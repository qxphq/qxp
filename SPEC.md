# qxp Protocol — Version 0

qxp is a small end-to-end encrypted messaging protocol for small groups of
people who trust each other. Clients own identity and chat state. Relays can
be replaced; they store encrypted packets without knowing who sent them or
who they are for.

## Overview

This specification has two jobs. It explains what qxp is to a human, and it
states the exact bytes that independent clients must produce. This section
does the first job; §0–§8 give the precise rules.

### The pieces

qxp has three kinds of participant:

- A **profile** is one person's identity. It is a single public key, derived
  from a 12-word recovery phrase. A person may use the profile on several
  **devices**. All of these devices hold the same keys.
- A **relay** is a simple HTTPS service. It keeps a **mailbox** for each
  profile: a list of encrypted packets, where new packets are only added at
  the end. The relay cannot read the packets, and it does not know who sent
  them or who they are for. Anyone can run a relay. A profile uses one relay
  at a time.
- A **peer** is another profile that the user added through an invitation
  or a contact request. The user trusts their peers.

There is no central server, account, or directory. Clients hold all identity
and chat state. Relays only store encrypted packets and deliver them.

### Life of a profile

1. **Create.** The client picks 16 random bytes and shows them to the user as
   the recovery phrase. Every key and credential is derived from these bytes,
   so the phrase alone is enough to restore all of them (§1).
2. **Get a mailbox.** The user needs a one-time **relay invite**: either an
   invitation from someone already on a relay (step 3), or a provisioning
   record from the relay operator. From the phrase and the relay's address, the client derives two
   values: the mailbox ID, and the **owner capability**, a secret that lets
   the client read the mailbox. It then creates the mailbox (§2.1). The
   relay address plus the mailbox ID form the mailbox's **destination**. The
   destination is public.
3. **Add a contact.** Alice shows Bob an invitation, for example as a QR
   code. The invitation holds her key, her destination, a one-time secret,
   and a one-time **send token**. A send token is a secret that lets its
   holder add packets to one mailbox. Bob answers with `peer-hello`. This
   message proves that Bob saw the invitation, and it carries Bob's
   destination and a send token for Alice. Alice replies with `peer-accept`,
   which carries her destination, profile data, and long-term send token for
   Bob. Now each of them can add
   packets to the other's mailbox (§3.1). Without an invitation, Bob can
   post a **contact request** to Alice's **request inbox**, which anyone who
   knows her destination may do; she accepts or declines it (§3.4).
4. **Send.** Alice writes an **event**: who sends it, in which conversation,
   when, what kind it is, and its content. She signs the event. For each
   recipient, she encrypts the signed event to that recipient's key. The
   result is a **packet**. She sends the packet to the recipient's mailbox,
   together with the send token that the recipient gave her. She also sends a
   copy to her own mailbox, so that her other devices see it too (§4).
5. **Receive.** Each of Bob's devices reads Bob's mailbox, starting after the
   last packet that this device processed. For each packet, the device
   decrypts it, checks Alice's signature, checks that Alice is allowed to send
   this event in this conversation, and saves it (§2.3, §4). The relay
   deletes each packet after its time to live, normally one week. The relay sees
   when each device reads and how far its cursor is, not what it read. A photo, video, voice message, or other
   file travels as a **blob**: the sender encrypts it with a new key, stores
   it once at its own relay, and puts the key in the message (§2.4).
6. **Keep devices up to date.** All devices of a profile read the same
   mailbox, so they all see the same incoming events. Some changes happen on
   one device only, such as a new contact, a block, or a new group. That
   device tells the other devices about the change with encrypted **device
   sync** events, which it sends to its own mailbox (§5.2).
7. **Groups.** Each group has one owner. The owner publishes the list of
   members. Each member creates one send token for the group, and the owner
   shares it with the other members. This lets members write to each other
   even if they are not peers. When a peer adds the user to a group, the
   client asks the user first. To join or leave a group, a member tells the
   owner (§5.3).
8. **Block, recover.** To block a peer, the user revokes (cancels) the
   send token that they gave to that peer. The relay then refuses that
   peer's direct packets (§2.2); its content in a shared group still arrives
   until the user leaves the group (§5.3). To recover the profile on a new device, the
   user enters the phrase and the relay address. The device finds the same
   mailbox again, and the profile's other devices send it the contacts and
   groups (§1.2).

### Where state lives

| Kept by | What |
|---|---|
| Recovery phrase | The profile keys; the mailbox ID and owner capability at any relay; every send token that the profile gives out, except invitation tokens |
| Each device | Peers, groups, open invitations, messages, and how far this device has read the mailbox |
| Relay | Mailboxes, encrypted packets and blobs until they are deleted, hashes of every capability it has accepted, and optional push registrations |

Send tokens are derived from the phrase and are not stored, so devices never
need to sync them.

### Security in brief

- Only the recipient can decrypt a packet, and only the sender can sign an
  event (§4).
- A relay sees mailbox IDs, packet sizes, timing, IP addresses, and hints of
  a packet's kind. It does not see senders, recipients, conversations, or
  content (§7).
- Every relay permission is a secret called a **capability**, except posting
  a contact request and fetching a blob or the push key. The relay stores
  only a hash of each capability (§2.1).
- If the phrase or a device is stolen, everything is exposed: all past and
  all future messages. The only fix is to create a new profile (§7).

### Small glossary

| Term | Plain meaning |
|---|---|
| Profile | One user's identity. It can be restored from the recovery phrase, and all of the user's devices share it. |
| Profile key | The profile's 32-byte public key. It identifies the profile and verifies its signatures. After conversion, it is also the key that packets are encrypted to. |
| Relay origin | The relay's base address, such as `https://relay.example`, without a mailbox path. |
| Mailbox | One profile's list of encrypted packets at one relay. |
| Destination | The public address of a mailbox: the relay URL plus the mailbox ID. |
| Request inbox | A few places in a mailbox for contact requests from anyone who knows its destination (§3.4). |
| Send token | A secret that lets one peer (or the members of one group) add packets to one mailbox. Most send tokens are derived from the profile's seed (§2.2). |
| Event | A signed message. It is the same for every recipient. |
| Delivery packet | An event, encrypted to one profile. The relay stores only packets. |
| Capability | A secret that gives exactly one permission at a relay. A send token is one kind of capability. |
| Blob | An encrypted file, such as a photo or a voice message, stored at the sender's relay. A message carries its key. |
| Device sync | Encrypted events that a profile sends only to itself, so that its devices share the same state. |

### Crypto words used here

qxp does not ask an application author to invent cryptography. Use
maintained libraries for the algorithms named below, and follow the inputs
exactly.

