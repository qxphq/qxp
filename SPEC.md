# QXP Protocol — Version 0

QXP is a minimal end-to-end encrypted instant-messaging protocol for small,
trusted circles. User identity and chat state live on clients. Relays are
replaceable, identity-blind mailboxes for opaque encrypted envelopes and
objects.

The protocol deliberately accepts metadata disclosure and simple failure
modes in exchange for a small, auditable design:

- compromise of any profile device compromises the profile;
- no forward secrecy or post-compromise security;
- no global ordering or exactly-once delivery;
- relay loss may lose undelivered envelopes and objects;
- losing all profile copies and the recovery phrase loses the profile;
- removing a group member cannot revoke content already delivered.

## 0. Conventions and fixed algorithms

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT,
RECOMMENDED, NOT RECOMMENDED, MAY, and OPTIONAL are interpreted as in BCP 14.

All protocol maps use deterministic CBOR (RFC 8949):

- definite lengths only;
- shortest integer encoding;
- map keys sorted by deterministic encoded byte order;
- no duplicate map keys;
- text-string keys for named fields.

Unknown map keys MUST be ignored unless a section says otherwise. Protocol
versions and algorithms are fixed in v0; there is no negotiation.

| Purpose | Algorithm |
|---|---|
| Hash | SHA-256 |
| MAC | HMAC-SHA-256 |
| KDF | HKDF-SHA-256 |
| Signatures | Ed25519 |
| Recipient encryption | HPKE RFC 9180, mode `base`, X25519/HKDF-SHA256/ChaCha20Poly1305 |
| Payload encryption | ChaCha20-Poly1305 |
| Object stream encryption | ChaCha20-Poly1305, independently authenticated chunks |
| Recovery words | BIP-39 English, 256-bit entropy |

Every hash input, KDF invocation, signature, and encryption context defined
below starts with the literal UTF-8 domain string specified for that operation.
Implementations MUST NOT reuse QXP keys or transcripts for another protocol.

Unless stated otherwise:

- timestamps are unsigned Unix milliseconds;
- random identifiers and capabilities are 32 random bytes;
- binary values are CBOR byte strings;
- URL representations of binary values use unpadded base64url;
- limits are checked before allocating or storing attacker-controlled data.

QR and link payloads use:

```text
qxp:<unpadded-base64url(deterministic-CBOR-payload)>
```

An HTTPS universal-link wrapper MAY place the complete `qxp:` URI in the URL
fragment. It MUST NOT place capabilities or invite secrets in an HTTP path,
query, or request body sent to the wrapper host.

## 1. Profile

### 1.1 Profile seed and recovery phrase

A profile begins with 32 cryptographically random bytes, `profile_seed`.
It is encoded as a 24-word BIP-39 English mnemonic for user recovery.
The optional BIP-39 passphrase feature MUST NOT be used.

The profile derives two purpose-specific key pairs:

```text
sign_seed = HKDF-SHA256(
  salt = "",
  ikm  = profile_seed,
  info = "qxp-profile-sign-v0",
  L    = 32
)

decrypt_seed = HKDF-SHA256(
  salt = "",
  ikm  = profile_seed,
  info = "qxp-profile-decrypt-v0",
  L    = 32
)
```

`sign_seed` is the Ed25519 private seed. `decrypt_seed` is the X25519 private
key material after the clamping required by X25519. Relay capabilities are
derived separately for each relay as defined in §3.2.

The profile identifier is:

```text
profile_id = SHA-256("qxp-profile-id-v0" || sign_public_key)
```

The signing key establishes identity and authenticity. The decryption key
receives HPKE-wrapped content keys. They are separate to prevent cross-purpose
key use, but both derive from one recoverable secret and both are shared by
every device using the profile.

### 1.2 Devices

Devices have no cryptographic identity in v0. Adding a device copies the
profile seed and client backup to that device. Consequently:

- every profile device has the same signing and decryption keys;
- a compromised device can impersonate and decrypt for the profile;
- one device cannot be cryptographically revoked independently;
- key rotation is not defined in v0.

A relay subscription identifier is random delivery bookkeeping. It is not a
device key and MUST NOT appear in peer handshakes or signed chat content.

### 1.3 Profile document

Peers identify a profile by this deterministic CBOR map:

```js
{
  "v": 0,
  "sign_key": h'32 bytes',
  "decrypt_key": h'32 bytes'
}
```

The document is self-authenticating because `profile_id` is derived from
`sign_key`. A peer MUST reject invalid Ed25519 or X25519 public-key encodings.

## 2. Peer trust and handshake

Peer trust is independent of every relay. A relay invite never establishes
peer trust, and a peer invite never grants relay access.

