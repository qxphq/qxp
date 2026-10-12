# qxp Protocol — Version 0

qxp is a small end-to-end encrypted messaging protocol for trusted circles.
Clients own identity and chat state. Relays are replaceable, identity-blind
mailboxes for opaque encrypted delivery packets.

qxp deliberately has no forward secrecy (a leaked key exposes past messages),
no post-compromise security (a leaked key keeps exposing future ones), no
global ordering, exactly-once delivery, per-device identity, or
individual-device revocation. Relay loss may lose queued packets and makes
the profile unreachable by peers until it provisions a new relay and
re-invites them (§3.2). Losing every profile copy and the recovery phrase
loses the profile.

## Read this first

This specification has two jobs: describe what qxp means to a human and state
the exact bytes independent clients must produce. Read this section first; the
remaining sections are the precise rules an implementation follows.

### The mental model

There are only three actors:

- **A profile** is one person's qxp identity. It can be used on several
  devices, which all share that profile's keys and local chat state.
- **A relay** is a simple internet mailbox service. It stores and forwards
  encrypted blobs; it cannot read messages or identify qxp users from them.
- **A peer** is a profile the user has explicitly added and trusts.

When Alice sends Bob a text, qxp creates a signed, encrypted event, seals it
in a delivery packet only Bob's profile can open, and submits that packet to
Bob's relay. Bob's devices fetch the packet, open it, verify Alice's signature
and permissions, save the result, then tell the relay it can delete that
queued copy. The relay never needs to understand the text, group, or sender.

Alice needs Bob's public **destination** (relay web address and mailbox ID)
and a secret **send token** Bob issued to Alice. If Bob blocks Alice, Bob
revokes that token. The relay then rejects Alice's future packets before
storing them or creating a push notification.

### Small glossary

| Term | Plain meaning |
|---|---|
| Profile | One user's recoverable identity, shared by their devices. |
| Profile document | The public part of a profile: its signing and encryption public keys. Think “contact card,” not a server account. |
| Relay origin | The relay's base web address, such as `https://relay.example`, without a mailbox path. |
| Mailbox | One profile's encrypted inbox at one relay. |
| Destination | The public address of a mailbox: relay URL plus mailbox ID. |
| Send token | A random secret that grants one peer permission to put packets in one mailbox. |
| Subscription | One device's independent queue for a mailbox. |
| Delivery packet | The encrypted blob the relay stores. Only its intended profile can open it. |
| Envelope | The signed, encrypted event inside a delivery packet; identical for every recipient. |
| Capability | A random secret that grants exactly one relay permission. A send token is one kind of capability. |

### Crypto words used here

qxp does not ask an application author to invent cryptography. Use maintained
libraries for the algorithms named below and follow the inputs exactly.

- A **hash** is a fixed-size fingerprint of bytes, used for IDs and integrity
  checks rather than encryption.
- A **signature** proves that the holder of a private signing key approved
  bytes; anyone with the public key can verify it.
- A **MAC** proves that someone holding a secret produced some bytes.
- A **KDF** (key-derivation function) turns one secret into named sub-keys.
- **AEAD** is encryption that also checks attached, unencrypted data.
- A **transcript** is the exact sequence of bytes that gets signed, MACed, or
  hashed.
- **Encryption** hides bytes from everyone except the matching decryption key.
- **HPKE** is public-key encryption used to give each recipient an encrypted
  copy of an event's temporary content key; to “open” a packet is to decrypt
  it with the recipient's private key.
- **CBOR** is a compact binary format. “Deterministic CBOR” means every
  implementation serializes the same value into identical bytes before signing
  or hashing.

### Normal implementation order

Implement profile creation and recovery first, then relay provisioning and
delivery, then the peer handshake, then encrypted direct messages. Groups and
optional push build on those pieces. `ARCHITECTURE.md` describes how to put the
shared protocol logic in a Rust core without putting platform code in it.

## 0. Conventions

The terms MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are interpreted as in
RFC 2119 (BCP 14). All maps use deterministic CBOR (RFC 8949): definite lengths,
shortest integer encoding, deterministic map-key order, no duplicate keys,
and text-string keys. Unknown keys MUST be ignored unless stated otherwise.
Values written as `["qxp-...", ...]` are deterministic CBOR arrays of the
listed values; the quoted string is that rule's domain string. Throughout this
document, `text`, `uint`, and `h'...'` denote CBOR text strings, unsigned
integers, and byte strings; `any` is any CBOR value; a trailing `?` marks an
optional value; and `...` in an array means repetition.
Algorithms and versions are fixed in v0; there is no negotiation.

| Purpose | Algorithm |
|---|---|
| Hash | SHA-256 |
| Message authentication (MAC) | HMAC-SHA-256 |
| Key derivation (KDF) | HKDF-SHA-256 |
| Signatures | Ed25519 |
| Recipient encryption | HPKE RFC 9180 base mode, X25519/HKDF-SHA256/ChaCha20Poly1305 |
| Content encryption | ChaCha20-Poly1305 |
| Recovery words | BIP-39 English, 128 random bits |

