# QXP Protocol — v0 draft

A minimal instant-messaging protocol for small circles. Identity is
`user@domain`, transport is HTTPS + WebSocket, end-to-end encryption is
MLS (RFC 9420), and servers are transient encrypted mailboxes that route,
filter push, and never see content.

v0 is **single-server**: an account talks only to accounts on its own
server.

Design rules, applied throughout:

1. **One way to do each thing.** One ciphersuite, one transport, one wire
   format, one auth scheme. No negotiation in v0.
2. **Server is a mailbox, not an archive.** Ciphertext is stored until
   delivered or expired, then deleted. Content lives on devices.
3. **Clients are dumb.** A client renders state and submits events. All
   protocol logic lives in the core library.
4. **Consent before contact.** No open inbox. First contact requires an
   invite; everything else requires an established group.
5. **Small enough to re-implement.** A second interoperable implementation
   must be feasible as a weeks-scale implementation.

Wire format: deterministic CBOR (RFC 8949). HTTP request/response bodies
use `Content-Type: application/cbor`; WebSocket frames are binary CBOR
items. Blobs travel raw over HTTP. Examples below use JSON-like diagnostic
notation for readability; protocol byte strings are CBOR `bstr`, not
base64 strings. Binary identifiers in URL paths, invite links, and push
payloads use lowercase hex. All sizes are bytes.

Deterministic CBOR profile: definite lengths only, shortest integer
encoding, map keys sorted by deterministic encoded byte order, no duplicate
map keys, and text-string map keys for named fields. Unknown map keys are
ignored unless a section says otherwise.

---

## 1. Identity

### 1.1 Addresses

```
address   = localpart "@" domain
localpart = 1*64( a-z / 0-9 / "." / "_" / "-" )
domain    = DNS hostname, ASCII/punycode, lowercase
```

Addresses have one canonical wire form: ASCII lowercase. Clients MAY
lowercase user input before submission, but every protocol field and route
parameter carries the canonical form only. The localpart allows no Unicode
or quoted-string syntax. The domain must equal `.well-known`
`address_domain`. Servers reject non-canonical addresses with
`400 invalid_address`.

### 1.2 Keys

| Key | Type | Role |
|-----|------|------|
| Account key | Ed25519 | Long-term identity. Signs device certificates. |
| Device key | Ed25519 | One per device/install. Creates server sessions, signs MLS leaf. |

**The account key is the identity; the address is the server-local
locator.** Verification, group membership and contact continuity bind to
the key.

- The account key is generated on first registration. Its seed is shown
  once as a BIP39 recovery phrase and is included in encrypted backups.
- A **device certificate** is a deterministic CBOR map:

  ```js
  {
    "v": 1,
    "account_key": h'...',
    "device_pubkey": h'...',
    "created_at": 1718000000000,
    "sig": h'...'
  }
  ```

  `created_at` is unix-ms. `sig` is Ed25519 using `account_key` over
  deterministic CBOR encoding of:

  ```js
  ["qxp-device-cert-v1", h'...', h'...', 1718000000000]
  // account_key, device_pubkey, created_at unix-ms
  ```

  `device_id` = first 16 bytes of SHA-256 over the 32-byte device public
  key, lowercase hex.
  Certificates carry no address — the address is a locator, not identity.
  Any surrounding `account_key` or `pubkey` field must match the certificate
  fields byte-for-byte.
- Submitting a device certificate also requires a device-key
  proof-of-possession signature over the auth transcript (§4.1).
  Certificate possession alone never registers a device or creates a
  session.
- **Sessions are server login state, not MLS identity.** A session is a
  bearer token, live sync connection, push registration, and optional TTL
  for one registered device. Device revocation kills all sessions for that
  device and prevents future sessions; session deletion only logs out.
- **Linking a device never moves the account key.** The new device
  generates its own device key and displays it as a QR; an existing device
  scans it, signs the device certificate with the account key, and the new
  device submits it. Full restore is different: the restored account key
  signs a fresh local device certificate, and the new device registers with
  `POST /devices`. A linked device cannot link further devices unless it
  was restored from the recovery phrase. There is no cross-signing graph —
  one root, flat device list.
- Sessions may be created with `session_ttl` (hours–days). Intended for
  browsers and other throwaway clients. A short session TTL limits bearer-token
  lifetime; removing a device key requires device revocation.
- Users verify each other by comparing account-key fingerprints
  (QR or short auth string). The wire fingerprint is lowercase hex
  SHA-256 over the 32-byte account public key. No key transparency
  infrastructure in v0; the target scale is people who can verify in
  person.

### 1.3 Server discovery

`GET https://<domain>/.well-known/qxp` →

```json
{
  "v": 0,
  "server": "https://qxp.example.org",
  "address_domain": "example.org"
}
```

Discovery is JSON with `Content-Type: application/json`; the CBOR wire
profile starts at `/v1`.

`address_domain` is the canonical domain part of user addresses (the API
may live on a subdomain); clients use it to build addresses during
onboarding. Registration, user lookup, and roster adds reject other domains
or non-canonical address strings. Cacheable; clients re-fetch on failure or
every 24h.

---

## 2. Encryption — MLS

- RFC 9420, ciphersuite pinned:
  `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519` (0x0001). No negotiation.
- Every conversation is an MLS group. 1:1 chat = group of two accounts.
- **Every group recipient device is a leaf.** Multi-device falls out of
  MLS; server sessions are only transport/auth state and are not MLS
  leaves.
- MLS credential = basic credential containing the account pubkey,
  `device_id`, and the device certificate. No address in the credential —
  receivers resolve key → address via the roster and verify the certificate
  chain against the account key.
- **KeyPackages**: each device publishes single-use KeyPackages to its home
  server (§4.6). Adding a member claims one KeyPackage per active target
  device. Adding a device leaf for an existing member claims one KeyPackage
  for each added device. Every `devices.add` has matching claims and
  Welcomes. The adding client verifies every claimed KeyPackage against
  the target account key and device certificate before using it; the server
  is not trusted for that binding.
- Servers never validate MLS cryptography. They route ciphertext and keep
  per-device mailboxes, nothing else.

### 2.1 Delivery Service role

Each group is **homed** on exactly one server — the creator's home server at
creation time. The homing server owns routing state and per-device
mailboxes. It does **not** own a total group order or validate MLS epochs.
Durable events carry a client-generated `event_id`; the server deduplicates
`(group, event_id)` while the event is retained and fans the ciphertext out
to recipient device mailboxes. Every event carries `base_commit`, the
commit head the sender built on. The server accepts an event only when
`base_commit` equals the group's current `commit_head`. For accepted
commits, it then sets `commit_head = event_id` in the same transaction.
This serializes membership-changing MLS commits without ordering normal
messages.

No replicated room state, no state resolution. If the homing server is
unavailable, the group cannot accept new submissions until it returns or
members clone/recreate the group.

---

## 3. Events

One primitive with two delivery classes:

| Class | Sequenced | Stored | Examples |
|-------|-----------|--------|----------|
| **durable** | no (`event_id`) | until delivered/expired | messages, reactions, edits, deletes, read markers, MLS commits |
| **ephemeral** | no | never | typing, live presence pings |

Both classes carry MLS-encrypted payloads — ephemerality is a routing
property, not a privacy downgrade.

