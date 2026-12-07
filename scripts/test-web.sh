#!/bin/sh
# Builds the relay and the WASM bindings, then runs the web tests under Node.
set -e
cd "$(dirname "$0")/.."
cargo build -p qxp-relay
./scripts/build-wasm.sh
node --test web/test/