### 2.1 Verified peer record

A verified peer record contains:

```js
{
  "profile": profile_document,
  "relays": [relay_destination, ...],
  "profile_seq": uint,
  "name": text?,       // presentation hint
  "avatar": object_ref?,
  "bio": text?
}
```

`relays` MAY be empty. `profile_seq` starts at zero. Names, avatars, and bios
are presentation data authenticated only after the handshake completes.

### 2.2 Handshake invite

The inviter creates:

```js
{
  "v": 0,
  "type": "peer-invite",
  "invite_id": h'32 random bytes',
  "secret": h'32 random bytes',
  "profile": profile_document,
  "relays": [relay_destination, ...],
  "profile_seq": uint,
  "name": text?,
  "bio": text?
}
```

The invite is encoded as deterministic CBOR and transported as a QR code or
out-of-band link. It is a one-time shared secret and MUST be treated as
sensitive until consumed or discarded. A usable v0 invite MUST contain at
least one relay destination.

The scanner sends a `peer-hello` through any destination advertised by the
inviter. The encrypted content has `kind = "peer-hello"` and this body:

```js
{
  "invite_id": h'...',
  "initiator": profile_document,
  "initiator_relays": [relay_destination, ...],
  "initiator_profile_seq": uint,
  "nonce": h'32 random bytes',
  "proof": h'32 bytes'
}
```

```text
proof = HMAC-SHA256(
  key = secret,
  data = deterministic_cbor([
    "qxp-peer-hello-v0",
    invite_id,
    initiator,
    initiator_relays,
    initiator_profile_seq,
    nonce
  ])
)
```

The inviter verifies that `initiator.sign_key` equals the envelope signer,
validates `proof`, consumes `invite_id` locally, stores the initiator as
verified, and responds with encrypted content having `kind = "peer-accept"`
and this body:

```js
{
  "invite_id": h'...',
  "responder": profile_document,
  "responder_relays": [relay_destination, ...],
  "responder_profile_seq": uint,
  "nonce": h'hello nonce'
}
```

The initiator verifies that `responder.sign_key` equals the envelope signer,
checks that the responder equals the profile from the scanned invite, checks
the echoed `invite_id` and `nonce`, and stores the responder as verified.

Handshake messages use ordinary encrypted QXP envelopes when possible.
`peer-hello` MAY be sent as a relay bootstrap envelope encrypted directly to
the inviter profile from the QR. Bootstrap envelopes have the same wire form
as §5 but are accepted only by the local pending-invite handler.

### 2.3 Profile updates

A verified profile may advertise changed relays or presentation data:

```js
{
  "profile_seq": uint,
  "relays": [relay_destination, ...],
  "name": text?,
  "avatar": object_ref?,
  "bio": text?
}
```

It is sent as signed encrypted content. A peer accepts it only when:

- the envelope signature verifies under the stored signing key; and
- `profile_seq` is greater than the highest stored value for that profile.

The update replaces the complete relay list. The first entry is the active
destination. v0 clients MUST NOT send through later entries. The list
representation reserves future multiple-relay delivery without defining its
semantics.

If the only known relay is lost, replacement coordinates must arrive through
an external path or a later protocol extension.

## 3. Relays and capabilities

A relay knows mailboxes, subscriptions, opaque envelopes, push registrations,
invites, and opaque objects. It does not know QXP profiles, contacts, groups,
message types, or decryption keys.

The relay API uses HTTPS. Request and response bodies use deterministic CBOR
with `Content-Type: application/cbor`, except object bodies, which use
`application/octet-stream`.

### 3.1 Capabilities

A capability is an unguessable 32-byte bearer secret. Possession authorizes
the operation. Mailbox capabilities are deterministically derived from the
profile seed and relay origin so a recovery phrase plus the relay URL restores
mailbox control. Relays MUST store capability hashes, never plaintext
capabilities:

```text
cap_hash = SHA-256("qxp-relay-cap-v0" || capability)
```

Capabilities MUST NOT appear in URL paths or query strings. They are carried
in the `Authorization` header:

```text
Authorization: QXP <base64url capability>
```

Relay responses and logs MUST NOT echo capabilities.

### 3.2 Relay origin and mailbox capabilities

A relay origin is an HTTPS origin with:

- lowercase ASCII host;
- no user information, path, query, or fragment;
- no explicit port when it is 443;
- an explicit decimal port otherwise.

For canonical UTF-8 `relay_origin`, derive:

```text
relay_root = HKDF-SHA256(
  salt = SHA-256("qxp-relay-origin-v0" || relay_origin),
  ikm  = profile_seed,
  info = "qxp-relay-root-v0",
  L    = 32
)

mailbox_id = SHA-256("qxp-relay-mailbox-v0" || relay_root)

owner_cap = HKDF-SHA256(
  salt = "", ikm = relay_root, info = "qxp-relay-owner-v0", L = 32
)

delivery_cap = HKDF-SHA256(
  salt = "", ikm = relay_root, info = "qxp-relay-delivery-v0", L = 32
)

object_put_cap = HKDF-SHA256(
  salt = "", ikm = relay_root, info = "qxp-relay-object-put-v0", L = 32
)
```

These values are relay-specific and reveal no profile public key to the relay.
The same profile derives different mailbox credentials at different origins.

### 3.3 Relay invite and mailbox creation

A relay administrator creates a one-time invite capability out of band.
Its QR/link payload is:

```js
{
  "v": 0,
  "type": "relay-invite",
  "origin": "https://relay.example",
  "invite_cap": h'32 random bytes'
}
```

The client canonicalizes and checks `origin`, derives the mailbox values from
§3.2, and submits:

```text
POST /v0/mailboxes
Authorization: QXP <invite capability>

{
  "mailbox_id": h'32 bytes',
  "owner_cap_hash": h'32 bytes',
  "delivery_cap_hash": h'32 bytes',
  "object_put_cap_hash": h'32 bytes'
}
```

Success consumes the invite and returns:

```js
{
  "limits": {
    "max_envelope": uint,
    "max_object": uint,
    "max_ttl": uint
  }
}
```

Each submitted hash is computed by §3.1. The relay MUST reject an existing
`mailbox_id`, duplicate capability hashes within the request, or malformed
hashes, and MUST consume the invite only when creation succeeds.

A recovery phrase and relay origin reproduce mailbox control. Losing or
deleting a relay does not change peer identity; the user may redeem an invite
at another relay and advertise the new destination to peers.

### 3.4 Relay destination

Peers receive only the capability needed to deliver:

```js
{
  "v": 0,
  "url": "https://relay.example",
  "mailbox_id": h'32 bytes',
  "delivery_cap": h'32 bytes'
}
```

`owner_cap`, subscription capabilities, push tokens, and `object_put_cap`
MUST NOT be shared with peers.

### 3.5 Subscriptions

Each profile device creates an independent relay subscription:

```text
POST /v0/mailboxes/{mailbox_id}/subscriptions
Authorization: QXP <owner_cap>
```

Response:

```js
{
  "subscription_id": h'32 random bytes',
  "subscription_cap": h'32 random bytes'
}
```

The relay fans each accepted durable envelope into every subscription that
exists at acceptance time. It stores the envelope bytes once and stores
per-subscription references. Acknowledging one subscription has no effect on
another.

A new subscription does not receive envelopes accepted before its creation.
History reaches a new device through profile transfer or backup, not through
the relay.

```text
DELETE /v0/mailboxes/{mailbox_id}/subscriptions/{subscription_id}
Authorization: QXP <owner_cap>
```

Deleting the last reference to an envelope permits immediate envelope
deletion.

### 3.6 Send

```text
POST /v0/mailboxes/{mailbox_id}/envelopes
Authorization: QXP <delivery_cap>
```

Body:

```js
{
  "envelope": h'opaque delivery-packet bytes (§4.5)',
  "store": bool,
  "push": bool,
  "ttl": uint  // seconds
}
```

`ttl` MUST be positive and no greater than the mailbox `max_ttl`.

The relay:

1. authenticates `delivery_cap` for `mailbox_id`;
2. rejects `push = true` when `store = false`;
3. rejects a durable send when the mailbox has no subscriptions;
4. enforces size, TTL, rate, storage, and bandwidth limits;
5. if `store` is true, stores the bytes and creates one reference for every
   current subscription;
6. if `store` is false, forwards to currently waiting subscriptions and does
   not retain the envelope;
7. requests push for subscriptions without an active receive request when
   `push` is true;
8. returns a relay receipt.

```js
{
  "relay_id": h'32 random bytes',
  "accepted_at": uint,
  "expires_at": uint
}
```

`relay_id` identifies this stored relay item. It is unrelated to the signed
message identifier. The relay does not deduplicate submissions. Repeating a
send may create duplicate relay items. A relay MUST generate a `relay_id`
that is unique within the mailbox's retained items and retry on collision.

`store = false` defines ephemeral delivery. Ephemeral loss is normal and
clients MUST NOT retry it automatically.

### 3.7 Receive and acknowledge

```text
GET /v0/subscriptions/{subscription_id}/envelopes?wait=25
Authorization: QXP <subscription_cap>
```