### 3.1 Envelope (the part the server sees)

```js
{
  "group": h'...',             // 32-byte group id
  "event_id": h'...',          // durable only: 16 random bytes
  "kind": "app" | "commit",
  "base_commit": h'...' | null, // current commit head
  "roster": {                  // commits only, iff account membership changes
    "add":    [ { "key": h'...', "address": "bob@b.org" } ],
    "remove": [ h'...' ]
  },
  "devices": {                 // commits only, iff MLS leaf membership changes
    "add":    [ { "key": h'...', "device_id": "..." } ],
    "remove": [ { "key": h'...', "device_id": "..." } ]
  },
  "mls": h'...'                // MLSMessage
}
```

`event_id` is generated by the sending client once per durable event before
encryption and reused on retry. It is 128 bits of randomness and unique
within the group for all practical purposes. The server treats
`(group, event_id)` as the durable event identity. A retry with an
already-retained `event_id` returns the original accept result and does not
fan out again. `base_commit` is the last accepted commit `event_id` known
to the sender, or `null` if the group has never accepted a commit. The
server accepts any event only when `base_commit` equals the group's current
`commit_head`, so stale clients do not fan out ciphertext encrypted for old
membership.

Delivery class is defined only by endpoint: `/events` is durable;
`/ephemeral` is live-only. The envelope never carries an `ephemeral` flag.
`commit` is valid only on `/events`; `typing` content is valid only on
`/ephemeral`.

Structural validation is strict:

| Request | Required | Forbidden |
|---------|----------|-----------|
| durable app (`POST /events`, `kind=app`) | `event_id`, `base_commit` | `roster`, `devices`, `claims`, `welcomes` |
| commit (`POST /events`, `kind=commit`) | `event_id`, `base_commit` | none |
| ephemeral (`POST /ephemeral`, `kind=app`) | `base_commit` | `event_id`, `roster`, `devices`, `claims`, `welcomes` |

Malformed requests fail with `400 bad_request` before any state change.
`claims` and `welcomes` are request sidecars (§4.3), not envelope fields.
For commit requests, `claims` and `welcomes` are allowed only with
`devices.add`; `devices.add` requires both.
For group-scoped endpoints, the path group id and clear envelope `group`
MUST match; mismatch fails with `400 group_mismatch` before authorization,
claim/invite consumption, or fanout.

On sync delivery of a durable group event, the server adds `ts` (server
unix-ms) and `sender` (derived from the bearer token that submitted the
event). Clients sort displayed messages by `(ts, event_id)` and must not
interpret that as a consensus log.

**Membership has two layers.** The `roster` delta is account membership
(account key + address). The `devices` delta is group recipient devices
(account key + device_id). Both duplicate, in the clear, what the MLS
commit does cryptographically; clients verify the clear deltas match the
MLS commit and reject commits where they diverge. Membership is
server-visible metadata because routing requires it.

That — group, event_id, kind, base_commit, roster, devices, ts, sender —
is the complete metadata a server ever learns about a message.

`mls` is a CBOR byte string containing exactly one complete, TLS-serialized
RFC 9420 `MLSMessage`; it is not itself CBOR. The message uses MLS 1.0 and
has no trailing bytes. QXP uses MLS `PrivateMessage` for every in-group
message:

- For `kind = app`, it has MLS content type `application`. Its decrypted
  application data is exactly the deterministic CBOR map from §3.2.
- For `kind = commit`, it has MLS content type `commit`. The MLS `Commit`
  contains the membership changes and optional update path; there is no
  §3.2 QXP content map inside it.

MLS `PublicMessage`, standalone proposal, `Welcome`, `GroupInfo`, and
`KeyPackage` messages are invalid in an event envelope. A `Welcome` is a
separate `welcomes[].mls` sidecar (§4.3); KeyPackages use the endpoints in
§4.6. MLS `authenticated_data` is the empty byte string. Clients reject an
envelope whose `mls` message has the wrong wire format, content type,
protocol version, non-empty authenticated data, or trailing bytes. Servers
continue to treat `mls` as opaque and do not perform these checks.

Senders SHOULD configure MLS `PrivateMessage` padding with a 256-byte block
size. Padding occupies the MLS padding field; it is not appended to the
deterministic CBOR application data.

### 3.2 Content (the part only devices see)

Inside the MLS application message, one deterministic CBOR map.

Durable app content:

```js
{ "group": h'...', "event_id": h'...', "type": "...", ... }
```

Ephemeral content:

```js
{ "group": h'...', "type": "typing", ... }
```

For durable app content, `group` and `event_id` are mandatory and must
equal the clear envelope values. For ephemeral content, `group` is
mandatory, must equal the clear envelope value, and `event_id` is
forbidden. Clients reject decrypted content whose inner binding values
differ. This binds app content to the QXP event identity without requiring
MLS extension support, while keeping ephemeral events unnumbered.

| type | Fields | Notes |
|------|--------|-------|
| `text` | `body` | UTF-8; client-side markdown subset |
| `media` | `blob`, `mime`, `w`, `h`, `alt`, `body?` | images, GIFs, and videos, distinguished by MIME; `body` = caption |
| `file` | `blob`, `mime`, `name`, `size` | |
| `voice` | `blob`, `mime`, `duration`, `waveform?` | |
| `react` | `to` (`event_id`), `emoji`, `remove?` | |
| `edit` | `to`, `body` | own `text` messages only |
| `delete` | `to` | tombstone request, peers honor |
| `read` | `seen` (array of `event_id`) | read receipt; durable, **off by default**, and valid only in 1:1 groups when the sender enabled read receipts. Clients MUST NOT send `read` in multi-member groups. Clients SHOULD debounce enabled receipts: at most one `read` per 1:1 group per 2 s, carrying newly visible event ids. |
| `typing` | `active` | **ephemeral class only** |
| `profile` | `name`, `avatar?` (blob), `bio?` | sender's **per-group** profile; clients keep latest per `(group, sender)`. No global profile service and no server-side profile storage — profiles travel e2ee inside groups. |

`text`, `media`, `file` and `voice` additionally accept `re` (`event_id` —
this message replies to that one) and `fwd: true` (forwarded marker).

There is no wire `info`/system-message type. System lines are local UI
derived from verified protocol state: commits, device/account notices plus
their resulting commits, key changes, and local errors. User-authored
announcements use ordinary `text`.

Event refs are same-group `event_id` values. Unknown `type` must be
ignored (forward compatibility — the only extension point in the content
layer). Clients never ask the server to resolve an event ref; server-side
history does not exist.

Clients apply content actions only after validating them against the
server-stamped `sender`:

1. `edit` applies only if target exists, target type is `text`, and target
   sender equals action sender.
2. `delete` applies only if target exists and target sender equals action
   sender.
3. `react` with `remove: true` removes only a reaction by the same sender
   on the same target.
4. `profile` updates profile state for the stamped sender only.
5. `read` marks only the listed event ids as read by the stamped sender,
   and only in a 1:1 group with receipts enabled.

Invalid actions are ignored locally. The server never enforces these
content rules because it cannot read content.

Profiles are group-scoped presentation state. A user may appear with
different or stale name/avatar/bio in different groups. Clients MAY copy
the latest local profile into a newly created/shared group as a normal
`profile` event, but the protocol gives no global profile freshness
guarantee. Local contact names may override received profiles in UI.