All hashes, KDF `info` values, transcripts, and associated-data values include
the domain string shown in their rule. HKDF is always invoked as
`HKDF-SHA256(salt, ikm, info, L)`: extract with the named salt (an empty salt
is the RFC 5869 zero-string salt), then expand with `info` to `L` bytes.
Every HKDF call in this document is written in that argument order. qxp keys
and transcripts MUST NOT be reused by another protocol. Timestamps are
unsigned Unix milliseconds; random
identifiers and capabilities are 32 random bytes; binary values are CBOR byte
strings; and implementations MUST limit attacker-controlled input before
allocating or retaining it.

v0 fixes these bounds: an encoded qxp object MUST NOT exceed 65536 bytes; a
`text` body MUST NOT exceed 8192 bytes; `name` and `bio` MUST NOT exceed 256
bytes each; a group-state MUST NOT list more than 256 members; and a canonical
relay origin MUST NOT exceed 512 bytes. Producers MUST stay within these
bounds, and receivers MUST reject oversized input before parsing, decrypting,
or allocating for it. The 65536-byte object bound is authoritative: a
256-member group-state with large relay origins may not fit in it, so
producers MUST verify the full encoded size before sending a state; the
member cap is a ceiling, not a target.

Peer invitations and relay-provisioning records are deterministic-CBOR objects.
How they are shared is out of scope. QR, links, NFC, or copied files are
optional encodings and MUST keep secrets out of HTTP paths and query strings.
The test vectors in §8 pin these byte-exact rules down; a compliant
implementation MUST reproduce them.

## 1. Profile

This section defines the durable, user-owned identity from which all profile
keys are derived. There is no central qxp account service.

### 1.1 Seed and keys

A profile starts with 16 random bytes, `profile_seed`, shown to the user for
recovery as a 12-word BIP-39 English phrase (no passphrase). The words encode
the 16 bytes directly; do not run BIP-39 seed derivation on them. The derived
keys are 32 bytes but only as strong as the 128-bit seed.

```text
; HKDF-SHA256(salt, ikm, info, L) — salt first, then input key material (§0).
sign_seed    = HKDF-SHA256("", profile_seed, "qxp-profile-sign-v0", 32)
decrypt_seed = HKDF-SHA256("", profile_seed, "qxp-profile-decrypt-v0", 32)
sign_public_key   = Ed25519 public key generated from the seed sign_seed
decrypt_public_key = X25519 public key generated from the private key decrypt_seed
profile_id   = SHA-256("qxp-profile-id-v0" || sign_public_key)
```

`sign_public_key` is the 32-byte Ed25519 verification key belonging to
`sign_seed`; `decrypt_public_key` is the 32-byte X25519 public key belonging to
`decrypt_seed`. `profile_id` is a hash of the signing public key.
`sign_seed` is an Ed25519 seed. `decrypt_seed` is an X25519 private key;
standard X25519 libraries apply the required key clamping. Every device for a
profile has these same keys, and the profile document's `sign_key` is
`sign_public_key` and its `decrypt_key` is `decrypt_public_key` (§1.2).

### 1.2 Profile document

A profile document is the public contact card shared during a handshake. It is
safe to give to a peer, but does not by itself establish trust.

```js
{ "v": 0, "sign_key": h'32 bytes', "decrypt_key": h'32 bytes' }
```

`profile_id` identifies the signing key, but does not authenticate the full
document or prove a relation between its public keys. A document is trusted
only through the handshake or a trusted group introduction. Invalid Ed25519 or
X25519 encodings MUST be rejected.

## 2. Relay

This section defines the intentionally simple server side: creating an inbox,
granting a peer permission to submit to it, and queuing opaque packets for
devices.

A relay knows mailboxes, subscriptions, opaque packets, and provisioning
invites. It does not know profiles, contacts, conversations, groups, or
plaintext. Its API uses HTTPS with `Content-Type: application/cbor` for the
deterministic-CBOR request and response bodies defined here. A successful
request returns 2xx; a rejected request returns 4xx, and response bodies are
defined only for success. Clients treat any non-2xx status as failure. 5xx
responses and network failures are transient; clients MAY retry any request.
Mailbox and subscription creation are idempotent under retry (§2.2, §2.3);
other retries are harmless (a retried send-token creation may mint an extra
unused token). `mailbox_id`
and `subscription_id` appear in request paths as the unpadded base64url of
their 32 bytes.

### 2.1 Origin and capabilities

A relay origin is the relay's base web address, written in one unambiguous
form so every client derives the same credentials. A client canonicalizes an
origin by parsing it as an HTTPS URL and serializing scheme, host, and port:
the scheme is lowercase `https`; the host is ASCII (IDN names convert to
lowercase punycode, IPv4 literals are dotted decimal, IPv6 literals are
lowercase and bracketed per RFC 5952); a single trailing dot in the host is
removed; a decimal port appears only if not 443. Origins with user
information, a path other than empty or `/`, a query, a fragment, or a
non-HTTPS scheme MUST be rejected.

Capabilities are 32-byte bearer secrets: whoever has one gets its associated
permission, much like an unguessable password. They are sent only as:

```text
Authorization: qxp <unpadded-base64url(capability)>
```

They MUST NOT occur in URLs or logs, and outside the provisioning exchanges
defined in this section they MUST NOT occur in request or response bodies.
The only permitted plaintext appearances are: an `invite_cap` in an
out-of-band provisioning record and its `Authorization` header (§2.2), a new
`send_token` in the send-token creation response and in a revocation request
body (§2.3), and a `subscription_cap` in its creation request (§2.3). Relays
store only:

```text
cap_hash = SHA-256("qxp-relay-cap-v0" || capability)
```

For a relay origin, derive:

```text
; HKDF-SHA256(salt, ikm, info, L) — salt first, then input key material (§0).
relay_root = HKDF-SHA256(
  SHA-256("qxp-relay-origin-v0" || relay_origin), profile_seed,
  "qxp-relay-root-v0", 32)
mailbox_id   = SHA-256("qxp-relay-mailbox-v0" || relay_root)
owner_cap    = HKDF-SHA256("", relay_root, "qxp-relay-owner-v0", 32)
```

### 2.2 Provisioning and destination

An administrator supplies this outside qxp:

```js
{ "v": 0, "type": "relay-provisioning", "origin": "https://relay.example",
  "invite_cap": h'32 random bytes' }
```

The client canonicalizes the origin, derives credentials, and creates a
mailbox:

```text
POST /v0/mailboxes
Authorization: qxp <invite_cap>

{ "mailbox_id": h'32 bytes', "owner_cap_hash": h'32 bytes' }
```

On success the relay consumes the invite and returns:

```js
{ "limits": { "max_packet": uint, "max_ttl": uint } }
```

`max_packet` is a byte count and `max_ttl` is a duration in milliseconds. It
MUST reject a mailbox ID that already exists under a different
`owner_cap_hash`, any duplicate capability hash, and malformed fields.
Re-creating an existing mailbox with the same `owner_cap_hash` is idempotent
and returns success, whether or not the invite was already consumed; an invite
is consumed only after successful creation.

A relay destination is public routing data:

```js
{ "v": 0, "url": "https://relay.example", "mailbox_id": h'32 bytes' }
```

`url` is the canonical relay origin defined in §2.1.

Each profile advertises at most one active relay in v0. `owner_cap` and
subscription capabilities MUST NOT be shared. A peer also needs a separate,
recipient-issued `send_token`, defined below, to submit to this destination.

### 2.3 Delivery

The mailbox owner creates a random 32-byte `send_token` for each peer that may
submit packets:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens
Authorization: qxp <owner_cap>
```

```js
{ "send_token": h'32 random bytes' }
```

The relay stores only
`SHA-256("qxp-relay-send-token-v0" || send_token)` and its active/revoked
state. A profile also mints at least one self token for its own mailbox to
submit self-addressed copies of its events for its other devices; each device
MAY mint its own self token. Self tokens are never shared outside the profile.
The owner revokes a peer's admission credential with:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens/revoke
Authorization: qxp <owner_cap>

{ "send_token": h'32 bytes' }
```

The token is sent to its intended peer only in encrypted qxp content or a
peer invitation. It is a bearer secret: possessing it authorizes submission to
this mailbox, but not reading, acknowledgement, subscription management, or
mailbox administration.

Each device generates a fresh random 32-byte `subscription_id` and
`subscription_cap` locally, then creates a separate subscription with this
request body:

```text
POST /v0/mailboxes/{mailbox_id}/subscriptions
Authorization: qxp <owner_cap>

{ "subscription_id": h'32 random bytes', "subscription_cap": h'32 random bytes' }
```

Re-creating an existing subscription ID with the same `subscription_cap` is
idempotent and returns success; with a different one, the relay returns 4xx.
The relay copies each accepted packet to all subscriptions that existed when
the packet was accepted. New subscriptions receive no earlier packets.

```text
POST /v0/mailboxes/{mailbox_id}/packets
Authorization: qxp <send_token>

{ "packet": h'opaque delivery-packet bytes', "ttl": uint }
```

`ttl` is a positive duration in milliseconds no greater than `max_ttl`; the
relay returns `expires_at = accepted_at + ttl`. The relay accepts only an
active token for the mailbox, rejects a mailbox with no subscriptions,
enforces limits, stores the packet, and returns:

```js
{ "relay_id": h'32 random bytes', "accepted_at": uint, "expires_at": uint }
```

It does not remove duplicates. Delivery is at least once.

```text
GET /v0/subscriptions/{subscription_id}/packets?wait=25
Authorization: qxp <subscription_cap>

POST /v0/subscriptions/{subscription_id}/ack
Authorization: qxp <subscription_cap>

{ "relay_ids": [h'32 bytes', ...] }
```

`wait` is a duration in seconds, 0 through 25. The receive call returns
`items`, each with `relay_id`, opaque `packet`, `accepted_at`, and
`expires_at`. A repeated acknowledgement has no effect. After durably
recording a processing decision, the client acknowledges the item; the relay
removes its subscription reference and deletes unreferenced bytes.

