#!/usr/bin/env bash
#
# Each mutation below changes behaviour; at least one test must fail for each.
# A survivor means either the tests do not cover that behaviour, or the two
# programs are genuinely equivalent, in which case say which in the output and
# pin the equivalence with a test.
#
# Run from anywhere: bash scripts/mutation-test.sh
set -u
cd "$(dirname "$0")/.." || exit 1
LIB=crates/core/src/lib.rs

if ! git diff --quiet -- "$LIB"; then
  echo "refusing to run: $LIB has uncommitted changes that would be discarded"
  exit 1
fi

run_one() { # label, search, replace
  git checkout -q -- "$LIB"
  if ! python3 - "$2" "$3" <<'PY'
import sys
p = "crates/core/src/lib.rs"
s = open(p).read()
old, new = sys.argv[1], sys.argv[2]
if old not in s:
    sys.exit(1)
open(p, "w").write(s.replace(old, new, 1))
PY
  then
    printf '%-46s %s\n' "$1" "STALE (target text not present)"
    stale=$((stale + 1))
    return
  fi
  if cargo test -q 2>&1 | grep -q 'FAILED\|error\[E'; then
    printf '%-46s %s\n' "$1" "killed"
  else
    printf '%-46s %s\n' "$1" "SURVIVED"
  fi
  git checkout -q -- "$LIB"
}

stale=0

printf '%-46s %s\n' "mutation" "outcome"
printf -- '-------------------------------------------------------\n'
run_one "identical fold: inclusive becomes strict" \
  "if theirs.lo <= self.lo && theirs.hi >= self.hi {" \
  "if theirs.lo < self.lo && theirs.hi > self.hi {"
run_one "Inside boundary: inclusive becomes strict" \
  "if theirs.lo >= self.lo && theirs.hi <= self.hi {" \
  "if theirs.lo > self.lo && theirs.hi < self.hi {"
run_one "Above becomes non-strict" \
  "if theirs.lo > self.hi {" "if theirs.lo >= self.hi {"
run_one "comparisons: Above test loosened" \
  "if self.hi_lo == Ordering::Less {" "if self.hi_lo != Ordering::Greater {"
run_one "comparisons: Brackets test loosened" \
  "if self.lo_lo != Ordering::Less && self.hi_hi != Ordering::Greater {" \
  "if self.lo_lo != Ordering::Less {"
run_one "band bounds dropped" \
  "if !(1..=BANDS).contains(&band) {" "if band > BANDS * 2 {"
run_one "inverted range accepted" \
  "if lo > hi {" "if lo > hi && false {"
printf -- '-------------------------------------------------------\n'

# Known equivalent mutant, kept visible so nobody reads it as a coverage hole.
# Containment claims every pair with a shared endpoint, so this branch is only
# reached when the high endpoints differ and the comparison cannot distinguish
# them. `covering_one_limit_implies_both_endpoints_differ` pins that.
run_one "CoversUpper boundary (known equivalent)" \
  "if theirs.hi > self.hi {" "if theirs.hi >= self.hi {"

git checkout -q -- "$LIB"
echo
echo "restored. clean suite:"
cargo test -q 2>&1 | grep -E 'test result: ok' | awk '{s+=$4} END {print "  tests passing: " s}'
git status --short "$LIB"

if [ "$stale" -gt 0 ]; then
  echo
  echo "$stale mutation(s) no longer match the code and tested nothing."
fi

exit $([ "$stale" -eq 0 ] && echo 0 || echo 1)
