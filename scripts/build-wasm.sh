#!/bin/sh
# Builds qxp-wasm and writes the JS bindings to web/pkg/.
set -e
cd "$(dirname "$0")/.."
cargo build -p qxp-wasm --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/qxp_wasm.wasm