## 3. Peer trust

This section is the “add contact” flow. An invitation gives two people a
shared secret; the handshake proves both sides possess it and exchanges what
they need for future delivery.

A verified peer record holds a profile document, its highest `profile_seq`, an
optional active relay destination, and local presentation data (display name
and bio). A profile's `profile_seq` starts at zero and increases by one with
each published profile change (relay, token, name, or bio).

### 3.1 Invitation

```js
{
  "v": 0, "type": "peer-invite", "invite_id": h'32 random bytes',
  "secret": h'32 random bytes', "profile": profile_document,
  "relay": relay_destination, "send_token": h'32 bytes', "profile_seq": uint,
  "name": text?, "bio": text?
}
```

`peer-hello` and `peer-accept` are content kinds carried in ordinary events,
using the direct `conversation_id` of the two profiles.

This is a one-time secret and contains a relay. The scanner sends encrypted
`peer-hello` content to that relay (a bootstrap delivery packet is allowed):

```js
{ "invite_id": h'32 bytes', "initiator": profile_document,
  "initiator_relay": relay_destination, "initiator_send_token": h'32 bytes',
  "initiator_profile_seq": uint,
  "nonce": h'32 random bytes', "proof": h'32 bytes' }
```

```text
proof = HMAC-SHA256(secret, deterministic_cbor([
  "qxp-peer-hello-v0", invite_id, initiator, initiator_relay, initiator_send_token,
  initiator_profile_seq, nonce
]))
```

Absent optional values in the transcript are encoded as CBOR `null`.

The inviter verifies the proof and the signature on the envelope, atomically
consumes the invitation, stores the initiator, then returns `peer-accept`
containing the following body:

```js
{ "invite_id": h'32 bytes', "responder": profile_document,
  "responder_relay": relay_destination?, "responder_profile_seq": uint,
  "nonce": h'hello nonce' }
```

The initiator verifies the signature on the responder's envelope, the exact
profile from the invitation, the invite ID, and the echoed nonce before
storing the responder. Until then it sends only bootstrap content. Bootstrap
packets are accepted only by a pending-invitation handler.

v0 requires the initiator to have a provisioned relay before scanning an
invitation: `initiator_relay` and `initiator_send_token` are required, and a
peer-hello omitting either is invalid (acknowledged and discarded). An
initiator without a relay MUST first provision one, or ask the peer for a
fresh invitation after doing so. If both sides have scanned each other's
invitations, the direct `conversation_id` is the same either way; each client
SHOULD complete only one handshake and discard the duplicate invitation. The
invitation is consumed on the first verified peer-hello; if the initiator does
not receive a peer-accept, it MAY resend the same peer-hello, and the inviter
re-verifies it and answers again.

### 3.2 Profile update

The invitation's `send_token` is the scanner's admission credential for the
inviter. Every v0 initiator advertises a relay (§3.1), so a fresh peer-hello
always includes its relay destination and a newly issued
`initiator_send_token` for the inviter. Each side stores the other side's
destination and token only after successful verification.

`profile-update` content is peer-specific and is:

```js
{ "profile_seq": uint, "relay": relay_destination?, "send_token": h'32 bytes'?,
  "name": text?, "bio": text? }
```

It is accepted only from the stored signing key and only if `profile_seq` is
higher than the recorded value. A new relay requires a newly issued token. Each
update is a full snapshot: an absent optional field clears the stored value.

A `profile-update` travels through the sender's old relay. If that relay is
lost before a migration update reaches a peer, the peer's stored destination
is dead and ordinary delivery cannot reach the profile. Re-establishment is
then out of band: the profile MUST send that peer a fresh peer invitation
containing its new relay destination and a newly issued send token (§3.1).

## 4. Encrypted events

This section is the exact recipe for making and checking a message. The event
is encrypted once; its temporary content key is separately encrypted for each
recipient. The relay forwards opaque packets while recipients see one
identical, signed event.

Every event has a random 32-byte `message_id`. Clients SHOULD ignore a
repeated `(sender_profile_id, message_id)` after signature verification.

Plain content is:

```js
{ "v": 0, "created_at": uint, "kind": text, "body": any }
```

The sender deterministically encodes it, chooses a random 32-byte content key
and 12-byte nonce, encrypts with ChaCha20-Poly1305, and signs:

```js
["qxp-envelope-v0", unsigned_envelope]
```

`unsigned_envelope` is the envelope below without its `signature` field. The
associated data for content encryption is:

```js
["qxp-content-aad-v0", message_id, conversation_id, sender_profile_id]
```

The envelope is:

```js
{ "v": 0, "message_id": h'32 bytes', "conversation_id": h'32 bytes',
  "sender_sign_key": h'32 bytes', "content_nonce": h'12 bytes',
  "content": h'ciphertext and tag', "signature": h'64 bytes' }
```

Create one HPKE packet per distinct recipient decryption key. HPKE has empty
associated data and this info:

```js
["qxp-delivery-packet-v0", recipient_profile_id]
```

