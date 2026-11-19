# qxp Protocol — Version 0

qxp is a small end-to-end encrypted messaging protocol for trusted circles.
Clients own identity and chat state. Relays are replaceable, identity-blind
mailboxes for opaque encrypted delivery packets.

qxp deliberately does not provide:

- forward secrecy (a leaked key exposes past messages);
- post-compromise security (a leaked key keeps exposing future ones);
- deniability (signatures let any recipient prove to others who wrote an
  event, §7);
- global ordering or exactly-once delivery;
- gap detection (a packet that expires before a device fetches it is lost
  silently);
- per-device identity or individual-device revocation.

Relay loss may lose queued packets and makes the profile unreachable by peers
until it provisions a new relay and re-invites them (§3.3). Losing every
device and the recovery phrase loses the profile. Losing every device but
keeping the phrase keeps the identity and mailbox but loses contacts (§1.3).

## Read this first

This specification has two jobs: describe what qxp means to a human and state
the exact bytes independent clients must produce. Read this section first; the
remaining sections are the precise rules an implementation follows.

### The mental model

There are only three actors:

- **A profile** is one person's qxp identity. It can be used on several
  devices, which all share that profile's keys and keep their contacts, tokens,
  and groups in step by sending each other encrypted sync events (§5.2).
- **A relay** is a simple internet mailbox service. It stores and forwards
  encrypted blobs; it cannot read messages or identify qxp users from them.
- **A peer** is a profile the user has explicitly added and trusts, either
  directly (by invitation) or because a group owner introduced it (§5.4).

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
| Profile document | The public part of a profile: its signing and encryption public keys, bound together by a signature. Think “contact card,” not a server account. |
| Relay origin | The relay's base web address, such as `https://relay.example`, without a mailbox path. |
| Mailbox | One profile's encrypted inbox at one relay. |
| Destination | The public address of a mailbox: relay URL plus mailbox ID. |
| Send token | A random secret that grants one peer permission to put packets in one mailbox. |
| Subscription | One device's independent queue for a mailbox. |
| Delivery packet | The encrypted blob the relay stores. Only its intended profile can open it. |
| Envelope | The signed, encrypted event inside a delivery packet; identical for every recipient. |
| Capability | A random secret that grants exactly one relay permission. A send token is one kind of capability. |
| Device sync | Encrypted events a profile sends only to itself so its devices share state. |
| Introduced peer | A group member trusted because the group owner listed it, not because of a direct invitation. |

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
delivery, then the peer handshake, then encrypted direct messages, then device
sync. Groups and optional push build on those pieces. `ARCHITECTURE.md`
(non-normative) describes how to put the shared protocol logic in a Rust core
without putting platform code in it.

## 0. Conventions

The terms MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are interpreted as in
RFC 2119 (BCP 14). Algorithms and versions are fixed in v0; there is no
negotiation.

| Purpose | Algorithm |
|---|---|
| Hash | SHA-256 |
| Message authentication (MAC) | HMAC-SHA-256 |
| Key derivation (KDF) | HKDF-SHA-256 |
| Signatures | Ed25519 (validation rules below) |
| Recipient encryption | HPKE RFC 9180 base mode, X25519/HKDF-SHA256/ChaCha20Poly1305 |
| Content encryption | ChaCha20-Poly1305 |
| Recovery words | BIP-39 English, 128 random bits |

### 0.1 Encoding

Every qxp object is CBOR (RFC 8949) in the core deterministic encoding of
RFC 8949 §4.2.1: definite lengths only; integers, lengths, and simple values
in their shortest form; map keys sorted by the bytewise lexicographic order of
their encodings; no duplicate keys. In addition:

- map keys are text strings;
- the only permitted data items are unsigned integers, byte strings, text
  strings (valid UTF-8), arrays, maps, and the simple values `false`, `true`,
  and `null`. Negative integers, floating-point values, tags, `undefined`,
  and every other simple value MUST NOT appear;
- nesting depth (arrays and maps inside each other) MUST NOT exceed 16.

Receivers MUST reject input that is not in exactly this form: decoding and
re-encoding an accepted object reproduces the received bytes. Unknown map keys
MUST be ignored unless stated otherwise, but they remain part of the object;
anything signed, MACed, or hashed covers them.

Values written as `["qxp-...", ...]` are deterministic CBOR arrays of the
listed values; the quoted string is that rule's domain string. Throughout this
document, `text`, `uint`, and `h'...'` denote CBOR text strings, unsigned
integers, and byte strings; `any` is any permitted CBOR value; a trailing `?`
marks an optional key that is either present or absent (never `null`); and
`...` in an array means repetition. `||` is byte concatenation. Timestamps are
unsigned Unix milliseconds; random identifiers and capabilities are 32 random
bytes; binary values are CBOR byte strings.

All hashes, KDF `info` values, transcripts, and associated-data values include
the domain string shown in their rule. HKDF is always invoked as
`HKDF-SHA256(salt, ikm, info, L)`: extract with the named salt (an empty salt
is the RFC 5869 zero-string salt), then expand with `info` to `L` bytes.
qxp keys and transcripts MUST NOT be reused by another protocol.

### 0.2 Bounds

v0 fixes these bounds. Producers MUST stay within them, and receivers MUST
reject oversized input before parsing, decrypting, or allocating for it.

| Object | Maximum encoded size |
|---|---|
| Delivery packet (§4) | 67584 bytes |
| Envelope (§4) | 66560 bytes |
| Plain content (§4) | 65536 bytes (so content ciphertext ≤ 65552) |
| Any other qxp object, including invitations, provisioning records, and relay request or response bodies | 65536 bytes |
| `text` body text | 8192 bytes |
| `name`, `bio` | 256 bytes each |
| Canonical relay origin | 512 bytes |

A group-state MUST NOT list more than 256 members, a `relay_ids` list or a
receive response MUST NOT hold more than 256 entries, and a `device-sync`
event MUST NOT hold more than 256 records. Each of these objects also obeys
its size bound; a count limit is a ceiling, not a target.

