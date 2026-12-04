# qxp Protocol — Version 0

qxp is a small end-to-end encrypted messaging protocol for trusted circles.
Clients own identity and chat state. Relays are replaceable, identity-blind
mailboxes for opaque encrypted delivery packets.

## Read this first

This specification has two jobs: describe what qxp means to a human and state
the exact bytes independent clients must produce. Read this section first; the
remaining sections are the precise rules an implementation follows.

### The mental model

There are only three actors:

- **A profile** is one person's qxp identity: a single public key. It can be
  used on several devices, which share that profile's keys and keep their
  contacts and groups in step by sending each other encrypted sync events
  (§5.2).
- **A relay** is a simple internet mailbox service. It keeps a log of
  encrypted blobs for each mailbox; it cannot read messages or identify qxp
  users from them.
- **A peer** is a profile the user has explicitly added by invitation and
  trusts.

When Alice sends Bob a text, qxp creates a signed event, encrypts it so only
Bob's profile can open it, and submits the resulting packet to Bob's relay.
Bob's devices read new packets from the relay, open them, verify Alice's
signature and permissions, and save the result. The relay never needs to
understand the text, group, or sender.

Alice needs Bob's public **destination** (relay web address and mailbox ID)
and a secret **send token** Bob issued to Alice. If Bob blocks Alice, Bob
revokes that token. The relay then rejects Alice's future packets before
storing them or creating a push notification.

### Small glossary

| Term | Plain meaning |
|---|---|
| Profile | One user's recoverable identity, shared by their devices. |
| Profile key | The profile's 32-byte public key. It identifies the profile, verifies its signatures, and (converted) receives its encrypted packets. |
| Relay origin | The relay's base web address, such as `https://relay.example`, without a mailbox path. |
| Mailbox | One profile's log of encrypted packets at one relay. |
| Destination | The public address of a mailbox: relay URL plus mailbox ID. |
| Send token | A secret, usually derived from the profile's seed (§2.2), that lets one peer (or one group's members) add packets to one mailbox. |
| Event | A signed message, identical for every recipient. |
| Delivery packet | An event encrypted to one profile. The relay stores only packets. |
| Capability | A secret that grants exactly one relay permission. A send token is one kind of capability. |
| Device sync | Encrypted events a profile sends only to itself so its devices share state. |

### Crypto words used here

qxp does not ask an application author to invent cryptography. Use maintained
libraries for the algorithms named below and follow the inputs exactly.

- A **hash** is a fixed-size fingerprint of bytes, used for IDs and integrity
  checks rather than encryption.
- A **signature** proves that the holder of a private signing key approved
  bytes; anyone with the public key can verify it.
- A **KDF** (key-derivation function) turns one secret into named sub-keys.
- A **transcript** is the exact sequence of bytes that gets signed or hashed.
- **HPKE** is public-key encryption: anyone can encrypt to a public key, and
  only its private key can decrypt. To “open” a packet is to decrypt it.
- **CBOR** is a compact binary format. “Deterministic CBOR” means every
  implementation serializes the same value into identical bytes before signing
  or hashing.

### What qxp does not do

qxp deliberately does not provide:

- forward secrecy (pointless when message history lives on the devices
  holding the key);
- post-compromise security (a leaked key exposes all later messages until
  the user abandons that identity and starts a new one);
- deniability (signatures let any recipient prove to others who wrote an
  event, §7);
- global ordering or exactly-once delivery;
- gap detection (a packet that expires before a device reads it is lost
  silently);
- per-device identity or individual-device revocation.

When two devices change the same thing at nearly the same time, people may
briefly see different orders or values; the next change settles it. qxp only
guards against lasting loss or corruption.

Relay loss may lose queued packets and makes the user unreachable by peers
until they set up a new relay and re-invite them (§3.3). Losing every device
and the recovery phrase (§1.1) loses the identity. Losing every device but
keeping the phrase keeps the identity and mailbox but loses contacts (§1.2).

### Normal implementation order

Implement profile creation and recovery first, then relay provisioning and
delivery, then the peer handshake, then direct messages, then device sync.
Groups and optional push build on those pieces. `ARCHITECTURE.md`
(non-normative) describes how to put the shared protocol logic in a Rust core
without putting platform code in it.

## 0. Conventions

The terms MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are interpreted as in
RFC 2119 (BCP 14). Algorithms and versions are fixed in v0; there is no
negotiation.

| Purpose | Algorithm |
|---|---|
| Hash | SHA-256 |
| Key derivation (KDF) | HKDF-SHA-256 |
| Signatures | Ed25519 (validation rules below) |
| Encryption | HPKE RFC 9180 base mode, X25519/HKDF-SHA256/ChaCha20Poly1305 |
| Recovery words | BIP-39 English, 128 random bits |

### 0.1 Encoding

Every qxp object is CBOR (RFC 8949). Producers MUST write it in the core
deterministic encoding of RFC 8949 §4.2.1: definite lengths only; integers,
lengths, and simple values in their shortest form; map keys sorted by the
bytewise lexicographic order of their encodings; no duplicate keys. In
addition:

- map keys are text strings;
- the only permitted data items are unsigned integers, byte strings, text
  strings (valid UTF-8), arrays, maps, and the simple values `false`, `true`,
  and `null`. Negative integers, floating-point values, tags, `undefined`,
  and every other simple value MUST NOT appear;
- nesting depth (arrays and maps inside each other) MUST NOT exceed 16.

Receivers need not check this form: a signature always covers bytes as
received (§4), never a re-encoding, so an ordinary CBOR decoder suffices.
Receivers MUST reject a map in which a key they read appears twice, so that
two decoders never read different values from the same bytes. Unknown map
keys MUST be ignored.

Values written as `["qxp-...", ...]` are deterministic CBOR arrays of the
listed values; the quoted string is that rule's domain string. Throughout this
document, `text`, `uint`, `bool`, and `h'...'` denote CBOR text strings,
unsigned integers, booleans, and byte strings; `any` is any permitted CBOR
value; a trailing `?` marks an optional key that is either present or absent
(never `null`); and `...` in an array means repetition. `||` is byte
concatenation. Timestamps are unsigned Unix milliseconds; random identifiers
and capabilities are 32 random bytes; binary values are CBOR byte strings.

