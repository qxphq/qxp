#!/bin/sh
# Builds qxp-wasm and writes the JS bindings to web/pkg/.
#
#   scripts/build-wasm.sh
#
# Needs the wasm32-unknown-unknown Rust target (rustup target add
# wasm32-unknown-unknown) and wasm-bindgen-cli at exactly the version of the
# wasm-bindgen crate in Cargo.lock: the two must match.
set -e
cd "$(dirname "$0")/.."
cargo build --locked -p qxp-wasm --profile wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir web/pkg target/wasm32-unknown-unknown/wasm/qxp_wasm.wasm