### 0.3 Key and signature validation

Ed25519 signatures are verified as in RFC 8032 §5.1.7, and MUST be rejected
if `S` is not less than the group order `L`, if the encoding of the public key
`A` or of `R` is non-canonical, or if `A` or `R` is a point of small order.
(libsodium's `crypto_sign_verify_detached` and ed25519-dalek's
`verify_strict` apply these rules.) Signing is RFC 8032 Ed25519, which is
deterministic.

An X25519 public key MUST be rejected if its most significant bit is set, if
its value as a little-endian integer is not less than 2^255 − 19, or if it is
of small order. A key is of small order exactly when `X25519(s, key)` is all
zero for any clamped scalar `s` (for example, 32 bytes of `0x01`). HPKE
implementations MUST also abort when a Diffie-Hellman output is all zero
(RFC 9180 §7.1.4).

### 0.4 Sharing and vectors

Peer invitations and relay-provisioning records are deterministic-CBOR objects.
How they are shared is out of scope. QR, links, NFC, or copied files are
optional encodings and MUST keep secrets out of HTTP paths and query strings.
The test vectors in §8 pin these byte-exact rules down; a compliant
implementation MUST reproduce them and MUST reject every input in §8.9.

## 1. Profile

This section defines the durable, user-owned identity from which all profile
keys are derived. There is no central qxp account service.

### 1.1 Seed and keys

A profile starts with 16 random bytes, `profile_seed`, shown to the user for
recovery as a 12-word BIP-39 English phrase (no passphrase). The words encode
the 16 bytes directly; do not run BIP-39 seed derivation on them. The derived
keys are 32 bytes but only as strong as the 128-bit seed.

```text
; HKDF-SHA256(salt, ikm, info, L) — salt first, then input key material (§0.1).
sign_seed    = HKDF-SHA256("", profile_seed, "qxp-profile-sign-v0", 32)
decrypt_seed = HKDF-SHA256("", profile_seed, "qxp-profile-decrypt-v0", 32)
sign_public_key    = Ed25519 public key generated from the seed sign_seed
decrypt_public_key = X25519 public key generated from the private key decrypt_seed
profile_id   = SHA-256("qxp-profile-id-v0" || sign_public_key)
```

`sign_seed` is an Ed25519 seed; `sign_public_key` is its 32-byte verification
key. `decrypt_seed` is an X25519 private key (standard X25519 libraries apply
the required key clamping); `decrypt_public_key` is its 32-byte public key.
`profile_id` is a hash of the signing public key. Every device for a profile
has these same keys.

### 1.2 Profile document

A profile document is the public contact card shared during a handshake and
listed in group states.

```js
{ "v": 0, "sign_key": h'32 bytes', "decrypt_key": h'32 bytes',
  "binding": h'64 bytes' }
```

```text
binding = Ed25519-Sign(sign_seed, deterministic_cbor([
  "qxp-profile-binding-v0", sign_key, decrypt_key
]))
```

`sign_key` is `sign_public_key` and `decrypt_key` is `decrypt_public_key`.
Because Ed25519 signing is deterministic, the whole document is derivable from
the seed. The binding proves that the holder of the signing key chose this
decryption key, so nobody else (for example a group owner) can pair a known
signing key with a decryption key they control.

Receivers MUST validate both keys (§0.3) and verify `binding` before using a
document anywhere. A profile never changes its keys, so a client that already
stores a document for a `profile_id` MUST reject any different document for
that ID. A valid document is safe to give to anyone, but does not by itself
establish trust; trust comes from the handshake (§3) or a group introduction
(§5.4).

### 1.3 Recovery and new devices

The recovery phrase restores the seed, keys, and profile document. Given the
relay origin, which the phrase does not contain and the user supplies again,
the client re-derives `mailbox_id` and `owner_cap` (§2.1); no provisioning
invite is needed, because the mailbox already exists. The device then mints a
self token (§2.3), creates a subscription (§2.4), and sends a
`device-sync-request` (§5.2).

A new subscription receives no packets accepted before it existed. Contacts,
issued tokens, invitations, and groups therefore reach a new or recovered
device only through device sync from another device of the profile. If no
other device remains, that state is lost: the profile cannot know or revoke
the tokens it issued, so it SHOULD revoke all send tokens (§2.3) and re-invite
the peers it wants back.

## 2. Relay

This section defines the intentionally simple server side: creating an inbox,
granting a peer permission to submit to it, and queuing opaque packets for
devices.

A relay knows mailboxes, subscriptions, opaque packets, and provisioning
invites. It does not know profiles, contacts, conversations, groups, or
plaintext. Its API uses HTTPS with `Content-Type: application/cbor` for the
deterministic-CBOR request and response bodies defined here. `mailbox_id` and
`subscription_id` appear in request paths as the unpadded base64url of their
32 bytes. Requests without a body section below send no body.

A successful request returns 2xx with the CBOR map shown, or `{}` when none is
shown. Failures have no defined body and use these statuses:

| Status | Meaning | Client behavior |
|---|---|---|
| 400 | Malformed path, header, body, or parameter. | Do not retry unchanged. |
| 401 | Missing capability, or a capability that is unknown, revoked, or not valid for the named mailbox or subscription. Also returned when the named mailbox or subscription does not exist, so callers cannot probe for them. | Do not retry; a send token that gets 401 is unusable (§7). |
| 409 | Idempotency conflict, capability hash already in use, revoked send token re-created, or packet sent to a mailbox with no subscriptions. | Do not retry unchanged. |
| 413 | Body or packet exceeds a bound or `max_packet`. | Do not retry unchanged. |
| 429 | Rate limited; MAY carry `Retry-After`. | Retry later. |
| 5xx | Transient relay failure. | MAY retry. |

Network failures are also transient; clients MAY retry any request after one.
Every write defined here is idempotent under retry.