- A **hash** is a fixed-size fingerprint of some bytes. qxp uses hashes for
  IDs and integrity checks, not for encryption.
- A **signature** proves that the holder of a private signing key approved
  some bytes. Anyone with the matching public key can check it.
- A **KDF** (key-derivation function) turns one secret into several named
  keys.
- A **transcript** is the exact sequence of bytes that is signed or hashed.
- **HPKE** is public-key encryption. Anyone can encrypt to a public key, and
  only the matching private key can decrypt. To “open” a packet means to
  decrypt it.
- **Ed25519** and **X25519** are the signature and Diffie-Hellman curves qxp
  uses. **Clamped** means the X25519 private key has its bit pattern fixed as
  §1.1 shows, so any implementation derives the same key from a seed.
- **AEAD** (authenticated encryption with associated data) encrypts and proves
  nothing was changed. qxp uses ChaCha20-Poly1305 with a 16-byte **tag** and a
  **nonce**, the per-message input that keeps two encryptions under one key
  apart.
- **CBOR** is a compact binary format. “Deterministic CBOR” means that every
  implementation turns the same value into exactly the same bytes.

### What qxp does not do

qxp deliberately does not provide:

- forward secrecy (it would not help, because the message history is stored
  on the same devices as the key);
- post-compromise security (a stolen key exposes all later messages, until
  the user stops using that identity and creates a new one);
- deniability (signatures let any recipient prove to others who wrote an
  event, §7);
- a single message order for everyone, or a guarantee that each message
  arrives exactly once;
- detection of missing packets (a packet that is deleted before a device
  reads it is lost without notice);
- separate identities for each device, or a way to lock out a single device.

When two devices change the same thing at almost the same time, people may
briefly see a different order or a different value. The next change makes
them the same again. qxp only protects against loss or corruption that
lasts.

If a relay is lost, packets waiting there may be lost too. Peers then cannot
reach the user until the user sets up a new relay and invites them again
(§3.3). Losing every device and the recovery phrase (§1.1) loses the
identity. Losing every device but keeping the phrase keeps the identity and
the mailbox, but loses the contacts (§1.2).

### Normal implementation order

Implement profile creation and recovery first. Then implement relay
provisioning and delivery, then the peer handshake, then direct messages, and
then device sync. Groups and optional push build on those parts.
`ARCHITECTURE.md` (non-normative) describes how to put the shared protocol
logic in a Rust core without putting platform code in it.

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
(producers never write `null`; receivers read a `null` as absent); and
`...` in an array means repetition. `||` is byte concatenation. Timestamps
are unsigned Unix milliseconds; random identifiers and capabilities are 32
random bytes; binary values are CBOR byte strings.

All hashes, KDF `info` values, and transcripts include the domain string shown
in their rule. HKDF is always invoked as `HKDF-SHA256(salt, ikm, info, L)`:
extract with the named salt (an empty salt is the RFC 5869 zero-string salt),
then expand with `info` to `L` bytes. qxp keys and transcripts are for qxp
only; another protocol does not reuse them.

### 0.2 Bounds

v0 fixes these bounds. Producers MUST stay within them, and receivers MUST
reject oversized input before parsing, decrypting, or allocating for it.

| Object | Maximum encoded size |
|---|---|
| Delivery packet (§4) | 66560 bytes |
| Packet submission or contact-request body (§2.3, §3.4) | 67584 bytes |
| Read response body (§2.3) | 1048576 bytes |
| Any other qxp object, including events, invitations, provisioning records, and other relay request or response bodies | 65536 bytes |
| `text` body text, `edit` text | 8192 bytes |
| `reaction` emoji | 64 bytes |
| `name`, `bio` | 256 bytes each |
| `avatar` | 49152 bytes |
| File `thumb` | 16384 bytes |
| `self` record `settings` (§5.2) | 4096 bytes |
| File `type`, file `name` | 256 bytes each |
| Blob (§2.4) | 67108864 bytes (64 MiB) |

A group-state (§5.3) MUST NOT list more than 128 members, a read response
(§2.3) MUST NOT hold more than 256 items, a request inbox (§3.4) holds at
most 7 requests, a `device-sync` event (§5.2)
MUST NOT hold more than 256 records, and a `history` event (§5.5) MUST NOT
hold more than 256 parts. Each of these objects also obeys its size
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

Some rules keep “the newer” of two values by comparing a date: `created_at`
(§4) or a record's own date (§5.2, §5.5). A device whose clock runs ahead must
not win forever, so when comparing, a receiver treats any date later than its
own clock at receipt as equal to its clock at receipt, and stores that value.

### 0.5 Sharing and vectors

Peer invitations and relay-provisioning records are deterministic-CBOR objects.
How they are shared is out of scope. QR, links, NFC, or copied files are
optional encodings and MUST keep secrets out of HTTP paths and query strings.
The test vectors (§8) pin these byte-exact rules down.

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
`mailbox_id` and `owner_cap` (§2.1); no relay invite is needed, because
the mailbox already exists. The device registers `self_token` (§2.2), reads
the mailbox from the start (§2.3), and sends a `device-sync-request` (§5.2).
The registration is also the proof: if the relay answers 401, no mailbox is
there — the origin is wrong, or the mailbox was never created. If it answers
410, the mailbox was deleted for inactivity (§2.5); the device MUST NOT read or
send, and its user may re-create the mailbox at the same relay from the seed
(§2.1) without an invitation, or provision one at another relay from an
invitation or a provisioning record. If it answers 409, the operator removed
the mailbox (§2.1); it cannot be created again at that relay, so the user must
provision one at another relay.

Reading from the start returns every packet the relay still holds, so a new
device sees recent history up to the relay's `max_ttl` (§2.1); older
messages come only from another device's history (§5.5). Contacts,
invitations, groups, and the profile's own name, bio, avatar, and relay
older than that reach it only through device sync from another device of the
profile. Until one answers, or the user sets them on the new device, it does
not know the profile's own profile data and MUST NOT send `profile-update`,
`peer-hello`, or `peer-accept`, or create an invitation: with absent fields, its snapshot would clear what its peers and its
other devices store (§3.2, §5.2). If no other device remains, that state is
lost; the user sets the profile again and the profile re-invites the peers it
wants back. Peers it no longer knows still hold valid tokens, but their
events are discarded (§5.1).

## 2. Relay

This section defines the intentionally simple server side: creating a
mailbox, granting a peer permission to add to it, and serving its log to the
profile's devices.

