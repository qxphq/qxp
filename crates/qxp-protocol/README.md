# qxp-protocol

The qxp v0 wire format and cryptography (`SPEC.md` §0–§5), as pure functions.

**In scope:** deterministic CBOR with bounds, base64url, origin validation,
profile keys and recovery phrases, relay capabilities and send tokens,
event signing and verification, HPKE packets, blob encryption, and every
CBOR object with its validation rules.

**Out of scope:** state, decisions, and I/O. No network, storage, clock, or
randomness: callers pass in seeds and ephemeral bytes. Client behavior lives
in `qxp-client-core`.

**Tests:** `cargo test -p qxp-protocol` reproduces `test-vectors.json`,
including every `must_reject` input.