### 2.1 Origin and capabilities

A relay origin is the relay's base web address, written in one unambiguous
form so every client derives the same credentials. A client canonicalizes an
origin with the WHATWG URL Standard's URL parser (which applies UTS #46
non-transitional IDNA processing and IPv4 number parsing), then:

- rejects it unless the scheme is `https`;
- rejects it if it has a username or password, a path other than empty or `/`,
  a query, or a fragment (an empty `?` or `#` counts as present);
- removes a single trailing dot from a domain host;
- serializes `https://`, the host as the URL Standard serializes it (lowercase
  ASCII; IDN labels as punycode; IPv4 dotted decimal; IPv6 compressed,
  lowercase, and bracketed), and `:port` only if the port is not 443.

A canonical origin longer than 512 bytes MUST be rejected.

Capabilities are 32-byte bearer secrets: whoever has one gets its associated
permission, much like an unguessable password. There are four kinds:
`invite_cap` (create one mailbox), `owner_cap` (administer a mailbox),
`send_token` (submit packets to a mailbox), and `subscription_cap` (read and
acknowledge one subscription). They are sent to a relay only as:

```text
Authorization: qxp <unpadded-base64url(capability)>
```

They MUST NOT occur in URLs or logs. In relay request and response bodies they
appear only as: a `send_token` in its creation and revocation requests (§2.3)
and a `subscription_cap` in its creation request (§2.4). An `invite_cap`
also appears in its out-of-band provisioning record (§2.2), and send tokens
travel to peers inside invitations and encrypted content (§3). Relays store
every capability, of every kind, only as:

```text
cap_hash = SHA-256("qxp-relay-cap-v0" || capability)
```

A relay MUST reject (409) creating a capability whose `cap_hash` is already
stored for any capability, except the idempotent re-creations defined below.

For a relay origin, derive:

```text
; HKDF-SHA256(salt, ikm, info, L) — salt first, then input key material (§0.1).
relay_root = HKDF-SHA256(
  SHA-256("qxp-relay-origin-v0" || relay_origin), profile_seed,
  "qxp-relay-root-v0", 32)
mailbox_id   = SHA-256("qxp-relay-mailbox-v0" || relay_root)
owner_cap    = HKDF-SHA256("", relay_root, "qxp-relay-owner-v0", 32)
```

A profile therefore has exactly one possible mailbox per relay origin.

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

`owner_cap_hash` is `cap_hash(owner_cap)`. On success the relay consumes the
invite and returns:

```js
{ "limits": { "max_packet": uint, "max_ttl": uint } }
```

`max_packet` is a byte count and `max_ttl` is a duration in milliseconds. A
relay MUST advertise `max_packet` of at least 67584, so every valid delivery
packet fits. It MUST reject a mailbox ID that already exists under a different
`owner_cap_hash`, a capability hash already in use, and malformed fields.
Re-creating an existing mailbox with the same `owner_cap_hash` and the invite
that created it is idempotent and returns success, even though the invite is
consumed; an invite is consumed only after successful creation.

A relay destination is public routing data:

```js
{ "v": 0, "url": "https://relay.example", "mailbox_id": h'32 bytes' }
```

`url` is the canonical relay origin defined in §2.1.

Each profile advertises at most one active relay in v0. `owner_cap` and
subscription capabilities MUST NOT be shared outside the profile. A peer also
needs a separate, recipient-issued `send_token`, defined below, to submit to
this destination.

### 2.3 Send tokens

The mailbox owner generates a random 32-byte `send_token` for each peer that
may submit packets, and registers it before giving it to anyone:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens
Authorization: qxp <owner_cap>

{ "send_token": h'32 random bytes' }
```

Re-creating an active token is idempotent; re-creating a revoked token returns
409. The owner revokes a token with:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens/revoke
Authorization: qxp <owner_cap>

{ "send_token": h'32 bytes' }
```

Revocation always succeeds. Revoking a token the relay has never seen records
it as revoked, so it can never be created later. The owner can also revoke
every send token of the mailbox at once, including self tokens:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens/revoke-all
Authorization: qxp <owner_cap>
```

A send token is a bearer secret: possessing it authorizes submission to this
mailbox, but not reading, acknowledgement, subscription management, or mailbox
administration. Each device mints its own **self token** for its own mailbox,
used to submit self-addressed copies of events (§4) and device sync (§5.2).
Self tokens are never shared outside the device.

### 2.4 Subscriptions and delivery

Each device generates a fresh random 32-byte `subscription_id` and
`subscription_cap` locally, then creates its subscription:

```text
POST /v0/mailboxes/{mailbox_id}/subscriptions
Authorization: qxp <owner_cap>

{ "subscription_id": h'32 random bytes', "subscription_cap": h'32 random bytes' }
```

Re-creating an existing subscription ID with the same `subscription_cap` is
idempotent; with a different one, the relay returns 409. A subscription of a
lost or retired device is removed with:

```text
POST /v0/mailboxes/{mailbox_id}/subscriptions/delete
Authorization: qxp <owner_cap>

{ "subscription_id": h'32 bytes' }
```

Deletion is idempotent. The relay drops the subscription's queued references,
its push registration (§6), and its capability.

A sender submits a packet with:

```text
POST /v0/mailboxes/{mailbox_id}/packets
Authorization: qxp <send_token>

{ "packet": h'opaque delivery-packet bytes', "ttl": uint }
```

`ttl` is a positive duration in milliseconds. Senders cannot see the
recipient relay's limits, so they SHOULD use 7 days (604800000), and the relay
clamps a larger `ttl` to its `max_ttl`. The relay accepts only an active token for
the mailbox, rejects a mailbox with no subscriptions (409), enforces limits,
copies the packet to every subscription that exists at that moment, and
returns:

```js
{ "relay_id": h'32 random bytes', "accepted_at": uint, "expires_at": uint }
```

`expires_at = accepted_at + ttl`, using the clamped `ttl`. New subscriptions receive no earlier
packets. The relay does not remove duplicates; delivery is at least once.

A device receives and acknowledges with:

```text
GET /v0/subscriptions/{subscription_id}/packets?wait=25
Authorization: qxp <subscription_cap>