All hashes, KDF `info` values, and transcripts include the domain string shown
in their rule. HKDF is always invoked as `HKDF-SHA256(salt, ikm, info, L)`:
extract with the named salt (an empty salt is the RFC 5869 zero-string salt),
then expand with `info` to `L` bytes. qxp keys and transcripts MUST NOT be
reused by another protocol.

### 0.2 Bounds

v0 fixes these bounds. Producers MUST stay within them, and receivers MUST
reject oversized input before parsing, decrypting, or allocating for it.

| Object | Maximum encoded size |
|---|---|
| Delivery packet (§4) | 66560 bytes |
| Packet submission body (§2.3) | 67584 bytes |
| Read response body (§2.3) | 1048576 bytes |
| Any other qxp object, including events, invitations, provisioning records, and other relay request or response bodies | 65536 bytes |
| `text` body text | 8192 bytes |
| `name`, `bio` | 256 bytes each |
| Relay origin | 512 bytes |

A group-state (§5.3) MUST NOT list more than 128 members, a read response
(§2.3) MUST NOT hold more than 256 items, and a `device-sync` event (§5.2)
MUST NOT hold more than 256 records. Each of these objects also obeys its size
bound; a count limit is a ceiling, not a target.

### 0.3 Keys and signatures

A profile key (§1.1) MUST be rejected unless it is the canonical encoding of a
point on the Ed25519 curve of prime order `L`: not the identity, and
multiplying it by `L` gives the identity (so it has no small-order part). Keys
made as in §1.1 always pass. libsodium's
`crypto_sign_ed25519_pk_to_curve25519` performs this check while converting,
and fails otherwise.

Ed25519 signatures are verified as in RFC 8032 §5.1.7, and MUST be rejected
if `S` is not less than the group order `L`, if the encoding of `R` is
non-canonical, or if `R` is of small order. (libsodium's
`crypto_sign_verify_detached` and ed25519-dalek's `verify_strict` apply these
rules.) Signing is RFC 8032 Ed25519, which is deterministic. HPKE
implementations MUST abort when a Diffie-Hellman output is all zero
(RFC 9180 §7.1.4).

### 0.4 Time

Some rules keep “the newer” of two values by comparing `created_at`
timestamps (§4). A device whose clock runs ahead must not win forever, so
when comparing, a receiver treats any `created_at` later than its own clock
at receipt as equal to its clock at receipt, and stores that value.

### 0.5 Sharing and vectors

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
sign_seed   = HKDF-SHA256("", profile_seed, "qxp-profile-sign-v0", 32)
profile_key = Ed25519 public key generated from the seed sign_seed
```

`profile_key` is the profile's identity: it is how peers, groups, and
conversations name the profile, and it verifies the profile's signatures.

For encryption, the same key pair is converted to X25519 with the standard
Ed25519-to-Curve25519 map:

```text
encrypt_key = Montgomery u-coordinate of profile_key   ; u = (1 + y) / (1 - y) mod 2^255 − 19
decrypt_key = first 32 bytes of SHA-512(sign_seed), clamped for X25519
              ; byte 0 &= 248; byte 31 &= 127; byte 31 |= 64
```

libsodium provides these as `crypto_sign_ed25519_pk_to_curve25519` and
`crypto_sign_ed25519_sk_to_curve25519`. Anyone who knows `profile_key` can
compute `encrypt_key`; only the profile's devices know `decrypt_key`. Every
device for a profile has these same keys, and a profile never changes them.

### 1.2 Recovery and new devices

The recovery phrase restores the seed and keys. Given the relay origin, which
the phrase does not contain and the user supplies again, the client re-derives
`mailbox_id` and `owner_cap` (§2.1); no provisioning invite is needed, because
the mailbox already exists. The device registers `self_token` (§2.2), reads
the mailbox from the start (§2.3), and sends a `device-sync-request` (§5.2).

Reading from the start returns every packet the relay still holds, so a new
device sees recent history up to the relay's `max_ttl` (§2.1). Contacts,
invitations, and groups older than that reach it only through device sync from
another device of the profile. If no other device remains, that state is lost
and the profile re-invites the peers it wants back. Peers it no longer knows
still hold valid tokens; it MAY revoke all send tokens (§2.2) to cut them off.

## 2. Relay

This section defines the intentionally simple server side: creating a
mailbox, granting a peer permission to add to it, and serving its log to the
profile's devices.

A relay knows mailboxes, opaque packets, push registrations (§6), and
provisioning invites (§2.1). It does not know profiles, contacts, conversations, groups, or
plaintext. Its API uses HTTPS with `Content-Type: application/cbor` for the
deterministic-CBOR request and response bodies defined here. `mailbox_id`
(§2.1) appears in request paths as the unpadded base64url of its 32 bytes. Requests
without a body section below send no body.

A successful request returns 2xx with the CBOR map shown, or `{}` when none is
shown. Failures have no defined body and use these statuses:

| Status | Meaning | Client behavior |
|---|---|---|
| 400 | Malformed path, header, body, or parameter. | Do not retry unchanged. |
| 401 | Missing capability, or a capability that is unknown, revoked, or not valid for the named mailbox. Also returned when the named mailbox does not exist, so callers cannot probe for mailboxes. | Do not retry; a send token that gets 401 is unusable (§7). |
| 409 | Idempotency conflict, or capability hash already in use. | Do not retry unchanged. |
| 413 | Body or packet exceeds a bound or `max_packet`. | Do not retry unchanged. |
| 429 | Rate limited; MAY carry `Retry-After`. | Retry later. |
| 5xx | Transient relay failure. | MAY retry. |

Network failures are also transient; clients MAY retry any request after one.
Every write defined here is idempotent under retry, except that a retried
packet submission may store the packet twice (§2.3).

### 2.1 Origin and capabilities

A relay origin is the relay's base web address. Credentials are derived from
it (below), so it has exactly one accepted spelling and clients do not
normalize it. An origin is valid only if it is:

- `https://`, then
- a host of one or more labels separated by `.`, each label 1 to 63 characters
  from `a`–`z`, `0`–`9`, and `-`, not starting or ending with `-`; the host is
  at most 253 characters and has no trailing dot; then
