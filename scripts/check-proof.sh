#!/usr/bin/env bash
# Build the Lean development and ask the kernel what it actually rests on.
#
# A compiling proof and a proof are different things. `sorry` typechecks, so a
# green build can establish nothing, and an added axiom can make anything
# provable. The only reliable statement of what a theorem depends on comes from
# the kernel, which is what `#print axioms` reports.
#
# The audit file is generated from the sources rather than kept beside them, so
# a theorem added later cannot be the one nobody audited.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root/proof"

# elan reads proof/lean-toolchain, the way rustup reads rust-toolchain.toml. A
# Lean installed by the system would be whatever version that system has.
if ! command -v lake > /dev/null 2>&1; then
  if [ -x "$HOME/.elan/bin/lake" ]; then
    export PATH="$HOME/.elan/bin:$PATH"
  else
    echo "lake is missing; install elan: https://github.com/leanprover/elan"
    exit 1
  fi
fi

lake build

names="$(grep -hoE '^(@\[[^]]*\] )?theorem [A-Za-z_0-9]+' Bracket/*.lean |
  sed 's/.*theorem //' | sort -u)"

# A pattern that stops matching would audit nothing and still pass, which is
# the way a check rots without saying so.
count="$(printf '%s\n' "$names" | grep -c . || true)"
if [ "$count" -lt 10 ]; then
  echo "found only $count theorems to audit; the extraction pattern is stale"
  exit 1
fi

audit="$(mktemp "${TMPDIR:-/tmp}/bracket-audit-XXXXXX.lean")"
trap 'rm -f "$audit"' EXIT
{
  echo "import Bracket"
  printf '%s\n' "$names" | sed 's/^/#print axioms Bracket./'
} > "$audit"

report="$(lake env lean "$audit")"
echo "$report"

# Lean ships three axioms and they are the trusted base. Anything else, and in
# particular the one `sorry` leaves behind, means the claim is not established.
unexpected="$(sed -n 's/.*depends on axioms: \[\(.*\)\]/\1/p' <<< "$report" |
  tr ',' '\n' | tr -d ' ' | sort -u |
  grep -vx -e propext -e Quot.sound -e Classical.choice || true)"

if [ -n "$unexpected" ]; then
  echo "outside Lean's trusted base: $(tr '\n' ' ' <<< "$unexpected")"
  exit 1
fi

echo "$count theorems, nothing beyond Lean's own axioms"