A relay knows mailboxes, opaque packets, push registrations (§6), and
relay invites (§2.1). It does not know profiles, contacts, conversations, groups, or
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
| 404 | Unknown path, blob not held (§2.4), or no pushes at this relay (§6). | Do not retry unchanged. |
| 405 | Known path, wrong method. | Do not retry unchanged. |
| 409 | Idempotency conflict, capability hash already in use, request inbox full (§3.4), or the mailbox was removed by the operator (§2.1). | Do not retry unchanged; a full inbox MAY be retried later. |
| 410 | The named mailbox was deleted for inactivity (§2.5). | Do not retry until the owner re-creates the mailbox from the seed. |
| 413 | Body or packet exceeds a bound or `max_packet`. | Do not retry unchanged. |
| 5xx | Transient relay failure. | MAY retry. |

Relays MUST serve web clients on any origin; capabilities travel in a header,
not cookies, so this grants nothing. Every response, failures included,
carries `Access-Control-Allow-Origin: *`. An `OPTIONS` request to any
path, without a capability, returns 204 with that and:

```text
Access-Control-Allow-Methods: GET, POST, PUT
Access-Control-Allow-Headers: Authorization, Content-Type
Access-Control-Max-Age: 86400
```

Network failures are also transient; clients MAY retry any request after one.
Every write defined here is idempotent under retry, except that a retried
packet submission or contact request may store the packet twice (§2.3,
§3.4).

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

They MUST NOT occur in URLs. In relay bodies they appear only as a
`send_token` in its registration and revocation requests (§2.2). Outside the
relay, an `invite_cap` travels in a provisioning record or is derived from an
invitation (below), and send tokens travel to peers inside invitations and
encrypted events (§3).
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

An `invite_cap` comes from one of two places. An administrator supplies a
provisioning record outside qxp:

```js
{ "v": 0, "type": "relay-provisioning", "origin": "https://relay.example",
  "invite_cap": h'32 random bytes' }
```

Or a member of the relay gives someone an invitation (§3.1), so every member
can bring in new people. Its invite is derived from the invitation's
`secret`, and the member registers it before showing the invitation:

```text
invite_cap = HKDF-SHA256("", secret, "qxp-relay-invite-v0", 32)

POST /v0/mailboxes/{mailbox_id}/invites
Authorization: qxp <owner_cap>

{ "invite_cap_hash": h'32 bytes' }
```

`invite_cap_hash` is `cap_hash(invite_cap)`. Registering a relay invite the relay
already has, used or not, changes nothing; a hash in use by another capability
is rejected (409).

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
consumed; an invite is consumed only after successful creation. With any
other invite it is rejected (409): a mailbox ID cannot be created again under
another invite; recovering there (§1.2) still works.

A mailbox deleted for inactivity (§2.5) leaves a tombstone holding its
`owner_cap_hash`. `POST /v0/mailboxes` with `Authorization: qxp <owner_cap>`
whose hash matches that tombstone and `owner_cap_hash` re-creates the same
`mailbox_id` with no invitation, inserts the owner capability, and removes the
tombstone. With any other capability the relay answers 410.

An operator MAY remove a mailbox. Afterwards its `owner_cap` and send tokens
fail with 401, invites it registered and nobody used yet are withdrawn (401),
and its mailbox ID cannot be created again (409). Its blobs (§2.4) are not
tied to the mailbox and stay fetchable until they expire. Clients treat this
like a lost relay (§3.3).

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
effect.

Blocking a peer revokes its `peer_token`; unblocking registers it again. A
send token is a bearer secret: possessing it authorizes adding packets to this
mailbox, and nothing else.

### 2.3 The mailbox log

A sender adds a packet with:

```text
POST /v0/mailboxes/{mailbox_id}/packets
Authorization: qxp <send_token>

{ "packet": h'opaque delivery-packet bytes', "ttl": uint, "quiet": bool? }
```

`ttl` is a positive duration in milliseconds. `quiet: true` marks a packet
not worth a push (§6); absent means false. Senders cannot see the
recipient relay's limits, so they MUST use 7 days (604800000), except for
`typing` and `presence` (§5.4), and the relay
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
higher position. A device the user is at adds `&device=` and its
`device_id` (§6) in unpadded base64url, so the relay pushes no device of the
mailbox while this read is in progress (§6). `wait` is a whole number of seconds from 0 through 25
(absent means 0). The relay answers as soon as at least one such packet
exists, or with an empty list once `wait` has elapsed:

```js
{ "items": [{ "position": uint, "packet": h'...',
              "accepted_at": uint, "expires_at": uint, "request": bool? }, ...],
  "last": uint }
```

`request: true` marks a contact request (§3.4); absent means false. `last`
is the highest position the relay has ever assigned in this log (0 if
none).

Items are in increasing position order, at most 256 per response; the relay
returns fewer to stay within the size bound (§0.2). Expired packets are simply
absent. Each device keeps its own **cursor**: the highest
position it has processed. It advances the cursor only after durably recording
the outcome of every packet up to that position (including discarding it),
and reads with `after` set to its cursor. If `last` is below its cursor, the
relay has lost part of its log: the device sets its cursor to 0 and ignores
repeated events (§4).

### 2.4 Blobs

A **blob** is an encrypted file too big for a packet: a photo, a video, a
voice message, or any other file. The sender encrypts it with a new random
key, stores it once at its own relay, and sends the key inside a `text`
event (§5.4). Anyone who knows a blob's ID can fetch it; only those who hold
the key can read it.

```text
blob_key   = 32 random bytes, new for every blob
ciphertext = ChaCha20-Poly1305(blob_key, nonce = 12 zero bytes,
                               aad = "qxp-blob-v0", plaintext)
blob_id    = SHA-256("qxp-blob-id-v0" || ciphertext)
```

ChaCha20-Poly1305 is the AEAD of RFC 8439; the ciphertext is the encrypted
plaintext followed by the 16-byte tag. A key encrypts exactly one plaintext,
so the zero nonce is safe; a key MUST NOT be used twice. The ciphertext
obeys the blob bound (§0.2), and relays MUST accept every blob within it.
The sender uploads it to its current relay:

```text
PUT /v0/mailboxes/{mailbox_id}/blobs/{blob_id}
Authorization: qxp <owner_cap>
Content-Type: application/octet-stream

<ciphertext>
```

`blob_id` appears in the path as unpadded base64url. The relay checks the
capability, rejects a body over the bound (413) or one whose hash is not
`blob_id` (400), keeps the blob until `expires_at = now + max_ttl`, and
returns:

```js
{ "expires_at": uint }
```

Uploading the same blob again is idempotent and MAY move `expires_at` later.
Encrypting the same plaintext again under its own `blob_key` yields the same
ciphertext and `blob_id`; that is not a second use of the key, so any
device holding a file MAY upload it again, to its own relay, to make it
fetchable for another `max_ttl` (§5.5).
Fetching needs no capability:

```text
GET /v0/blobs/{blob_id}
```