- optionally `:` and a port from 1 to 65535 in decimal without leading zeros,
  other than 443.

Clients MAY lowercase what a user typed before checking, and MUST reject
anything else: uppercase, paths (even `/`), queries, fragments, user
information, IPv6 literals, and Unicode host names. An internationalized
domain is written in its `xn--` form.

Capabilities are 32-byte bearer secrets: whoever has one gets its associated
permission, much like an unguessable password. There are three kinds:
`invite_cap` (create one mailbox), `owner_cap` (read and administer a
mailbox), and `send_token` (add packets to a mailbox). They are sent to a
relay only as:

```text
Authorization: qxp <unpadded-base64url(capability)>
```

They MUST NOT occur in URLs or logs. In relay request and response bodies they
appear only as a `send_token` in its registration and revocation requests
(§2.2). An `invite_cap` also appears in its out-of-band provisioning record,
and send tokens travel to peers inside invitations and encrypted events (§3).
Relays store every capability only as:

```text
cap_hash = SHA-256("qxp-relay-cap-v0" || capability)
```

A relay MUST reject (409) creating a capability whose `cap_hash` is already
stored for a different capability use, except the idempotent re-creations
defined below.

For a relay origin, derive:

```text
; HKDF-SHA256(salt, ikm, info, L) — salt first, then input key material (§0.1).
relay_root = HKDF-SHA256(
  SHA-256("qxp-relay-origin-v0" || relay_origin), profile_seed,
  "qxp-relay-root-v0", 32)
mailbox_id   = SHA-256("qxp-relay-mailbox-v0" || relay_root)
owner_cap    = HKDF-SHA256("", relay_root, "qxp-relay-owner-v0", 32)
```

A profile therefore has exactly one possible mailbox per relay origin, and a
relay never learns credentials that work at another relay.

An administrator supplies this provisioning record outside qxp:

```js
{ "v": 0, "type": "relay-provisioning", "origin": "https://relay.example",
  "invite_cap": h'32 random bytes' }
```

The client validates the origin, derives credentials, and creates the mailbox:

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
relay MUST advertise `max_packet` of at least 66560, so every valid delivery
packet fits. It MUST reject a mailbox ID that already exists under a different
`owner_cap_hash`, a capability hash already in use, and malformed fields.
Re-creating an existing mailbox with the same `owner_cap_hash` and the invite
that created it is idempotent and returns success, even though the invite is
consumed; an invite is consumed only after successful creation.

A relay destination is public routing data:

```js
{ "v": 0, "url": "https://relay.example", "mailbox_id": h'32 bytes' }
```

`url` is the relay origin. Each profile advertises at most one active relay
in v0. `owner_cap` MUST NOT be shared outside the profile.

### 2.2 Send tokens

Send tokens are derived from `relay_root`, so every device of a profile
computes the same token for the same peer or group and no token list ever
needs to be synced:

```text
; HKDF-SHA256(salt, ikm, info, L) — salt first, then input key material (§0.1).
peer_token(peer_key) = HKDF-SHA256("", relay_root,
  deterministic_cbor(["qxp-peer-token-v0", peer_key]), 32)
group_token(group_id) = HKDF-SHA256("", relay_root,
  deterministic_cbor(["qxp-group-token-v0", group_id]), 32)
self_token = HKDF-SHA256("", relay_root, "qxp-self-token-v0", 32)
```

`peer_token` admits one peer (named by its profile key), `group_token` admits
every member of one group (§5.3), and `self_token` admits the profile's own
devices for self-copies (§4) and device sync (§5.2). The only random send
token is the invitation token (§3.1). A token is registered before it is given
to anyone:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens
Authorization: qxp <owner_cap>

{ "send_token": h'32 bytes' }
```

Registering an active token is idempotent, and registering a revoked token
makes it active again. A token is revoked with:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens/revoke
Authorization: qxp <owner_cap>

{ "send_token": h'32 bytes' }
```

Revoking is idempotent; revoking a token the relay does not know has no
effect. The owner can also revoke every send token of the mailbox at once:

```text
POST /v0/mailboxes/{mailbox_id}/send-tokens/revoke-all
Authorization: qxp <owner_cap>
```

This also revokes `self_token` and group tokens; the profile then registers
again those it still uses.

Blocking a peer revokes its `peer_token`; unblocking registers it again. A
send token is a bearer secret: possessing it authorizes adding packets to this
mailbox, and nothing else.

### 2.3 The mailbox log

A sender adds a packet with:

```text
POST /v0/mailboxes/{mailbox_id}/packets
Authorization: qxp <send_token>

{ "packet": h'opaque delivery-packet bytes', "ttl": uint }
```

`ttl` is a positive duration in milliseconds. Senders cannot see the
recipient relay's limits, so they SHOULD use 7 days (604800000), and the relay
clamps a larger `ttl` to its `max_ttl`. The relay accepts only an active token
for the mailbox, enforces limits, appends the packet to the mailbox's log, and
returns:

```js
{ "position": uint, "accepted_at": uint, "expires_at": uint }
```

`position` is the packet's place in the log: positions start at 1, increase
with every accepted packet, and are never reused. `expires_at = accepted_at +
ttl`, using the clamped `ttl`. The relay deletes each packet at its
`expires_at`. It does not remove duplicates; delivery is at least once.

A device reads the log with:

```text
GET /v0/mailboxes/{mailbox_id}/packets?after=0&wait=25
Authorization: qxp <owner_cap>
```

`after` is a position (absent means 0); the relay returns packets with a
higher position. `wait` is a whole number of seconds from 0 through 25
(absent means 0). The relay answers as soon as at least one such packet
exists, or with an empty list once `wait` has elapsed:

```js
{ "items": [{ "position": uint, "packet": h'...',
              "accepted_at": uint, "expires_at": uint }, ...],
  "last": uint }
```

`last` is the highest position the relay has ever assigned in this log (0 if
none).

Items are in increasing position order, at most 256 per response; the relay
returns fewer to stay within the size bound (§0.2). Expired packets are simply
absent. Each device keeps its own **cursor**: the highest
position it has processed. It advances the cursor only after durably recording
the outcome of every packet up to that position (including discarding it),
and reads with `after` set to its cursor. If `last` is below its cursor, the
relay has lost part of its log: the device sets its cursor to 0 and ignores
repeated events (§4).