Unknown refs degrade locally:

1. `re` renders as a reply to an unavailable message.
2. `react` is ignored if the target is unknown.
3. `edit` is ignored if the target is unknown.
4. `delete` creates a tombstone only if the target is known; otherwise it
   is ignored.
5. `read` ignores unknown event ids.

Unread state for multi-member groups is local to each device. The protocol
does not expose per-member group read state in v0.

### 3.3 Membership

Groups are egalitarian in v0: no admins, no posting policies, no channels.
All current members may post, add member accounts, remove member accounts,
add/remove device leaves, and leave. MLS cryptography remains
authoritative for whether the commit is valid; the server only checks
clear membership state and fans out the event.

A group has two server-visible sets:

1. **Account roster**: account keys allowed in the group, plus routing
   address.
2. **Device recipients**: device IDs that should receive group traffic.

`roster` mutates only the account roster. `devices` mutates only the
device recipient set. Adding/removing a device leaf for an existing member
uses a commit with `devices` and no `roster`. Adding/removing a member
account uses both: account-level `roster` delta plus matching device leaf
`devices` delta.

Authorization rules:

1. A durable or ephemeral event requires a sender account in the roster
   and sender device in the device recipient set.
2. A commit with `roster`, `devices`, or neither is allowed from any
   current group recipient device.
3. Server structural checks: `roster.add` keys must not be in the
   pre-commit roster; `roster.add` addresses must be canonical and match a
   visible registered account for the named account key; `roster.remove`
   keys must be in the pre-commit roster and must remove all recipient
   devices for that account. `devices.add` keys must be in the post-commit
   roster, name active non-revoked registered devices for that account,
   and name devices not already in the pre-commit recipient set.
   `devices.remove` keys must be in the pre-commit roster and name devices
   already in the pre-commit recipient set.
4. Clients verify the clear `roster`/`devices` deltas against the MLS
   commit. If they diverge, clients reject the commit locally and mark the
   group broken.

Clients maintain a local `commit_head` per group. It starts as `null` at
group creation, becomes the adding commit `event_id` when joining from a
Welcome, and advances to a commit's `event_id` only after that commit is
accepted by MLS locally. The next outgoing group event uses this value as
`base_commit`.

If a delivered commit cannot be processed by MLS, or its clear
`roster`/`devices` deltas do not match the processed MLS state, the group is
**broken** on that client. A broken group is read-only: the client stops
sending app events, commits, read receipts, and ephemerals for it. Recovery
is clone/recreate from the last locally valid state; v0 does not attempt
server rollback or commit repair.

Clients never submit `sender`. For every accepted durable or ephemeral
event, the server derives sender account/device from the bearer token and
stamps that identity onto the delivered frame. Clients verify the MLS
credential in the encrypted message matches the stamped sender; mismatch =
reject locally.

Admin/member roles are intentionally out of v0.

### 3.4 Attachments

`blob` field:

```js
{
  "url": "https://qxp.example.org/v1/blobs/<id>",
  "key": h'...',       // 32-byte key
  "nonce": h'...',     // 12-byte nonce
  "hash": h'...',      // SHA-256 of ciphertext
  "size": 123456
}
```

- Content encrypted client-side with AES-256-GCM, uploaded to the
  **sender's** home server, fetched by recipients via plain
  authenticated-by-capability GET (the unguessable id is the capability;
  the `hash` check defeats substitution). URLs are absolute.
- Blob storage is a transport cache, not durable attachment storage.
  Retention is an independent blob TTL because the server cannot read which
  encrypted events reference which blobs. Default TTL is 30 days; servers
  MAY use a shorter TTL, reported as `expires_at` in the upload response.
  Account deletion does not delete blob bytes early; blobs survive until
  TTL so recipients do not lose attachment fetches before the advertised
  expiry. Saved/bookmarked messages do not extend server blob lifetime.
  Clients that want durable access must download and cache locally.
- Forwarding or re-sending an attachment uploads a new blob with a new
  URL/key/nonce/hash; clients MUST NOT assume the original blob URL still
  exists. Expired blob = attachment unavailable unless already cached
  locally. Max blob size: server-declared, ≥ 100 MiB suggested.

---

## 4. Client–server API

Base: `<server>/v1`. Authenticated endpoints use
`Authorization: Bearer <session token>`. Exceptions are `POST /register`,
`POST /login`, unauthenticated `POST /devices`, and bearer-free
`GET /blobs/{id}`. TLS mandatory everywhere.

### 4.1 Registration, login, devices & sessions

```
POST /v1/register   { "registration_token": "<token>",
                      "address": "alice@example.org",
                      "account_key": h'...',
                      "device": {pubkey: h'...', cert: { ... }, name: "..."},
                      "ts": 1718000000000,
                      "nonce": h'...',       // 16 random bytes
                      "sig": h'...',         // device-key signature
                      "session_ttl"?: 86400,
                      "bot": false }
                  → { "session": "<session_id>", "token": "<bearer>" }
```

Registration is **invite-only**. Registration tokens are minted
out-of-band by the server operator; there is no in-protocol way to obtain
one. Open signup is out of scope.
Registration tokens are server admission only. Contact invites (§4.9) never
create accounts and never authorize registration.

Registration tokens are random bearer secrets and appear only in the
request body. They are single-use, default to 7 days, and max at 30 days.
The server consumes a registration token atomically only when registration
succeeds; failed registration attempts do not burn it. Used, expired,
revoked, unknown, or malformed tokens return
`403 invalid_registration_token`.

`address` must be canonical (§1.1), unused, and under this server's
`address_domain`; otherwise registration returns `400 invalid_address` or
`409 address_taken`. `device.cert.account_key` must equal `account_key`,
`device.cert.device_pubkey` must equal `device.pubkey`, and the
certificate signature must verify before the auth transcript is accepted.

```
POST /v1/login      { "device_id": "...", "ts": 1718000000000,
                      "nonce": h'...',
                      "sig": h'...',
                      "session_ttl"?: 86400 }
                  → { "session": "<session_id>", "token": "<bearer>" }
```

`ts` within ±300s. Session tokens are opaque and revocable.
`session_ttl` is optional seconds; absent means server default, bounded by
server policy. Expired sessions are deleted and their bearer tokens stop
working. Any authenticated request updates the session's `last_active` and
the device's `last_active`. Sessions do not own mailboxes, cursors,
KeyPackages, or MLS leaves; those remain device state. `POST /login`
creates a new session only for an already registered device id. It does not
register a fresh device after recovery; use unauthenticated `POST /devices`
for that.

All unauthenticated session-creating endpoints (`/register`, `/login`, and
unauthenticated `/devices`) use the same signed auth transcript. The
signature input is deterministic CBOR encoding of this array:

```js
[
  "qxp-auth-v1",
  "<origin>",
  "<METHOD>",
  "<path>",
  h'...',              // SHA-256 of deterministic CBOR request body without sig
  1718000000000,       // ts, unix-ms
  h'...'               // nonce, 16 random bytes
]
```

`origin` is the canonical scheme/host/port of the API origin. `method` is
uppercase HTTP method. `path` excludes query. The request body without
`sig` is deterministically encoded before hashing.

