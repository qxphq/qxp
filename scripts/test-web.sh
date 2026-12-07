#!/bin/sh
# Builds the relay and the WASM bindings, type-checks web/src, then runs the
# web tests under Node.
set -e
cd "$(dirname "$0")/.."
cargo build -p qxp-relay
./scripts/build-wasm.sh
tsc -p web
node --test web/test/