`wait` is an integer from 0 through 25 seconds. The relay returns immediately
when items exist, otherwise it may long-poll for the requested duration.

Response:

```js
{
  "items": [
    {
      "relay_id": h'32 bytes',
      "envelope": h'opaque bytes',
      "accepted_at": uint,
      "expires_at": uint
    }
  ]
}
```

The relay MAY redeliver any unacknowledged item. Delivery is at least once.

After the client has durably stored an item:

```text
POST /v0/subscriptions/{subscription_id}/ack
Authorization: QXP <subscription_cap>

{ "relay_ids": [h'...', ...] }
```

Acknowledgement is idempotent. Unknown or already acknowledged identifiers
are ignored. The relay removes the subscription references and deletes
unreferenced envelope bytes.

### 3.8 Push

```text
PUT /v0/subscriptions/{subscription_id}/push
Authorization: QXP <subscription_cap>

{
  "provider": "apns" | "fcm",
  "token": text
}
```

```text
DELETE /v0/subscriptions/{subscription_id}/push
Authorization: QXP <subscription_cap>
```

Push payloads contain no sender, group, content, or message identifier. They
only tell the application that the subscription may have waiting data.

The sender-selected `push` flag is advisory. Relays MAY suppress pushes for
rate limiting, coalescing, an active receive request, or provider failure.

### 3.9 Mailbox deletion

```text
DELETE /v0/mailboxes/{mailbox_id}
Authorization: QXP <owner_cap>
```

This deletes the mailbox, subscriptions, pending envelopes, push
registrations, and unexpired objects owned by that mailbox. Clients MUST treat
`404` and `410` from an active destination as a delivery failure and wait for
an updated profile or out-of-band replacement coordinates.

## 4. Content encryption and signatures

### 4.1 Message identifiers

Every logical content event has a sender-generated 32-byte random
`message_id`. It is used for replies, edits, receipts, local duplicate
suppression, and user-visible delivery state.

The protocol does not guarantee uniqueness or exactly-once processing.
Clients SHOULD suppress a repeated `(sender_profile_id, message_id)` after
signature verification. Duplicate ordinary messages are otherwise valid.

### 4.2 Plain content

The encrypted plaintext is:

```js
{
  "v": 0,
  "created_at": uint,
  "kind": text,
  "body": any
}
```

The signed envelope supplies `message_id`, `conversation_id`, and the sender
signing key. `kind` and `body` are client chat semantics. §6 defines the
interoperable v0 set. Relays never parse this map.

### 4.3 Recipient set

For a one-to-one conversation, recipients are both profiles so all sender
devices can decrypt their own sent content.

For a group, recipients are every member profile in the current accepted
group state, including the sender.

For an initial `group-state`, recipients are all proposed members. For a
successor `group-state`, recipients are the union of the previous and proposed
member sets. These are the only events whose recipient set is derived from
content not yet accepted by receivers.

Each distinct decryption public key appears once. Profiles sharing a
decryption key share a wrapper entry.

### 4.4 Shared envelope creation

The sender:

1. encodes the plain content deterministically;
2. generates random `content_key` (32 bytes) and `content_nonce` (12 bytes);
3. encrypts the content once with ChaCha20-Poly1305;
4. signs the complete unsigned shared envelope.

The AEAD additional data is deterministic CBOR:

```js
[
  "qxp-content-aad-v0",
  message_id,
  conversation_id,
  sender_profile_id
]
```

Unsigned envelope:

```js
{
  "v": 0,
  "message_id": h'32 bytes',
  "conversation_id": h'32 bytes',
  "sender_sign_key": h'32 bytes',
  "content_nonce": h'12 bytes',
  "content": h'ciphertext and tag'
}
```

Signature input:

```js
[
  "qxp-envelope-v0",
  unsigned_envelope
]
```

Wire envelope:

```js
{
  "v": 0,
  "message_id": h'32 bytes',
  "conversation_id": h'32 bytes',
  "sender_sign_key": h'32 bytes',
  "content_nonce": h'12 bytes',
  "content": h'ciphertext and tag',
  "signature": h'64 bytes'
}
```

### 4.5 Per-recipient delivery packet

The sender creates one opaque delivery packet per recipient profile. HPKE
uses the recipient decryption key with:

```text
info = deterministic_cbor([
  "qxp-delivery-packet-v0",
  recipient_profile_id
])
```

and empty HPKE associated data. The HPKE plaintext is:

```js
{
  "content_key": h'32 bytes',
  "envelope": h'deterministic CBOR wire-envelope bytes'
}
```

The relay-visible delivery packet is:

```js
{
  "v": 0,
  "enc": h'HPKE encapsulated key',
  "sealed": h'HPKE ciphertext'
}
```