POST /v0/subscriptions/{subscription_id}/ack
Authorization: qxp <subscription_cap>

{ "relay_ids": [h'32 bytes', ...] }
```

`wait` is a whole number of seconds from 0 through 25; absent means 0. The
relay answers as soon as at least one item is queued, or with an empty list
once `wait` has elapsed:

```js
{ "items": [{ "relay_id": h'32 bytes', "packet": h'...',
              "accepted_at": uint, "expires_at": uint }, ...] }
```

Items are ordered by `accepted_at`, oldest first, at most 256 per response;
the rest stay queued. Acknowledging an unknown or already acknowledged
`relay_id` has no effect. After durably recording a processing decision, the
client acknowledges the item; the relay removes that subscription's reference
and deletes bytes no subscription references. Unacknowledged items are deleted
at `expires_at` without notice.

## 3. Peer trust

This section is the “add contact” flow. An invitation gives two people a
shared secret; the handshake proves both sides possess it and exchanges what
they need for future delivery.

A **peer record** holds:

- the peer's profile document;
- `trust`: `"direct"` (from a handshake) or `"introduced"` (from a group,
  §5.4);
- the peer's latest accepted profile data: `profile_seq`, `profile_hash`,
  relay destination, the `send_token` the peer issued to us, name, and bio
  (§3.2);
- the send tokens we issued to the peer, and whether we block it.

A profile's `profile_seq` starts at zero and increases by one with each
published profile change (relay, token, name, or bio).

### 3.1 Invitation and handshake

```js
{
  "v": 0, "type": "peer-invite", "invite_id": h'32 random bytes',
  "secret": h'32 random bytes', "profile": profile_document,
  "relay": relay_destination, "send_token": h'32 bytes', "profile_seq": uint,
  "name": text?, "bio": text?
}
```

The invitation's `send_token` (the **invitation token**) is registered with
the relay before the invitation is shown. An invitation is a one-time secret.

`peer-hello` and `peer-accept` are content kinds carried in ordinary events
(§4) in the direct conversation of the two profiles (§5.1). Together they are
**bootstrap content**: the only content accepted from a profile that is not yet
a peer. Bootstrap content is sent only to the other profile, never as a
self-copy.

**Hello.** The scanner (the **initiator**) MUST already have a provisioned
relay. It mints a send token for the inviter and sends `peer-hello` to the
invitation's relay, using the invitation token:

```js
{ "invite_id": h'32 bytes', "initiator": profile_document,
  "initiator_relay": relay_destination, "initiator_send_token": h'32 bytes',
  "initiator_profile_seq": uint, "initiator_name": text?,
  "initiator_bio": text?, "nonce": h'32 random bytes', "proof": h'32 bytes' }
```

```text
proof = HMAC-SHA256(secret, deterministic_cbor([
  "qxp-peer-hello-v0", invite_id, initiator, initiator_relay,
  initiator_send_token, initiator_profile_seq, nonce
]))
```

The name and bio are outside the proof; the envelope signature covers them.

**Accept.** Only the device that created the invitation answers it; the
inviter's other devices ignore the hello and learn the result through device
sync. That device accepts the hello only if all of these hold:

- it holds the open invitation `invite_id`;
- the `initiator` document is valid (§1.2);
- the envelope's `sender_sign_key` equals `initiator.sign_key`, and its
  `conversation_id` is the direct conversation of the two profiles;
- `proof` matches, compared in constant time.

It then atomically consumes the invitation, stores the initiator as a direct
peer with the hello's relay, token, profile sequence, name, and bio, registers
a fresh `responder_send_token` with its relay, and sends `peer-accept` to the
initiator's relay with `initiator_send_token`:

```js
{ "invite_id": h'32 bytes', "responder_send_token": h'32 bytes',
  "nonce": h'hello nonce' }
```

The initiator device that sent the hello accepts the first `peer-accept` that
names a pending `invite_id` it sent, echoes its nonce, and is signed by the
invitation's `profile.sign_key` in the direct conversation. It stores the
inviter as a direct peer with the invitation's profile, relay, profile
sequence, name, and bio, and `responder_send_token` as its token. Later
accepts for that invitation are ignored.

**Retries and retirement.** Until the initiator has accepted a `peer-accept`
it sends only bootstrap content, and it MAY resend the same `peer-hello`. The
inviter re-verifies a resent hello for a consumed invitation from the same
initiator and answers with the same `peer-accept`. The inviter revokes the
invitation token once it receives the first non-bootstrap event from the
initiator, which proves the initiator holds `responder_send_token`; this
limits the damage if the invitation itself was seen by someone else.

A `peer-hello` that is invalid (including one without a relay or token) is
acknowledged and discarded. If both people scanned each other's invitations,
both handshakes may complete; the later one replaces the earlier one's relay
and token data, and the tokens it superseded SHOULD be revoked.

When a handshake completes, the device that ran it sends a device-sync `peer`
record and, on the inviter, an `invite` record marked consumed (§5.2).

### 3.2 Profile update

`profile-update` content tells one peer about a profile change:

```js
{ "profile_seq": uint, "relay": relay_destination?, "send_token": h'32 bytes'?,
  "name": text?, "bio": text? }
```

`relay` and `send_token` are both present or both absent, and a new relay
always comes with a token newly issued on it. Each update is a full snapshot:
an absent optional field clears the stored value. Because the token differs
per peer, a profile-update is sent only to that peer, never as a self-copy;
the profile's own devices learn the change from a `self` sync record (§5.2).

```text
profile_hash = SHA-256("qxp-profile-update-v0" || deterministic_cbor(
  the profile-update with its "send_token" key removed))
