# qxp-wasm

WebAssembly bindings that put `qxp-client-core` in the web client.

**In scope:** a `Client` class with the core's actions (`blob_upload` too),
the outbox and read requests, effects, and a state view; and the free
functions the web client calls instead of keeping its own copy of a rule:
blob seal/open, `blob_url` and `gif_url`, history pack/unpack, the message
change and history views (`message_change`, `message_history`), per-chat
settings, encrypted backup records, paths and `messages.json`, the saved state's
seal/open, file-name cutting (`fit_file_name`), the push key, `retryable`,
bounds, and base64. Keys, IDs, invitations, and records cross as base64url
strings; views and effects as JSON. Time and randomness come from the
browser (`Date.now`, `crypto.getRandomValues`).

**Out of scope:** storage, HTTP, and UI. The web adapter (`web/`) sends the
requests, stores `save()` with the effects in one transaction, and renders.

```sh
cargo test -p qxp-wasm  # the crate's own tests (seal, backup, history views)
scripts/build-wasm.sh   # writes web/pkg/
scripts/test-web.sh     # relay + bindings, tsc, Node and browser tests

nix develop             # rustc, cargo, wasm-bindgen-cli at Cargo.lock's
                        # version, nodejs, and the wasm32 target
scripts/build-wasm.sh
```

Prerequisites: see the headers of `scripts/build-wasm.sh` and
`scripts/test-web.sh` (Node, `tsc`, the wasm target, `wasm-bindgen-cli`,
Chromium).