The relay answers with the ciphertext as `application/octet-stream`, or 404
when it does not hold the blob: never uploaded, or expired. A receiver rejects a body whose length is not the file's `size`
plus 16 (§5.4), then decrypts it; a failed decryption means the blob is
invalid. Blobs expire like packets, so receivers SHOULD fetch a blob soon
after its event arrives and keep the file locally.

### 2.5 Inactivity

A relay deletes a mailbox its owner has not used for a while, so accounts
nobody uses do not linger. Any request with the mailbox's `owner_cap` counts
as use; the relay MAY note it coarsely, such as at most hourly. The owner
reads how long the mailbox may go unused with:

```text
GET /v0/mailboxes/{mailbox_id}/expiry
Authorization: qxp <owner_cap>
```

which returns:

```js
{ "active_at": uint, "inactive_after": uint }
```

and sets it with:

```text
PUT /v0/mailboxes/{mailbox_id}/expiry
Authorization: qxp <owner_cap>

{ "inactive_after": uint }
```

`inactive_after` is in milliseconds, from 30 days (2592000000) through 365
days (31536000000), else 400; it is 180 days (15552000000) until the owner
sets it. `active_at` is when the owner last used the mailbox. A mailbox
whose `active_at` plus `inactive_after` has passed is deleted with its
packets, send tokens, and push registrations, leaving a tombstone (§2.1);
blobs expire by their own TTL (§2.4). While the tombstone stands, every request
naming the mailbox gets 410, except the owner's re-creation (§2.1). Clients
show the choice as 1, 3, 6, or 12 months.

## 3. Peer trust

This section is the “add contact” flow. An invitation gives two people a
shared secret; the handshake proves the scanner holds it and exchanges what
both need for future delivery.

A **peer record** holds the peer's profile key, its latest profile data
(relay destination, the token the peer issued to us, name, bio, and avatar)
dated by `updated_at`, the `created_at` of the event (§4) that set it, and
whether we block it (§5.2).

### 3.1 Invitation and handshake

```js
{ "v": 0, "type": "peer-invite", "secret": h'32 random bytes',
  "profile": h'profile_key', "relay": relay_destination,
  "send_token": h'32 random bytes', "name": text?, "bio": text? }
```

The invitation's `send_token` (the **invitation token**) is random. Before
the invitation is shown, the token and the invitation's relay invite (§2.1)
are registered with the relay, and the invitation is synced to the profile's
other devices (§5.2). An invitation is a one-time secret.

A scanner without a relay first creates its mailbox at the invitation's relay
(`relay.url`) with the invitation's `invite_cap` (§2.1), then sends the hello.
A scanner that already has a relay ignores the relay invite.

`peer-hello` and `peer-accept` are event kinds in the direct conversation of
the two profiles (§5.1). Together they are **bootstrap content**: the only
content accepted from a profile that is not yet a peer. Bootstrap content is
sent only to the other profile, never as a self-copy (§4).

**Hello.** The scanner (the **initiator**) MUST have a ready relay. If the
inviter is not yet its peer, it first stores the inviter as a peer with the
invitation's relay, name, and bio, no `send_token`, and `updated_at` 0, and
syncs that record (§5.2), so its other devices know the inviter before any
answer arrives. An invitation is not signed, so it never changes an existing
peer record; only the signed `peer-accept` does. A removed peer is added
again (§5.2). The initiator then registers its `peer_token` for the inviter
and sends `peer-hello` to the invitation's relay, using the invitation token:

```js
{ "secret": h'32 bytes', "relay": relay_destination,
  "send_token": h'32 bytes', "name": text?, "bio": text?, "avatar": bytes? }
```

`relay` and `send_token` are the initiator's destination and its `peer_token`
for the inviter. The hello is encrypted to the inviter and signed by the
initiator, so carrying `secret` proves the initiator saw the invitation.

**Accept.** Any inviter device that holds the invitation (§5.2) accepts the
hello only if its `secret` matches (compared in constant time) an invitation
that is open, or was consumed by this same initiator. It then marks the
invitation consumed, stores the initiator (the event's `sender`) as a peer
with the hello's relay, token, name, bio, and avatar, registers its
`peer_token` for the initiator, and sends `peer-accept` to the initiator's
relay with the hello's token:

```js
{ "relay": relay_destination, "send_token": h'32 bytes',
  "name": text?, "bio": text?, "avatar": bytes? }
```

The body is the inviter's current profile data, as in a `profile-update`
(§3.2), with `relay` and `send_token` required; `send_token` is the inviter's
`peer_token` for the initiator. Any initiator device with a peer record for
the accept's `sender` that is neither blocked nor removed accepts the
`peer-accept` by the rules of a `profile-update` (§3.2). An invalid
`peer-accept` is discarded.

Because tokens are derived, every answer to the same hello carries the same
tokens, so resent hellos, several inviter devices answering, and two people scanning each
other's invitations at once all end in the same peer records. While its peer
record for the inviter has no `send_token`, the initiator sends the inviter
only bootstrap content and MAY resend its `peer-hello`. The inviter revokes
the invitation token when it receives the first non-bootstrap event from the
initiator. An invalid `peer-hello` is discarded.

### 3.2 Profile update

`profile-update` content tells one peer about a profile change:

```js
{ "name": text?, "bio": text?, "avatar": bytes? }
```

`avatar` is the profile's picture: a square JPEG
or WebP image, recognized by its first bytes (`ff d8 ff`, or `RIFF` and
`WEBP` at offset 8); clients SHOULD send 512×512 pixels. A body whose avatar
is neither is invalid. Each update is a full snapshot: an absent
optional field clears the stored value. A profile-update is sent to each
peer and never as a self-copy; the profile's own devices learn the change from
a `self` sync record (§5.2). A device that
does not yet know the profile's own profile data MUST NOT send one (§1.2).

A profile-update is accepted only from the peer, in the direct conversation,
and only if its `created_at` is not older than that of the event that set the
stored profile data (§0.4).

### 3.3 Relay loss

A profile uses one relay for its lifetime (§2.1); it does not move to
another one. If that relay is lost or refuses the mailbox, peers cannot reach
the profile any more. Recovering the profile from its phrase on another relay
(§1.2, §2.1) gives it a new mailbox there. Re-establishing with peers is out
of band: the profile sends each peer a fresh peer invitation (§3.1). The peer
scans it even though it already knows the profile, and the `peer-accept` gives
it the current relay and token.

### 3.4 Contact requests

A profile can also add someone whose destination it knows, from a contact
card (§5.4) or a shared group's `members` (§5.3), without an invitation. Every mailbox has a request
inbox that anyone may post to, without a capability:

```text
POST /v0/mailboxes/{mailbox_id}/requests

{ "packet": h'opaque delivery-packet bytes' }
```

A contact request carries no `Authorization` header; a relay MUST ignore that
header on this path. The relay answers 409 if the mailbox already holds 7
requests. Otherwise it
appends the packet to the mailbox log (§2.3) as an item with `request: true`
and `expires_at` 7 days (604800000) after `accepted_at`, and returns `{}`. A
request counts until it expires or the owner releases it, which deletes it
from the log:

```text
POST /v0/mailboxes/{mailbox_id}/requests/release
Authorization: qxp <owner_cap>

{ "position": uint }
```

Releasing a position that holds no request changes nothing. A relay with
pushes (§6) pushes for a request.

A request's event is a `peer-hello` (§3.1) without `secret`, in the direct
conversation of the two profiles. The sender acts as an initiator (§3.1):
it stores the recipient as a peer with the destination it knows, its name
if known, no `send_token`, and `updated_at` 0, syncs that record (§5.2),
registers its `peer_token` for the recipient, and then posts the request.
If the inbox is full, it tells the user to try again later.

A device accepts a `peer-hello` without `secret` only from an item marked
`request`, and from such an item nothing else. Then, by the sender:

- a blocked peer: the device discards the request;
- a peer that is neither blocked nor removed: the device answers as in
  §3.1 (Accept);
- anyone else: the device asks the user. On accept, it stores the sender as
  a peer and answers as in §3.1 (Accept); on decline, it does nothing more.

In each case it then releases the request. The question is not synced: each
device may ask, and since tokens are derived, every accept ends in the same
peer records. A declined sender is not told; its peer record keeps no
`send_token` until its user removes it.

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
  "avatar": bytes?, "updated_at": uint, "settings": bytes?, "settings_at": uint? }