It contains no profile, sender, recipient, conversation, or message
identifier in plaintext. Different recipients receive different delivery
packets containing the same signed envelope and content ciphertext.

### 4.6 Delivery-packet processing

A recipient:

1. decodes deterministic CBOR and enforces size limits;
2. HPKE-opens the delivery packet using its own `profile_id` in `info`;
3. decodes the inner envelope and derives `sender_profile_id` as
   `SHA-256("qxp-profile-id-v0" || sender_sign_key)`;
4. verifies the envelope signature;
5. decrypts `content` with `content_key` and the specified AAD;
6. verifies conversation and group authorization under §6;
7. durably stores the result before acknowledging the relay item.

An unknown but valid sender is not automatically trusted. Only pending
handshake bootstrap content may be processed from an unverified profile.
Other content from unverified senders is discarded.

Malformed, undecryptable, invalidly signed, unauthorized, duplicate, and
discarded packets MUST still be acknowledged after the client has durably
recorded the processing decision or no longer needs crash recovery. Otherwise
one bad packet could block or repeatedly consume a subscription.

## 5. Delivery to several recipients

The sender submits the recipient's delivery packet to one destination for
each recipient profile. The signed envelope and its content ciphertext are
identical, but the outer HPKE packet differs per recipient.

Sending succeeds per recipient, not atomically for a conversation. The client
tracks relay receipts locally. A partial group send MAY be retried for failed
recipients; successful recipients may consequently receive duplicates.

Delivery status is:

- **sending**: no relay has accepted the envelope for that recipient;
- **sent**: at least one destination for the recipient accepted it;
- **failed**: no attempted destination accepted it;
- **read**: an authenticated `receipt` content event was received.

There is no protocol-level “delivered to device” receipt. Relay acceptance
does not prove that a person or device read the content.

## 6. Conversations and chat semantics

Chat semantics are encrypted content conventions. Relays have no
conversation or group tables.

### 6.1 One-to-one conversations

For profiles A and B:

```text
conversation_id = SHA-256(
  "qxp-dm-v0" || min(A, B) || max(A, B)
)
```

where A and B are 32-byte `profile_id` values and ordering is lexicographic.

### 6.2 Groups

A group is created with:

```text
conversation_id = 32 random bytes
```

Its creator is the owner. Group state is:

```js
{
  "v": 0,
  "group_id": h'conversation_id',
  "seq": uint,
  "previous": h'32 bytes or empty',
  "owner": h'profile_id',
  "members": [
    {
      "profile": profile_document,
      "relays": [relay_destination, ...],
      "profile_seq": uint,
      "name": text?,
      "bio": text?
    },
    ...
  ],
  "name": text?,
  "avatar": object_ref?
}
```

Members are sorted by derived `profile_id` and unique. The owner MUST be a
member. Initial `seq` is zero and `previous` is empty.

The state hash is:

```text
state_hash = SHA-256(
  "qxp-group-state-v0" || deterministic_cbor(group_state)
)
```

Only the owner may emit `group-state`. A successor state is valid when:

- its envelope is signed by the stored owner;
- `group_id` and `owner` are unchanged;
- `seq = previous seq + 1`;
- `previous` equals the accepted state hash;
- every member profile and destination is structurally valid.

An owner MUST add only profiles already present in its own verified or
introduced peer records.

An initial state is valid only when:

- `seq` is zero and `previous` is empty;
- the envelope conversation equals `group_id`;
- the envelope signer equals `owner`;
- the receiver and owner are members;
- the owner is already a verified or introduced peer of the receiver.

The owner introduces group members to one another. A receiver MAY create an
introduced peer record from a valid owner-signed group state, marked with the
owner as introducer. Directly scanned verification and owner introduction are
distinct local trust facts but both authorize group messaging.
A stricter local policy MAY require direct peer verification and reject or
quarantine groups containing introduced-only members.

For a profile already known to the receiver, the member's profile document
MUST exactly match the stored signing and decryption keys. Group state cannot
rotate another member's keys. Member entries bootstrap delivery coordinates;
subsequent signed `profile-update` events supersede their relay and
presentation fields without changing group membership.

A client receiving two different valid states for the same `(group_id, seq)`
MUST mark the group forked and stop sending until the user recreates it.
There is no merge or owner transfer in v0.

The owner sends the new state to the union of old and new members. A removed
member learns that they were removed but receives no subsequent events.

Ordinary group content is accepted only when its sender is in the highest
accepted group state. Content does not carry a group epoch. Messages racing
with a membership update may be accepted or ignored according to the
receiver's locally accepted state.