Its plaintext is `{ "content_key": h'32 bytes', "envelope": h'CBOR bytes' }`;
the relay-visible packet is `{ "v": 0, "enc": h'...', "sealed": h'...' }`.
For direct messages and groups, recipients include the sender so all the
sender's devices can decrypt sent content.

Recipients validate sizes (§0), HPKE-open with their profile ID, verify the
signature, decrypt, authorize under §5, durably record the result, then ack.
Only pending handshake bootstrap content may be accepted from an unverified
profile. Invalid and discarded packets are also acknowledged.

## 5. Conversations

This section defines which signed events belong to a direct chat or group and
which profiles are allowed to send them. It is client state, not relay state.

For direct profiles A and B:

```text
conversation_id = SHA-256("qxp-dm-v0" || min(A, B) || max(A, B))
```

`A` and `B` are profile IDs, compared as byte strings. Direct content is
accepted only from the verified other profile at this ID.

A group ID is random and is its conversation ID. Its owner emits `group-state`:

```js
{ "v": 0, "group_id": h'32 bytes', "seq": uint, "previous": h'32 bytes or empty',
  "owner": h'profile_id', "members": [{ "profile": profile_document,
  "relay": relay_destination?, "profile_seq": uint }], "name": text? }
```

Members are unique, sorted by profile ID, and include the owner. Initial state
has sequence zero and empty `previous`; successors preserve owner and group ID,
increment sequence by one, and set `previous` to:

```text
SHA-256("qxp-group-state-v0" || deterministic_cbor(previous_group_state))
```

The hash covers the exact bytes of the previous state as sent. Only the owner
may send state. A state is accepted only if it is signed by the owner, keeps
the group ID, lists unique members sorted by profile ID including the owner,
and has a sequence higher than any accepted state. The initial state
additionally requires a verified owner and the recipient's own membership;
states from an unverified owner are rejected. Successors go to the union of
old and new members; a member present in both is represented by the
successor's own entry (its relay and `profile_seq` replace the stored ones).
Conflicting valid states at the same sequence fork the group:
the first accepted state at a sequence is kept and later states at that
sequence are ignored; v0 has no merge or owner transfer. A member absent from
the highest accepted state stops sending group content but keeps accepting
states, so a later state can re-add it. Ordinary group content is accepted only
from a member in the highest accepted state.

Group membership does not grant relay admission. Before a profile sends to a
group member, it MUST hold an active send token issued by that recipient; a
group send may therefore be partially deliverable while members establish
direct peer relationships. A member may also be trusted because the verified
owner introduced them; clients MAY require a direct handshake instead.

Required kinds are `text`, `profile-update`, and `group-state`. The `text`
body is:

```js
{ "text": text, "reply_to": h'message_id'? }
```

Unknown kinds are retained as unsupported or ignored without invalidating later
events.

## 6. Optional push and extensions

This section is optional for a first implementation. It explains how a relay
can wake a device without learning message content and without allowing a
blocked sender to trigger a notification.

Push is an optional relay extension. It is a content-free wake-up; it never
contains sender, conversation, message ID, or plaintext. The relay cannot see
an encrypted event kind, so a push is only a generic wake-up; the receiving
device decides locally whether the packet deserves a notification (normally
`text`). An active `send_token` is required for every submission, so revoking
a contact's token stops future packet delivery and pushes from that contact;
packets already accepted stay queued until acknowledged or expired. No second
push-specific token exists.

A device registers its provider token on its subscription:

```text
PUT /v0/subscriptions/{subscription_id}/push
Authorization: qxp <subscription_cap>

{ "provider": "apns" | "fcm", "token": text }
```

The relay may combine or drop pushes for rate limiting or provider failure. It
sends only a generic indication that the subscription may have data. This lets
the relay stop Apple/FCM pushes from a blocked contact without learning that
contact's qxp identity.

QR/link formats, ephemeral events, attachments, reactions, edits, deletes,
receipts, calls, backup, and device transfer are outside v0. An extension MAY
add content kinds or relay endpoints, but MUST NOT change v0 identity,
capabilities, envelope or packet formats, delivery, or authorization.

A relay sees mailbox/subscription IDs, capability use, IP addresses, sizes,
timing, TTLs, and fetch/ack timing. It cannot derive profiles, senders,
recipients, conversations, kinds, or plaintext from packets. Traffic analysis
(guessing who talks to whom from sizes and timing) is not a v0 goal.

Capabilities are bearer secrets. A leaked send token can submit packets until
revoked; a subscription capability can read and ack its subscription; an owner
capability can manage send tokens and subscriptions. A profile seed or
complete local backup permits impersonation and decryption of recorded traffic.
Relays SHOULD limit sends, polling, retained bytes, and provisioning attempts.

## 7. Implementation guidance

The protocol is deliberately independent of client implementation. The
recommended shared-core architecture is documented in `ARCHITECTURE.md`.
## 8. Test vectors

