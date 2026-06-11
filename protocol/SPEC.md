# QXP Protocol — v0 draft

A minimal instant-messaging protocol for small circles. Identity is
`user@domain`, transport is HTTPS + WebSocket, end-to-end encryption is
MLS (RFC 9420), and servers are transient encrypted mailboxes that route,
order, and filter push — and never see content.

v0 is **single-server**: an account talks only to accounts on its own
server. Federation is designed-for but deferred — binding invariants in
§5, full mechanics in `FEDERATION.md`.

Design rules, applied throughout:

1. **One way to do each thing.** One ciphersuite, one transport, one wire
   format, one auth scheme. Negotiation is a bug factory; we pin instead.
2. **Server is a mailbox, not an archive.** Ciphertext is stored until
   delivered or expired, then deleted. Content lives on devices.
3. **Clients are dumb.** A client renders state and submits events. All
   protocol logic lives in the core library.
4. **Consent before contact.** No open inbox. First contact requires an
   invite; everything else requires an established group.
5. **Small enough to re-implement.** A second interoperable implementation
   must be a realistic weekend-to-weeks project, not a career.

Wire format: JSON envelopes (UTF-8); binary payloads (MLS messages, keys)
are base64url in JSON. Blobs travel raw over HTTP. All sizes are bytes.

---

## 1. Identity

### 1.1 Addresses

```
address   = localpart "@" domain
localpart = 1*64( a-z / 0-9 / "." / "_" / "-" )
domain    = DNS hostname, lowercase
```

Addresses are case-insensitive, stored and transmitted lowercase.

### 1.2 Keys

| Key | Type | Role |
|-----|------|------|
| Account key | Ed25519 | Long-term identity. Signs device certificates. |
| Device key | Ed25519 | One per device/install. Authenticates to the server, signs MLS leaf. |

**The account key is the identity; the address is a mutable locator.**
Verification, group membership and contact continuity bind to the key.
The address can change (server death, migration) without losing either —
see `move` (§3.5).

- The account key is generated on first registration (re-registration
  after a move supplies the existing key, §3.5). Its seed is shown once as
  a BIP39 recovery phrase and is included in encrypted backups.
- A **device certificate** is the account key's signature over
  `(account_pubkey, device_pubkey, created_at)`. `device_id` =
  first 16 bytes of SHA-256(device pubkey), hex. Certificates carry no
  address — the address is a locator, not identity, and certs survive a
  `move` unchanged.
- **Linking a device never moves the account key.** The new device
  generates its own device key and displays it as a QR; an existing device
  scans it, signs the device certificate with the account key, and submits
  it. The account key leaves a device only via the recovery phrase (full
  restore). A linked device cannot link further devices unless it was
  restored from the recovery phrase. There is no cross-signing graph — one
  root, flat device list.
- Devices may register with a `ttl` (hours–days): auto-evicted on expiry.
  Intended for browser sessions and other throwaway clients — a stolen
  short-TTL device key expires fast and never had history.
- Users verify each other by comparing account-key fingerprints
  (QR or short auth string). No key transparency infrastructure in v0;
  the target scale is people who can verify in person.

### 1.3 Server discovery

`GET https://<domain>/.well-known/qxp` →

```json
{
  "v": 0,
  "server": "https://qxp.example.org",
  "server_key": "<base64url Ed25519 pubkey>"
}
```

`server_key` is reserved for federation (`FEDERATION.md`); unused in v0.
Cacheable; clients re-fetch on failure or every 24h.

---

## 2. Encryption — MLS

- RFC 9420, ciphersuite pinned:
  `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519` (0x0001). No negotiation.
- Every conversation is an MLS group. 1:1 chat = group of two accounts.
- **Every device is a leaf.** Multi-device falls out of MLS; there is no
  separate session machinery.
- MLS credential = basic credential containing the account pubkey,
  `device_id`, and the device certificate. No address in the credential —
  receivers resolve key → address via the roster and verify the certificate
  chain against the account key. Credentials survive a `move` unchanged.
- **KeyPackages**: each device publishes single-use KeyPackages to its home
  server (§4.6). Adding a member claims one KeyPackage per device of the
  invitee.
- Servers never validate MLS cryptography. They sequence commits and store
  ciphertext, nothing else.

### 2.1 Ordering (the Delivery Service role)

Each group is **homed** on exactly one server — the creator's home server at
creation time. The homing server:

