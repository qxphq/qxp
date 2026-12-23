#!/bin/sh
# Builds the relay and the WASM bindings, type-checks web/src, then runs the
# web tests under Node. Needs what scripts/build-wasm.sh names (the wasm32
# target, wasm-bindgen-cli) plus Node and tsc. Writes web/pkg/ and target/.
# The browser test needs Chromium (QXP_CHROME or a Playwright cache); without
# it, it is skipped and the run fails.
# QXP_SHOTS=<dir> saves screenshots.
set -e
cd "$(dirname "$0")/.."
cargo build -p qxp-relay
./scripts/build-wasm.sh
tsc -p web
out=$(mktemp)
trap 'rm -f "$out"' EXIT
node --test web/test/ | tee "$out"
# The pipe hides node's exit status: read the counts. A cancelled test
# (one that timed out) is a failure too.
grep -q '^ℹ fail 0$' "$out" && grep -q '^ℹ cancelled 0$' "$out" || exit 1
# A skipped test is not a passed one: the gate would hide every browser journey.
if ! grep -q '^ℹ skipped 0$' "$out"; then
  echo 'A test was skipped: no Chromium found? Set QXP_CHROME.' >&2
  exit 1
fi