```

A profile-update is accepted only from the peer's stored signing key, in the
direct conversation or as an introduction in a group conversation (§5.4), and
only if its `profile_seq` is higher than the stored one, or equal with a
`profile_hash` that is lower (bytewise) than the stored one. The tie-break
lets every peer converge when two devices of a profile publish the same
sequence number concurrently.

A device publishing a profile change uses the profile's highest known
`profile_seq` plus one, sends the matching `self` sync record first, then
sends each peer its own profile-update.

### 3.3 Relay loss

A `profile-update` travels through the sender's old relay to the peer's relay,
so moving relays normally works by sending each peer an update. If the old
relay is lost before an update reaches a peer, the peer's stored destination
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
and 12-byte nonce, and encrypts with ChaCha20-Poly1305 using this associated
data, where `sender_profile_id` is the sender's `profile_id`:

```js
["qxp-content-aad-v0", message_id, conversation_id, sender_profile_id]
```

The envelope is:

```js
{ "v": 0, "message_id": h'32 bytes', "conversation_id": h'32 bytes',
  "sender_sign_key": h'32 bytes', "content_nonce": h'12 bytes',
  "content": h'ciphertext and tag', "signature": h'64 bytes' }
```

`signature` is the sender's Ed25519 signature over:

```js
["qxp-envelope-v0", unsigned_envelope]
```

`unsigned_envelope` is the envelope map without its `signature` key; a
receiver builds it from the received map, keeping any unknown keys.

Create one HPKE packet per distinct recipient profile. HPKE has empty
associated data and this info:

```js
["qxp-delivery-packet-v0", recipient_profile_id]
```

Its plaintext is `{ "content_key": h'32 bytes', "envelope": h'CBOR bytes' }`;
the relay-visible packet is `{ "v": 0, "enc": h'...', "sealed": h'...' }`.

The recipients of an event are set by its kind (§5.5). For ordinary direct and
group content they include the sender's own profile, so the sender's other
devices receive a **self-copy**, submitted to its own mailbox with a self
token.

A receiving device:

1. checks the packet size (§0.2) and HPKE-opens it with info naming its own
   `profile_id`;
2. checks the envelope and content ciphertext sizes, validates
   `sender_sign_key` (§0.3), and verifies the signature;
3. decrypts the content with the associated data built from the envelope's
   `message_id`, `conversation_id`, and `SHA-256("qxp-profile-id-v0" ||
   sender_sign_key)`;
4. authorizes the event under §3 and §5;
5. durably records the result, then acknowledges the relay item.

Invalid and discarded packets are also acknowledged.

## 5. Conversations

This section defines which signed events belong to a direct chat, a profile's
own device sync, or a group, and which profiles may send them. It is client
state, not relay state.

### 5.1 Direct conversations

For profiles A and B:

```text
conversation_id = SHA-256("qxp-dm-v0" || min(A, B) || max(A, B))
```

`A` and `B` are profile IDs, compared as byte strings. Content in a direct
conversation is accepted only from the other profile when it is a peer (direct
or introduced) that is not blocked, or from the receiver's own profile
(self-copies). Bootstrap content is the only exception (§3.1).

### 5.2 Device sync

A profile's devices keep shared state in step with events in the profile's
**self conversation**:

```text
self_conversation_id = SHA-256("qxp-self-v0" || profile_id)
```

Content there is accepted only from the profile's own signing key, and is
sent only to the profile itself. `device-sync` content carries records:

```js
{ "records": [record, ...] }
```

Each record is one of:

```js
{ "type": "self", "profile_seq": uint, "relay": relay_destination?,
  "name": text?, "bio": text? }

{ "type": "peer", "profile": profile_document, "trust": "direct" | "introduced",
  "profile_seq": uint, "relay": relay_destination?, "send_token": h'32 bytes'?,
  "name": text?, "bio": text?, "issued_tokens": [h'32 bytes', ...],
  "blocked": bool }

{ "type": "invite", "invite": peer_invite, "consumed": bool }

{ "type": "group", "state": group_state }
```

Devices apply records as follows:

- `self` and the profile-data fields of `peer` (`profile_seq`, `relay`,
  `send_token`, `name`, `bio`) follow the §3.2 rule: higher `profile_seq`, or
  equal with lower `profile_hash`, where `profile_hash` is computed from those
  fields as if they formed a profile-update.
- `trust` only upgrades: `"direct"` replaces `"introduced"`, never the
  reverse.
- `issued_tokens` and `blocked` take the value from the event with the higher
  `(created_at, message_id)`, compared as an integer and then bytewise.
  `issued_tokens` lists the active tokens issued to that peer; blocking a peer
  revokes all of them at the relay and records an empty list.
- `consumed` only goes from `false` to `true`.
- `group` records follow the group-state rules of §5.3, except that the record
  itself is trusted because the profile signed it.

A device SHOULD send a record whenever the corresponding state changes. A new
or recovered device sends `device-sync-request` content (body `{}`) to its
self conversation after creating its subscription. Every other device that
receives it SHOULD answer with `device-sync` events holding all of its
records, split across events to stay within the bounds of §0.2.

### 5.3 Groups

A group ID is random and is its conversation ID. Its owner emits
`group-state`:

```js
{ "v": 0, "group_id": h'32 bytes', "seq": uint, "owner": h'profile_id',
  "members": [profile_document, ...], "name": text? }
