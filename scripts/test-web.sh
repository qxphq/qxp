#!/bin/sh
# Builds the relay and the WASM bindings, type-checks web/src, then runs the
# web tests under Node. The browser test needs Chromium (QXP_CHROME or a
# Playwright cache) and is skipped without it; QXP_SHOTS=<dir> saves
# screenshots.
set -e
cd "$(dirname "$0")/.."
cargo build -p qxp-relay
./scripts/build-wasm.sh
tsc -p web
node --test web/test/
