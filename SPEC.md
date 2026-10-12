# qxp Protocol — Version 0

qxp is a small end-to-end encrypted messaging protocol for trusted circles.
Clients own identity and chat state. Relays are replaceable, identity-blind
mailboxes for opaque encrypted delivery packets.

qxp deliberately has no forward secrecy (a leaked key exposes past messages),
no post-compromise security (a leaked key keeps exposing future ones), no
global ordering, exactly-once delivery, per-device identity, or
individual-device revocation. Relay loss may lose queued packets. Losing every
profile copy and the recovery phrase loses the profile.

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
the domain string shown in their rule. qxp keys and transcripts MUST NOT be
reused by another protocol. Timestamps are unsigned Unix milliseconds; random
identifiers and capabilities are 32 random bytes; binary values are CBOR byte
strings; and implementations MUST limit attacker-controlled input before
allocating or retaining it.

v0 fixes these bounds: an encoded qxp object MUST NOT exceed 65536 bytes; a
`text` body MUST NOT exceed 8192 bytes; `name` and `bio` MUST NOT exceed 256
bytes each; and a group-state MUST NOT list more than 256 members. Producers
MUST stay within these bounds, and receivers MUST reject oversized input before
parsing, decrypting, or allocating for it.

Peer invitations and relay-provisioning records are deterministic-CBOR objects.
How they are shared is out of scope. QR, links, NFC, or copied files are
optional encodings and MUST keep secrets out of HTTP paths and query strings.

## 1. Profile

This section defines the durable, user-owned identity from which all profile
keys are derived. There is no central qxp account service.

### 1.1 Seed and keys

A profile starts with 16 random bytes, `profile_seed`, shown to the user for
recovery as a 12-word BIP-39 English phrase (no passphrase). The words encode
the 16 bytes directly; do not run BIP-39 seed derivation on them. The derived
keys are 32 bytes but only as strong as the 128-bit seed.

```text
sign_seed    = HKDF-SHA256("", profile_seed, "qxp-profile-sign-v0", 32)
decrypt_seed = HKDF-SHA256("", profile_seed, "qxp-profile-decrypt-v0", 32)
profile_id   = SHA-256("qxp-profile-id-v0" || sign_public_key)
```

`sign_seed` is an Ed25519 seed. `decrypt_seed` is an X25519 private key;
standard X25519 libraries apply the required key clamping. Every device for a
profile has these same keys.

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
plaintext. Its API uses HTTPS and deterministic-CBOR request/response bodies.
It returns 2xx on success and 4xx on rejection; response bodies are defined
only for success. Clients treat any non-2xx status as failure. `mailbox_id`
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

They MUST NOT occur in URLs, response bodies, or logs. Relays store only:

```text
cap_hash = SHA-256("qxp-relay-cap-v0" || capability)
```

For a relay origin, derive:

```text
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
MUST reject existing mailbox IDs, duplicate capability hashes, and malformed
fields; it consumes an invite only after successful creation.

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
state. A profile also mints one token for its own mailbox to submit
self-addressed copies of its events for its other devices; that self token is
never shared. The owner revokes a peer's admission credential with:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens/revoke
Authorization: qxp <owner_cap>

{ "send_token": h'32 bytes' }
```

The token is sent to its intended peer only in encrypted qxp content or a
peer invitation. It is a bearer secret: possessing it authorizes submission to
this mailbox, but not reading, acknowledgement, subscription management, or
mailbox administration.

Each device creates a separate subscription:

```text
POST /v0/mailboxes/{mailbox_id}/subscriptions
Authorization: qxp <owner_cap>
```

```js
{ "subscription_id": h'32 random bytes', "subscription_cap": h'32 random bytes' }
```

The relay copies each accepted packet to all subscriptions that existed when
the packet was accepted. New subscriptions receive no earlier packets.

```text
POST /v0/mailboxes/{mailbox_id}/packets
Authorization: qxp <send_token>

{ "packet": h'opaque delivery-packet bytes', "ttl": uint }
```

`ttl` is a positive duration in milliseconds no greater than `max_ttl`. The
relay accepts only an active token for the mailbox, rejects a mailbox with no
subscriptions, enforces limits, stores the packet, and returns:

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
and bio).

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
  "initiator_relay": relay_destination?, "initiator_send_token": h'32 bytes'?,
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

### 3.2 Profile update

The invitation's `send_token` is the scanner's admission credential for the
inviter. When the scanner advertises a relay, it creates and includes an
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
states from an unverified owner are rejected. Successors go to the union of old
and new members. Conflicting valid states at the same sequence fork the group:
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
