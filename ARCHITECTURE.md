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

`qxp-protocol` owns strict deterministic-CBOR encoding and rejection, bounds
checks, key derivation, profile documents and their bindings, key validation,
relay identifiers and capability hashes, origin canonicalization, invitation
transcripts, signatures, HPKE packets, content encryption, and the
profile-update and group-state hash and tie-break rules. It performs no
network, filesystem, database, or UI I/O.

`qxp-client-core` owns peer records, handshakes, device sync, group state,
introductions and forwarding, duplicate suppression, send-token lifecycle
(including invitation-token retirement), blocking decisions, and the durable
"process then acknowledge" invariant.

Platform adapters own secure key storage, entropy, SQLite or other local
persistence, HTTPS and long-poll transport, APNs/FCM registration, UI,
permissions, application lifecycle, and optional QR/link presentation. The
core must not directly call platform services.

## Client-core boundary

`qxp-client-core` should be an event/effect state machine. Given a user action
or received bytes, it returns explicit effects such as `PersistEvent`,
`SendPacket`, and `AckRelayItem`. Platform code executes those effects and
supplies later inputs. This keeps protocol decisions deterministic and makes
the durable-store-before-acknowledgement invariant testable.

## Interoperability and bindings

Shared source is not sufficient for interoperability. Every implementation
must pass the normative vectors in `SPEC.md` §8, including the rejection cases
in §8.9. Beyond those, the project should maintain conformance tests for relay
status codes and idempotency, handshake retries, device-sync merge rules, and
group-state decisions.

Swift/Kotlin bindings may use UniFFI; web clients may compile the pure crates
to WASM. Bindings should expose a narrow byte-oriented API rather than Rust
internal data models.