For replay protection, after a signature validates the server records
`(device_id, nonce)` for at least 10 minutes before issuing any session.
For `/register` and `/devices`, `device_id` is derived from the submitted
device pubkey. Reusing the same pair returns `409 replay`. Invalid
signatures return `401 invalid_signature`.
For `/login`, the server looks up the stored device pubkey by `device_id`;
unknown or revoked devices return `403 device_revoked`. Otherwise the
server verifies the auth transcript signature under the stored device
pubkey, then records the nonce before issuing the session. Invalid
signatures return `401 invalid_signature`.

```
GET    /v1/devices                 → { "devices": [{device_id, name, revoked, last_active}] }
POST   /v1/devices                 { "account_key": h'...',
                                      "device": {pubkey: h'...', cert: { ... }, name: "..."},
                                      "ts": 1718000000000,
                                      "nonce": h'...',
                                      "sig": h'...',
                                      "session_ttl"?: 86400 }
                                   → { "session": "<session_id>",
                                       "token": "<bearer>" }
GET    /v1/sessions                → { "sessions": [
                                         { "session": "<session_id>",
                                           "device_id": "...",
                                           "current": true|false,
                                           "created_at": 1718000000000,
                                           "last_active": 1718000000000,
                                           "expires_at"?: 1718086400000 }
                                      ] }
DELETE /v1/sessions/{id}           → 204
DELETE /v1/devices/{id}            → 204   (revoke own device)
POST   /v1/devices/{id}/delete     { "ts": 1718000000000,
                                      "nonce": h'...',
                                      "sig": h'...' } → 204
```

`GET /devices` and `GET /sessions` return only rows for the authenticated
account. `GET /devices` may include revoked own devices while retained for
management/audit; it never lists other accounts' devices.

`POST /devices` registers a fresh device key for an existing account and
creates its first session. It is used by both device-link and full-restore
flows. In the link flow, an existing device signed the certificate
out-of-band. In the full-restore flow, the restored account key signs a
fresh local device certificate. Either way, the new device submits the
certificate and proves device-key possession by signing the auth
transcript. `ts` uses the same ±300s window as login. A newly registered
device is not automatically in existing MLS groups. Full restore registers
the account identity and lets the device upload KeyPackages, but it does
not self-rejoin old groups: until an existing group recipient device adds
it with a `devices.add` commit plus matching Welcome sidecar (§4.3), the
restored device has only local backup history and no live group access.
Full-restore re-add is user-mediated: another current group recipient must
add the restored device. v0 has no automatic "new device available" notice.

Device-link local transfer is outside `/v1`. The canonical payloads are
deterministic CBOR; URI/QR text forms use the same field names and encode
binary fields as lowercase hex. The new device presents:

```js
{
  "v": 1,
  "server": "https://qxp.example.org",
  "device_pubkey": h'...',
  "name"?: "..."
}
```

An existing device MUST verify `server` equals its account server, ask for
local user confirmation, sign the device certificate, and return:

```js
{
  "v": 1,
  "account_key": h'...',
  "device": {pubkey: h'...', cert: { ... }, name: "..."}
}
```

The new device submits that `device` unchanged to `POST /devices`.

If the account key is unknown/deleted, return `404 not_found`. If the
device id already exists, return
`409 device_exists`; if it was revoked, return `403 device_revoked`. The
submitted certificate must match `account_key`/`device.pubkey` and verify
under `account_key`.

`DELETE /sessions/{id}` deletes a session in the authenticated account:
bearer token invalidated, live sync closed, push registration removed.
Unknown or non-owned sessions return `404 not_found`. Session deletion does
not remove device identity, mailbox, KeyPackages, or MLS leaves; the device
can create a new session with `POST /login` unless revoked.

`DELETE /devices/{id}` revokes the authenticated device itself: `{id}` must
equal the session's device id, otherwise `403 account_key_required`.
`POST /devices/{id}/delete` revokes another device in the same account and
requires bearer auth plus an account-key signature. Unknown or non-owned
device ids return `404 not_found`.

The other-device deletion signature input is deterministic CBOR encoding
of this array:

```js
[
  "qxp-device-delete-v1",
  "<origin>",
  "POST",
  "/v1/devices/{id}/delete",
  h'...',              // account_key
  "...",               // device_id
  1718000000000,       // ts, unix-ms
  h'...'               // nonce, 16 random bytes
]
```

`ts` is accepted within ±300s. The server records
`(account_key, "device_delete", nonce)` for at least 10 minutes and
rejects reuse with `409 replay`.
Missing or invalid account-key proof returns `403 account_key_required`.

Device revocation is permanent for that device key: all sessions are
invalidated, live sync closed, push registrations removed, queue dropped,
and KeyPackages deleted. The revoked device id cannot create new sessions;
use a fresh linked device key to return. Group recipient entries for that
device become stale: they are no longer deliverable because the device is
revoked, but they remain in group state until a `devices.remove` commit
removes the MLS leaf. The server sends notices to the account's groups
prompting those MLS removes — same effects as idle eviction (§4.4).

```
POST /v1/account/delete   { "ts": 1718000000000,
                            "nonce": h'...',
                            "sig": h'...' } → 204
```

Account deletion requires normal bearer auth plus an account-key signature.
The signature input is deterministic CBOR encoding of this array:

```js
[
  "qxp-account-delete-v1",
  "<origin>",
  "POST",
  "/v1/account/delete",
  h'...',              // account_key
  1718000000000,       // ts, unix-ms
  h'...'               // nonce, 16 random bytes
]
```

`ts` is accepted within ±300s. The server records
`(account_key, "account_delete", nonce)` for at least 10 minutes and
rejects reuse with `409 replay`.
Missing or invalid account-key proof returns `403 account_key_required`.

Deletes the account: sessions, devices, mailboxes, KeyPackages, push
registrations, mutes, invites, and pending claims. Blob bytes are not
deleted early; they survive until their normal TTL. Group roster/device
entries for that account become stale until a member commit removes them.
The account's groups receive a final `notice` before the user's rows go.
Irreversible. Linked devices that do not hold the account key cannot
perform account deletion; they can still delete their current session with
`DELETE /sessions/{id}` or revoke their own device with
`DELETE /devices/{id}`.

### 4.2 Sync — the one socket

```
GET /v1/sync?cursor=<n>        (WebSocket upgrade)
```

- Server → client: every durable frame for the authenticated session's
  device, starting after the server-stored device cursor (a device-scoped
  monotonic position assigned by the server):
  Welcome sidecars addressed to the device, and group events for groups
  where this device is in the recipient set. Group events carry `event_id`,
  `ts`, and server-stamped `sender`; they include events submitted by this
  same device. Then live tail, with ephemerals interleaved.
- Client → server: `{"ack": <cursor>}` — at-least-once delivery. A client
  MUST ack only after durably writing all frames up to that cursor to its
  local store. Decrypt/apply may happen later; after crash, the client
  replays locally stored raw frames. Clients dedup group events by
  `(group, event_id)`, Welcome sidecars by `(group, event_id, device_id)`,
  and notices by `notice_id`.
- Server → client, interleaved: **notices** — cleartext advisory frames
  authored by the server (it cannot encrypt), e.g. "device Y for member X
  is gone, remove that MLS leaf" or "member X is deviceless, remove their
  stale MLS leaves". Notices prompt client action; state changes always
  come from verified events, never from notices.