## 3. Peer trust

This section is the “add contact” flow. An invitation gives two people a
shared secret; the handshake proves the scanner holds it and exchanges what
both need for future delivery.

A **peer record** holds the peer's profile key, its latest profile data
(relay destination, the token the peer issued to us, name, and bio) with the
`created_at` of the event (§4) that set it, and whether we block it.

### 3.1 Invitation and handshake

```js
{ "v": 0, "type": "peer-invite", "secret": h'32 random bytes',
  "profile": h'profile_key', "relay": relay_destination,
  "send_token": h'32 random bytes', "name": text?, "bio": text? }
```

The invitation's `send_token` (the **invitation token**) is random. Before
the invitation is shown, it is registered with the relay and the invitation
is synced to the profile's other devices (§5.2). An invitation is a
one-time secret.

`peer-hello` and `peer-accept` are event kinds in the direct conversation of
the two profiles (§5.1). Together they are **bootstrap content**: the only
content accepted from a profile that is not yet a peer. Bootstrap content is
sent only to the other profile, never as a self-copy (§4).

**Hello.** The scanner (the **initiator**) MUST already have a provisioned
relay. It first stores the inviter as a peer with the invitation's relay,
name, and bio, no `send_token`, and `updated_at` 0, and syncs that record
(§5.2), so its other devices know the inviter before any answer arrives. It
then registers its `peer_token` for the inviter and sends `peer-hello` to the
invitation's relay, using the invitation token:

```js
{ "secret": h'32 bytes', "relay": relay_destination,
  "send_token": h'32 bytes', "name": text?, "bio": text? }
```

`relay` and `send_token` are the initiator's destination and its `peer_token`
for the inviter. The hello is encrypted to the inviter and signed by the
initiator, so carrying `secret` proves the initiator saw the invitation.

