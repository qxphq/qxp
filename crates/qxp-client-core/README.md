# qxp-client-core

The qxp client as a state machine (`ARCHITECTURE.md`): everything a client
decides, with no I/O.

**In scope:** profile creation and recovery, provisioning and relay moves,
the outbox and the read cursor, the peer handshake, direct messages, device
sync, groups with join status, profile updates, blocking, and duplicate
suppression.

**Out of scope:** network, storage, clock, randomness, and UI. The adapter
passes in time and random bytes, sends the HTTP requests the core queues,
reports the results, and saves the state together with the effects after
every call. Adapters: `qxp-cli` and, through `qxp-wasm`, the web client.

**Tests:** `cargo test -p qxp-client-core` runs a deterministic simulator
with several profiles and devices, in-memory relays behind the real HTTP
router, and a controlled clock.