- assigns a strictly increasing `seq` to every durable event in the group;
- accepts **at most one commit per MLS epoch**: a commit carries its target
  `epoch` in the clear envelope; a commit for an epoch that already has one
  is rejected with `409 epoch_conflict`, and the client rebases and retries.

That is the entire consensus mechanism. No replicated room state, no state
resolution. If the homing server is down, the group is paused — accepted
trade for the target scale.

---

## 3. Events

One primitive with two delivery classes:

| Class | Sequenced | Stored | Examples |
|-------|-----------|--------|----------|
| **durable** | yes (`seq`) | until delivered/expired | messages, reactions, edits, deletes, read markers, MLS commits/welcomes |
| **ephemeral** | no | never | typing, live presence pings |

Both classes carry MLS-encrypted payloads — ephemerality is a routing
property, not a privacy downgrade.

### 3.1 Envelope (the part the server sees)

```json
{
  "group": "<group_id, 32-byte base64url>",
  "kind": "app" | "commit" | "move",
  "epoch": 42,                 // commits only
  "roster": {                  // commits only, iff membership/roles change
    "add":    [ { "key": "<account pubkey>", "address": "bob@b.org", "role": "member" } ],
    "remove": [ "<account pubkey>" ],
    "role":   [ { "key": "<account pubkey>", "role": "admin" } ]
  },
  "mls": "<base64url MLSMessage>",
  "ephemeral": false
}
```

Server adds on acceptance: `seq` (per group), `ts` (server unix-ms).

**Membership is keyed by account key; the address is a routing hint** the
member can update (§3.5). The `roster` delta is how the homing server
learns membership for routing and enforces authorization (§3.3). It
duplicates, in the clear, what the MLS commit does cryptographically;
clients verify the two match and reject commits where they diverge.
Membership was already server-visible metadata (routing requires it) —
roles add nothing new to the metadata position.

That — group, kind, epoch, roster, seq, ts, sender — is the complete
metadata a server ever learns about a message.

### 3.2 Content (the part only devices see)

Inside the MLS application message, one JSON object:

```json
{ "type": "...", ... }
```

| type | Fields | Notes |
|------|--------|-------|
| `text` | `body` | UTF-8; client-side markdown subset |
| `media` | `blob`, `mime`, `w`, `h`, `alt`, `body?` | images & gifs (animation = gif/webp mime); `body` = caption |
| `file` | `blob`, `mime`, `name`, `size` | |
| `voice` | `blob`, `mime`, `duration`, `waveform?` | |
| `react` | `to` (event ref), `emoji`, `remove?` | |
| `edit` | `to`, `body` | own `text` messages only |
| `delete` | `to` | tombstone request, peers honor |
| `read` | `upto` (event ref) | read marker; durable so it syncs devices |
| `typing` | `active` | **ephemeral class only** |
| `profile` | `name`, `avatar?` (blob), `bio?` | sender's profile; clients keep latest per account. No server-side profile storage — profiles travel e2ee inside groups. |
| `info` | `body` | rendered as system line |

`text`, `media`, `file` and `voice` additionally accept `re` (event ref —
this message replies to that one) and `fwd: true` (forwarded marker).

Event ref = `(group, seq)` of the target. Unknown `type` must be ignored
(forward compatibility — the only extension point in the content layer).

Clients SHOULD pad the serialized content to the next 256-byte multiple
(MLS padding) before encryption.

### 3.3 Roles & moderation

Two roles, no hierarchy beyond them: **admin** and **member**. The creator
is admin. By client convention a 1:1 group makes both sides admin.

Per-group posting policy, set at creation, changeable by admins:

| `policy` | Meaning |
|----------|---------|
| `all` (default) | every member posts |
| `admins` | moderated group / channel: only admins post durable `app` events |

Authorization rules, enforced **twice** — by the homing server on the
cleartext envelope (spam/abuse guard) and by every client on the decrypted
commit content (authoritative, server-distrust):

1. A commit with a non-empty `roster` delta requires an admin sender.
2. A commit with an empty delta (MLS self-update, PCS) is allowed from any
   member — key hygiene must never be gated.