**Accept.** Any inviter device that holds the invitation (§5.2) accepts the
hello only if its `secret` matches (compared in constant time) an invitation
that is open, or was consumed by this same initiator. It then marks the
invitation consumed, stores the initiator (the event's `sender`) as a peer
with the hello's relay, token, name, and bio, registers its `peer_token` for
the initiator, and sends `peer-accept` to the initiator's relay with the
hello's token:

```js
{ "send_token": h'32 bytes' }
```

`send_token` is the inviter's `peer_token` for the initiator. Any initiator
device whose peer record for the accept's `sender` has no `send_token`
accepts the `peer-accept`, and stores its `send_token` with the accept's
`created_at` as `updated_at`.

Because tokens are derived, every answer to the same hello is identical, so
resent hellos, several inviter devices answering, and two people scanning each
other's invitations at once all end in the same peer records. While its peer
record for the inviter has no `send_token`, the initiator sends the inviter
only bootstrap content and MAY resend its `peer-hello`. The inviter revokes
the invitation token when it receives the first non-bootstrap event from the
initiator. An invalid `peer-hello` is discarded.

### 3.2 Profile update

`profile-update` content tells one peer about a profile change:

```js
{ "relay": relay_destination?, "send_token": h'32 bytes'?,
  "name": text?, "bio": text? }
```

`send_token` is the sender's `peer_token` for that peer on `relay`; the two are
both present or both absent. Each update is a full snapshot: an absent
optional field clears the stored value. Because the token differs per peer, a
profile-update is sent only to that peer, never as a self-copy; the profile's
own devices learn the change from a `self` sync record (§5.2).

A profile-update is accepted only from the peer, in the direct conversation,
and only if its `created_at` is not older than that of the event that set the
stored profile data (§0.4).

### 3.3 Relay loss

A `profile-update` travels from the sender to the peer's relay, so moving
relays normally works by sending each peer an update (and each group owner a
`group-join`, §5.3). If the old relay is lost before an update reaches a peer,
that peer cannot reach the profile any more. Re-establishment is then out of
band: the profile MUST send that peer a fresh peer invitation (§3.1).

## 4. Events and packets

This section is the exact recipe for making and checking a message. An event
is signed once and is identical for every recipient; it is then encrypted
separately to each recipient.

An event is:

```js
{ "message_id": h'32 random bytes', "conversation_id": h'32 bytes',
  "sender": h'profile_key', "created_at": uint, "kind": text, "body": any }
```

The sender encodes it once as `event_bytes` and signs, with Ed25519:

```js
["qxp-event-v0", event_bytes]
```

The **signed event** carries those exact bytes:

```js
{ "v": 0, "event": h'event_bytes', "signature": h'64 bytes' }
```

A receiver verifies the signature over `event` as received, and never
re-encodes an event to check it. Wherever this document says “event”, the
signed event is what travels and is stored. Clients SHOULD ignore a repeated
`(sender, message_id)` after signature verification.

For each recipient profile, the sender HPKE-seals the encoded signed event to
that profile's `encrypt_key`, with empty associated data and this info:

```js
["qxp-packet-v0", recipient_profile_key]
```

The packet the relay stores is `{ "v": 0, "enc": h'...', "sealed": h'...' }`.

The recipients of an event are set by its kind (§5.4). For ordinary direct and
group content they include the sender's own profile, so the sender's other
devices receive a **self-copy**, submitted to its own mailbox with
`self_token`.

A receiving device:

1. checks the packet size (§0.2) and HPKE-opens it with its `decrypt_key` and
   info naming its own profile key;
2. checks the size of the signed event, decodes it and its `event` bytes,
   validates `sender` (§0.3), and verifies the signature over `event`;
3. authorizes the event under §3 and §5;
4. durably records the result, then advances its cursor (§2.3).

Invalid and unauthorized events are discarded, and the cursor still advances.

## 5. Conversations

This section defines which signed events belong to a direct chat, a profile's
own device sync, or a group, and which profiles may send them. It is client
state, not relay state.

### 5.1 Direct conversations

For profiles with keys A and B:

```text
conversation_id = SHA-256("qxp-dm-v0" || min(A, B) || max(A, B))
```

Keys are compared as byte strings. Events in a direct conversation are
accepted only from the other profile when it is a peer that is not blocked, or
from the receiver's own profile (self-copies). Bootstrap content is the only
exception (§3.1).

### 5.2 Device sync

A profile's devices share contacts, invitations, and groups through events in
the profile's **self conversation**:

```text
self_conversation_id = SHA-256("qxp-self-v0" || profile_key)
```

Events there are accepted only from the profile itself and are sent only to
it, using `self_token`. `device-sync` content carries records:

```js
{ "records": [record, ...] }
```

Each record is a snapshot of one item:

```js
{ "type": "self", "relay": relay_destination?, "name": text?, "bio": text?,
  "updated_at": uint }

{ "type": "peer", "profile": h'profile_key', "relay": relay_destination?,
  "send_token": h'32 bytes'?, "name": text?, "bio": text?,
  "updated_at": uint, "blocked": bool, "blocked_at": uint }

{ "type": "invite", "invite": peer_invite, "consumed": bool }

{ "type": "group", "left": bool,
  "event": h'the owner's signed group-state event, as received' }
```

Each value carries its own date, and a record changes a stored value only if
that date is newer (§0.4); the date of the sync event itself does not matter:

- `self`: `updated_at` is when the user last changed it.
- `peer`, keyed by profile key: `relay`, `send_token`, `name`, and `bio` are
  the profile data, dated by `updated_at`, the `created_at` they came with
  (§3.1, §3.2). `blocked` is dated by `blocked_at`, when the user last
  changed it (0 if never).
- `invite`, keyed by `secret`: the invitation never changes, and once
  `consumed` is true it stays true.
- `group`: the device verifies the owner's original event and applies it
  exactly as if it had arrived from the owner (§5.3). `left` (§5.3) replaces
  the stored flag if the event is newer than the stored state; for the same
  state, `true` wins.

Records of an unknown `type` are ignored. Send tokens are derived (§2.2), so
records never carry tokens this profile issued.

A device SHOULD send a record whenever the item changes. A new or recovered
device sends `device-sync-request` content (body `{}`) to the self
conversation after it first reads its mailbox; every other device that
receives it SHOULD answer with `device-sync` events holding all of its
records, split to stay within the bounds of §0.2.

### 5.3 Groups

A group ID is random and is its conversation ID. Its owner emits
`group-state`:

```js
{ "v": 0, "group_id": h'32 bytes', "owner": h'profile_key',
  "members": [{ "profile": h'profile_key', "relay": relay_destination?,
                "send_token": h'32 bytes'? }, ...],
  "name": text? }
```

Members are unique, sorted by profile key, and include the owner. The owner
MUST list only itself and profiles that are its peers. A member's `relay` and
`send_token` are that member's own destination and `group_token` for this
group; they are both present or both absent, and are used only to send
ordinary group content, never to change a peer record. `group-state` and
`group-join` are sent like direct events: to the recipient's relay with the
`send_token` from the sender's peer record for it (`self_token` for the
owner's own copy).

A recipient accepts a group-state, sent in the conversation `group_id`, only
if its `sender` is the profile named `owner`, every member key is valid
(§0.3), and:

- for the first state the recipient accepts for this group: the owner is a
  peer of the recipient and the recipient is a member;
- for later states: `group_id` and `owner` are unchanged and the event's
  `created_at` is newer than the current state's (§0.4).

Each state is a full snapshot. If two of the owner's devices publish at nearly
the same time, the next state settles it. v0 has no owner transfer.

A member that has not left the group and accepts a state listing it without
the right `relay` and `send_token` registers its `group_token` and sends the
owner `group-join` content in the group conversation, sent only to the owner:

```js
{ "relay": relay_destination, "send_token": h'32 bytes' }
```

The owner accepts `group-join` only from a member of its current state, and
includes the values in its next state. A member also sends `group-join` after
moving relays.

To leave, a member marks the group **left**, revokes its `group_token`, and
sends the owner `group-join` with body `{}`; the owner drops that member from
its next state. A left member discards the group's content and does not join
again. A member that accepts a state no longer listing it revokes its
`group_token`, clears `left`, and keeps that state, so older states of the
group are not accepted again. The owner cannot leave its own group; it can
remove every other member.

The owner sends a new state to the union of the members of its previous state
and the new one, including itself. Ordinary group content is sent to every
member of the sender's current state that has a `relay` and `send_token`,
plus the sender itself, and is accepted only from a member of the receiver's
current state. Blocking acts on peer tokens only; to stop receiving a group's
content, leave the group.

### 5.4 Event kinds

| Kind | Conversation | Sent to |
|---|---|---|
| `text` | direct or group | the conversation's members, including self |
| `profile-update` | direct | the peer only |
| `peer-hello`, `peer-accept` | direct | the other profile only |
| `group-state` | group | old and new members, including self |
| `group-join` | group | the group owner only |
| `device-sync`, `device-sync-request` | self | own profile only |

All of these kinds are required. The `text` body is:

```js
{ "text": text, "reply_to": h'message_id'? }
```

An event of a known kind in a conversation the table does not allow is
discarded. Unknown kinds are retained as unsupported or ignored without
invalidating later events.

## 6. Optional push and extensions

This section is optional for a first implementation. It explains how a relay
can wake a device without learning message content and without allowing a
blocked sender to trigger a notification.

Push is an optional relay extension. It is a content-free wake-up; it never
contains sender, conversation, message ID, or plaintext. The relay cannot see
an event kind, so a push is only a generic wake-up; the receiving device
decides locally whether the packet deserves a notification (normally `text`).
An active `send_token` is required for every submission, so revoking a
contact's token stops future packet delivery and pushes from that contact;
packets already accepted stay in the log until they expire. No second
push-specific token exists.

Each device picks a random 32-byte `device_id` and registers its provider
token on the mailbox:

```text
PUT /v0/mailboxes/{mailbox_id}/push
Authorization: qxp <owner_cap>

{ "device_id": h'32 random bytes', "provider": "apns" | "fcm", "token": text }
```

Registering again with the same `device_id` replaces that device's entry; a
body with only `device_id` removes it. On each accepted packet the relay MAY
push to every registered device, and may combine or drop pushes for rate
limiting or provider failure. This lets the relay stop Apple/FCM pushes from a
blocked contact without learning that contact's qxp identity.

QR/link formats, ephemeral events, attachments, reactions, edits, deletes,
receipts, calls, backup, and device transfer are outside v0. An extension MAY
add event kinds or relay endpoints, but MUST NOT change v0 identity,
capabilities, event or packet formats, delivery, or authorization.

## 7. Security considerations

**What a relay sees.** Mailbox IDs, capability use, IP addresses, packet
sizes, timing, TTLs, read timing, and, with push, provider device tokens. It
cannot derive profiles, senders, recipients, conversations, kinds, or
plaintext from packets. Traffic analysis (guessing who talks to whom from
sizes and timing) is not a v0 goal.

**Capabilities are bearer secrets.** A leaked send token can add packets until
revoked; a leaked `owner_cap` can read the mailbox's (encrypted) packets and
manage its tokens. Derived tokens cannot be rotated: a peer's token is the
same until revoked. An invitation leaked before use lets its finder race the
intended peer; after a completed handshake the invitation token is revoked
(§3.1). Relays SHOULD limit sends, reads, retained bytes, and provisioning
attempts.

**One key for signing and encryption.** The profile's Ed25519 key is also used,
converted, for X25519 encryption (§1.1). This combination is analyzed in the
literature and used by widely deployed tools, but it is less conservative than
two independent keys. qxp accepts it to keep a profile a single public key.

**Profile compromise.** A profile seed or a device's local store permits
impersonation and decryption of all recorded and future traffic; there is no
forward secrecy or post-compromise security, and no way to revoke a single
device. Rotating to a new profile is the only remedy.

**Signatures are transferable.** Every event is Ed25519-signed by its author,
so a recipient can prove to anyone what the author wrote, and could re-encrypt
a signed event to someone else. Recipients only accept an event inside the
conversation it names, so a forwarded event cannot be passed off in another
chat. qxp offers no deniability.

**Blocking is observable.** A blocked sender's submissions get 401, so the
sender can tell that its token stopped working (though not why).

**Silent loss.** Packets expire after their TTL whether or not a device read
them, so a device offline longer than the TTL misses events without notice. It
SHOULD send `device-sync-request` when it has been offline longer than the
relay's `max_ttl`.

**Groups trust the owner.** The owner decides membership and sees every
member's group token. A removed member still knows the other members' group
tokens and can still add packets to their mailboxes; their clients discard
that content. A sender whose group state is stale may send content to a member
that was just removed; that member can decrypt it but its clients discard it.

**Clocks.** Newer-wins rules use sender clocks. A device whose clock runs
behind can lose an update it should have won; one that runs ahead is capped at
the receiver's clock (§0.4). Either way the next change settles it.

## 8. Test vectors

These vectors are normative: a compliant v0 implementation MUST reproduce
every value in §8.1–§8.8 and MUST reject every input in §8.9. Unless a rule
says otherwise, each hex value is the exact deterministic-CBOR encoding of the
structure named at its left. Fixed inputs (seeds, secrets, IDs, the HPKE
ephemeral key) are byte patterns such as `0001020304…` for reproducibility;
production MUST generate them randomly. Optional keys marked `?` are either
present or absent, never `null`. The HPKE implementation used to produce this
section validates against RFC 9180 §A.2.1 (X25519/HKDF-SHA256/ChaCha20-Poly1305
base mode) before any qxp value is computed, the Ed25519-to-X25519 conversion
is checked against the converted private key, and every emitted delivery
packet is reopened end-to-end before printing. The generator is
`scripts/gen-test-vectors.py`.

### 8.1 Relay origins

| Origin | Valid |
|---|---|
| `https://relay.example` | yes |
| `https://relay.example:8443` | yes |
| `https://xn--exmple-cua.com` | yes |
| `https://192.0.2.1` | yes |
| `https://a-b.c0.example` | yes |
| `https://Relay.example` | REJECTED |
| `https://relay.example/` | REJECTED |
| `http://relay.example` | REJECTED |
| `https://relay.example:443` | REJECTED |
| `https://relay.example:0443` | REJECTED |
| `https://relay.example:` | REJECTED |
| `https://relay.example:65536` | REJECTED |
| `https://relay.example.` | REJECTED |
| `https://-relay.example` | REJECTED |
| `https://exämple.com` | REJECTED |
| `https://[2001:db8::1]` | REJECTED |
| `https://user@relay.example` | REJECTED |
| `https://relay.example?x=1` | REJECTED |
| `https://relay.example#frag` | REJECTED |

### 8.2 Profile keys

`alice` — all values below derive from `alice_profile_seed`:

```text
alice_profile_seed:  000102030405060708090a0b0c0d0e0f
alice_sign_seed:     1899529029b3b49f2014c2c7a684a7f8f9f7a947da29744ef183e7488d7097c5
alice_profile_key:   7ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89
alice_encrypt_key:   4e7abaf9e4c66a612e21d72c33b783cc1a41f4d85d36f36ad60ae0cb4c306115
alice_decrypt_key:   30a0092931e70a303888acee2f501d33d697f4d7d9002e3d1f89c51ca256f548
```

`bob` — all values below derive from `bob_profile_seed`:

```text
bob_profile_seed:  101112131415161718191a1b1c1d1e1f
bob_sign_seed:     66df695849b05c882b7913c45f61f818c0c576d654e5cc2a55b084fde9d8d1b2
bob_profile_key:   650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee8
bob_encrypt_key:   cdfff023d114fee1d5ce4c80340123f3c38ae3488e1a4eaec4e6247fa666fe7b
bob_decrypt_key:   2866e981033a20e683993d8047607cb51b1de2d62c76c90a8e9522c07d575c49
```

### 8.3 Relay credentials and send tokens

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

Derived send tokens (§2.2). `group_id` is the §8.5 group:

```text
group_id:                      202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
alice_peer_token_for_bob:      b60fd6a12ae1faedbca3de20d288db4797041491646b728498ea9738c001c897
alice_peer_token_for_bob_hash: 9215347484b0fe6e85c8edeb5de04a6b82dbed25f3ee8036e6ec37d929c80275
bob_peer_token_for_alice:      4777e9c04c74fee8d5fcea041e91629b9a9a96f88b7db6a21fdaee7b6f2009cb
alice_group_token:             7623869e097595216d020bfba5d3f4dfdfd97766642ec4740a490e7734f5f621
bob_group_token:               bfb9623bda5ff907e70f88b22f0764e5869b92587d8c984b036ef35ad874464f
alice_self_token:              e3a5bedbb9505f9d385b44bab3da08429d8c6e098156129b1cfa09ae9d915291
register_send_token_body (46 B): a16a73656e645f746f6b656e5820b60fd6a12ae1faedbca3de20d288db4797041491646b728498ea9738c001c897
```

### 8.4 Direct message event and delivery packets

Alice sends Bob the text `hello qxp` (no `reply_to`):

```text
conversation_id:           9676e8f058541f659cdd0bca17bb3375afb027cd3582a5d19491f321a4e27c12
message_id:                404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f
created_at:                1791763200000   # 2026-10-12T00:00:00Z
event_bytes (188 B): a664626f6479a164746578746968656c6c6f20717870646b696e6464746578746673656e64657258207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896a637265617465645f61741b000001a12d68b8006a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6f636f6e766572736174696f6e5f696458209676e8f058541f659cdd0bca17bb3375afb027cd3582a5d19491f321a4e27c12
signature_transcript (204 B): 826c7178702d6576656e742d763058bca664626f6479a164746578746968656c6c6f20717870646b696e6464746578746673656e64657258207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896a637265617465645f61741b000001a12d68b8006a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6f636f6e766572736174696f6e5f696458209676e8f058541f659cdd0bca17bb3375afb027cd3582a5d19491f321a4e27c12
signature:                 4bf175b71f780af23928a4ae0e9fc111cfe6c034537b55d27a94e1f4b23d2f5d980be70e08df16b25b6ddf263313fe7ac4694c26ea46671dee110ec9bc72790d
signed_event (276 B): a3617600656576656e7458bca664626f6479a164746578746968656c6c6f20717870646b696e6464746578746673656e64657258207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896a637265617465645f61741b000001a12d68b8006a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6f636f6e766572736174696f6e5f696458209676e8f058541f659cdd0bca17bb3375afb027cd3582a5d19491f321a4e27c12697369676e617475726558404bf175b71f780af23928a4ae0e9fc111cfe6c034537b55d27a94e1f4b23d2f5d980be70e08df16b25b6ddf263313fe7ac4694c26ea46671dee110ec9bc72790d
```

Recipient `bob` — sealed to `bob_encrypt_key`:

```text
hpke_info (49 B): 826d7178702d7061636b65742d76305820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee8
hpke_enc:                  1045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d
hpke_sealed (292 B): dfa296bdb6a1c05b25ce1c572a1fe772b4b2702d0603cf798cca2a26d2da58892850317cb8f370092b424c503b74de3270ac2278ce07f821bcc035c80657c15a7249cd7491bc002f2820f38da9020fe300c20be713ee5fea64472b7c591dcf8ee0a2344bcb6cf3d0236f11789c11b243bdf9dd36e990652163eb766eaa4832447d4aeb0e5a0b5fbd1d8bc982f0892095f0aff60a8b71727e7c1a41ca2489e78fa8a4f9587f8eb8700e30a86d5fd3b8477fe26dc5b2b824394cd06d94c18e6370741169e5a64ca65c8be04fc36b8d31d340f91f5a70b2fc81cc88a7d6c3ffea4c04a0e29820b6cc8fbbb04e767442b24704f9b9e8b48799744a452a4ab69c753cef850224ac8d8e561958a3da452b52390ebcda8dd86b42bdb4da33badff71fc92e80a9d6
delivery_packet (344 B): a361760063656e6358201045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d667365616c6564590124dfa296bdb6a1c05b25ce1c572a1fe772b4b2702d0603cf798cca2a26d2da58892850317cb8f370092b424c503b74de3270ac2278ce07f821bcc035c80657c15a7249cd7491bc002f2820f38da9020fe300c20be713ee5fea64472b7c591dcf8ee0a2344bcb6cf3d0236f11789c11b243bdf9dd36e990652163eb766eaa4832447d4aeb0e5a0b5fbd1d8bc982f0892095f0aff60a8b71727e7c1a41ca2489e78fa8a4f9587f8eb8700e30a86d5fd3b8477fe26dc5b2b824394cd06d94c18e6370741169e5a64ca65c8be04fc36b8d31d340f91f5a70b2fc81cc88a7d6c3ffea4c04a0e29820b6cc8fbbb04e767442b24704f9b9e8b48799744a452a4ab69c753cef850224ac8d8e561958a3da452b52390ebcda8dd86b42bdb4da33badff71fc92e80a9d6
delivery_packet_sha256  (32 B): f0276cf6af96be3c26cfdccefda45aaaba7008cb56e4dd1ed8ff7a56c31e8dcf
```

Recipient `alice_self` — sealed to `alice_encrypt_key`:

```text
hpke_info (49 B): 826d7178702d7061636b65742d763058207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89
hpke_enc:                  1045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d
hpke_sealed (292 B): 7a6af07763f9a024acf7b63cb89a4c33f920a2ebf12dbb9b1ee21e1215d07b5439a5bf38dd89426d4ff496c6aaf8473893c4d6316b3f2c03f1f2becc5f586a66ab1ea662ff9bf8ff3c07c2dd510e4b97d5e07667137928f6c7d9c8267151ac250e6893f970a872b3af8463cc233871108b4f4e1fc29a295754cdf9f729db9f98adab8fa588be176b16bf040193ba7b0bc13b4e83d1c6db3eeae9e0cf729695421dcacda01d6e020124f013264f7919de39136bb34c1a89bfe194419657076d5bff85a6b9c5f02e9e1f4b985b6e12db2df210069296edea5dbe5c127f6bc96a5ce32b51304f5ff59f5b2985f2f992cd73a38655fdc73adce7a9d07014dbcd53c6de02ed4bd92a1c7439cba4e27d4845f75677b092743b8f827d4b3e54af2dc7676c2f4cf8
delivery_packet (344 B): a361760063656e6358201045e1e902b78d7f74c668716b022bd513378d552a526d6533ef16e286749c3d667365616c65645901247a6af07763f9a024acf7b63cb89a4c33f920a2ebf12dbb9b1ee21e1215d07b5439a5bf38dd89426d4ff496c6aaf8473893c4d6316b3f2c03f1f2becc5f586a66ab1ea662ff9bf8ff3c07c2dd510e4b97d5e07667137928f6c7d9c8267151ac250e6893f970a872b3af8463cc233871108b4f4e1fc29a295754cdf9f729db9f98adab8fa588be176b16bf040193ba7b0bc13b4e83d1c6db3eeae9e0cf729695421dcacda01d6e020124f013264f7919de39136bb34c1a89bfe194419657076d5bff85a6b9c5f02e9e1f4b985b6e12db2df210069296edea5dbe5c127f6bc96a5ce32b51304f5ff59f5b2985f2f992cd73a38655fdc73adce7a9d07014dbcd53c6de02ed4bd92a1c7439cba4e27d4845f75677b092743b8f827d4b3e54af2dc7676c2f4cf8
delivery_packet_sha256  (32 B): a820d7b11665722ed22aef7f8317f7e4b909a4c468064bd1373e50b2632da0ae
```

### 8.5 Group state and join

Alice (owner) creates a two-member group. Members are sorted by profile key,
so `bob` (`650b…`) precedes `alice` (`7ae3…`). The first state has no tokens yet:

```text
initial_state (201 B): a5617600646e616d656d4578616d706c652047726f7570656f776e657258207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89676d656d6265727382a16770726f66696c655820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee8a16770726f66696c6558207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
```

Bob sends Alice `group-join`; Alice fills in both entries and publishes a
new state:

```text
bob_group_join_body (127 B): a26572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b6a73656e645f746f6b656e5820bfb9623bda5ff907e70f88b22f0764e5869b92587d8c984b036ef35ad874464f
successor_state (453 B): a5617600646e616d656d4578616d706c652047726f7570656f776e657258207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f89676d656d6265727382a36572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b6770726f66696c655820650bf40957671ca1a00e5b8807ddd64fa1472f483b840f7b0ed886906af0dee86a73656e645f746f6b656e5820bfb9623bda5ff907e70f88b22f0764e5869b92587d8c984b036ef35ad874464fa36572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e6770726f66696c6558207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896a73656e645f746f6b656e58207623869e097595216d020bfba5d3f4dfdfd97766642ec4740a490e7734f5f6216867726f75705f69645820202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f
```

### 8.6 Peer handshake

Alice shows an invitation; Bob scans it and sends `peer-hello`; Alice
answers with `peer-accept`:

```text
peer_invite (241 B): a7617600646e616d6565416c69636564747970656b706565722d696e766974656572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e667365637265745820606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f6770726f66696c6558207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896a73656e645f746f6b656e5820000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
peer_hello_body (177 B): a4646e616d6563426f626572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820556ff2a370c9c92882301c99548e66a8142959e4d7ad5f784319da6519a63b4b667365637265745820606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f6a73656e645f746f6b656e58204777e9c04c74fee8d5fcea041e91629b9a9a96f88b7db6a21fdaee7b6f2009cb
peer_accept_body (46 B): a16a73656e645f746f6b656e5820b60fd6a12ae1faedbca3de20d288db4797041491646b728498ea9738c001c897
```

### 8.7 Profile update

Alice tells Bob her name:

```text
profile_update_body (138 B): a3646e616d6565416c6963656572656c6179a36176006375726c7568747470733a2f2f72656c61792e6578616d706c656a6d61696c626f785f69645820cbc476ca3908f07b40ed15ec6f205ff4036b1977d5a62c46e41092f52ef03d9e6a73656e645f746f6b656e5820b60fd6a12ae1faedbca3de20d288db4797041491646b728498ea9738c001c897
```

### 8.8 Self conversation

```text
alice_self_conversation_id: f4708b42a5073efbd496eac5e7ff3d9bff9523e00afcaf16c9d0dc04a448503e
```

### 8.9 Inputs that MUST be rejected

- The §8.4 signed event with its `signature` entry repeated (duplicate
  key, §0.1):

```text
duplicate_key_signed_event (352 B): a4617600656576656e7458bca664626f6479a164746578746968656c6c6f20717870646b696e6464746578746673656e64657258207ae37896ce05ea20563d56c9d70fca7a302dd0cdfb7fe9bd35467b1cd13c6f896a637265617465645f61741b000001a12d68b8006a6d6573736167655f69645820404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f6f636f6e766572736174696f6e5f696458209676e8f058541f659cdd0bca17bb3375afb027cd3582a5d19491f321a4e27c12697369676e617475726558404bf175b71f780af23928a4ae0e9fc111cfe6c034537b55d27a94e1f4b23d2f5d980be70e08df16b25b6ddf263313fe7ac4694c26ea46671dee110ec9bc72790d697369676e617475726558404bf175b71f780af23928a4ae0e9fc111cfe6c034537b55d27a94e1f4b23d2f5d980be70e08df16b25b6ddf263313fe7ac4694c26ea46671dee110ec9bc72790d
```

- The §8.4 signed event with `signature` replaced by the same `R` and `S + L`
  (non-canonical `S`; a lenient verifier accepts it):

```text
non_canonical_signature:   4bf175b71f780af23928a4ae0e9fc111cfe6c034537b55d27a94e1f4b23d2f5d85dfdc6b2242290a320ad7c9110ddd8fc4694c26ea46671dee110ec9bc72791d
```

- These profile keys:

| Key | Reason |
|---|---|
| `0100000000000000000000000000000000000000000000000000000000000000` | identity point (small order) |
| `ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f` | point of order 2 (small order) |
| `edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f` | non-canonical: y = 2^255 − 19 |
| `9599999999999999999999999999999999999999999999999999999999999999` | base point plus a point of order 2 (not of order L) |

- The §8.4 signed event with any byte of `event` changed and `signature`
  unchanged.
- The §8.4 Bob delivery packet opened with the HPKE info naming
  `alice_profile_key`.
- The §8.6 `peer-hello` with a different `secret`.