```

Members are unique, sorted by profile ID, and include the owner. The owner
MUST list only itself and profiles that are its direct peers. Each state is a
full snapshot; states are not chained, and a recipient may skip sequence
numbers. A state's hash is:

```text
state_hash = SHA-256("qxp-group-state-v0" || deterministic_cbor(group_state))
```

A recipient accepts a group-state, sent in the conversation `group_id`, only
if all of these hold:

- it is signed by the profile named `owner`, and every member document is
  valid (§1.2) and equals any document the recipient already stores for that
  profile ID;
- for the first state the recipient accepts for this group: `seq` may have any
  value, the owner is a direct peer of the recipient, and the recipient is a
  member;
- for later states: `group_id` and `owner` are unchanged, and `seq` is higher
  than the current state's, or equal with a `state_hash` that is lower
  (bytewise) than the current one's.

The tie-break makes every member converge when two of the owner's devices
publish the same sequence number concurrently; owner devices see each other's
states through self-copies and SHOULD use the highest known `seq` plus one.
v0 has no owner transfer.

The owner sends a new state to the union of the members of its previous state
and the new one, including itself. A removed member thus learns of its
removal, keeps the state, and receives nothing further unless a later state
re-adds it. Ordinary group content is sent to the members of the sender's
current state, including itself, and is accepted only from a member of the
receiver's current state.

### 5.4 Introductions inside a group

Group membership does not grant relay admission: a profile needs a send token
from each member it sends to. Members that are not yet peers exchange tokens
through **introductions**. Clients MAY ignore introductions and require a
direct handshake instead.

When member M's current state lists a member B for which M has no peer record,
M mints a send token for B and sends B a `profile-update` (§3.2) in the group
conversation, sent only to B, carrying M's relay and that token. B accepts a
profile-update in a group conversation only from a member of B's current state
for that group. If B has no peer record for M, it creates one with trust
`"introduced"` and M's document from the state; otherwise the update applies
as usual. B then holds a token for M and SHOULD introduce itself to M
directly the same way.

If M holds no token for B, it builds the complete delivery packet for that
profile-update, sealed to B only, and sends the group owner `forward` content
in the group conversation, sent only to the owner:

```js
{ "to": h'profile_id', "packet": h'delivery packet' }
```

The owner accepts `forward` only from a member of its current state, for a
`to` that is a member and one of its direct peers, and for a `packet` of at
most 4096 bytes. It then submits `packet` unchanged to that peer's relay with
the token it holds. The owner cannot open the packet. It SHOULD rate-limit
forwards and MAY decline them.

### 5.5 Content kinds

| Kind | Conversation | Sent to |
|---|---|---|
| `text` | direct or group | the conversation's members, including self |
| `profile-update` | direct, or group (§5.4) | one peer only |
| `peer-hello`, `peer-accept` | direct | the other profile only |
| `group-state` | group | old and new members, including self |
| `forward` | group | the group owner only |
| `device-sync`, `device-sync-request` | self | own profile only |

All of these kinds are required. The `text` body is:

```js
{ "text": text, "reply_to": h'message_id'? }
```

Content of a known kind in a conversation the table does not allow, or sent
to the wrong recipients, is discarded. Unknown kinds are retained as
unsupported or ignored without invalidating later events.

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

## 7. Security considerations

**What a relay sees.** Mailbox and subscription IDs, capability use, IP
addresses, packet sizes, timing, TTLs, fetch and acknowledgement timing, and,
with push, provider device tokens. It cannot derive profiles, senders,
recipients, conversations, kinds, or plaintext from packets. Traffic analysis
(guessing who talks to whom from sizes and timing) is not a v0 goal.

**Capabilities are bearer secrets.** A leaked send token can submit packets
until revoked; a subscription capability can read and acknowledge its
subscription; an owner capability can manage send tokens and subscriptions.
An invitation leaked before use lets its finder race the intended peer; after
a completed handshake the invitation token is revoked (§3.1). Relays SHOULD
limit sends, polling, retained bytes, and provisioning attempts.

**Profile compromise.** A profile seed or a complete local store permits
impersonation and decryption of all recorded and future traffic; there is no
forward secrecy or post-compromise security, and no way to revoke a single
device. Rotating to a new profile is the only remedy.

**Signatures are transferable.** Every event is Ed25519-signed by its author,
so a recipient can prove to anyone what the author wrote. qxp offers no
deniability.

**Blocking is observable.** A blocked sender's submissions get 401, so the
sender can tell that its token stopped working (though not why). A 409 for a
mailbox with no subscriptions likewise tells a sender the recipient has no
devices.

**Silent loss.** Packets expire after their TTL whether or not a device
fetched them, and nothing numbers events per sender, so a device offline
longer than the TTL misses events without notice.

**Groups trust the owner.** The owner decides membership and can see which
members introduce themselves to which others (but not the tokens). Profile
document bindings (§1.2) stop the owner from substituting keys for a member.
A sender whose group state is stale may send content to a member that was
just removed; that member can decrypt it but its clients discard it.

**Multi-device convergence.** Devices of one profile converge through device
sync and the tie-break rules of §3.2 and §5.3, but a device that is offline
past the TTL may miss sync records; it SHOULD send `device-sync-request` when
it has been offline longer than the relay's `max_ttl`.

## 8. Test vectors

These vectors are normative: a compliant v0 implementation MUST reproduce
every value in §8.1–§8.8 and MUST reject every input in §8.9. Unless a rule
says otherwise, each hex value is the exact deterministic-CBOR encoding of the
structure named at its left. Fixed inputs (seeds, tokens, nonces, the HPKE
ephemeral key) are byte patterns such as `0001020304…` for reproducibility;
production MUST generate them randomly. Optional keys marked `?` are either
present or absent, never `null`. The HPKE implementation used to produce this
section validates against RFC 9180 §A.2.1 (X25519/HKDF-SHA256/ChaCha20-Poly1305
base mode) before any qxp value is computed, and every emitted delivery packet
is reopened end-to-end before printing. The generator is
`scripts/gen-test-vectors.py`.

### 8.1 Origin canonicalization

| Input origin | Canonical origin |
|---|---|
| `HTTPS://Example.COM` | `https://example.com` |
| `https://Example.COM:443/` | `https://example.com` |
| `https://example.com:0443` | `https://example.com` |
| `https://example.com:` | `https://example.com` |
| `https://example.com:8443/` | `https://example.com:8443` |
| `https://exämple.com` | `https://xn--exmple-cua.com` |
| `https://faß.de` | `https://xn--fa-hia.de` |
| `https://ex%61mple.com` | `https://example.com` |
| `https://[2001:0DB8::0001]:8443` | `https://[2001:db8::1]:8443` |
| `https://192.0.2.1` | `https://192.0.2.1` |
| `https://0x7f.1` | `https://127.0.0.1` |
| `https://3221225985` | `https://192.0.2.1` |
| `https://example.com./` | `https://example.com` |
| `http://example.com` | REJECTED |
| `https://user@example.com` | REJECTED |
| `https://example.com/path` | REJECTED |
| `https://example.com/?x=1` | REJECTED |
| `https://example.com/?` | REJECTED |
| `https://example.com#frag` | REJECTED |
| `https://example.com:65536` | REJECTED |

