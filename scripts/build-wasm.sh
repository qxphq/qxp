#!/bin/sh
# Builds qxp-wasm and writes the JS bindings to web/pkg/.
set -e
cd "$(dirname "$0")/.."
cargo build --locked -p qxp-wasm --profile wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir web/pkg target/wasm32-unknown-unknown/wasm/qxp_wasm.wasm