3. In `policy: "admins"` groups, durable `app` envelopes from members are
   rejected (`403 not_authorized`). Ephemeral events stay open to all
   members (typing in a channel is pointless; clients just don't send it).
4. Admins can remove any member; members can remove only themselves (leave).

Known v0 limit: the server cannot see content types, so rule 3 blocks
members' reactions and read markers in moderated groups too — member read
state stays device-local there. Documented, not worked around.

### 3.4 Attachments

`blob` field:

```json
{
  "url": "https://qxp.example.org/v1/blobs/<id>",
  "key": "<base64url 32-byte key>",
  "nonce": "<base64url 12-byte nonce>",
  "hash": "<base64url SHA-256 of ciphertext>",
  "size": 123456
}
```

- Content encrypted client-side with AES-256-GCM, uploaded to the
  **sender's** home server, fetched by recipients via plain
  authenticated-by-capability GET (the unguessable id is the capability;
  the `hash` check defeats substitution). URLs are absolute so the model
  survives federation unchanged.
- Blob retention mirrors its referencing events: deleted when the mailbox
  copies expire (§4.4). Max blob size: server-declared, ≥ 100 MiB suggested.

### 3.5 Locator updates (`move`)

A member who changed servers announces the new address with a `move`
envelope, submitted per group from the **new** server:

```json
{
  "group": "<id>",
  "kind": "move",
  "move": {
    "key": "<account pubkey>",
    "to": "alice@b.org",
    "ts": 1718000000000,
    "sig": "<account-key signature over 'qxp-move|'+group+'|'+to+'|'+ts>"
  }
}
```

- The homing server verifies `sig` against the member's account key,
  updates the roster routing entry, and sequences the event like any
  durable event — members' clients update their contact's locator.
- Consent is satisfied by membership-by-key: the sender's server is
  accepted because the key is in the roster, regardless of address.
- Certs, credentials, devices and history are unaffected — none of them
  embed the address (§1.2, §2).
- `move` is exempt from posting policy (§3.3 rule 3 applies to `app`
  kind only): members of moderated groups can always announce a move.
- In single-server v0, `move` covers planned whole-community migration
  (old server still up, announcing the new home). Its full power —
  recovering contacts through surviving third-party servers after a
  sudden death — activates with federation (`FEDERATION.md`). Either way
  the account key makes re-verification unnecessary; contacts with no
  surviving shared channel need a fresh invite (§4.8).

---

## 4. Client–server API

Base: `<server>/v1`. Auth: `Authorization: Bearer <token>` (all endpoints
except register/login). TLS mandatory everywhere.

### 4.1 Registration, login & devices

```
POST /v1/register   { "invite": "<token>", "address": "alice@example.org",
                      "account_key": "...", "device": {pubkey, cert, name},
                      "bot": false }
                  → { "token": "<bearer>" }
```

Registration is **invite-only** (server-operator-issued tokens). No open
signup, no CAPTCHA arms race.

```
POST /v1/login      { "device_id": "...", "ts": 1718000000000,
                      "sig": "<device-key signature over 'qxp-login|'+ts>" }
                  → { "token": "<bearer>" }
```

`ts` within ±300s. Tokens are opaque, revocable, long-lived.

```
GET    /v1/devices                 → { "devices": [{device_id, name, ttl?, last_active}] }
POST   /v1/devices                 { "device": {pubkey, cert, name}, "ttl"?: 86400 }
                                   → { "token": "<bearer>" }
DELETE /v1/devices/{id}            → 204
```

`POST` completes the linking flow (§1.2): the cert was signed out-of-band
by an existing device; the new device submits it and authenticates as
itself from then on. `DELETE` revokes: token invalidated, queue dropped,
KeyPackages deleted, `info` event to the account's groups prompting MLS
removes — same effects as TTL/idle eviction (§4.4).

```
DELETE /v1/account   → 204
```

Deletes the account: devices, mailboxes, KeyPackages, push registrations,
blobs. Groups homed here with remaining remote members are handed their
final `info` event before the user's rows go. Irreversible.

### 4.2 Sync — the one socket

```
GET /v1/sync?cursor=<n>        (WebSocket upgrade)
```

- Server → client: every durable event for the device's groups with
  `seq` ordering per group, starting after `cursor` (a device-scoped
  monotonic position assigned by the server); then live tail, with
  ephemerals interleaved.
- Client → server: `{"ack": <cursor>}` — at-least-once delivery, client
  dedups by `(group, seq)`.
- Reconnect with last acked cursor resumes losslessly. This socket is the
  only stateful connection in the protocol.

### 4.3 Groups & events

```
POST /v1/groups                      { "policy": "all"|"admins" }
                                     → { "group": "<id>" }      (homed here)
POST /v1/groups/{id}/events          envelope (§3.1) → { "seq": n, "ts": t }
POST /v1/groups/{id}/ephemeral       envelope → 204
POST /v1/groups/{id}/welcome         { "for": ["bob@b.org", ...],
                                       "mls": "<Welcome>" } → 204
```

Welcome messages are routed to the invitee's devices outside any group
mailbox.
A member with no devices left, or whose server returns `410 unknown_user`,
is reported to the group via an `info` durable event so an admin client
issues the MLS remove commit.

### 4.4 Mailbox semantics

- The server keeps, per device, an undelivered-event queue.
- A durable event is deleted when **all recipient devices acked it**, or
  after **30 days**, whichever is first.
- A device idle for **90 days** is evicted: its queue is dropped, its
  KeyPackages deleted, and an `info` event is emitted to its groups
  prompting an MLS remove. (Stale-device hygiene is in the protocol, not an
  afterthought.)

### 4.5 Push

```
PUT    /v1/push        { "provider": "apns"|"fcm", "token": "..." }
DELETE /v1/push
PUT    /v1/mutes       { "groups": [ { "group": "<id>", "until": 1718003600000 } ] }
GET    /v1/mutes       → same shape
```

- Mutes are **account-level** (one list, filters push to every device) and
  **full-replace**: PUT sends the complete current list; unmute = omit the
  group. `until: null` = forever.
- **Expiry is lazy**: a group is muted iff an entry exists and
  (`until` is null or `now < until`) — evaluated at push-decision time.
  No expiry jobs, no client re-PUT at wake-up; timed mutes work even if
  every device is offline when the timer ends. Expired entries are
  garbage-collected on the next PUT.
- On a durable event for an offline device: if the group is not muted,
  server sends `{group, seq}` through the push gateway. Payload never
  contains content; the client/NSE fetches and decrypts.
- Muted groups send **nothing** — server-side filtering is a first-class
  feature, not a client workaround. Other devices learn mute state via
  GET on sync connect; mid-session cross-device staleness is accepted.
- Known limit, accepted: servers cannot see mentions, so muted groups are
  fully silent until next sync. Honest minimalism beats encrypted-content
  heuristics.

### 4.6 KeyPackages & users

```
POST /v1/keypackages               { "packages": ["<KeyPackage>", ...] }
GET  /v1/users/{address}/keypackages?claim=devices
                                   → { "packages": [ ... ] }   (one per device)
GET  /v1/users/{address}/keys      → { "account_key": "...", "bot": false,
                                       "devices": [{device_id, pubkey, cert}] }
GET  /v1/users/{address}/last-seen → { "last_seen": 1718000000000 }  (consent-gated)
PUT  /v1/last-seen                 { "visible": true|false }
```

`last-seen` answers only for requesters sharing ≥1 group with the target,
and only if the target opted in.

### 4.7 Bots

A bot is an ordinary account — same registration, same MLS devices, same
consent rules. No parallel bot API, no webhook side-channel (a server-side
bot runtime would have to read plaintext; never). What the protocol adds is
exactly three small things:

1. **A flag.** `"bot": true` at registration, echoed by
   `GET /v1/users/{address}/keys`. Clients render the badge and never
   show a bot in "last seen" UX.
2. **Headless onboarding.** Registration and login are plain API calls with
   an invite token — `qxp-bot init <invite-url>` needs no UI. (Already true;
   stated here as a guarantee, not an accident.)
3. **Command convention.** A `text` body starting with `/` is a command;
   clients render `/cmd` in messages as tappable, pre-filling the composer.
   No command-registry protocol in v0.

Everything else falls out of existing rules: bots reach users only via
invite or group membership (consent = no bot spam), a bot in a moderated
group posts only if admin, and the practical SDK is qxp-core itself — a bot
is a ~50-line script talking JSON-RPC to `qxp-rpc-server`, with all MLS
handled underneath.

### 4.8 Invites

```
POST /v1/invites      { } → { "invite": "<token>", "url": "https://.../#i=<token>" }
DELETE /v1/invites/{token}
```

An invite token authorizes one stranger contact: the redeemer's first
welcome/group-add to the issuer bypasses the consent check (§5.2). Encoded
in links/QRs together with the issuer's address and account-key fingerprint
— scanning an invite yields contact + verified key in one step.

---

## 5. Federation — deferred

v0 is single-server: an account talks only to accounts on its own server;
all groups are homed there. Full s2s design lives in `FEDERATION.md`
(normative draft) with an activation checklist.

**Binding invariants** — v0 implementations must preserve these so
federation lands as an addition, not a redesign:

1. Addresses keep the `user@domain` form; the domain part may be ignored
   at registration but never repurposed.
2. Identity is the account key; rosters are keyed by it; `move` (§3.5)
   stays in the protocol.
3. `.well-known/qxp` discovery stays; `server_key` stays reserved.
4. Envelope model, homing/sequencing (§2.1), and consent-by-invite are
   unchanged by federation — do not let single-server shortcuts leak into
   them (e.g. group_ids must stay globally unique random, blob URLs
   absolute).

---

## 6. What a server is

The complete server state:

| Table | Contents |
|-------|----------|
| users | address, account key, last-seen, visibility flag, mutes (group, until) |
| devices | device_id, pubkey, cert, push token, sync cursor |
| keypackages | unclaimed KeyPackages |
| groups | group_id, members (account key, address, role), policy, next seq, epoch high-water |
| mailbox | undelivered envelopes per device |
| blobs | id, bytes, expiry |
| invites | bookkeeping |

(Federation adds dedup/retry tables and per-member server tracking —
`FEDERATION.md` §4.)

Reference implementation target: one Rust binary (axum + SQLite + blob
dir), runs a family server on a $5 VPS. No external services besides the
push gateway.

What a server can see: who its users talk with (group membership), event
timing/sizes/kinds, device counts, push tokens, mute lists incl.
durations. What it can
never see: content, reactions, read states, who's typing, attachment
plaintext. This is the accepted metadata position (vs. chatmail's blind
relay) — bought: server-side push filtering, ordering, stale-device
hygiene, no client-side mailbox scanning.

---

## 7. Versioning & errors

- Protocol version in `.well-known` (`"v": 0`) and the URL path (`/v1`).
  Breaking change = new version, no in-protocol negotiation.
- Content-layer evolution: new `type` values, ignored when unknown.
- Errors: HTTP status + `{ "error": "<snake_case_code>", "msg": "..." }`.
  Codes are part of the spec surface; keep the list short and exact.

## 8. Non-goals (v0, deliberate)

- **Live federation** — designed-for, not in MVP; invariants in §5,
  mechanics in `FEDERATION.md`.
- Calls, bridges, server-side bot runtimes (bots are clients, §4.7).
- Multi-server group replication / homing migration.
- Server-side history, server-side search, infinite archive.
- Public user directory; mention-aware push for muted groups.
- Key transparency / audit logs (QR verification covers the target scale).
- Any second ciphersuite, transport, or serialization format.

## 9. Open questions

1. **Group homing failover** — v0 accepts pause-when-down. Cheap improvement
   later: export/import of homing state (member list + next seq) to migrate
   a group; needs a signed handoff.
2. **Push gateway operation** — APNs requires the app vendor's key, so the
   gateway is per-app-vendor, not per-server: the one semi-central component.
   Spec the gateway API so self-builders can run their own.
3. **MIMI convergence** — IETF MIMI is solving the same problem over MLS.
   Track vocabulary; adopt if it lands compatibly.
4. **Read-marker fan-out cost** — durable `read` events per message could
   dominate traffic; possibly batch (`upto` already aggregates — verify in
   the TUI POC).
5. **Orphaned groups** — if every admin's devices are evicted (§4.4), the
   group cannot change membership. Possible v1 fix: after 30 admin-less
   days the homing server permits a first-wins admin-claim roster commit
   from any member. Needs thought; not in v0.
6. **Member reactions in moderated groups** — wants an envelope-level
   distinction the server can check without seeing content; deliberately
   punted (§3.3).
7. **Web clients** — work as WhatsApp-style linked devices: browser
   generates keys, shows QR, phone signs the cert (§1.2) — account key
   never enters the browser; register with short `ttl`. Phone-offline
   operation falls out (linked device is a full MLS leaf, no proxy-via-
   phone). Remaining work: CORS policy on c2s + blob endpoints and a wasm
   build of qxp-core with an IndexedDB/OPFS storage backend. History is
   naturally short (MLS forward secrecy + 30d mailbox) — acceptable for
   this client class. Optional later: encrypted history push from the
   linking device, WhatsApp-2.0 style.