### 8.2 Profile derivation

`alice` — all values below derive from `alice_profile_seed`:

```text
alice_profile_seed:      000102030405060708090a0b0c0d0e0f
alice_sign_seed:        1899529029b3b49f2014c2c7a684a7f8f9f7a947da29744ef183e7488d7097c5
alice_decrypt_seed:     525d2ebf0440ba9fd77997ad1b249ca7a039ab504cd6d3aba1592363f5c91f27
alice_sign_public_key:  7ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89
alice_decrypt_public_key: 93b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d79
alice_profile_id:       cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e
alice_binding_transcript (92 B): 83767178702d70726f66696c652d62696e64696e672d763058207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d79
alice_binding:          ec314cb76f1e2afb0f6159dcc81eae3c6365b05918ed78b27fb9e5feef93d15e53a01e3686e80716fcdd70de398693dcb01b69c0e69df49ef11bf0b9ea8adc07
alice_profile_document (167 B): a46176006762696e64696e675840ec314cb76f1e2afb0f6159dcc81eae3c6365b05918ed78b27fb9e5feef93d15e53a01e3686e80716fcdd70de398693dcb01b69c0e69df49ef11bf0b9ea8adc07687369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b646563727970745f6b6579582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d79
```

`bob` — all values below derive from `bob_profile_seed`:

```text
bob_profile_seed:      101112131415161718191a1b1c1d1e1f
bob_sign_seed:        66df695849b05c882b7913c45f61f818c0c576d654e5cc2a55b084fde9d8d1b2
bob_decrypt_seed:     e10cc58bc1f6c252c15883ae2af722d5b9b5e41ff74f6335fab05f5f9af42a08
bob_sign_public_key:  650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee8
bob_decrypt_public_key: fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e
bob_profile_id:       4c28dfeda293c940e61e905f22899b20613352a0b29f897da348fbcfdd98aebb
bob_binding_transcript (92 B): 83767178702d70726f66696c652d62696e64696e672d76305820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee85820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e
bob_binding:          5d1a8750867544391aa11a768443ac972bb5a2127c1253dc7ecae1b9b2493acbbf85b557048027a7927f611346fb5663323c17b7a8e55420be76cb2b83007609
bob_profile_document (167 B): a46176006762696e64696e6758405d1a8750867544391aa11a768443ac972bb5a2127c1253dc7ecae1b9b2493acbbf85b557048027a7927f611346fb5663323c17b7a8e55420be76cb2b83007609687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e
```

### 8.3 Relay credentials

Both profiles are provisioned on `https://relay.example`:

```text
alice_relay_root:     e3d3f5750b9a279c14d8740daead50e96f934597be41e1bd7a8acce8810fafd7
alice_mailbox_id:     cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e
alice_owner_cap:      cc93df1c9ec290582d351a086953c90b823ec0137ba74a791d9395aeac4dca43
alice_owner_cap_hash: e2ea96b41a78fe4460bffc005ef7cb7c8d7bac3aad55272ec4d268e9a901e7d7
bob_relay_root:     5bd9ccd752c3d27d1cc8f6f46ee4369e30fc8a519363f3d688ec06bc002b9120
bob_mailbox_id:     556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b
bob_owner_cap:      f858c9a58db4e59f2115aa4ef310194ddda30573ac9f9407b01aa46291c193f9
bob_owner_cap_hash: 72059d623c37b78160a6db399a7fb5fe7df5c2704b1c9ae094d2682e1ccead55
```

Alice's mailbox-creation request body:

```text
create_mailbox_body (95 B): a26a6d61696c626f785f69645820cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e6e6f776e65725f6361705f686173685820e2ea96b41a78fe4460bffc005ef7cb7c8d7bac3aad55272ec4d268e9a901e7d7
```

Alice registers a send token for Bob's use on her mailbox:

```text
alice_send_token:      303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f
alice_send_token_hash: 41d9958214837dce1b63eaac03f6dfd73e79d5edd2fd01dd581fc64e164257bf
create_send_token_body (46 B): a16a73656e645f746f6b656e5820303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f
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

### 8.5 Group states and the same-sequence tie-break

Alice (owner) creates a two-member group. Members are sorted by profile ID,
so Bob (`4c28…`) precedes Alice (`cc5e…`):

```text
group_id:                  202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
initial_state (454 B): a66176006373657100646e616d656d4578616d706c652047726f7570656f776e65725820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e676d656d6265727382a46176006762696e64696e6758405d1a8750867544391aa11a768443ac972bb5a2127c1253dc7ecae1b9b2493acbbf85b557048027a7927f611346fb5663323c17b7a8e55420be76cb2b83007609687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4ea46176006762696e64696e675840ec314cb76f1e2afb0f6159dcc81eae3c6365b05918ed78b27fb9e5feef93d15e53a01e3686e80716fcdd70de398693dcb01b69c0e69df49ef11bf0b9ea8adc07687369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b646563727970745f6b6579582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d796867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
initial_state_hash:        300bb2eced221976099d6527c261cd1807e1785eda51db45c7a3dde788a01889
```

Two of Alice's devices concurrently publish `seq` 1: one renames the group,
the other removes Bob. Every member keeps the state with the lower hash.

```text
rename_state (454 B): a66176006373657101646e616d656d52656e616d65642047726f7570656f776e65725820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e676d656d6265727382a46176006762696e64696e6758405d1a8750867544391aa11a768443ac972bb5a2127c1253dc7ecae1b9b2493acbbf85b557048027a7927f611346fb5663323c17b7a8e55420be76cb2b83007609687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4ea46176006762696e64696e675840ec314cb76f1e2afb0f6159dcc81eae3c6365b05918ed78b27fb9e5feef93d15e53a01e3686e80716fcdd70de398693dcb01b69c0e69df49ef11bf0b9ea8adc07687369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b646563727970745f6b6579582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d796867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
rename_state_hash:         be7f8e6bc052c3453e8e2727b5bffa3fac112da24181a4de8f6b6de261017ad5
removal_state (287 B): a66176006373657101646e616d656d4578616d706c652047726f7570656f776e65725820cc5eee5d1731df1448b88256d7d4983007143413b58f74fcb784198139cd9d5e676d656d6265727381a46176006762696e64696e675840ec314cb76f1e2afb0f6159dcc81eae3c6365b05918ed78b27fb9e5feef93d15e53a01e3686e80716fcdd70de398693dcb01b69c0e69df49ef11bf0b9ea8adc07687369676e5f6b657958207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896b646563727970745f6b6579582093b629eee1596478134f3ae7ca7f0708d367e04c0475a957dbf10a3e7a243d796867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
removal_state_hash:        58ce70b152d0b92916ec9ca01e8e630e2472076499f94c1f2c376567afe965e6
accepted:                  removal
```

### 8.6 Peer handshake

Bob scans Alice's invitation and sends `peer-hello`; Alice answers with
`peer-accept`:

```text
invite_id:                 000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
invite_secret:             606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f
hello_nonce:               909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf
initiator_send_token:      505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f
responder_send_token:      707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f
```

```text
proof_transcript (364 B): 87717178702d706565722d68656c6c6f2d76305820000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1fa46176006762696e64696e6758405d1a8750867544391aa11a768443ac972bb5a2127c1253dc7ecae1b9b2493acbbf85b557048027a7927f611346fb5663323c17b7a8e55420be76cb2b83007609687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4ea36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b5820505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f005820909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf
proof:                     4f26d2f4abcb87b4751ff92ae4fe63f64dbe2b83f82b3a7fbb4438442ad3b8cc
peer_hello_body (490 B): a8656e6f6e63655820909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf6570726f6f6658204f26d2f4abcb87b4751ff92ae4fe63f64dbe2b83f82b3a7fbb4438442ad3b8cc69696e69746961746f72a46176006762696e64696e6758405d1a8750867544391aa11a768443ac972bb5a2127c1253dc7ecae1b9b2493acbbf85b557048027a7927f611346fb5663323c17b7a8e55420be76cb2b83007609687369676e5f6b65795820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86b646563727970745f6b65795820fa57bd92cf1debd9d79dddb87abb046f97f43a0bb9fae0afb515e27a9d913f4e69696e766974655f69645820000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f6e696e69746961746f725f6e616d6563426f626f696e69746961746f725f72656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b74696e69746961746f725f73656e645f746f6b656e5820505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f75696e69746961746f725f70726f66696c655f73657100
peer_accept_body (140 B): a3656e6f6e63655820909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeaf69696e766974655f69645820000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f74726573706f6e6465725f73656e645f746f6b656e5820707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f
```

### 8.7 Profile update

Alice tells Bob her name, re-sending her relay with a new token:

```text
profile_update_body (151 B): a4646e616d6565416c6963656572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e6a73656e645f746f6b656e5820d0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeef6b70726f66696c655f73657101
profile_hash_input (106 B): a3646e616d6565416c6963656572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e6b70726f66696c655f73657101
profile_hash:              7777e3e58dd35ccc6a1ee7301403ba5bb9888d7815146f8d33514f0ba59e2333
```

### 8.8 Self conversation

```text
alice_self_conversation_id: 8a4916de62bb682fa74a2ef29f800bd80afa8c85870e529f3bd13f4b5905b0ff
```

### 8.9 Inputs that MUST be rejected

Each CBOR item below is a small map that violates §0.1:

| Bytes | Reason |
|---|---|
| `a161761800` | integer not in shortest form |
| `a178017600` | text length not in shortest form |
| `a2617600616100` | map keys not in bytewise order |
| `a2617600617600` | duplicate key |
| `bf617600ff` | indefinite-length map |
| `a1617620` | negative integer |
| `a161760000` | trailing bytes after the item |
| `a16176` | truncated item |
| `a10000` | non-text map key |
| `a1617661ff` | text string is not valid UTF-8 |
| `a16176f90000` | floating-point value |
| `a16176c100` | tag |
| `a16176f7` | `undefined` |

These are derived from the vectors above:

- The §8.4 envelope with `signature` replaced by the same `R` and `S + L`
  (non-canonical `S`; a lenient verifier accepts it):

```text
non_canonical_signature:   e03e4540e4bca732506bdedfe7bf82a553f5f7426f35f4dc73c065b6e578914f22584ee6132ccbe990ab03074b78be19268adefe0e1d43e2ed0b758655bd4a15
```

- A profile document whose `decrypt_key` is of small order:

```text
small_order_decrypt_key:   0000000000000000000000000000000000000000000000000000000000000000
small_order_decrypt_key:   e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800
```

- Alice's §8.2 profile document with the lowest bit of the first `binding`
  byte flipped.
- The §8.6 `peer-hello` with `nonce` replaced and `proof` unchanged.
- The §8.4 Bob delivery packet opened with the HPKE info naming
  `alice_profile_id`.
- Whichever §8.5 `seq` 1 state was not accepted, received after the
  removal state.