A client SHOULD retain otherwise-valid events for an unknown group for a
bounded period and reevaluate them if an initial group state arrives. This
handles relay delivery reordering without imposing relay ordering.

### 6.3 Required content kinds

#### `text`

```js
{ "text": text, "reply_to": h'message_id'?, "forwarded": bool? }
```

#### `object`

```js
{
  "object": object_ref,
  "role": "image" | "video" | "audio" | "voice" | "file",
  "caption": text?,
  "duration_ms": uint?,
  "width": uint?,
  "height": uint?
}
```

#### `reaction`

```js
{ "target": h'message_id', "value": text, "remove": bool }
```

A sender may add or remove only their own reaction.

#### `edit`

```js
{ "target": h'message_id', "text": text }
```

An edit applies only to an existing `text` event from the same sender.

#### `delete`

```js
{ "target": h'message_id' }
```

A delete applies only to an event from the same sender. It is advisory; a
recipient may retain prior content.

#### `receipt`

```js
{ "target": h'message_id', "state": "read" }
```

Receipts are ordinary durable encrypted events. Clients SHOULD send them only
when enabled by local user preference.

#### `typing`

```js
{ "active": bool }
```

Typing is sent with relay `store = false`, `push = false`, and a short TTL.

#### `profile-update`

Defined in §2.3.

#### `group-state`

```js
{ "state": group_state }
```

#### `group-leave`

```js
{ "group_id": h'conversation_id' }
```

A non-owner member sends this request to the current group. The owner SHOULD
remove that member in the next `group-state`. The requester may hide or delete
the group locally immediately. The owner cannot leave; they must recreate the
group without themselves if ownership must end.

#### `call-signal`

Opaque call setup data:

```js
{ "call_id": h'32 bytes', "signal": any }
```

Media calling protocols are outside QXP v0.

Unknown kinds MUST be stored as unsupported events or ignored without
invalidating later events.

## 7. Opaque objects

Objects carry attachments too large for envelopes. An object is encrypted by
the sender, uploaded once, and downloaded by every recipient from the same
relay object. v0 uploads to the sender's active configured relay.

### 7.1 Object encryption

The sender generates:

- `object_key`: 32 random bytes;
- `object_id`: 32 random bytes;
- `base_nonce`: 12 random bytes.

Plaintext is divided into chunks of at most 1 MiB. Chunk `i` uses a
ChaCha20-Poly1305 nonce formed by replacing the final 8 bytes of
`base_nonce` with unsigned big-endian `i`.

Chunk AAD is:

```js
[
  "qxp-object-chunk-v0",
  object_id,
  i,
  plaintext_size,
  chunk_count
]
```

Each encrypted chunk is encoded as:

```text
uint32 big-endian ciphertext_length || ciphertext_and_tag
```

The complete stored object begins with a deterministic CBOR header prefixed
by its unsigned 32-bit big-endian byte length:

```js
{
  "v": 0,
  "object_id": h'32 bytes',
  "base_nonce": h'12 bytes',
  "plaintext_size": uint,
  "chunk_size": 1048576,
  "chunk_count": uint
}
```

The object hash is:

```text
ciphertext_hash = SHA-256(
  "qxp-object-ciphertext-v0" || complete_stored_object_bytes
)
```

### 7.2 Upload

```text
POST /v0/objects
Authorization: QXP <object_put_cap>
Content-Type: application/octet-stream
QXP-Object-TTL: <seconds>

<encrypted object stream>
```

Response:

```js
{
  "handle": h'32 random bytes',
  "get_cap": h'32 random bytes',
  "expires_at": uint
}
```

Relays stream uploads to storage while enforcing maximum size. They do not
parse the encrypted object header. `handle` MUST be unique among retained
objects and regenerated on collision.

### 7.3 Object reference

The encrypted chat content carries:

```js
{
  "v": 0,
  "url": "https://relay.example/v0/objects/<public random handle>",
  "get_cap": h'32 bytes',
  "object_id": h'32 bytes',
  "object_key": h'32 bytes',
  "ciphertext_hash": h'32 bytes',
  "plaintext_size": uint,
  "mime": text,
  "name": text?
}
```

The URL handle is a non-secret lookup identifier. `get_cap` authorizes
download and MUST be sent in the `Authorization` header. All reference fields
are protected by the encrypted signed message.

### 7.4 Download

```text
GET /v0/objects/{handle}
Authorization: QXP <get_cap>
```

The client verifies `ciphertext_hash` while streaming, validates the encrypted
header against the signed reference, authenticates every chunk, and verifies
the final plaintext size before exposing the file.

Objects expire by TTL. There are no per-recipient acknowledgements, pinning,
or reference counts. Clients retain downloaded objects locally. Forwarding an
object SHOULD upload fresh ciphertext so expiry and access are independent.

