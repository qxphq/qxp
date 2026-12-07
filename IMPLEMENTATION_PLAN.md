# qxp implementation plan

Non-normative. Order of work for the Rust core library, the relay server, and
the web client.
`SPEC.md` is the source of truth and `ARCHITECTURE.md` defines the crate
boundaries; this plan only sets the order and the gate for each step.

## Layout

A Cargo workspace in `crates/`, in this repository:

```text
crates/
  qxp-protocol/     pure primitives, no I/O
  qxp-relay/        relay server
  qxp-client-core/  client state machine, no I/O
  qxp-cli/          reference client (thin platform adapter)
  qxp-wasm/         WASM bindings for the web client
web/                the web client (PWA)
assets/             logo and icon generator
```

`target/` goes in `.gitignore`. `scripts/github-push.sh` publishes the whole
repository, so the code ships with the spec.

## Prerequisites

- Rust stable via rustup, installed per user.
- Crates from crates.io, fetched on first build.

## Dependencies

Pure Rust, so the same crates build for WASM.

| Need | Crate |
|---|---|
| Ed25519 signing, strict verification | `ed25519-dalek` |
| Profile-key check, Ed25519-to-X25519 | `curve25519-dalek` |
| HPKE | `hpke` (`x25519`), `rand_core` (traits only) |
| SHA-256, HKDF | `sha2`, `hkdf` |
| CBOR | `ciborium`, `serde`, `serde_bytes` |
| Recovery words | `bip39` (no default features) |
| Relay HTTP and storage | `axum`, `tokio`, `rusqlite` |
| CLI HTTP client | `ureq` (`rustls`) |
| WASM bindings | `wasm-bindgen`, `js-sys`, `getrandom` (`js`), `serde_json` |
| Test only: libsodium cross-check | `libsodium-sys` (needs libsodium headers) |

Hand-written: origin validation, the X25519 private-key conversion, unpadded
base64url. The core takes randomness as input and needs no RNG crate; `hpke`
receives the caller's ephemeral bytes through a one-shot `rand_core::RngCore`.
Decoders reject trailing bytes after a CBOR object.

## Steps

Each step ends at its gate. Do not start the next step before the gate
passes.

### 1. `qxp-protocol`

CBOR types and encoding, key derivation, profile-key validation, origin
validation, send tokens, capability hashes, event signing and verification,
HPKE packets.

Check first, before building on them:

- `ciborium` with `serde` rejects duplicate keys for fields it reads, and
  encodes structs byte-for-byte as in `test-vectors.json`.
- libsodium rejects the mixed-order key `9599…99` (`must_reject`), as
  `SPEC.md` §0.3 claims.

If either fails, change the spec first.

**Gate:** one test loads `test-vectors.json`, reproduces every value, and
rejects every `must_reject` input.

### 2. `qxp-relay`

The relay of `SPEC.md` §2: create mailbox, register, revoke, and revoke-all
send tokens, add packet, long-poll read with `last`. SQLite storage; one
table per log with position, packet, and expiry. An admin command creates
provisioning records. Push (§6) comes later.

Built before the client core because it is small, fully specified, and every
later test needs it.

**Gate:** tests for every status code, idempotent retries, positions and
`last`, `ttl` clamping, size bounds, and expiry.

### 3. `qxp-client-core`

Event/effect state machine (`ARCHITECTURE.md`), in the spec's order:

1. profile creation and recovery;
2. provisioning, sending, and the read loop with its cursor;
3. peer handshake;
4. direct messages;
5. device sync;
6. groups, with join status and leaving;
7. profile update and relay moves;
8. blocking.

Test with a deterministic simulator: several profiles and devices, an
in-memory relay, and controlled clock and packet order.

**Gate:** simulator scenarios pass for:

- a stale device's sync reply not overwriting newer data;
- the handshake race (other devices keep a new contact's first messages);
- leaving a group, then being added again;
- a relay that loses its log;
- every rule above in the normal, in-order case.

### 4. `qxp-cli`

Thin adapter: SQLite, HTTP client, terminal. Exercises the core against the
real relay and serves as the model for the web adapter.

**Gate:** two profiles with two devices each, on a local relay, complete a
handshake, direct messages, a group, a block, and a recovery.

### 5. Web client (PWA)

The only client app. Plain JavaScript modules and HTML: no framework, no
bundler, no build step beyond `wasm-bindgen`. Types are JSDoc comments
checked by `tsc --noEmit`, a development tool only. The DOM is built by one
helper that sets text, never HTML, and a strict Content-Security-Policy
allows only the app's own scripts.

1. Relay CORS: `SPEC.md` first (relays answer browser preflights; no
   cookies, so any origin), then `qxp-relay`.
2. `qxp-wasm`: `qxp-client-core` behind a narrow API (actions, `pending`,
   `on_response`, `read_request`, `on_read`, effects, state snapshots). Time
   and randomness come from the browser through `js-sys` and `getrandom`.
3. `web/` adapter: IndexedDB with one transaction per core call, `fetch`
   with a long-poll read, `crypto.getRandomValues`, Web Locks so one tab owns
   the profile, `navigator.storage.persist()` with a warning if refused.
4. `web/` UI: onboarding (create with recovery phrase, provision, recover),
   chats (direct and group, text and replies), contacts (share and paste
   invitations, block), groups (create, members, join or decline, leave),
   settings (name and bio, recovery phrase, relay move). Local only: pin,
   mute, archive, drafts, unread, search, delete for me.
5. PWA shell: manifest, icons from `assets/` (add a `web` platform to the
   generator), a service worker that caches the app for offline start.

**Gate:**

- the step 4 scenarios pass through `qxp-wasm` under Node against a local
  relay, with an in-memory store;
- installed to the home screen on an iPhone and on a desktop browser, two
  profiles complete a handshake, direct messages, a group, a block, and a
  recovery.

### 6. Later

- Push (§6) as Web Push: a `webpush` provider, and a submit flag so the
  relay pushes only for packets worth a notification. `SPEC.md` first.
- Encrypted export and import of the local state.

## Rules while implementing

- When code exposes an ambiguity in the spec, fix `SPEC.md` first, then the
  code.
- When a rule has no vector yet, add one to `scripts/gen-test-vectors.py`.
