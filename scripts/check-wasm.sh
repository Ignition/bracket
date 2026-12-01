#!/usr/bin/env bash
#
# Drives both protocol legs through the real wasm bindings, the same functions
# the page calls, and checks the JSON shapes the page relies on.
#
# This is the only automated check that crosses the wasm boundary, and the only
# thing that can tell whether an optimised module still loads: a stale binaryen
# corrupts wasm-bindgen's externref table, and no Rust test notices. So the
# module under test is optimised exactly as the shipped one is.
set -u
cd "$(dirname "$0")/.." || exit 1

# A distribution's default node is often older than this tooling accepts, so
# prefer the newest one nvm has when there is one.
for candidate in "$HOME"/.nvm/versions/node/v2*/bin; do
  [ -d "$candidate" ] && NODE_BIN="$candidate"
done
export PATH="${NODE_BIN:-}:$PATH"

OUT=target/pkg-node
wasm-pack build crates/wasm --target nodejs --out-dir "../../$OUT" --release 2>&1 \
  | grep -E "error|Done" | tail -2

# The same optimiser and flags build.py uses on the browser module. Keep them
# in step: testing an unoptimised module would miss the one failure this check
# exists to catch.
OPT=node_modules/.bin/wasm-opt
if [ -x "$OPT" ]; then
  "$OPT" -O2 --strip-debug --strip-producers --strip-target-features \
    "$OUT/bracket_wasm_bg.wasm" -o "$OUT/opt.wasm" || exit 1
  mv "$OUT/opt.wasm" "$OUT/bracket_wasm_bg.wasm"
else
  # The bindings are still worth exercising on a checkout that has not run
  # npm ci, but say so: the failure this check exists to catch only appears
  # once the module has been through the optimiser.
  echo "  note: $OPT is missing, so the OPTIMISED module is NOT covered (run npm ci)"
fi

WASM_PKG="$(pwd)/$OUT/bracket_wasm.js" node crates/wasm/tests/smoke.js