## 8. Device transfer and backup

Device transfer is separate from peer trust and ordinary relay delivery, but
relays MUST support independent subscriptions as defined in §3.5.

### 8.1 Backup contents

A complete encrypted client backup contains:

- `profile_seed`;
- verified peers and highest `profile_seq` values;
- conversations and highest accepted group states;
- message database and local duplicate index;
- locally retained objects;
- configured relay origins;
- application settings.

Subscription identifiers, subscription capabilities, and push tokens SHOULD
NOT be copied. The new device creates its own subscription and push
registration.

### 8.2 QR device transfer

The receiving device creates an ephemeral X25519 key pair and random
`transfer_id`, then displays:

```js
{
  "v": 0,
  "type": "device-transfer",
  "transfer_id": h'32 bytes',
  "receiver_key": h'32-byte X25519 public key',
  "secret": h'32 random bytes',
  "addresses": [text, ...]
}
```

`addresses` contains local-network or implementation-selected transport
addresses. Internet rendezvous is outside the core messaging protocol.

The existing device scans the QR, establishes an ephemeral encrypted channel
authenticated by `secret`, and:

1. creates a fresh subscription on each configured relay;
2. records those new subscription identifiers so it can delete them if the
   transfer fails;
3. snapshots and streams the encrypted backup plus the newly created
   subscription identifiers and capabilities.

Creating subscriptions before the snapshot ensures that envelopes accepted
during transfer wait for the new device. The transfer channel MUST provide
confidentiality, integrity, replay protection, and a final transcript hash
displayed or checked by both devices.

The sender creates an ephemeral X25519 key pair and sends its public key as
the first channel frame. Both sides derive:

```text
shared = X25519(sender_private, receiver_key)

transfer_key = HKDF-SHA256(
  salt = secret,
  ikm  = shared,
  info = deterministic_cbor([
    "qxp-device-transfer-v0",
    transfer_id,
    sender_public,
    receiver_key
  ]),
  L = 32
)
```

The backup stream is divided into chunks of at most 1 MiB. Frame `i` is:

```js
{
  "i": uint,
  "final": bool,
  "ciphertext": h'ChaCha20-Poly1305 ciphertext and tag'
}
```

The 12-byte nonce is four zero bytes followed by unsigned big-endian `i`.
Frame AAD is:

```js
[
  "qxp-device-transfer-frame-v0",
  transfer_id,
  i,
  final
]
```

The decrypted frame plaintext is:

```js
{
  "data": h'next backup bytes',
  "backup_hash": h'32 bytes'?  // required iff final = true
}
```

For the final frame:

```text
backup_hash = SHA-256(
    "qxp-device-transfer-backup-v0" || complete_backup_plaintext
)
```

where `complete_backup_plaintext` is the concatenation of every frame's
`data`. Indices start at zero, are contiguous, and MUST NOT repeat. The
receiver rejects truncation, extra frames after `final`, a missing or
mismatched hash, or any authentication failure.

After import, the new device:

1. derives the profile keys from `profile_seed`;
2. stores the transferred fresh subscriptions;
3. registers its own push token;
4. begins receiving queued and new envelopes.

The existing device and its subscriptions remain valid.

### 8.3 Recovery phrase restore

A recovery phrase restores `profile_seed`, and therefore the signing and
decryption keys. Given a relay origin, it also restores that relay's mailbox
identifier and owner, delivery, and object-upload capabilities. The restored
device creates a fresh subscription and can receive newly queued messages.

It does not restore:

- contacts;
- relay origins;
- groups;
- message history;
- objects.

Those require a client backup or device transfer. A phrase-only restore is the
same cryptographic profile but the user must supply the relay origin and
begins with no social or message history.

## 9. Relay storage and failure semantics

The complete required relay state is:

| State | Contents |
|---|---|
| mailboxes | mailbox id, hashed owner/delivery/object-put capabilities, limits |
| subscriptions | subscription id, hashed capability, mailbox id |
| envelopes | relay id, opaque bytes, timestamps, expiry |
| delivery refs | subscription id → relay id |
| push | subscription id, provider, token |
| invites | hashed invite capability, expiry, consumed flag |
| objects | handle, hashed get capability, opaque bytes, expiry, owning mailbox |

A relay backup is operationally useful but not part of the protocol. Restoring
one may preserve queued data; starting empty is valid.

After relay loss:

- peers and local history remain valid;
- undelivered envelopes and unexpired remote-only objects may be lost;
- users remove the failed relay, join another through a new relay invite, and
  advertise it through a signed profile update or out-of-band coordination;
