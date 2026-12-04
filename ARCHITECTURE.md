# qxp architecture

This document is non-normative implementation guidance. `SPEC.md` defines
interoperable protocol behavior; this document defines how qxp clients should
share that behavior without coupling platform code to the core.

## Crate boundaries

```text
qxp-protocol       Pure protocol primitives
qxp-client-core    Client state machine and durable-state rules
platform adapters  iOS / Android / desktop / web
```

`qxp-protocol` owns deterministic-CBOR encoding, duplicate-key rejection,
bounds checks, key derivation and the Ed25519-to-X25519 conversion, key
validation, origin validation, relay identifiers, derived send tokens,
capability hashes, event signing and verification, and HPKE packets. It
performs no network, filesystem, database, or UI I/O.

`qxp-client-core` owns peer records, handshakes, device sync, group state
and joins, duplicate suppression, token registration and revocation
(including invitation-token retirement), blocking decisions, and the durable
"process, then advance the cursor" invariant.

Platform adapters own secure key storage, entropy, SQLite or other local
persistence, HTTPS and long-poll transport, APNs/FCM registration, UI,
permissions, application lifecycle, and optional QR/link presentation. The
core must not directly call platform services.

## Client-core boundary

`qxp-client-core` is an event/effect state machine. Every call takes the
time and fresh random bytes from the adapter. A user action, a relay response,
or a read result changes the core's state, may queue relay requests in its
outbox, and may emit effects such as a message to store or an invitation to
show. After each call the adapter saves the core state and the drained effects
in one transaction. The cursor and the outbox are part of that state, so
"durably record, then advance the cursor" and "never lose a queued send" hold
by construction. The adapter sends the head request of each outbox lane (one
lane per mailbox) and reports the HTTP status back. This keeps protocol
decisions deterministic and testable with a simulator.

## Interoperability and bindings

Shared source is not sufficient for interoperability. Every implementation
must pass the normative vectors in `test-vectors.json` (`SPEC.md` §8),
including the `must_reject` cases. Beyond those, the project should maintain conformance tests for relay
status codes and idempotency, handshake retries, device sync, and group-state
decisions.

Swift/Kotlin bindings may use UniFFI; web clients may compile the pure crates
to WASM. Bindings should expose a narrow byte-oriented API rather than Rust
internal data models.