These vectors are normative: a compliant v0 implementation MUST reproduce
every unpacked value in this section. Unless a rule says otherwise, each hex
value is the exact deterministic-CBOR encoding of the structure named at its
left. Fixed inputs (seeds, tokens, nonces, the HPKE ephemeral key) are byte
patterns such as `0001020304…` for reproducibility; production MUST
generate them randomly. Optional fields marked `?` in §0-style schemas are
present or fully omitted as keys; CBOR `null` is used only where a rule
requires it (§3.1). The HPKE implementation used to produce this section
validates against RFC 9180 §A.2.1 (X25519/HKDF-SHA256/ChaCha20-Poly1305 base
mode) before any qxp value is computed, and every emitted delivery packet is
reopened end-to-end before printing. The generator is
`scripts/gen-test-vectors.py`.

### 8.1 Origin canonicalization

| Input origin | Canonical origin |
|---|---|
| `HTTPS://Example.COM` | `https://example.com` |
| `https://Example.COM:443/` | `https://example.com` |
| `https://exämple.com` | `https://xn--exmple-cua.com` |
| `https://[2001:0DB8::0001]:8443` | `https://[2001:db8::1]:8443` |
| `https://192.0.2.1` | `https://192.0.2.1` |
| `https://example.com./` | `https://example.com` |
| `http://example.com` | REJECTED |
| `https://user@example.com` | REJECTED |
| `https://example.com/path` | REJECTED |
| `https://example.com/?x=1` | REJECTED |
| `https://example.com#frag` | REJECTED |

### 8.2 Profile derivation

`alice` — all keys below derive from `alice_profile_seed`:

```text
alice_profile_seed:      000102030405060708090a0b0c0d0e0f
alice_sign_seed:        1899529029b3b49f2014c2c7a684a7f8f9f7a947da29744ef183e7488d7097c5
alice_decrypt_seed:     525d2ebf0440ba9fd77997ad1b249ca7a039ab504cd6d3aba1592363f5c91f27
alice_sign_public_key:  7ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89
alice_decrypt_public_key: 93b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d79
alice_profile_id:       cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e
```

`bob` — all keys below derive from `bob_profile_seed`:

```text
bob_profile_seed:      101112131415161718191a1b1c1d1e1f
bob_sign_seed:        66df695849b05c882b7913c45f61f818c0c576d654e5cc2a55b084fde9d8d1b2
bob_decrypt_seed:     e10cc58bc1f6c252c15883ae2af722d5b9b5e41ff74f6335fab05f5f9af42a08
bob_sign_public_key:  650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee8
bob_decrypt_public_key: fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e
bob_profile_id:       4c28dfeda293c940e61e905f22899b20613352a0b29f897da348fbcfdd98aebb
```

### 8.3 Relay credentials

Both profiles are provisioned on `https://relay.example`:

```text
alice_relay_root:  e3d3f5750b9a279c14d8740daead50e96f934597be41e1bd7a8acce8810fafd7
alice_mailbox_id:  cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e
alice_owner_cap:   cc93df1c9ec290582d351a086953c90b823ec0137ba74a791d9395aeac4dca43
bob_relay_root:  5bd9ccd752c3d27d1cc8f6f46ee4369e30fc8a519363f3d688ec06bc002b9120
bob_mailbox_id:  556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b
bob_owner_cap:   f858c9a58db4e59f2115aa4ef310194ddda30573ac9f9407b01aa46291c193f9
```

A send token mints for Bob's use on Alice's mailbox:

```text
alice_send_token:      303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f
alice_send_token_hash: 0aaeef4114c2a763a0352a81f2c9dd2b7fc7065f1360a40786f23a2920dd4e2f
```

### 8.4 Direct message envelope and delivery packets

Alice sends Bob the text `hello qxp` (no `reply_to`):

```text
alice_profile_id:          cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e
bob_profile_id:            4c28dfeda293c940e61e905f22899b20613352a0b29f897da348fbcfdd98aebb
conversation_id:           25d72d27007e4748da6ef4b419f98b4dc5f1a63588940bc111385b01b13afc88
message_id:                404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f
content_key:               808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f
content_nonce:             c0c1c2c3c4c5c6c7c8c9cacb
created_at:                1791763200000   # 2026-10-12T00:00:00Z
```

```text
plain_content (55 B): a461760064626f6479a164746578746968656c6c6f20717870646b696e6464746578746a637265617465645f61741b000001a12d68b800
content_aad (122 B): 84727178702d636f6e74656e742d6161642d76305820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f582025d72d27007e4748da6ef4b419f98b4dc5f1a63588940bc111385b01b13afc885820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e
ciphertext (71 B): 87ec2207659ce1914a7848946a3203ac67dabf891d31cb40584361b979dd53db64fe175d6fcb1c8e35bfe7c8d94ea5fcb113e4caaba5516b4520da0ffa0b055a2acb16aa50a7c1
```

```text
signature_transcript (274 B): 826f7178702d656e76656c6f70652d7630a661760067636f6e74656e74584787ec2207659ce1914a7848946a3203ac67dabf891d31cb40584361b979dd53db64fe175d6fcb1c8e35bfe7c8d94ea5fcb113e4caaba5516b4520da0ffa0b055a2acb16aa50a7c16a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6d636f6e74656e745f6e6f6e63654cc0c1c2c3c4c5c6c7c8c9cacb6f636f6e766572736174696f6e5f6964582025d72d27007e4748da6ef4b419f98b4dc5f1a63588940bc111385b01b13afc886f73656e6465725f7369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89
signature:                 e03e4540e4bca732506bdedfe7bf82a553f5f7426f35f4dc73c065b6e578914f35845889f9c8b891ba0e0c646c7edf04268adefe0e1d43e2ed0b758655bd4a05
```

