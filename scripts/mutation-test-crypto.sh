#!/usr/bin/env bash
#
# Breaks the bit-proof verifier in specific ways and requires the suite to
# notice. A rejection test that still passes when verification is sabotaged is
# not testing anything.
set -u
cd "$(dirname "$0")/.." || exit 1
SRC=crates/core/src/bit_proof.rs

if ! git diff --quiet -- "$SRC"; then
  echo "refusing to run: $SRC has uncommitted changes that would be discarded"
  exit 1
fi

run_one() { # label, search, replace
  git checkout -q -- "$SRC"
  if ! python3 - "$2" "$3" <<'PY'
import sys
p = "crates/core/src/bit_proof.rs"
s = open(p).read()
old, new = sys.argv[1], sys.argv[2]
if old not in s:
    sys.exit(1)
open(p, "w").write(s.replace(old, new, 1))
PY
  then
    printf '%-52s %s\n' "$1" "STALE (target text not present)"
    stale=$((stale + 1))
    return
  fi
  out=$(cargo test -q 2>&1)
  if printf '%s' "$out" | grep -q 'FAILED\|error\[E'; then
    which=$(printf '%s' "$out" | grep -oE "^thread '[a-z_]+'" | sort -u | tr '\n' ' ')
    printf '%-52s killed by %s\n' "$1" "${which:-compile error}"
  else
    printf '%-52s %s\n' "$1" "SURVIVED"
  fi
  git checkout -q -- "$SRC"
}

stale=0

printf '%-52s %s\n' "sabotage" "outcome"
printf -- '---------------------------------------------------------------\n'

run_one "verifier always accepts" \
  "        let BitProof { e, z } = &self.proof;" \
  "        if true { return true; }
        let BitProof { e, z } = &self.proof;"

run_one "the challenge sum is never checked" \
  "        e[0] + e[1] == challenge(public, &self.ciphertext, &a, &b)" \
  "        let _ = challenge(public, &self.ciphertext, &a, &b);
        true"

run_one "the generator commitment is left out of the hash" \
  "        e[0] + e[1] == challenge(public, &self.ciphertext, &a, &b)" \
  "        e[0] + e[1] == challenge(public, &self.ciphertext, &b, &b)"

run_one "only branch zero's commitment is derived" \
  "        for branch in 0..2 {" \
  "        for branch in 0..1 {"

run_one "both branches derive from branch zero's challenge" \
  "            a[branch] = RistrettoPoint::mul_base(&z[branch]) - e[branch] * self.ciphertext.c1;" \
  "            a[branch] = RistrettoPoint::mul_base(&z[branch]) - e[0] * self.ciphertext.c1;"

# Dropping the key or the ciphertext from the hash is an equivalent mutation
# now, not a gap: a verifier derives a = zG - e*c1 and b = zP - e(c2 - iG), so
# hashing a and b already binds c1, c2 and the key. The sabotages below go at
# what the derivation itself rests on instead.
run_one "the response is not bound to the challenge" \
  "        z[real] = nonce + e_real * mask;" \
  "        z[real] = nonce + e_fake * mask;"

run_one "the fabricated branch is not fabricated" \
  "        a[fake] = RistrettoPoint::mul_base(&z_fake) - e_fake * ciphertext.c1;" \
  "        a[fake] = RistrettoPoint::mul_base(&z_fake);"

run_one "the transcript label is dropped" \
  "    hasher.update(TRANSCRIPT_LABEL);" \
  "    // label omitted"

run_one "ciphertext dropped from the challenge transcript" \
  "    hasher.update(ciphertext.c1.compress().as_bytes());
    hasher.update(ciphertext.c2.compress().as_bytes());" \
  "    // ciphertext omitted"

run_one "branch target ignores which branch it is" \
  "    ciphertext.c2 - RistrettoPoint::mul_base(&Scalar::from(branch as u64))" \
  "    ciphertext.c2"

run_one "non-canonical encodings accepted on parse" \
  "            *scalar = Option::<Scalar>::from(Scalar::from_canonical_bytes(raw))?;" \
  "            *scalar = Scalar::from_bytes_mod_order(raw);"

printf -- '---------------------------------------------------------------\n'
git checkout -q -- "$SRC"
echo
if [ "$stale" -gt 0 ]; then
  echo
  echo "$stale sabotage(s) no longer match the code and tested nothing."
  echo "Re-aim them at what the verifier does now, or delete them."
fi

echo "restored. clean suite:"
cargo test -q 2>&1 | grep -E 'test result: ok' | awk '{s+=$4} END {print "  tests passing: " s}'
git status --short "$SRC"

exit $([ "$stale" -eq 0 ] && echo 0 || echo 1)