{ "type": "peer", "profile": h'profile_key', "relay": relay_destination?,
  "send_token": h'32 bytes'?, "name": text?, "bio": text?, "avatar": bytes?,
  "updated_at": uint, "blocked": bool, "blocked_at": uint,
  "removed": bool?, "removed_at": uint? }

{ "type": "invite", "invite": peer_invite, "consumed": bool, "consumed_by": h'profile_key'? }

{ "type": "group", "status": "pending" | "joined" | "left",
  "status_at": uint,
  "event": h'the owner's signed group-state event, as received' }

{ "type": "device", "id": h'32 bytes', "name": text?, "removed": bool?,
  "seen_at": uint, "updated_at": uint }
```

Each value carries its own date, and a record changes a stored value only if
that date is newer (§0.4); the date of the sync event itself does not matter:

- `self`: `updated_at` is when the user last changed it, except `settings`,
  dated by `settings_at` (0 or absent if never).
- `peer`, keyed by profile key: `relay`, `send_token`, `name`, `bio`, and
  `avatar` are the profile data, dated by `updated_at`, the `created_at` they came with
  (§3.1, §3.2). A record dated 0, for a peer that has not answered yet
  (§3.1, §3.4), still fills a stored peer that has no profile data.
  `blocked` is dated by `blocked_at`, when the user last
  changed it (0 if never), and `removed` by `removed_at` (absent means false
  and 0).
- `invite`, keyed by `secret`: the invitation never changes, and once
  `consumed` is true it stays true. `consumed_by` is the initiator that
  consumed it, present once a device knows it.
- `group`: the device verifies the owner's original event and applies it
  as if it had arrived from the owner (§5.3), except for relay work
  (registering or revoking tokens, sending `group-join`): the device that
  sent the record did it. `status` (§5.3) is dated by `status_at`.
- `device`, keyed by `id`: one of the profile's devices, so the user can
  see them and pick one (§5.5). `name` and `removed` are dated by
  `updated_at`, when the user last changed them; `seen_at`, when the device
  last ran, only moves forward.

`settings` holds the clients' preferences for the user's own devices, such
as a color; it is never sent to peers and the protocol does not read it. It
is one CBOR map with text keys, encoded as in §0.1; the newest `settings_at`
replaces it whole. Clients write a version key `"v"` with value `1`. A client
changing it MUST keep the keys it does not know and ignores a value it cannot
read. A client that cannot read the map, or whose version value is not 1,
ignores it and MUST NOT overwrite it with its own.

Removing a peer revokes the send token issued to it, as blocking does
(§2.2), and every device then treats it as no peer: it shows it nowhere
and ignores its direct messages. It stays a member of shared groups. A new
handshake with it (§3.1), dated at or after the removal, adds it again:
`removed` to false and `removed_at` to the handshake's date.

A device that gets 410 when sending to a peer marks it gone: its mailbox
was deleted (§2.5), so it is shown as a deleted account and sent nothing
more. Each device learns this from its own 410; it is not synced. A
`peer-hello`, `peer-accept`, or `profile-update` from the peer dated after
that (§3.1, §3.2) means it lives on elsewhere and clears the mark.

Device records are optional. A device that sends them picks a random
32-byte `id` once, sends its record when it first reads its mailbox and when
its user renames it; `seen_at` is when it last ran. Any device
may mark another `removed`, for one that is lost; a device that receives a
newer record marking itself removed while it still runs sends its record
again with `removed` false, dated one millisecond past the received
`updated_at` when that is later than its own clock. A device's own record
about itself wins a tie against another device's record about that device. A `name` obeys the `name` bound (§0.2).

Records of an unknown `type`, and malformed records, are ignored; the
other records still apply. Send tokens are derived (§2.2), so
records never carry tokens this profile issued.

A device MUST send a record whenever its user changes an item. A change
that comes from an event every device receives, such as a `profile-update`
or a `group-state`, needs no record. A new or recovered
device sends `device-sync-request` content (body `{}`) to the self
conversation after it first reads its mailbox; every other device that
receives it MUST answer with `device-sync` events holding all of its
records, split to stay within the bounds of §0.2.

### 5.3 Groups

A group ID is random. The group's conversation ID is derived from it, so
it never equals a direct or self conversation ID:

```text
conversation_id = SHA-256("qxp-group-v0" || group_id)
```

Its owner emits
`group-state`:

```js
{ "v": 0, "group_id": h'32 bytes', "owner": h'profile_key',
  "members": [{ "profile": h'profile_key', "relay": relay_destination?,
                "send_token": h'32 bytes'? }, ...],
  "name": text?, "avatar": group_avatar? }

group_avatar = { "id": h'32 bytes', "key": h'32 bytes', "url": origin,
                 "size": uint }
```

`avatar` is the group's picture: a sealed blob (§2.4) holding a JPEG or WebP
image of at most the `avatar` bound (§0.2, §3.2); only the owner sets it,
like `name`. The owner uploads the blob to its own relay before publishing the
state. Any device that holds the picture MAY upload it again to its own relay
to make it fetchable for another `max_ttl` (§2.4), and a receiver SHOULD fetch
it soon after the state arrives and keep it on the device.

Members are unique, sorted by profile key, and include the owner. The owner
MUST list only itself and profiles that are its peers. A member's `relay` and
`send_token` are that member's own destination and `group_token` for this
group; they are both present or both absent, and are used only to send
ordinary group content, never to change a peer record. `group-state` and
`group-join` are sent like direct events: to the recipient's relay with the
`send_token` from the sender's peer record for it (`self_token` for the
owner's own copy).

A recipient accepts a group-state, sent in the group's conversation, only
if its `sender` is the profile named `owner`, every member key is valid
(§0.3), and:

- for the first state the recipient accepts for this group: the owner is the
  recipient's own profile or a peer of the recipient, and the recipient is a
  member;
- for later states: `group_id` and `owner` are unchanged and the event's
  `created_at` is newer than the current state's (§0.4).

Each state is a full snapshot. If two of the owner's devices publish at nearly
the same time, the next state settles it. v0 has no owner transfer.

Nobody joins a group without agreeing. A member keeps a **status** for each
group: `pending` (the user has not decided), `joined`, or `left`. A group
learned from a first state starts as `pending` with date 0, and the client
asks the user. While the status is `pending` or `left`, the member registers
no `group_token`, sends no `group-join`, and discards the group's content, so
the other members cannot reach it. Accepting sets `joined`, and the member
joins as below. Declining or leaving sets `left`: the member revokes its
`group_token` and sends the owner `group-join` with body `{}`, and the owner
drops that member from its next state. The status is dated by when it was
set (§5.2).

A `joined` member that accepts a state listing it without the right `relay`
and `send_token` registers its `group_token` and sends the owner `group-join`
content in the group conversation, sent only to the owner:

```js
{ "relay": relay_destination, "send_token": h'32 bytes' }
```

The owner accepts `group-join` only from a member of its current state, and
includes the values in its next state.

A member that accepts a state no longer listing it revokes its
`group_token`, sets the status to `pending` dated by that state's
`created_at`, and keeps that state, so older states of the group are not
accepted again. If a later state lists the member again, the user is asked
again; blocking the owner stops this. The owner's own group is `joined`. The
owner cannot leave it, but can remove every other member.

The owner sends a new state to the union of the members of its previous state
and the new one, including itself. Ordinary group content is sent to every
member of the sender's current state that has a `relay` and `send_token`,
plus the sender itself, and is accepted only from a member of the receiver's
current state. Blocking acts on peer tokens only; to stop receiving a group's
content, leave the group.

### 5.4 Event kinds

| Kind | Conversation | Sent to |
|---|---|---|
| `text`, `reaction`, `edit`, `delete` | direct or group | the conversation's members, including self |
| `receipt` | direct or group | the author of the named message, and self |
| `typing` | direct or group | the conversation's other members only |
| `presence` | direct | the peer only |
| `profile-update` | direct | the peer only |
| `peer-hello`, `peer-accept` | direct | the other profile only |
| `group-state` | group | old and new members, including self |
| `group-join` | group | the group owner only |
| `device-sync`, `device-sync-request` | self | own profile only |
| `history-request`, `history-answer`, `history` | self | own profile only |

All of these kinds are required except `typing`, `presence`, and the
history kinds (§5.5). The `text` body is:

```js
{ "text": text, "reply_to": h'message_id'?, "file": file?, "forwarded": bool?,
  "location": location?, "gif": gif?, "contact": contact? }

file = { "url": text, "id": h'blob_id', "key": h'blob_key', "size": uint,
         "type": text, "name": text?, "width": uint?, "height": uint?,
         "duration": uint?, "voice": bool?, "thumb": bytes? }

location = { "lat": uint, "lon": uint, "accuracy": uint? }

gif = { "id": text, "width": uint?, "height": uint? }

contact = { "profile": h'profile_key', "relay": relay_destination, "name": text? }
```

`file` attaches one blob (§2.4); `text` is then its caption and may be
empty. Several files are sent as several messages.

- `url` is the relay origin that holds the blob, the sender's relay when it
  sent the message; `id` and `key` are `blob_id` and `blob_key`.
- `size` is the plaintext's length in bytes.
- `type` is the file's media type, such as `image/jpeg`, `video/mp4`, or
  `audio/webm`. It says how to show the file, but is not trusted (§7).
- `name` is the file's name; `width` and `height` are pixels and `duration`
  is milliseconds: hints for laying the file out before it is fetched.
- `voice: true` marks a recorded voice message; absent means false.
- `thumb` is a small preview, JPEG or WebP like `avatar` (§3.2).

A body whose `file` breaks these rules or the bounds of §0.2 is invalid.
An `edit` replaces only the caption.

`location` shares a place; `text` is then its caption and may be empty.
`lat` is the latitude plus 90 and `lon` the longitude plus 180 (WGS 84),
in millionths of a degree, so neither is negative (§0.1): at most 180000000
and 360000000. `accuracy` is how far off it may be, in meters, at most
20000000. A body with both `file` and `location`, or a value out of range,
is invalid.

`gif` shares an animation from GIPHY; `text` is then its caption and may be
empty. `id` is GIPHY's ID for it, 1 to 64 characters from `A`–`Z`, `a`–`z`,
and `0`–`9`; `width` and `height` are pixels, hints for laying it out. The
receiver fetches it from exactly
`https://media.giphy.com/media/{id}/200.mp4`, and a still picture of its
first frame, if wanted, from exactly
`https://media.giphy.com/media/{id}/100_s.gif`; never from an address the
sender chose (§7). A body with `gif` and `file` or `location`, or a bad `id`,
is invalid.

`contact` shares a profile, a **contact card**, so that the recipients can
add it with a contact request (§3.4); `text` is then its caption and may be
empty. A body with `contact` and `file`, `location`, or `gif`, or an invalid
`profile` (§0.3), is invalid.

`forwarded: true` marks a message passed on from another chat; absent means
false. It says nothing of where it came from or who wrote it. Forwarding a
file MAY reuse its `file` value, which works until the blob expires.

`reaction`, `edit`, and `delete` change an earlier message of the same
conversation, named by its `message_id`:

```js
{ "message": h'message_id', "emoji": text }   // reaction
{ "message": h'message_id', "text": text }    // edit
{ "message": h'message_id' }                  // delete
```

- A `reaction` may target any member's message. It replaces the sender's
  earlier reaction to that message; an empty `emoji` removes it.
- An `edit` or `delete` targets only the sender's own message, so the receiver
  looks it up by (sender, `message`). An edit replaces the text. A delete
  removes it for good; later edits and reactions to it are ignored.
- Of several reactions, or several edits, from one sender to one message, the
  one with the latest `created_at` wins.
- A change to a message the receiver does not have is ignored.

`receipt` tells the author of a message that the sender has it:

```js
{ "message": h'message_id', "read": bool }
```

It covers every message of that author in the conversation up to the named
one (by `created_at`), and says they are read when `read` is true, else only
delivered. A receiver keeps, per sender, the latest message covered as
delivered and as read; a receipt never moves either back. A receipt from the
receiver's own profile means it read them on another device. Sending
receipts is optional, and one receipt may cover many messages. Receipts
never cause a notification (see §6).

`typing` says the sender is typing in the conversation now. Its body is an
empty map, `{}`. It is sent at most every few seconds while typing, `quiet`
with a `ttl` of 30 seconds (30000). A receiver shows it for a few seconds or
until the sender's next `text`, and never stores it. It ignores one whose
`created_at` is more than 30 seconds before its own clock, and need not
remove repeats (§4): they do no harm. Sending it is optional; a client that
hides read receipts should not send it either.

`presence` says the sender came to the foreground or left it:

```js
{ "online": bool }
```

A device sends `online: true` to every peer when it comes to the
foreground and every 30 seconds while it stays there, `quiet` with a `ttl`
of one minute (60000), and `online: false` when it leaves, `quiet` with a
`ttl` of one day (86400000), so last seen outlives the heartbeats. A receiver
keeps, per peer, the newest by `created_at` (§0.4), and need not remove
repeats (§4). It shows the peer as online while the newest says `online` and is less than
1 minute old, else as last seen at that time. Any other event from the
peer moves that time forward to its `created_at` (§0.4), whatever its
kind or conversation. Sending it is optional; a
client that does not send it should not show others' either.

An event of a known kind in a conversation the table does not allow is
discarded. Unknown kinds are retained as unsupported or ignored without
invalidating later events.

### 5.5 Message history

A new device sees only what its relay still holds (§1.2). To get older
messages, the user asks one of the profile's other devices, picked from the
device records (§5.2), to send its history; that device's user confirms
first. All of this is optional.

The asking device sends to the self conversation:

```js
{ "to": h'device id', "from": h'device id', "since": uint }   // history-request
```

`to` is the device asked, `from` the asking one, and `since` the oldest
`created_at` wanted (0 for all). Every other device ignores the request. The
device asked keeps it, shows it to its user until answered, and drops it
once it is 7 days old. Its user's answer:

```js
{ "bytes": uint, "files": uint, "request": h'message_id', "accepted": bool }
```

`request` is the `history-request` event's `message_id`. Accepted, `bytes`
and `files` say how much will be uploaded and how many files that holds, so
the asking device can show progress; declined, both are 0. An accepted
device then uploads its history and sends:

```js
{ "parts": [part, ...], "request": h'message_id' }   // history

part = { "id": h'blob_id', "key": h'blob_key', "url": text, "size": uint }
```

Each part is a blob (§2.4) at `url`, the sending device's relay, whose
`size`-byte plaintext is:

```js
{ "messages": [entry, ...] }

entry = { "body": text_body, "sender": h'profile_key', "deleted": bool?,
          "edited_at": uint?, "reactions": [reaction, ...]?,
          "created_at": uint, "message_id": h'32 bytes',
          "received_at": uint, "conversation_id": h'32 bytes' }

reaction = { "at": uint, "emoji": text, "profile": h'profile_key' }
```

An entry is one `text` event (§5.4) as the sending device holds it now:
`body` with the latest edit applied (an empty `text` and no `file` if
deleted, and nothing attached), `edited_at` the `created_at` of that edit, and `reactions` the
latest non-empty reaction per profile with its `created_at`. `received_at`
is when it first reached one of the profile's devices. The sending device
includes every `text` message it holds with `created_at` at or after
`since`. For each `file` it still has, it uploads the blob again to its own
relay (§2.4) and sets `url` to that relay; other files keep theirs and may
be gone.

The asking device fetches the parts, rejects one whose plaintext is not
valid, and merges each entry by `(sender, message_id)`: an unknown message
is added with its `received_at` (capped at its own clock, §0.4); a known one
takes a newer `edited_at`, a delete, and per profile the newer reaction.
Entries are not new: they never notify and are not unread. It SHOULD fetch
their files soon, as their blobs expire like any other (§2.4).

## 6. Optional push and extensions

This section is optional for a first implementation. It explains how a relay
can wake a device without learning message content and without allowing a
blocked sender to trigger a notification.

Push is an optional relay extension. It is a content-free wake-up; it never
contains sender, conversation, message ID, or plaintext. The relay cannot see
an event kind, so senders mark every packet except `text` to another profile
`quiet` (§2.3): receipts, changes, typing, presence, sync, and self-copies never push. An active
`send_token` is required for every submission except a contact request
(§3.4), so revoking a contact's token stops its future direct packets and
their pushes; its content in a shared group still arrives (§5.3), and
packets already accepted stay in the log until they expire. No second push-specific token
exists.

A relay that sends pushes publishes its VAPID key (RFC 8292), an uncompressed
P-256 point; a relay without pushes answers 404:

```text
GET /v0/push-key

{ "key": h'65 bytes' }
```

Each device picks a random 32-byte `device_id`, whether it gets pushes or
not. It is independent of the `device` sync record's `id` (§5.2). A device that wants them registers its Web Push
subscription's endpoint (an https URL from the browser) on its mailbox:

```text
PUT /v0/mailboxes/{mailbox_id}/push
Authorization: qxp <owner_cap>

{ "device_id": h'32 random bytes', "provider": "webpush", "token": text }
```

Registering again with the same `device_id` replaces that device's endpoint;
a body with only `device_id` removes it. `provider` has one defined value,
`"webpush"`; a relay MUST answer 400 for any other value, and an extension
that adds one changes this section. The relay MAY refuse endpoints outside
known push services (400), and forgets a device whose push service answers
404 or 410.

For each accepted packet that is not `quiet`, the relay sends each
registered device an empty Web Push (RFC 8030) signed for that key, except:

- a device pushed within the last 30 seconds;
- every device, while any device of the mailbox is open: the user is
  reading there. A device is open while it has a read with its `device_id`
  in progress (§2.3), and for 5 seconds after one ends, the moment between
  long polls; a read ends when it is answered or its connection closes.

A device names itself in reads only while the user is at it: shown,
focused, and used within the last 2 minutes. When the user leaves, it ends
its read at once and reads on without `device`.

A device that gets a push shows a notification: browsers require one per
push. It MAY read its mailbox and show the new texts, decrypted on
the device, without processing them (the app does that when it runs),
leaving out those its own profile's receipts there mark as read (§5.4);
else it shows one without content.

QR/link formats, calls, backup, and device transfer are outside v0. An extension MAY
add event kinds or relay endpoints, but MUST NOT change v0 identity,
capabilities, event or packet formats, delivery, or authorization.

## 7. Security considerations

**What a relay sees.** Mailbox IDs, capability use, IP addresses, packet
sizes, timing, TTLs, the `quiet` flag, which items are contact requests, read
timing, blob sizes and fetches, and, with push, provider device tokens. The
`quiet` flag and TTLs (§2.3, §5.4) tell it texts to another profile, typing,
and presence apart from other packets. It cannot derive profiles, senders,
recipients, conversations, or plaintext from packets or blobs. Traffic analysis (guessing who talks to whom from
sizes and timing) is not a v0 goal.

**Capabilities are bearer secrets.** A leaked send token can add packets until
revoked; a leaked `owner_cap` can read the mailbox's (encrypted) packets and
manage its tokens. Derived tokens cannot be rotated: a peer's token is the
same until revoked. An invitation leaked before use lets its finder race the
intended peer; after a completed handshake the invitation token is revoked
(§3.1). An invitation also lets one new profile join the inviter's relay;
the operator can remove a mailbox that misuses this (§2.1).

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

**Anyone can post a contact request.** Whoever knows a destination can fill
its request inbox, holding up other requests for up to 7 days; it cannot
send anything else (§3.4). Destinations are shared with every peer and in
contact cards, so they are not secret.

**Blocking is observable.** A blocked sender's submissions get 401, so the
sender can tell that its token stopped working (though not why).

**Deletion is observable.** A mailbox deleted for inactivity answers 410 to
anyone who names it (§2.5), so whoever knows its ID, normally only its
owner's contacts, learns that it is gone.

**Inactivity loses messages.** A profile unused on all its devices for its
chosen period loses its mailbox with its messages and files; its contacts mark
it gone (§5.2). The recovery phrase restores its keys; it may re-create an
empty mailbox at the same relay, but not its contacts or old messages.

**Silent loss.** Packets expire after their TTL whether or not a device read
them, so a device offline longer than the TTL misses events without notice. It
SHOULD send `device-sync-request` when it has been offline longer than 7
days (§2.3), or the relay's `max_ttl` if known. The messages it missed come
back only if the user asks another device for its history (§5.5).

**History.** Whoever has the recovery phrase can ask a device for its
history (§5.5), so a device sends it only after its user confirms the
request, which names the asking device.

**Blobs.** A blob lives at the sender's relay, so that relay sees the IP
address of every device that fetches it, and when: it learns roughly how
many receive a file, though not who they are. Anyone who learns a `file`
value can read the file until the blob expires. The `type` comes from the
sender: a client shows a file inline only as an image, video, or audio type
it decodes safely, and MUST NOT open a received file as a web page, script,
or other active content in its own context.

**GIFs.** Showing a `gif` (§5.4) fetches it from GIPHY, which sees the
viewer's IP address and when it looked; searching sends GIPHY what the user
types. Because the receiver builds the address from the ID alone, a sender
cannot make it fetch anything else.

**Maps.** Showing a `location` (§5.4) loads map tiles from OpenStreetMap,
which sees the viewer's IP address, when it looked, and roughly where the
place is.

**Transcription.** A client MAY turn voice messages into text through a
speech-to-text server the user sets up. The client sends the audio there in
plaintext, so it is only as private as that server. Nothing about it goes on
the wire: a transcript stays on the device, and a recording turned into
text is sent as an ordinary text body.

**Groups trust the owner.** The owner decides membership and sees every
member's group token. A removed member still knows the other members' group
tokens and can still add packets to their mailboxes; their clients discard
that content. A sender whose group state is stale may send content to a member
that was just removed; that member can decrypt it but its clients discard it.

**Clocks.** Newer-wins rules use sender clocks. A device whose clock runs
behind can lose an update it should have won, and the next change settles it.
One that runs ahead is capped at the receiver's clock (§0.4), but keeps its
own changes against later ones from other devices until real time catches
up.

## 8. Test vectors

`test-vectors.json`, next to this document, is normative: a compliant v0
implementation MUST reproduce every value in it and MUST reject every input
under `must_reject`. Byte values are lowercase hex, and CBOR values are their
exact deterministic encoding (§0.1). Fixed inputs (seeds, secrets, IDs, the
HPKE ephemeral key, the blob key) are byte patterns such as `0001020304…` for
reproducibility; production MUST generate them randomly.

| Key | Covers |
|---|---|
| `origins` | which relay origins are valid (§2.1) |
| `profiles` | profile keys from a seed (§1.1) |
| `relay` | mailbox credentials, send tokens, a group's conversation ID, a provisioning record, and request and response bodies (§2.1–§2.5, §5.3, §6) |
| `direct_message` | event, signature, and delivery packets for two recipients (§4), and its body with `"reply_to": null`, read as without (§0.1) |
| `group` | group-state, join, and leave (§5.3) |
| `handshake` | invitation, its `invite_cap` and registration body, `peer-hello`, `peer-accept` (§2.1, §3.1) |
| `contact_request` | request and release paths and bodies, a read item marked `request`, a `peer-hello` without `secret`, and a `text` body with a `contact` (§2.3, §3.4, §5.4) |
| `profile_update` | `profile-update` body, also with an avatar (§3.2) |
| `blob` | blob encryption and ID, its upload path and response, `text` bodies with a `file`, one of them forwarded, one with a `location`, and one with a `gif` (§2.4, §5.4) |
| `message_changes` | `reaction`, `edit`, `delete`, `receipt`, `typing`, and `presence` bodies (§5.4) |
| `self_conversation` | self conversation ID (§5.2) |
| `device_sync` | `device-sync` records of each type, group status, a removed peer, a device record, and a malformed record that is skipped (§5.2, §5.3) |
| `history` | `history-request`, `history-answer` (accepted and declined), and `history` bodies, and a part's plaintext and blob with a file moved to another relay, an edit, a reaction, and a delete (§5.5) |
| `must_reject` | invalid profile keys (§0.3), signed events (§0.1, §0.3, §4), a packet opened with the wrong HPKE info (§4), tampered and truncated blobs (§2.4), a `peer-hello` with the wrong secret (§3.1), invalid event bodies by kind (§0.1, §0.2, §3.2, §5.3, §5.4), and invalid base64url (§2) |

The file also has a top-level `description` note; the table above lists its
vector groups.

The file is generated by `scripts/gen-test-vectors.py`, which first checks its
HPKE code against RFC 9180 §A.2.1, its Ed25519-to-X25519 conversion against
the converted private key, and every value it emits by reopening packets,
verifying signatures, and confirming that each `must_reject` input other
than `bodies` fails.