- Clients apply durable state changes **only** from `/sync`. POST responses
  are submission results, not authoritative local state.
- Reconnect is server-authoritative. The `cursor` query parameter is the
  client's view of the last acked cursor and must equal the server-stored
  device cursor. If it differs, the server closes sync with
  `409 cursor_conflict` and sends no frames; clients must not skip ahead.
  A restored server MAY perform the cursor-forward repair described in
  §5.2 before applying this check.
  On each accepted sync connection, the server tracks `sent_high_water`.
  It accepts an ack only when `stored_cursor < ack <= sent_high_water`;
  otherwise it closes sync with `400 bad_ack` and does not advance stored
  cursor. This socket is the only stateful connection in the protocol.
- There is at most one live sync socket per device. Opening `/sync` for a
  device replaces any existing sync socket for that device; the old socket
  is closed with `409 sync_replaced` and must not advance the device cursor
  after replacement. This keeps the device-scoped mailbox cursor safe even
  when multiple sessions exist for the same device.
- A device is online while it has an open sync socket. Closing the socket
  makes the device offline but does not delete any session.

Durable group event frame:

```js
{
  "t": "event",
  "cursor": 123,
  "group": h'...',
  "event_id": h'...',
  "ts": 1718000000000,
  "sender": { "key": h'...', "device_id": "..." },
  "kind": "app" | "commit",
  "base_commit": h'...' | null,
  "roster": { "...": "..." },
  "devices": { "...": "..." },
  "mls": h'...'
}
```

Ephemeral frames use the same `sender` shape and include `base_commit`.
They omit `cursor`, `event_id`, and `ts`.

Welcome sidecar frame:

```js
{
  "t": "welcome",
  "cursor": 124,
  "group": h'...',
  "event_id": h'...',          // commit that added this device
  "base_commit": h'...' | null,
  "device_id": "...",          // recipient device
  "mls": h'...',
  "roster": [ { "key": h'...', "address": "alice@example.org" } ],
  "devices": [ { "key": h'...', "device_id": "..." } ]
}
```

`base_commit` equals the accepted commit envelope's `base_commit`. After
joining from the Welcome, the client records `event_id` as the group's
current `commit_head`.

Notice frame:

```js
{
  "t": "notice",
  "cursor": 125,
  "notice_id": h'...',          // 16 random bytes
  "group": h'...',
  "type": "device_revoked" | "member_deviceless" | "account_deleted",
  "key": h'...',                // affected account key
  "device_id": "..."            // present only for device_revoked
}
```

Notices are durable sync frames with the same cursor, ack, dedup, and
30-day mailbox retention rules as events and Welcomes. They are queued to
remaining non-revoked recipient devices in the affected group. They are
advisory only: clients may use them to start an MLS cleanup commit, but
clients render durable membership state only from the resulting verified
commit.

### 4.3 Groups & events

```
POST /v1/groups                      { "group": h'...' } → 201  (homed here)
POST /v1/groups/{id}/events          { "event": envelope (§3.1),
                                        "claims"?: [
                                          { "key": h'...',
                                            "claim_id": "<claim_id>" }
                                        ],
                                        "welcomes": [
                                          { "key": h'...',
                                            "device_id": "...",
                                            "kp_hash": h'...',
                                            "mls": h'...' }
                                        ] } → { "event_id": h'...',
                                               "ts": 1718000000000,
                                               "duplicate": false }
POST /v1/groups/{id}/ephemeral       envelope → 204
```

`POST /groups` bootstraps the group routing state from the authenticated
account/device. The client first generates a 32-byte random `group`, uses
that id when creating the initial MLS group for exactly this device, then
submits `{group}`. Server creates account roster = `{sender account}` and
device recipients = `{sender device}`, with `commit_head = null`. Duplicate
group id returns `409 group_exists`. The creator's other devices are not
auto-added; they join later through the normal `devices.add` +
Welcome-sidecar flow.

For durable `POST /events`, duplicate detection happens before current-head
validation. A retained duplicate `(group, event_id)` returns the original
accept result with `duplicate: true` and does not check the current
`commit_head` or fan out again. A new event id is accepted only if the
envelope matches the server's current routing view (§2.1), including
`{id} == event.group` and `base_commit == commit_head`. `welcomes` is empty
except for commits with `devices.add`. If `base_commit` does not equal the
group's current `commit_head`, the server returns `409 commit_conflict` and
stores nothing. When a commit is accepted, the server sets
`commit_head = event_id` in the same transaction.
For commits with `devices.add`, the request must include claims covering
exactly the added devices and exactly one Welcome sidecar per added device,
matching `(key, device_id, kp_hash)` from the claim, or the server
rejects the whole request with `400 welcome_mismatch` or
`400 claim_mismatch`. The server does not parse or validate MLS Welcome
cryptography; recipient clients do that.

Every `devices.add` requires a pending KeyPackage claim (§4.6). The sender
must include one `{key, claim_id}` per account appearing in `devices.add`;
the pending claim's target account must equal `key`, and that claim covers
exactly the device ids being added for that account. A claim records the
consent path: self, an existing shared group with that account, or an
unexpired invite token issued by that account. An invite-based claim is
valid only for a commit that also adds the target account via `roster.add`.
A `roster.add` commit must add all currently active target devices. A
device-only add must target an account already in the pre-commit roster. If
the target account/device is absent, not visible, or the claim is
unknown/not owned, the server returns `404 not_found` so existence and lack
of consent look the same. If the claim is expired, used, or stale, the
server returns `409 claim_stale`; clients restart the add flow. Staleness
depends on commit shape: for `roster.add`, stale means the target account's
active, non-revoked device set differs from the claim; for device-only
`devices.add`, stale means any named target device is now revoked/inactive
or its claimed KeyPackage no longer matches the pending claim. Unrelated
target-device changes do not stale a device-only add. If the claim
target/devices do not match `roster.add`, `devices.add`, and Welcome
sidecars, the server returns `400 claim_mismatch`.

Acceptance is one transaction: store the event; for commits, update
account/device membership, queue the commit to the pre-commit device
recipient set, and queue Welcome sidecars to the added devices; for
durable app events, queue to the current device recipient set. For every
`devices.add`, consume each matching `claim_id` in that same transaction;
if a claim was invite-based, consume the invite too. A `devices.add` is
never activated unless its claim is consumed and Welcome is queued in the
same transaction.

A lost POST response is handled by reusing the same `event_id`. If the
server already accepted it, the retry returns `duplicate: true`. On
`409 commit_conflict`, clients sync, rebuild on the latest local group
state, and resubmit if still valid. Durable retries use a fresh `event_id`
unless retrying a lost accepted response. If the server returns
`429 rate_limited`, no durable event was stored and no claim/invite was
consumed; clients retry only after backoff and never in a tight loop.

Durable `app` events are queued to the current device recipient set.
Commit events are queued to the pre-commit device recipient set, including
removed device leaves and the submitting device. Ephemeral events are
relayed live to current device recipients only when
`base_commit == commit_head`; otherwise the server returns
`409 commit_conflict`. Accepted ephemerals carry server-stamped `sender`.
Welcome sidecars are queued to added device leaves outside any group
mailbox; those devices receive the Welcome, including the accepted commit
`event_id`, before any later group event for that group.

