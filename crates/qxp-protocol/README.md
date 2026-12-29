# qxp-protocol

The qxp v0 wire format and cryptography (`SPEC.md` §0–§6), as pure functions.

**Layout** (`src/`):
- `b64.rs` — unpadded base64url.
- `blob.rs` — blob seal/open, the plaintext bound.
- `cbor.rs` — canonical CBOR with bounds and duplicate-key rejection.
- `event.rs` — event kinds, conversation IDs, signing and verification.
- `keys.rs` — profile keys, recovery phrases, validation.
- `origin.rs` — relay origin validation.
- `packet.rs` — HPKE packets, sealing and opening.
- `relay.rs` — capabilities and their hashes, credential derivation.
- `types.rs` — every CBOR object with its validation rules, plus the optional
  body keys qxp clients share (`CLIENT-CONVENTIONS.md`).
- `lib.rs` — errors, bounds (`§0.1–§0.2`), the §0.1 KDF and `§3.1` constant-time compare.

Normative vectors: `../../test-vectors.json` (§8).

**In scope:** deterministic CBOR with bounds, base64url, origin validation,
profile keys and recovery phrases, relay capabilities and send tokens,
event signing and verification, HPKE packets, blob encryption, and every
CBOR object with its validation rules.

**Out of scope:** state, decisions, and I/O. No network, storage, clock, or
randomness: callers pass in seeds and ephemeral bytes. Client behavior lives
in `qxp-client-core`.

**Tests:** `cargo test -p qxp-protocol` reproduces `test-vectors.json`,
including every `must_reject` input.

## Build and test

```sh
cargo test -p qxp-protocol
nix develop -c cargo test -p qxp-protocol   # Rust and the inputs from the flake
```
