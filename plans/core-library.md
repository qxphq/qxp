# Plan: qxp-core — Rust QXP engine

The client engine (deltachat-core-rust's role): protocol, storage, MLS,
sync, chat semantics; emits events; exposes JSON-RPC. Clients are dumb
renderers. This plan is implementation-grade: module layout, schemas, the
RPC catalog and phase tasks here are normative; SPEC (`../SPEC.md`) wins
on any wire-format conflict.

## 1. Workspace & dependencies

```
core/
  Cargo.toml               # workspace
  qxp-core/                # engine lib
    src/
      lib.rs
      accounts.rs          # Account manager — single profile (create/open/delete)
      context.rs           # one Account: db, api client, sync task, emitter
      events.rs            # CoreEvent enum + emitter (tokio broadcast)
      store/
        mod.rs             # Connection holder, tx helper, migrations
        schema.rs          # migration 001 (see §3)
        chats.rs messages.rs contacts.rs outbox.rs kv.rs
      api.rs               # typed REST client for SPEC §4 (reqwest)
      sync.rs              # WS loop: connect/resume/apply/ack/backoff
      apply.rs             # frame → tx: decrypt, store, emit (see §5)
      mls/
        mod.rs             # group ops: create/add/remove/encrypt/decrypt
        provider.rs        # OpenMLS StorageProvider over sqlite (mls_kv)
        keys.rs            # account/device keys, certs, recovery phrase
        keypackages.rs     # batch publish / top-up (target 100, min 50)
      content.rs           # §3.2 content structs (serde) + 256B padding
      send.rs              # outbox pipeline (see §6)
      blobs.rs             # encrypt/upload/fetch/cache (phase 4)
      invite.rs            # invite URL/QR parse+build (see §7)
  qxp-jsonrpc/             # method/notification types + dispatch (no I/O)
  qxp-rpc-server/          # binary: stdio JSON-RPC (see §8)
  qxp-ffi/                 # later (iOS)
```

Dependencies (closed list, per methodology): `openmls` +
`openmls_traits` + an own sqlite storage provider (no openmls default
storage), `rusqlite` (`bundled`; `sqlcipher` behind feature flag
`encrypted-db`), `tokio`, `reqwest`, `tokio-tungstenite`, `serde`,
`serde_json`, `ed25519-dalek`, `sha2`, `rand`, `base64`, `aes-gcm`
(blobs), `bip39` (recovery phrase), `tracing`. Nothing else without a
DECISIONS entry.

## 2. Key material (SPEC §1.2)

- Account: Ed25519 from a 32-byte seed; seed ↔ BIP39 24 words
  (`bip39`, English). Stored in `kv` (`account_seed`).
- Device: Ed25519 generated at install; `device_id` = first 16 bytes of
  SHA-256(pubkey), lowercase hex.
- Device cert = account-key signature over the byte string
  `"qxp-device-cert" || account_pubkey || device_pubkey || created_ms_le64`.
  (Byte layout pinned here; SPEC names the fields.)
- MLS credential = serialized
  `{account_key: b64u, device_id, cert: b64u, cert_created_ms}` as the
  basic-credential identity bytes. Ciphersuite pinned:
  `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`.

## 3. Per-account SQLite schema (migration 001)

```sql
CREATE TABLE kv (k TEXT PRIMARY KEY, v BLOB NOT NULL);
-- keys used: account_seed, device_key, device_cert, cert_created_ms,
--            address, server_url, bearer_token, sync_cursor, profile_json

CREATE TABLE chats (
  group_id BLOB PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('dm','group','self')),
  name TEXT,                                -- dm/self: derived; group: profile
  last_seq INTEGER NOT NULL DEFAULT 0,
  last_activity_ms INTEGER NOT NULL DEFAULT 0,
  unread INTEGER NOT NULL DEFAULT 0,
  read_upto INTEGER NOT NULL DEFAULT 0,     -- own read position
  pinned INTEGER NOT NULL DEFAULT 0,
  archived INTEGER NOT NULL DEFAULT 0,
  muted_until_ms INTEGER,                   -- mirror of server mutes
  draft TEXT
);

CREATE TABLE members (
  group_id BLOB NOT NULL, account_key BLOB NOT NULL,
  address TEXT NOT NULL, role TEXT NOT NULL, join_seq INTEGER NOT NULL,
  PRIMARY KEY (group_id, account_key)
);

CREATE TABLE messages (
  group_id BLOB NOT NULL, seq INTEGER NOT NULL,
  sender_key BLOB NOT NULL, sender_device TEXT NOT NULL,
  type TEXT NOT NULL,                       -- §3.2 type
  body TEXT, blob_json TEXT,
  re_seq INTEGER, fwd INTEGER NOT NULL DEFAULT 0,
  edited INTEGER NOT NULL DEFAULT 0,
  deleted INTEGER NOT NULL DEFAULT 0,       -- tombstoned by `delete`
  ts_ms INTEGER NOT NULL,
  PRIMARY KEY (group_id, seq)
);

CREATE TABLE reactions (
  group_id BLOB NOT NULL, target_seq INTEGER NOT NULL,
  sender_key BLOB NOT NULL, emoji TEXT NOT NULL,
  PRIMARY KEY (group_id, target_seq, sender_key)
);

CREATE TABLE read_marks (                   -- other members' positions
  group_id BLOB NOT NULL, member_key BLOB NOT NULL,
  upto_seq INTEGER NOT NULL,
  PRIMARY KEY (group_id, member_key)
);

CREATE TABLE contacts (
  account_key BLOB PRIMARY KEY,
  address TEXT NOT NULL, name TEXT, bio TEXT, avatar_blob TEXT,
  local_name TEXT, bot INTEGER NOT NULL DEFAULT 0,
  verified INTEGER NOT NULL DEFAULT 0       -- fingerprint confirmed
);

CREATE TABLE outbox (
  id INTEGER PRIMARY KEY,
  group_id BLOB NOT NULL, content_json TEXT NOT NULL,
  created_ms INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE mls_kv (                       -- OpenMLS storage provider
  label BLOB NOT NULL, k BLOB NOT NULL, v BLOB NOT NULL,
  PRIMARY KEY (label, k)
);
```

Account DBs live at `<data_dir>/accounts/<uuid>/qxp.db`, blobs at
`…/<uuid>/blobs/`. `Accounts` manager keeps an `accounts.json` index
(order, last-selected).

## 4. OpenMLS integration

- `provider.rs` implements `openmls_traits` storage over `mls_kv`,
  parameterized by a live `rusqlite::Transaction` — **MLS state mutations
  and message writes always share one transaction** (decrypt advances the
  ratchet; crash between ratchet-write and message-write must be
  impossible — DECISIONS D10).
- Crypto provider: OpenMLS default rust-crypto provider.
- KeyPackages: maintain ≥50 unclaimed on server (target 100); top up when
  the publish/claim response or reconnect shows fewer; regenerate any
  older than 90d. Private parts live in `mls_kv` until consumed by a
  Welcome or expired.

## 5. Sync engine (`sync.rs` + `apply.rs`)

State machine per account: `Offline → Connecting → Live`, transitions
emitted as `ConnectivityChanged`.

```
loop:
  ws = GET {server}/v1/sync?cursor={kv.sync_cursor}   (bearer)
  on frame:
    "event"    → apply_event(frame)   (one tx, below); ack-debounce
    "welcome"  → mls join via Welcome; insert chat + members; emit ChatAdded
    "notice"   → handle (member_deviceless → emit NoticePrompt; clients
                 may auto-issue the remove commit for self-groups)
    "ephemeral"→ decrypt, emit Typing{group, member} (no storage)
  ack: send {"ack": cursor} max once per second; persist kv.sync_cursor
       in the same tx as the applied frame (atomic with effects)
  on disconnect: backoff 1s,2s,4s…60s + jitter; resume from cursor
  after reconnect: flush outbox (§6), top up keypackages (§4)
```

`apply_event` (single tx): dedup by `(group, seq) ≤ chats.last_seq` →
skip; `kind=commit` → `mls.process_commit` + apply roster delta to
`members` + zero-admin promotion rule (same as server, §3.3 rule 4);
`kind=app` → `mls.decrypt` → match content `type`:

| type | effect (all in-tx) + emitted event |
|------|------------------------------------|
| text/media/file/voice | insert `messages`; bump chat last_activity/unread; `MessageAdded` |
| react | upsert/delete `reactions`; `MessageUpdated` |
| edit | update body+edited of target (sender must match); `MessageUpdated` |
| delete | tombstone target (body=NULL, deleted=1); `MessageUpdated` |
| read | upsert `read_marks`; if sender is self (other device) → chats.read_upto/unread; `ChatUpdated` |
| profile | upsert `contacts`(name/bio/avatar); `ContactsChanged` |
| info | insert as `messages` with type info |
| unknown | ignore (forward compat) |

## 6. Send pipeline (`send.rs`)

`send_*` RPC → build content JSON → pad to 256B multiple → if Live:
encrypt (`mls.encrypt`) + `POST events`; on 200 insert into `messages`
with returned seq (sender's other devices get it via mailbox; the
sending device inserts directly — its mailbox copy is excluded
server-side). If offline or POST fails: row into `outbox`, emit
`MessageAdded` with `seq=NULL` (pending); flush on reconnect in order.
`epoch_conflict` on commits → `mls` rebase (process pending remote
commit first, rebuild own commit, retry once; second failure surfaces
as `CommitFailed` event).

Read markers: client rule — at most one `read` per group per 2 s (§3.2),
carrying highest seen seq; emitted on chat view/scroll by clients via
`mark_read`.

## 7. Invite URLs (pinned format)

```
https://<domain>/i#<token>:<address>:<account_key_b64u>
```
Fragment (never sent to a web server) = registration-or-contact token +
issuer address + issuer account key. QR encodes the same URL.
`invite.rs` parses/builds; deep-link and QR are the same payload
(ONB-006/008, QR-004/005).

## 8. JSON-RPC (qxp-jsonrpc + qxp-rpc-server)

Transport: JSON-RPC 2.0, LF-delimited JSON objects over stdio
(`qxp-rpc-server` binary; flag `--data-dir`). Server→client notifications
use method `"event"`, params = the CoreEvent JSON.

Method catalog (params → result; all take `account_id` unless global):

```
get_system_info        {} → {version, data_dir}
list_accounts          {} → [{account_id, address}]   # 0 or 1 (single profile)
create_account         {invite_url} → {account_id, address, recovery_phrase}
login_account          {server_url, address, recovery_phrase} → {account_id}
delete_account         {account_id} → {}
get_connectivity       → {state: offline|connecting|live, cursor_lag}
create_invite          → {url}            // contact invite
redeem_invite          {invite_url} → {contact_key}   // starts DM (§7 flow)
list_chats             → [{group_id, kind, name, last_activity, unread,
                           pinned, archived, muted_until, last_message?}]
get_messages           {group_id, before_seq?, limit} → [Message]
send_text              {group_id, body, re_seq?} → {seq?}
send_reaction          {group_id, target_seq, emoji, remove?} → {}
edit_message           {group_id, target_seq, body} → {}
delete_message         {group_id, target_seq} → {}     // for everyone
mark_read              {group_id, upto_seq} → {}        // 2s debounce inside
send_typing            {group_id, active} → {}
create_group           {member_keys: []} → {group_id}
add_member             {group_id, contact_key} → {}
remove_member          {group_id, member_key} → {}
leave_group            {group_id} → {}
set_chat_flags         {group_id, pinned?, archived?} → {}
set_mute               {group_id, until_ms?|null|0} → {}   // 0 = unmute
list_contacts          → [Contact]
set_contact_name       {contact_key, local_name} → {}
get_encryption_info    {contact_key|group_id} → {devices: [...], verified}
get_fingerprint        {contact_key?} → {fingerprint}   // own if absent
set_verified           {contact_key, verified} → {}
set_profile            {name?, bio?} → {}               // avatar: phase 4
list_devices           → [{device_id, name, ttl?, last_active, this}]
start_device_link      {qr_payload} → {}    // existing device signs+POSTs
get_device_link_qr     → {payload}          // new device displays
revoke_device          {device_id} → {}
set_push_token         {provider, token} → {}
```

Notifications (CoreEvent): `ConnectivityChanged`, `ChatAdded`,
`ChatUpdated`, `ChatlistChanged`, `MessageAdded {group_id, seq?, pending}`,
`MessageUpdated {group_id, seq}`, `ContactsChanged`,
`Typing {group_id, member_key, active}`, `NoticePrompt {code, group_id,
member_key}`, `CommitFailed {group_id}`.

Rule: if a client needs protocol knowledge to do something, the fix is a
new method here — never client-side protocol code.

## 9. Phases

Every phase: integration tests in `qxp-core/tests/` run against a real
`qxp-server` binary (env `QXP_TEST_SERVER=path`) on a temp dir; CI builds
both workspaces. DoD per phase = listed tests green + RPC methods of the
phase callable end-to-end.

### Phase 0 — Walking skeleton  *(needs server S0)*
- [ ] workspace, crates, migrations, kv store, event emitter
- [ ] keys.rs: seed/phrase/device key/cert + unit tests (vectors committed)
- [ ] api.rs: register, group create, event post; sync.rs: connect/ack
- [ ] mls: provider over mls_kv; group-of-1 create; encrypt/decrypt text
- [ ] rpc-server: get_system_info, create_account, send_text, get_messages
- Exit test `skeleton_self_message`: create account → self-group → send →
  restart process → message persisted, cursor resumed.

### Phase 1 — Accounts & devices  *(S1)*
- [ ] single-account manager (refuses 2nd; DECISIONS D16) + accounts.json index; delete_account (server+local)
- [ ] login_account from recovery phrase
- [ ] device linking both roles (get_device_link_qr / start_device_link),
      revoke_device, ttl param
- Exit tests: `two_accounts_isolated`, `link_second_device`,
  `revoked_device_token_dead`.

### Phase 2 — Contacts & 1:1 messaging  *(S1)*  → **TUI POC checkpoint**
- [ ] invites (§7), redeem → keypackage claim → welcome → DM chat
- [ ] full apply table (§5) + send pipeline (§6) + outbox
- [ ] chat list model, drafts, read markers w/ debounce, typing
- Exit tests: `dm_full_lifecycle` (text/reply/react/edit/delete/read both
  directions), `offline_outbox_flush`, `second_device_converges`,
  `restart_resumes_lossless`.

### Phase 3 — Verification & device hygiene  *(S2)*
- [ ] fingerprint (= account key, hex grouped 4×4) show/verify/set
- [ ] TOFU default; `strict_verified` account flag blocks sending to
      unverified (ENCRYPT-014)
- [ ] notice handling: member_deviceless → NoticePrompt + auto-remove
      commit when any member triggers it; device_evicted housekeeping
- Exit tests: `verify_roundtrip`, `evicted_device_removed_from_groups`,
  `strict_mode_blocks_unverified`.

### Phase 4 — Media  *(S3)*
- [ ] blobs.rs: AES-256-GCM encrypt → POST /v1/blobs; lazy fetch w/ size
      gate (kv setting); hash check; local blob cache
- [ ] media/file/voice content types end-to-end; avatar in profile
- Exit tests: `image_roundtrip_encrypted`, `lazy_fetch_gate`,
  `blob_hash_mismatch_rejected`.

### Phase 5 — Groups  *(S2)*
- [ ] create_group/add/remove/leave; roster commits + delta validation
      against MLS state; zero-admin promotion (client side)
- [ ] epoch-conflict rebase path under concurrent commits (test forces it)
- Exit tests: `group_three_members`, `kick_excludes_cryptographically`,
  `offline_member_converges`, `concurrent_commit_rebase`,
  `zero_admin_promotes_senior`.

### Phase 6 — Push  *(S4)*
- [ ] set_push_token / mute sync (set_mute → PUT /v1/mutes mirror)
- [ ] fetch-one path: `get_event(group, seq)` used by NSE-shaped clients
- Exit tests (mock APNs): `muted_no_push`, `push_payload_resolves`.

### Phase 7 — Parity sweep
- [ ] backup export/import (tar: db snapshot + blobs + manifest, AES-GCM
      with passphrase) — BACKUP-001/002
- [ ] FTS5 search tables + search RPC; self-group personal-state sync
      (local_name, chat flags) — CHATLIST-012
- [ ] stock strings module (L10N-003); spec-anchor comment sweep
- Exit: `qxp-core-status.md` scan green on all phase-referenced IDs.

## 10. Risks

1. OpenMLS storage-provider-in-tx is the trickiest integration; Phase 0
   proves it before anything is built on top.
2. Epoch-conflict rebase correctness — forced-concurrency test in Phase 5,
   not left to chance.
3. Scope gravity — Phases 0-2 are the POC path; nothing from later phases
   may be pulled forward without a DECISIONS entry.

## Non-goals
Desktop/iOS migration (post-POC plans), 🧪 catalog backlog beyond Phase 7,
calls/webxdc, federation.