A missing device/member is reported via a server **notice** on the sync
stream — cleartext and advisory, because servers cannot author encrypted
events — so a member client issues the MLS cleanup commit. If only one
device is gone, the notice type is `device_revoked` and the commit carries
`devices.remove`. If the account has no devices left but still exists, the
notice type is `member_deviceless` and the commit carries only
`devices.remove` for all remaining stale leaves; the account stays in the
roster so a restored device can later be added with device-only
`devices.add`. If the account is deleted, the notice type is
`account_deleted` and the commit carries `roster.remove` plus
`devices.remove` for all remaining stale leaves.
Clients render the resulting state change from the commit, never from the
notice.

### 4.4 Mailbox semantics

- The server keeps, per device, an undelivered durable-frame queue.
- A durable frame is removed from a device mailbox only when that device's
  stored ack cursor reaches/passes the frame cursor, or after **30 days**,
  whichever is first.
- Durable payload rows for events, Welcomes, and notices may be deleted
  only after all target device mailboxes have released their frame refs, or
  after 30 days. Event-id dedup for `(group, event_id)` lasts while the
  event row is retained.
- A device with no session activity for **30 days** is evicted/revoked at
  the same horizon as mailbox expiry: its sessions are deleted, its queue
  is dropped, its KeyPackages are deleted, and a `notice` is sent to its
  groups prompting an MLS device-leaf remove. Session TTL expiry alone is
  only logout; it does not revoke the device.

### 4.5 Push

```
PUT    /v1/push        { "provider": "apns"|"fcm", "token": "..." }
DELETE /v1/push
GET    /v1/mutes       → { "groups": [ { "group": "<id>",
                                         "until": 1718003600000|null } ] }
PUT    /v1/mutes/{group}    { "until": 1718003600000|null } → 204
DELETE /v1/mutes/{group}    → 204
```

- Mutes are **account-level** (one list, filters push to every device) and
  updated per group to avoid cross-device lost updates. `until: null` =
  forever. `DELETE` unmutes that group. Same-group concurrent writes are
  last-write-wins. Unknown or non-member groups return `404 not_found`.
- **Expiry is lazy**: a group is muted iff an entry exists and
  (`until` is null or `now < until`) — evaluated at push-decision time.
  No expiry jobs, no client re-PUT at wake-up; timed mutes work even if
  every device is offline when the timer ends. Expired entries are
  garbage-collected on later mute reads/writes.
- On a durable event for a recipient device with no live sync socket: for
  each push-registered session on that device, if the group is not muted,
  the server pushes `{group, event_id}` directly to APNs/FCM, encoded as
  lowercase hex strings because platform push payloads are text. Push
  credentials (APNs key, FCM key) live in server config; absent = no push,
  clients still sync normally. Payload never contains content; the
  client/NSE fetches and decrypts.
- Push registration is per authenticated session. `PUT /push` replaces only
  the current session's registration; `DELETE /push` removes only the
  current session's registration. `provider` selects the push network for
  the token: `apns` for Apple Push Notification service, `fcm` for Firebase
  Cloud Messaging. Unsupported providers return `400 invalid_push_provider`.
  Session deletion removes that session's push registration; device
  revocation/account deletion remove all affected push registrations.
- Muted groups send **nothing** — server-side filtering is a first-class
  feature, not a client workaround. Other sessions/devices learn mute state
  via `GET /mutes`; clients SHOULD fetch it on sync connect and when
  foregrounding or opening notification settings. Live sync does not push
  mute changes. Mid-session cross-device UI staleness is accepted; the
  server's push decision is authoritative.
- Known limit: servers cannot see mentions, so muted groups are fully
  silent until next sync.

### 4.6 KeyPackages & users

```
POST /v1/keypackages               { "packages": [h'...', ...] }
                                  → { "accepted": 10,
                                      "duplicates": 0,
                                      "pool_remaining": 90 }
POST /v1/users/{address}/keypackages/claim
                                  { "invite"?: "<token>",
                                    "devices"?: ["..."] }
                                   → { "claim_id": "<claim_id>",
                                       "expires_at": 1718000600000,
                                       "packages": [
                                         { "device_id": "...",
                                           "pubkey": h'...',
                                           "cert": { ... },
                                           "kp_hash": h'...',
                                           "mls": h'...' }
                                      ] }   (one per selected device)
                                   → 409 keypackages_exhausted if any device's
                                     pool is empty — adder retries later; no
                                     last-resort reusable package in v0
GET  /v1/users/{address}/keys
                                   → { "account_key": h'...', "bot": false,
                                       "devices": [{device_id, pubkey, cert}] }
POST /v1/users/{address}/keys/lookup
                                  { "invite": "<token>" }
                                   → { "account_key": h'...', "bot": false,
                                       "devices": [{device_id, pubkey, cert}] }
GET  /v1/users/{address}/last-seen → { "last_seen": 1718000000000 }  (consent-gated, rounded)
PUT  /v1/last-seen                 { "visible": true|false }
```

KeyPackage upload appends to the authenticated device's own pool only.
There is no request field for target device id; the server derives
`device_id` from bearer auth and stores `{device_id, kp_hash, mls,
created_at}`. Server does not parse MLS. `kp_hash` is
`SHA-256(KeyPackage)` as a 32-byte `bstr`. Duplicate `kp_hash` for the
same device is ignored and counted as `duplicates`. Each device pool is
capped at 100 unclaimed packages; a request that would exceed the cap is
rejected with
`409 keypackage_pool_full` and stores nothing. Clients SHOULD replenish
their own pool before it becomes empty.

User lookup is consent-gated. `GET /keys` returns key/device data only for
the requester's own account or a target sharing ≥1 group with the
requester. Invite-gated lookup uses `POST /keys/lookup` with the invite in
the request body; invite tokens MUST NOT appear in API request URLs.
KeyPackage claim uses the same gate; self-claim is allowed and is how an
existing device gets KeyPackages for newly linked own devices. `devices` is
an optional non-empty list of target device ids. If omitted, the claim
targets all active, non-revoked devices for the target account. If present,
the claim targets exactly those active devices; this is used for adding
device leaves for existing members. Claim is destructive, so claim
rate-limits are checked before any package is consumed. Servers SHOULD
limit by requester account/device plus target account, and by invite token
when an invite is used. A limited claim returns `429 rate_limited` and
consumes nothing. Returned KeyPackages are consumed atomically by the claim
response. The server also creates a short-lived pending claim, default 10
minutes, binding
`claim_id` to requester account/device, target account, target device ids,
claimed KeyPackage ids/hashes, and the consent path. For each target
device, claim consumes the oldest unclaimed package in that device's pool.
If any target device pool is empty, the whole claim returns
`409 keypackages_exhausted` and consumes nothing.
For omitted `devices`, the pending claim remembers that it was an
all-active-device claim; the matching `roster.add` becomes stale if the
target's active device set changes before the commit is accepted. For
explicit `devices`, the pending claim is exact-target; unrelated later
device adds/removes do not stale it.
Clients include the `claim_id` in the matching `devices.add` `POST /events`
(§4.3). If the response is lost, the client restarts the add flow and may
consume another set. Clients SHOULD claim only when ready to immediately
submit the add commit. A successful invite-based claim does **not** consume
the invite; the matching accepted first group add consumes the pending
claim and invite atomically. If the target is absent or not visible to the
requester, `/keys`, `/keys/lookup`, and `/keypackages/claim` return
`404 not_found`.

