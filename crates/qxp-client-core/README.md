# qxp-client-core

The qxp client as a state machine (`ARCHITECTURE.md`): everything a client
decides, with no I/O.

**In scope:** profile creation and recovery, provisioning and relay moves,
the outbox and the read cursor, the peer handshake, direct messages, device
sync, groups with join status, profile updates, blocking, duplicate
suppression, message history transfer (§5.5), shared settings, the JSON views
adapters render, backups, notification previews, and mailbox expiry.

**Out of scope:** network, storage, clock, randomness, and UI. Adapters:
`qxp-cli` (the library the CLI and the TUI share) and, through `qxp-wasm`,
the web client.

**Using the core** (the adapter contract, `ARCHITECTURE.md` "Client-core
boundary"): create (`Core::create` / `Core::recover`) or load `Core::load(save())`
the saved state; an opaque blob, CBOR of `State`; a `load` error means the
bytes do not open (truncated or newer app) and must never be saved over.
Each adapter loop:

1. `pending()` gives each lane's head `(id, HttpRequest)`; send it.
2. Hand the answer to `on_response(env, id, Outcome)`: `Ok` runs follow-ups,
   `Retry` (5xx, no answer) leaves the request at the head, `Rejected`
   drops it and its follow-ups.
3. `read_request(wait, device)` gives the mailbox read; hand its answer to
   `on_read(env, origin, Outcome)`. The cursor advances only after a packet is
   applied. `peek_request()` / `peek(body)` is the notification preview
   (no cursor, no state change).
4. Save `save()` and the effects from `take_effects()`, in **one**
   transaction, after every call (the caller's own step wrapper, not the
   core's). Then show or store each effect.
5. If the save fails: drop the core and reload the last good save. Keeping a
   core whose save failed would skip the effects that were lost.

**Layout** (`src/`): `lib.rs` — `Core`, effects, errors, lifecycle, relay
answers, profile, settings, invites, contacts, messages; `sync.rs` — §5.2
device sync records and events; `groups.rs` — §5.3 owner and member actions
and the group receive path; `recv.rs` — the §4 receive steps and §5.4 kinds;
`history.rs` — §5.5 message history; `messages.rs` — the §5.4/§5.5 change and
merge rules every client shares; `net.rs` — queued `Request`s and `Outcome`;
`state.rs` — the saved `State`; `settings.rs` — the shared-settings map;
`views.rs` — the JSON views; `backup.rs` — backups and `messages.json`.

**Tests:** `cargo test -p qxp-client-core` runs a deterministic simulator
with several profiles and devices, in-memory relays behind the real HTTP
router, and a controlled clock.

## Build and test

```sh
cargo test -p qxp-client-core
nix develop -c cargo test -p qxp-client-core   # Rust and the inputs from the flake
```