- no identity or conversation migration occurs.

## 10. Security and privacy

### 10.1 Relay knowledge

A relay can observe:

- mailbox and subscription identifiers;
- which delivery capability submits to which mailbox;
- source IP addresses;
- envelope and object sizes;
- timing, TTL, durability, and push requests;
- push-provider tokens;
- fetch and acknowledgement timing.

A relay cannot derive from protocol plaintext:

- profile signing or decryption public keys;
- sender identity;
- conversation or group identifiers;
- message kind or content;
- object keys, filenames, MIME types, or plaintext.

Traffic analysis and collusion may infer relationships. Preventing that is not
a v0 goal.

### 10.2 Capability leakage

Capabilities are bearer secrets:

- leaked `delivery_cap` permits sending and requesting push;
- leaked `subscription_cap` permits reading and acknowledging one
  subscription;
- leaked `owner_cap` permits subscription management and mailbox deletion;
- leaked `object_put_cap` consumes storage quota;
- leaked `get_cap` permits downloading encrypted object bytes.

Message and object encryption still protect plaintext unless the associated
content or object key also leaks.

Every peer receiving a `delivery_cap` can continue submitting opaque packets
until the mailbox is deleted. v0 has no per-peer delivery capability or
capability rotation. Blocking a peer is therefore a local content policy, not
a relay-side revocation mechanism.

### 10.3 Compromised profile

Possession of `profile_seed`, the recovery phrase, or any complete device
backup permits identity impersonation and decryption of recorded envelopes
for that profile. QXP v0 provides no individual-device revocation, forward
secrecy, post-compromise security, or key rotation.

Users recover socially by creating a new profile and performing new peer
handshakes.

### 10.4 Replay and duplicates

Relays may replay signed envelopes. Clients use `(sender, message_id)` for
best-effort duplicate suppression. Stateful actions are constrained by sender
authorization and monotonic sequence numbers where required.

Replaying an old profile or group update cannot roll back a client that
retains its highest accepted sequence. Loss of all client state also loses
rollback protection.

### 10.5 Resource abuse

Relays SHOULD enforce per-capability limits for:

- sends per time window;
- concurrent long polls;
- stored envelope bytes and count;
- object bytes and upload rate;
- push requests;
- invite creation and redemption.

Abuse controls inspect metadata only. Relays never need message plaintext.

## 11. Errors

Relay errors use HTTP status and deterministic CBOR:

```js
{
  "error": text,
  "retry_after_ms": uint?
}
```

Required errors:

| HTTP | Error | Meaning |
|---|---|---|
| 400 | `invalid_request` | Invalid CBOR, fields, sizes, or parameters |
| 401 | `invalid_capability` | Missing, unknown, or malformed capability |
| 404 | `not_found` | Unknown mailbox, subscription, or object |
| 409 | `invite_used` | Relay invite already consumed |
| 409 | `no_subscriptions` | Durable send to a mailbox with no subscriptions |
| 410 | `expired` | Resource or invite expired |
| 413 | `too_large` | Envelope or object exceeds limits |
| 429 | `rate_limited` | Retry after `retry_after_ms` |
| 503 | `unavailable` | Temporary relay failure |

Authentication failures SHOULD be indistinguishable where practical.

## 12. Limits

Relays advertise concrete limits when creating a mailbox. Every
implementation MUST support at least:

| Item | Required supported maximum |
|---|---|
| Encoded envelope | 256 KiB |
| Recipients per envelope | 128 |
| Receive batch | 100 items |
| Ack batch | 500 relay ids |
| Object plaintext | 100 MiB |
| Durable TTL | 30 days |
| Ephemeral TTL | 60 seconds |
| Relay destinations per profile | 8 |
| Group members | 128 |

Clients SHOULD keep ordinary text envelopes well below 64 KiB.

## 13. Non-goals

QXP v0 deliberately does not define:

- usernames, addresses, phone-number identity, or public discovery;
- relay federation or server-to-server routing;
- simultaneous delivery through several relays;
- relay migration or relay-membership recovery;
- server-side contacts, groups, ordering, deduplication, search, moderation,
  mute state, bot runtimes, or message history;
- exactly-once delivery or atomic group fanout;
- forward secrecy, post-compromise security, device keys, individual-device
  revocation, or key rotation;
- owner transfer, concurrent group administration, group-state merging, or
  revocation of content already delivered;
- server-side object reference counting or permanent object storage;
- backup discovery, cloud backup storage, or recovery of local history from a
  mnemonic alone;
- anonymity, traffic-analysis resistance, sealed-sender routing, or metadata
  privacy;
- call media transport.

These omissions are protocol boundaries, not unfinished mandatory features.
