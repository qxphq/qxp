# qxp-wasm

WebAssembly bindings that put `qxp-client-core` in the web client.

**In scope:** a `Client` class with the core's actions, the outbox and read
requests, effects, and a state view; and the free functions the web client
calls instead of keeping its own copy of a rule: blob seal/open, history
pack/unpack, per-chat settings, backup tar headers and `messages.json`, the
saved state's seal/open, the push key, bounds, and base64. Keys, IDs,
invitations, and records cross as base64url strings; views and effects as
JSON. Time and randomness come from the browser (`Date.now`,
`crypto.getRandomValues`).

**Out of scope:** storage, HTTP, and UI. The web adapter (`web/`) sends the
requests, stores `save()` with the effects in one transaction, and renders.

```sh
scripts/build-wasm.sh   # writes web/pkg/
scripts/test-web.sh     # gate test under Node against a real relay
```

Prerequisites: see the header of `scripts/build-wasm.sh`.