Clients MUST verify claimed KeyPackages before building the MLS add commit:

1. `SHA-256(KeyPackage)` equals returned `kp_hash`.
2. The KeyPackage signature verifies under the leaf signature key.
3. The MLS credential account key equals the expected target account key.
   The expected key comes from existing group roster, verified contact
   state, or the invite/account-key fingerprint plus consent-gated key
   lookup.
4. The MLS credential `device_id` equals the returned `device_id`.
5. The credential device certificate is signed by the target account key
   and certifies the same device public key used as the MLS leaf signature
   key.
6. The credential device id, pubkey, and cert match the returned package
   entry. If the client also has a same-flow `/keys` or `/keys/lookup`
   device list, they must match that list too.

If any check fails, the client discards the claim, does not send the add
commit, and surfaces a local cannot-encrypt/key-mismatch error. Server-side
claim binding (§4.3) is a routing and freshness check, not a substitute for
client MLS credential validation.

`last-seen` is server-stamped; clients never submit timestamps.
`PUT /last-seen` changes only the visibility flag. If `visible=true`, the
server updates the account's `last_seen` when any device has an
authenticated sync connection or submits a durable/ephemeral event. The
stored value is rounded down to the nearest minute before being returned.
If `visible=false`, the server stops externally exposing `last_seen`;
`GET /last-seen` returns `404 not_found` even if an old value exists.

`last-seen` answers only for requesters sharing ≥1 group with the target,
and only if the target opted in. If the target is absent, not shared, or
not opted in, it returns `404 not_found`.

### 4.7 Bots

A bot is an ordinary account: same registration, MLS devices, and consent
rules. There is no bot-specific API or webhook side channel. The protocol
adds only:

1. **A flag.** `"bot": true` at registration, echoed by consent-gated user
   key lookup. Clients render the badge and never show a bot in "last seen"
   UX.
2. **Headless onboarding.** Registration and login are plain API calls. A
   new bot needs a server-issued registration token; a contact invite only
   authorizes first contact after the bot account exists.
3. **Command convention.** A `text` body starting with `/` is a command;
   clients render `/cmd` in messages as tappable, pre-filling the composer.
   No command-registry protocol in v0.

All other bot behavior uses normal account rules. Bots can reach users
only via invite or group membership, and MLS is handled by qxp-core.

### 4.8 Blobs

```
POST /v1/blobs        raw bytes (Content-Type: application/octet-stream)
                      → { "id": "<unguessable>",
                          "url": "https://.../v1/blobs/<id>",
                          "expires_at": 1720592000000 }
GET  /v1/blobs/{id}   → raw bytes   (no auth — the id is the capability)
413 over server-declared max size; expired blobs: 404.
```

Blob fetch is bearer-token-free. The unguessable id is a
capability to encrypted bytes only; possession of the URL may reveal size
and timing metadata but not plaintext. Server retention is best-effort
transport caching, not archive semantics (§3.4). Clients SHOULD upload
blobs shortly before sending the referencing event; orphan uploads expire
without special cleanup.

### 4.9 Invites

```
POST /v1/invites      { "ttl"?: 604800 }
                       → { "id": "<invite_id>",
                           "invite": "<token>",
                           "url": "https://qxp.example.org/#i=<token>&a=alice@example.org&k=<64-hex-account-key-fingerprint>",
                           "expires_at": 1718604800000 }
DELETE /v1/invites/{id} → 204
```

An invite token authorizes one stranger contact: the redeemer may claim
the issuer's KeyPackages and use the token once in the first group-add
commit. The token is consumed only with the accepted add transaction, so a
failed add does not burn consent. Encoded in links/QRs together with the
issuer's address and account-key fingerprint — scanning an invite yields
contact + verified key in one step.

Invite URL fragment fields:

- `i`: invite token.
- `a`: issuer canonical address.
- `k`: issuer account-key fingerprint: lowercase hex SHA-256 over the
  32-byte account public key.

The fragment is never sent in HTTP requests. Clients MUST verify that
consent-gated `/keys` lookup or KeyPackage claim returns an account key
whose fingerprint equals `k`; mismatch aborts contact setup with a local
key-mismatch error.

Invite tokens are short-lived bearer consent. Default TTL is 7 days; max
TTL is 30 days. `id` is an issuer-local management handle, not embedded in
invite links/QRs and not accepted as consent. `DELETE /invites/{id}` revokes
an active token owned by the authenticated issuer. Active tokens may be used
for invite-gated key lookup, KeyPackage claim, and the matching first add.
Consumed, revoked, expired, unknown, or wrong-issuer tokens behave like
absent consent: affected lookup/claim/add paths return `404 not_found`
unless another consent path exists. Unknown or non-owned invite ids also
return `404 not_found`.

### 4.10 Abuse limits

Servers SHOULD enforce per-device durable event rate limits before storing
the event and before mailbox fanout. Servers MAY also rate-limit by
account or group. Rejected durable submissions return
`429 rate_limited`; no durable state changes, invite consumption, Welcome
queueing, push, or event storage happen.

Servers SHOULD rate-limit destructive KeyPackage claims before consuming
packages. The minimum useful buckets are `(requester account/device,
target account)` and invite token when present. Rejected claims return
`429 rate_limited`; no KeyPackage is consumed and no pending claim is
created.

Ephemeral events are best-effort: servers MAY drop them under load or
return `429 rate_limited`. Clients MUST treat ephemeral loss as normal and
MUST NOT retry ephemerals aggressively.

Rate limits are metadata-only abuse guards. They never require content
inspection.

---

## 5. What a server is

The complete server state:

| Table | Contents |
|-------|----------|
| users | address, account key, last-seen, visibility flag, mutes (group, until) |
| devices | device_id, pubkey, cert, revoked flag, sync cursor, last_active |
| sessions | session_id, device_id, token hash, created_at, last_active, expires_at |
| push_tokens | session_id, provider, token, updated_at |
| keypackages | device_id, kp_hash, MLS KeyPackage, created_at, claimed flag |
| keypackage_claims | claim id, requester account/device, target account, target devices, claimed package hashes, consent path, expiry, used flag |
| groups | group_id, members (account key, address), recipient devices (account key, device_id), commit_head |
| events | group_id, event_id, kind, base_commit, roster/devices deltas, sender account/device, MLS ciphertext, ts |
| mailbox | undelivered event/welcome/notice refs per device |
| blobs | id, bytes, expiry |
| registration_tokens | token, expiry, consumed/revoked flags |
| auth_nonces | device_id, nonce, expiry |
| account_action_nonces | account key, nonce, purpose, expiry |
| invites | id, token, issuer account, expiry, consumed/revoked flags |
| server_meta | origin, address_domain, restore_generation |

Reference implementation target: one Rust binary (axum + SQLite + blob
dir), suitable for a small VPS. No external services are required except
APNs/FCM when push credentials are configured.

What a server can see: who its users talk with (group membership), which
devices receive each group, event sender, event timing/sizes/kinds, device
counts, push tokens, mute lists incl. durations. What it can
never see: content, reactions, read states, who's typing, attachment
plaintext. Group peers also do not receive read state in multi-member
groups. This metadata model enables server-side push filtering,
stale-device cleanup, and no client-side mailbox scanning.