```text
envelope (333 B): a761760067636f6e74656e74584787ec2207659ce1914a7848946a3203ac67dabf891d31cb40584361b979dd53db64fe175d6fcb1c8e35bfe7c8d94ea5fcb113e4caaba5516b4520da0ffa0b055a2acb16aa50a7c1697369676e61747572655840e03e4540e4bca732506bdedfe7bf82a553f5f7426f35f4dc73c065b6e578914f35845889f9c8b891ba0e0c646c7edf04268adefe0e1d43e2ed0b758655bd4a056a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6d636f6e74656e745f6e6f6e63654cc0c1c2c3c4c5c6c7c8c9cacb6f636f6e766572736174696f6e5f6964582025d72d27007e4748da6ef4b419f98b4dc5f1a63588940bc111385b01b13afc886f73656e6465725f7369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89
hpke_plaintext (392 B): a268656e76656c6f706559014da761760067636f6e74656e74584787ec2207659ce1914a7848946a3203ac67dabf891d31cb40584361b979dd53db64fe175d6fcb1c8e35bfe7c8d94ea5fcb113e4caaba5516b4520da0ffa0b055a2acb16aa50a7c1697369676e61747572655840e03e4540e4bca732506bdedfe7bf82a553f5f7426f35f4dc73c065b6e578914f35845889f9c8b891ba0e0c646c7edf04268adefe0e1d43e2ed0b758655bd4a056a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6d636f6e74656e745f6e6f6e63654cc0c1c2c3c4c5c6c7c8c9cacb6f636f6e766572736174696f6e5f6964582025d72d27007e4748da6ef4b419f98b4dc5f1a63588940bc111385b01b13afc886f73656e6465725f7369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b636f6e74656e745f6b65795820808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f
```

Recipient `bob` — one HPKE packet, sealed to `bob_decrypt_public_key`:

```text
hpke_info (58 B): 82767178702d64656c69766572792d7061636b65742d763058204c28dfeda293c940e61e905f22899b20613352a0b29f897da348fbcfdd98aebb
hpke_enc:                  1045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d
hpke_sealed (408 B): 0a7f3a78b4fcdc892e6ccb459aca857ee419eb5ece7420bfb9e907d06970f5f5cd18c08e75e363076c9b0d486fdd7cca899c9801242674ee8c8cf974c5beeb36da96ecd896f0023b17ca0901f68044193bf50536c04a1d2bf2c99e5bf419be3471d9024e31c54a0b7d8556fe43a9028076fc5c9e9c7d89c0f7e747afa202647786be145f91475312cf0df409e35f24bf4ecca7355ad545cd3cd082cdb0875968a17bb68ce259085598021c0affa4d73e5aa039b9576153f22e2c4ac3e9ea020ec18e1f43cb359f2406a1d5acba1eccd32ce7469c9d064351ff15866992f9dd25245b4376d16991ce5010c0cb2237f5748383817cb412dc7c50ef09fdfb5e1a948a3962922a37160c6e1e4e1920c1a0fbc4cde933e268753cfd1eb4aab66262f7164f701aa650023ec51d6c013bcffa7918c781a706990e4a04772450845e8b093199428b6f996904ebc84e09df49840df03f295479b35685ec232e18ef7a722fabf018a4d838d88774bb67a21be87f64afd42c70b43bc8f96491596138b2c524749a71f1c102c323c1d38506fe50cb6dd2143e4d350e9118
delivery_packet (460 B): a361760063656e6358201045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d667365616c65645901980a7f3a78b4fcdc892e6ccb459aca857ee419eb5ece7420bfb9e907d06970f5f5cd18c08e75e363076c9b0d486fdd7cca899c9801242674ee8c8cf974c5beeb36da96ecd896f0023b17ca0901f68044193bf50536c04a1d2bf2c99e5bf419be3471d9024e31c54a0b7d8556fe43a9028076fc5c9e9c7d89c0f7e747afa202647786be145f91475312cf0df409e35f24bf4ecca7355ad545cd3cd082cdb0875968a17bb68ce259085598021c0affa4d73e5aa039b9576153f22e2c4ac3e9ea020ec18e1f43cb359f2406a1d5acba1eccd32ce7469c9d064351ff15866992f9dd25245b4376d16991ce5010c0cb2237f5748383817cb412dc7c50ef09fdfb5e1a948a3962922a37160c6e1e4e1920c1a0fbc4cde933e268753cfd1eb4aab66262f7164f701aa650023ec51d6c013bcffa7918c781a706990e4a04772450845e8b093199428b6f996904ebc84e09df49840df03f295479b35685ec232e18ef7a722fabf018a4d838d88774bb67a21be87f64afd42c70b43bc8f96491596138b2c524749a71f1c102c323c1d38506fe50cb6dd2143e4d350e9118
delivery_packet_sha256  (32 B): 16935d3a42bc7f6d90f1d350cc91a0b3ae4c6ab99064682d2e9a1696200dd050
```

