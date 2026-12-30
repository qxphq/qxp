# qxp architecture

This document is non-normative implementation guidance. `SPEC.md` defines
interoperable protocol behavior; this document defines how qxp clients should
share that behavior without coupling platform code to the core, and
`CLIENT-CONVENTIONS.md` holds what the clients share on top of the protocol.

## Crate boundaries

```text
qxp-protocol       Pure protocol primitives
qxp-client-core    Client state machine and durable-state rules
platform adapters  CLI and TUI (sharing qxp-cli's library), web (PWA)
```

`qxp-protocol` owns deterministic-CBOR encoding, duplicate-key rejection,
bounds checks, key derivation and the Ed25519-to-X25519 conversion, key
validation, origin validation, relay identifiers, derived send tokens,
capability hashes, event signing and verification, HPKE packets, and blob
encryption. It
performs no network, filesystem, database, or UI I/O.

`qxp-client-core` owns peer records, handshakes, contact requests waiting
for the user and releasing them, device sync, group state
and joins, duplicate suppression, token registration and revocation
(including invitation-token retirement), blocking decisions, and the durable
"process, then advance the cursor" invariant.

Platform adapters own secure key storage, entropy, SQLite or other local
persistence, HTTPS and long-poll transport, push registration, UI,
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
lane per mailbox) and reports the HTTP status back; a contact request
(`SPEC.md` §3.4) carries no `Authorization` header. This keeps protocol
decisions deterministic and testable with a simulator.

Blobs (`SPEC.md` §2.4) stay out of the core state: a file can be large, and
the state is saved after every call. The adapter seals the file, uploads it
with the request the core builds, then passes the resulting `file` to the
core's send call. Fetching, decrypting, and keeping received files is
adapter work too.

History transfer (`SPEC.md` §5.5): the core keeps device records and
requests waiting for an answer; the clients pack it (the core's
`pack_history`), upload, fetch, and merge. Their UX is in
`CLIENT-CONVENTIONS.md`.

## Clients

The clients are the web client (also inside the desktop app, `qxp-app`),
the terminal client (`qxp`), and the command line client (`qxp-cli`);
the last two share `qxp-cli`'s library as their adapter. They are each
other's devices, so they must agree on everything one device writes and
another reads.

- **One copy of every shared format.** What one device writes and another
  reads lives in `qxp-client-core`, never in a client: the protocol's
  objects, the shared settings, history parts (`pack_history`),
  messages as JSON (`views`), and backups (`backup`: a passphrase-encrypted
  stream of `messages.json` and the files, which any client restores).
  The web client reaches them through `qxp-wasm`. Each is pinned by a
  vector (`SPEC.md` §8) or a core test.
- **What is left to each client** is how it shows things: unread counts,
  receipts per message, notifications, local cleanup.

What clients otherwise share — extra body keys, pictures, settings keys,
notices, cleanup, push display, outside services — is in
`CLIENT-CONVENTIONS.md`.

Features by client (`-`: left out on purpose):

| Feature | Web | TUI | CLI |
|---|---|---|---|
| Messages, replies, reactions, edits, deletes | yes | yes | yes |
| Markdown in message text | yes | - | - |
| Forward | yes | yes | - |
| Files | yes | yes | yes |
| Pictures shown | yes | yes | - |
| Pictures sent together, as one gallery | yes | - | - |
| Photos shrunk on send | yes | - | - |
| Voice messages: record / play | yes | - / open | send file |
| GIF search, places | yes | - | - |
| Contact cards, requests | yes | yes | yes |
| Invitation QR, scanned by a phone | yes | - | - |
| Join a relay that hands out invites (open invites) | yes | - | - |
| Groups | yes | yes, no picture | yes |
| Receipts and typing | yes | yes | send only |
| Presence | yes | yes | - |
| Pin, mute, archive | yes | yes | - |
| Mark as unread | yes | - | - |
| Own bubble color per chat | yes | - | - |
| Devices, history to and from | yes | yes | - |
| Push notifications | yes | - | - |
| Desktop notifications | yes | yes | - |
| Search | yes | - | - |
| Export, message cleanup | yes | yes | - |
| Backup and restore | desktop app | yes | - |
| Profile photo, account deletion when away | yes | yes | photo |
| Move to another relay | yes | yes | yes |
| Transcribing voice messages (own server) | yes | yes | - |
| Link to the project page, about.qxp.chat | yes | - | - |

A change to what a client does updates this table.

## Implementation order and libraries

Implement profile creation and recovery first. Then implement relay
provisioning and delivery, then the peer handshake, then direct messages, and
then device sync. Groups and optional push build on those parts.

For `SPEC.md` §0.3 and §1.1: libsodium's
`crypto_sign_ed25519_pk_to_curve25519` performs the key check while
converting, and fails otherwise, and `crypto_sign_ed25519_sk_to_curve25519`
converts the private key; libsodium's `crypto_sign_verify_detached` and
ed25519-dalek's `verify_strict` apply the signature rules.

## Interoperability and bindings

Shared source is not sufficient for interoperability. Every implementation
must pass the normative vectors in `test-vectors.json` (`SPEC.md` §8),
including the `must_reject` cases. Beyond those, the project should maintain conformance tests for relay
status codes and idempotency, handshake retries, device sync, and group-state
decisions.

The web client compiles the pure crates to WASM. Bindings should expose a
narrow byte-oriented API rather than Rust internal data models.