### 5.1 Server backup export

Server backup is a snapshot of protocol state needed to resume routing on
the same server origin.

Required backup state:

| State | Rows |
|-------|------|
| server_meta | origin, address_domain, restore_generation, next cursor allocator state |
| users | address, account key, last-seen, visibility flag, mutes |
| devices | device_id, pubkey, cert, revoked flag, sync cursor, last_active |
| groups | group_id, account roster, recipient devices, commit_head |
| keypackages | unclaimed package rows and claimed rows still referenced by pending claims |
| keypackage_claims | pending claim rows, claimed package hashes, consent path, expiry, used flag |
| registration_tokens | token, expiry, consumed/revoked flags |
| auth_nonces | device_id, nonce, expiry |
| account_action_nonces | account key, nonce, purpose, expiry |
| invites | id, token, issuer account, expiry, consumed/revoked flags |

Optional backup state:

| State | Effect if omitted |
|-------|-------------------|
| sessions | Clients create fresh sessions with `/login`. |
| push_tokens | Clients re-register push on next session. |
| events, Welcomes, notices, mailbox refs, event-id dedup rows | Undelivered durable frames accepted after the previous backup may be lost. |
| blobs | Some attachments may be unavailable unless already cached by clients. |

Export MUST be transactionally consistent: every foreign-key reference in
the backup must point to a row present in the same backup. A backup MUST NOT
contain half of an accepted commit transaction; if a commit is present, its
updated group `commit_head`, roster/device recipient changes, Welcome
sidecars, mailbox refs, claim consumption, and invite consumption are
present together.

To preserve social graph while allowing recent app messages to be lost,
servers SHOULD checkpoint required backup state before returning success
for these routing-critical transactions:

1. account registration, account deletion, device registration, device
   revocation, and session deletion;
2. group creation;
3. every accepted `commit`;
4. accepted `devices.add` with Welcome sidecars and claim/invite
   consumption;
5. invite creation/revocation and mute changes.

Durable app events and mailbox refs MAY use periodic checkpoints. Losing
them after restore means only that recipients may miss undelivered messages
since the last backup.

### 5.2 Server restore

Restore replaces the server protocol database with one backup snapshot. The
restored server is the same server identity: same API origin, same
`address_domain`, same account keys, same device ids, and same group ids as
of the backup. Changing origin or address domain is a migration, not a
restore.

Restore order:

1. Stop accepting API and sync traffic.
2. Load `server_meta`.
3. Load users.
4. Load devices.
5. Load groups, account roster, and recipient devices.
6. Load KeyPackages, pending claims, registration tokens, nonces, invites,
   mutes, and optional sessions/push tokens.
7. Load optional retained events, Welcomes, notices, mailbox refs, event-id
   dedup rows, and blobs.
8. Drop expired sessions, tokens, claims, nonces, invites, KeyPackages,
   mailboxes, events, notices, and blobs.
9. Set `restore_generation = backup.restore_generation + 1`.
10. Initialize cursor allocation above every restored device cursor and
    every restored mailbox frame cursor.
11. Start accepting traffic.

If session rows were restored, existing bearer tokens remain valid until
their normal expiry because only token hashes are server state. If session
rows were omitted, clients create fresh sessions with `/login`.

Cursor repair handles clients that acked frames after the backup point and
then reconnect to a restored server whose stored device cursor is older:

1. If `/sync?cursor=<client_cursor>` has `client_cursor == stored_cursor`,
   normal sync begins.
2. If `client_cursor > stored_cursor`, the server MAY atomically advance
   that device's stored cursor to `client_cursor`, drop mailbox refs at or
   below `client_cursor`, and begin sync from the repaired cursor. Future
   cursors for that device MUST be greater than the repaired cursor.
3. If `client_cursor < stored_cursor`, the server returns
   `409 cursor_conflict` and sends no frames.

Duplicate event behavior after restore:

1. If `(group, event_id)` exists in restored dedup state, retry returns the
   original accept result.
2. If the original accept happened after the backup and is absent after
   restore, retrying the same `event_id` is treated as a new submission.
   Recipient clients dedup locally by `(group, event_id)` if they already
   saw it before restore.
3. If an accepted post-backup commit was lost, clients whose local
   `commit_head` advanced beyond the restored server `commit_head` MUST NOT
   roll MLS state backward. They mark the group read-only and use the normal
   clone/recreate recovery path.

Restore is lossless only up to the backup point. Required backup state is
what preserves accounts, devices, contacts, groups, and social graph.
Optional backup state decides how much undelivered message/blob/session
state survives.

---

## 6. Errors

Errors use HTTP status plus CBOR map:

```js
{ "error": "<snake_case_code>", "msg": "..." }
```

Clients branch only on `error`; `msg` is debug text and not stable.

| Status | Code | Use |
|--------|------|-----|
| 400 | `bad_ack` | Invalid sync ack; close sync. |
| 400 | `bad_request` | Malformed bodies, structurally invalid envelopes, malformed/mismatched device certificates. |
| 400 | `group_mismatch` | Path group id differs from clear envelope `group`. |
| 400 | `invalid_address` | Address parsing or canonicalization failure. |
| 400 | `invalid_push_provider` | Unsupported push provider. |
| 400 | `welcome_mismatch` | Missing or mismatched Welcome sidecars. |
| 400 | `claim_mismatch` | Structurally mismatched KeyPackage claims. |
| 401 | `invalid_signature` | Bad auth transcript or device-certificate signature. |
| 403 | `account_key_required` | Protected account action without valid account-key proof. |
| 403 | `device_revoked` | Unknown or revoked device creating a session. |
| 403 | `invalid_registration_token` | Registration token absent, malformed, used, expired, revoked, or unknown. |
| 404 | `not_found` | Unknown, non-owned, absent, hidden, not-visible, not-shared, or revoked-capability resources. Used intentionally to avoid existence leaks. |
| 409 | `address_taken` | Duplicate address registration. |
| 409 | `claim_stale` | Expired, used, or stale pending KeyPackage claim. |
| 409 | `commit_conflict` | Event `base_commit` does not equal current group `commit_head`. |
| 409 | `cursor_conflict` | Sync query cursor differs from stored device cursor; close before sending frames. |
| 409 | `device_exists` | Duplicate device registration. |
| 409 | `group_exists` | Duplicate group creation. |
| 409 | `keypackage_pool_full` | Upload would exceed sender device's KeyPackage pool cap. |
| 409 | `keypackages_exhausted` | Any target device pool is empty during claim. |
| 409 | `replay` | Nonce reuse. |
| 409 | `sync_replaced` | New sync socket for same device replaced old socket. |
| 429 | `rate_limited` | Rate limit hit; response SHOULD include `retry_after_ms`. |

Duplicate retained event ids return success with `duplicate: true`, not an
error.

## 7. Non-goals (v0, deliberate)

- Calls, bridges, server-side bot runtimes (bots are clients, §4.7).
- Server-side history, server-side search, infinite archive.
- Public user directory; mention-aware push for muted groups.
- Key transparency / audit logs (QR verification covers the target scale).
- Any second ciphersuite, transport, or serialization format.