Recipient `alice_self` — one HPKE packet, sealed to `alice_decrypt_public_key`:

```text
hpke_info (58 B): 82767178702d64656c69766572792d7061636b65742d76305820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e
hpke_enc:                  1045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d
hpke_sealed (408 B): 0feaf46ebbe34775df83448a27b7263e087c457ac85e27748e9604c057e0ff2ea7642f5eaec0917d056cba2a992684d49728b9da1371933f776355934b23d85a12422bf18901b9ce2db02fd7d91ec12e07311abbcae1c8c7835f306562d8d81b954278da0175fb91cb830bd91e118feda00209d62a2d83fe9c925ee27b7e1c5e254cc0c0a42135e2a0fa60241fcfd89298256d8f85466cb75aabd236cb700f3f7b13e5bf0120e81688e057c4c54e116c8f8672ac8ec9e1ed1b2d5d29c70a14dd3e8a3fbcaf774a67f3459f283c6df67756cbaff2a72c3d351fd385bb808b16c1e7a1e96a8241d3feda9b95f586687c989110e653d8be27f0f4945be09fd1c4ddc1aeefd6fbbf22b6c3335663372bbdb02010d980466b36193602b61c3b412cb77a0efe2f330e8c349b3adfb7692db07a582e5ff203543a1ab1ca25f09e84b799bb1a4fa6924b34b947c67183630ea99c62298e86e8dba8c327c5bee72e51664d69786f0b463628f0cd1b5a95472f6c591eb399ab9666acb6c4d5c6f42b562a0d6bd4e39a2b074fed2975852b1497eb05823d87da21a41c5d
delivery_packet (460 B): a361760063656e6358201045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d667365616c65645901980feaf46ebbe34775df83448a27b7263e087c457ac85e27748e9604c057e0ff2ea7642f5eaec0917d056cba2a992684d49728b9da1371933f776355934b23d85a12422bf18901b9ce2db02fd7d91ec12e07311abbcae1c8c7835f306562d8d81b954278da0175fb91cb830bd91e118feda00209d62a2d83fe9c925ee27b7e1c5e254cc0c0a42135e2a0fa60241fcfd89298256d8f85466cb75aabd236cb700f3f7b13e5bf0120e81688e057c4c54e116c8f8672ac8ec9e1ed1b2d5d29c70a14dd3e8a3fbcaf774a67f3459f283c6df67756cbaff2a72c3d351fd385bb808b16c1e7a1e96a8241d3feda9b95f586687c989110e653d8be27f0f4945be09fd1c4ddc1aeefd6fbbf22b6c3335663372bbdb02010d980466b36193602b61c3b412cb77a0efe2f330e8c349b3adfb7692db07a582e5ff203543a1ab1ca25f09e84b799bb1a4fa6924b34b947c67183630ea99c62298e86e8dba8c327c5bee72e51664d69786f0b463628f0cd1b5a95472f6c591eb399ab9666acb6c4d5c6f42b562a0d6bd4e39a2b074fed2975852b1497eb05823d87da21a41c5d
delivery_packet_sha256  (32 B): cbc57a08f322408c7a413903b2d00e539309c7be3296179e476ebe18e2843c0e
```

### 8.5 Group-state hash chain

Alice (owner) creates a two-member group:

```text
group_id:                  202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
initial_state (360 B): a76176006373657100646e616d656d4578616d706c652047726f7570656f776e65725820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e676d656d6265727382a26770726f66696c65a3617600687369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b646563727970745f6b6579582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d796b70726f66696c655f73657100a26770726f66696c65a3617600687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e6b70726f66696c655f736571006867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f6870726576696f757340
```

```text
successor_previous:        ee90bffba52fb1c6bea8fca93e2f0d6f85db00655d6c3708b7d02e91a92f7018
successor_state (393 B): a76176006373657101646e616d656d4578616d706c652047726f7570656f776e65725820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e676d656d6265727382a26770726f66696c65a3617600687369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b646563727970745f6b6579582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d796b70726f66696c655f73657100a26770726f66696c65a3617600687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e6b70726f66696c655f736571006867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f6870726576696f75735820ee90bffba52fb1c6bea8fca93e2f0d6f85db00655d6c3708b7d02e91a92f7018
```

### 8.6 Peer-hello proof

Bob scans Alice's invitation and sends `peer-hello`:

```text
invite_id:                 000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
invite_secret:             606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f
hello_nonce:               909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf
initiator:                 a3617600687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e
initiator_relay:           a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b
initiator_send_token:      505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f
```

```text
proof_transcript (290 B): 87717178702d706565722d68656c6c6f2d76305820000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1fa3617600687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4ea36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b5820505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f005820909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf
proof:                     73499af25c8af898b8792119446a9b0bdc01afae6a0d415a4d44e5c2590df576
```
