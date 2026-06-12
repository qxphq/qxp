# Plan: qxp-server — reference QXP server

Implements `../SPEC.md` §4–§6 exactly. One Rust binary, axum + SQLite +
blob dir. Single-server MVP (no s2s; `../FEDERATION.md` deferred). This
plan is written to be executable by an implementer with no other context:
schemas, behaviors, status codes and tests are normative here unless the
SPEC says otherwise; where the SPEC is silent, defaults pinned here apply.

## 1. Crate & dependencies

```
server/
  Cargo.toml             # workspace member; binary crate `qxp-server`
  src/
    main.rs              # config load, db open/migrate, router, jobs spawn
    config.rs            # TOML structs (serde)
    db.rs                # connection pool (1 writer + N readers), migrations
    auth.rs              # bearer tokens, login signature check
    api/
      mod.rs             # router assembly
      register.rs        #  §4.1
      devices.rs         #  §4.1
      sync.rs            #  §4.2 websocket
      groups.rs          #  §4.3 events/ephemeral/welcome
      push_api.rs        #  §4.5 push + mutes endpoints
      keypackages.rs     #  §4.6
      users.rs           #  §4.6 keys/last-seen
      blobs.rs           #  §4.8
      invites.rs         #  §4.9
      well_known.rs      #  §1.3
    accept.rs            # the event-acceptance algorithm (§5 below)
    fanout.rs            # mailbox insertion + live socket wakeup + push
    jobs.rs              # retention + eviction sweeps
    push.rs              # APNs (and later FCM) delivery
    notices.rs           # notice construction
  tests/
    conformance/         # black-box HTTP/WS tests (see §9)
```

Allowed dependencies (methodology: each is last-resort-justified; add
nothing else without a DECISIONS entry): `axum` (+ws feature), `tokio`,
`rusqlite` (feature `bundled`), `serde`, `serde_json`, `ed25519-dalek`,
`sha2`, `rand`, `base64`, `toml`, `tracing`, `jsonwebtoken` (ES256 for
APNs) + `reqwest` (HTTP/2, for APNs only). No ORM, no migration
framework (hand-rolled `user_version` migrations in `db.rs`).

## 2. Config (TOML, one file)

```toml
domain   = "example.org"            # must match .well-known serving domain
listen   = "127.0.0.1:8080"         # TLS terminates at reverse proxy
db_path  = "/var/lib/qxp/server.db"
blob_dir = "/var/lib/qxp/blobs"
max_blob_mb = 100

[limits]
events_per_minute_per_device = 120  # 429 above
keypackages_per_device       = 200  # publish truncates to this
mailbox_days                 = 30   # SPEC §4.4
device_idle_days             = 90   # SPEC §4.4

[push.apns]                          # optional table; absent = no APNs
team_id  = "ABCDE12345"
key_id   = "XYZ987"
key_p8   = "/etc/qxp-server/apns.p8"
topic    = "chat.qxp"
sandbox  = false
```

Server Ed25519 keypair (`server_key`, reserved for federation) is
generated on first start and stored in the `kv` table.

## 3. SQLite schema (migration 001)

```sql
CREATE TABLE kv (k TEXT PRIMARY KEY, v BLOB NOT NULL);

CREATE TABLE users (
  id INTEGER PRIMARY KEY,
  address TEXT NOT NULL UNIQUE,            -- lowercase, §1.1 grammar
  account_key BLOB NOT NULL UNIQUE,        -- 32B Ed25519
  bot INTEGER NOT NULL DEFAULT 0,
  last_seen_ms INTEGER NOT NULL DEFAULT 0,
  last_seen_visible INTEGER NOT NULL DEFAULT 0,
  created_ms INTEGER NOT NULL
);

CREATE TABLE devices (
  device_id TEXT PRIMARY KEY,              -- 32 lowercase hex (§1.2)
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  pubkey BLOB NOT NULL,                    -- 32B Ed25519
  cert BLOB NOT NULL,                      -- 64B account-key signature
  cert_created_ms INTEGER NOT NULL,        -- signed timestamp (§1.2)
  name TEXT NOT NULL DEFAULT '',
  token_hash BLOB,                         -- SHA-256(bearer); NULL = logged out
  push_provider TEXT,                      -- 'apns' | 'fcm' | NULL
  push_token TEXT,
  ttl_ms INTEGER,                          -- NULL = no ttl
  next_cursor INTEGER NOT NULL DEFAULT 1,
  acked_cursor INTEGER NOT NULL DEFAULT 0,
  last_active_ms INTEGER NOT NULL,
  created_ms INTEGER NOT NULL
);

CREATE TABLE mutes (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  group_id BLOB NOT NULL,
  until_ms INTEGER,                        -- NULL = forever
  PRIMARY KEY (user_id, group_id)
);

CREATE TABLE keypackages (
  id INTEGER PRIMARY KEY,
  device_id TEXT NOT NULL REFERENCES devices(device_id) ON DELETE CASCADE,
  data BLOB NOT NULL,
  created_ms INTEGER NOT NULL
);

CREATE TABLE groups (
  group_id BLOB PRIMARY KEY,               -- 32 random bytes, server-generated
  next_seq INTEGER NOT NULL DEFAULT 1,
  committed_epoch INTEGER NOT NULL DEFAULT 0,
  created_ms INTEGER NOT NULL
);

CREATE TABLE members (
  group_id BLOB NOT NULL REFERENCES groups(group_id) ON DELETE CASCADE,
  account_key BLOB NOT NULL,
  address TEXT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('admin','member')),
  join_seq INTEGER NOT NULL,
  PRIMARY KEY (group_id, account_key)
);

CREATE TABLE events (
  group_id BLOB NOT NULL,
  seq INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('app','commit')),
  epoch INTEGER,
  roster_json TEXT,
  mls BLOB NOT NULL,
  ts_ms INTEGER NOT NULL,
  PRIMARY KEY (group_id, seq)
);

CREATE TABLE mailbox (                     -- per-device delivery queue
  device_id TEXT NOT NULL,
  cursor INTEGER NOT NULL,                 -- from devices.next_cursor
  payload TEXT NOT NULL CHECK (payload IN ('event','welcome','notice')),
  group_id BLOB, seq INTEGER,              -- payload='event'
  welcome BLOB,                            -- payload='welcome'
  notice_json TEXT,                        -- payload='notice'
  created_ms INTEGER NOT NULL,
  PRIMARY KEY (device_id, cursor)
);
CREATE INDEX mailbox_by_event ON mailbox (group_id, seq) WHERE payload='event';

CREATE TABLE invites (
  token TEXT PRIMARY KEY,                  -- 32 random bytes base64url
  kind TEXT NOT NULL CHECK (kind IN ('registration','contact')),
  issuer_user INTEGER REFERENCES users(id) ON DELETE CASCADE,
  created_ms INTEGER NOT NULL,
  used_ms INTEGER                          -- single-use: non-NULL = spent
);

CREATE TABLE blobs (
  id TEXT PRIMARY KEY,                     -- 32 random bytes base64url
  owner_user INTEGER NOT NULL,
  size INTEGER NOT NULL,
  created_ms INTEGER NOT NULL              -- file at <blob_dir>/<id>
);
```

## 4. Auth & common rules

- Bearer token = 32 random bytes, base64url, returned once; only
  `SHA-256(token)` stored. Every authenticated request updates
  `devices.last_active_ms` and `users.last_seen_ms`.
- `POST /v1/login` signature: Ed25519 over ASCII `"qxp-login|" + ts`
  (decimal unix-ms) with the device key; `|ts - now| ≤ 300_000`.
- Errors: `{ "error": "<code>", "msg": "<human text>" }`. Codes used:
  `invalid_token` 401, `not_authorized` 403, `not_found` 404,
  `address_taken` 409, `epoch_conflict` 409, `keypackages_exhausted` 409,
  `invite_invalid` 403, `too_large` 413, `rate_limited` 429,
  `bad_request` 400.
- All binary fields on the wire: base64url, no padding.

## 5. Event acceptance (the core algorithm, one SQLite tx)

`POST /v1/groups/{id}/events`, body = envelope (SPEC §3.1):

```
1  validate: sender device's user is a member of group (by account_key)
2  if kind == 'commit':
3      if envelope.epoch != groups.committed_epoch + 1 → 409 epoch_conflict
4      if roster delta non-empty → require sender role == 'admin',
5          EXCEPT: delta is exactly {remove:[K]} where user K has zero
6          devices (deviceless cleanup, §3.3 rule 3)
7      apply delta to members (add: join_seq = assigned seq; remove; role)
8      if no member has role='admin' → promote member with MIN(join_seq)
9      groups.committed_epoch = envelope.epoch
10 seq = groups.next_seq;  groups.next_seq += 1
11 INSERT events row (ts = now)
12 fan out: for every device of every member (incl. sender's other
   devices, excl. the submitting device):
       INSERT mailbox(device, next_cursor++, 'event', group, seq)
13 COMMIT, then: wake live sync sockets; for offline devices with a push
   token, if NOT muted (mutes row: until IS NULL or until > now) →
   enqueue push {group, seq}
14 reply { "seq": seq, "ts": ts }
```

Ephemeral (`POST .../ephemeral`): steps 1 only, then relay to currently
connected member devices; never stored, never pushed, 204.

Welcome (`POST .../welcome`, body `{for: [address], mls, invite?}`):
consent = sender shares ≥1 group with target **or** a valid unspent
`contact` invite token issued by the target is supplied (mark spent).
Insert `mailbox(payload='welcome')` for each device of each target. 204.
(Same consent rule guards KeyPackage claims.)

## 6. Sync socket (§4.2)

`GET /v1/sync?cursor=<n>` upgrades to WebSocket. Text frames, one JSON
object each.

Server → client:
```json
{"t":"event","cursor":7,"group":"…","seq":42,"ts":…,"kind":"app","epoch":null,"roster":null,"mls":"…"}
{"t":"welcome","cursor":8,"mls":"…"}
{"t":"notice","cursor":9,"code":"member_deviceless","group":"…","member":"<account key>"}
{"t":"ephemeral","group":"…","mls":"…"}          // no cursor, live only
```
Client → server: `{"ack": <cursor>}` → set `acked_cursor = max(acked, n)`,
delete mailbox rows `cursor ≤ n` for this device.

On connect: replay mailbox rows with `cursor > ?cursor` in order, then
live tail. Notice codes in v0: `member_deviceless`, `member_deleted`
(account deletion), `device_evicted` (sent to the *account's other*
devices when one of theirs is evicted/revoked).

## 7. Remaining endpoint behaviors (delta to SPEC text)

- **register**: validate address grammar + uniqueness; verify device cert
  against supplied account key; require unspent `registration` invite
  (mark spent). Registration invites are minted only via the
  `qxp-server invite [--count N]` CLI subcommand (writes invite rows,
  prints URLs); on startup with zero users the server mints and logs one
  — that bootstraps the first user/operator. `POST /v1/invites` issues
  `contact` invites only. Re-registration with an existing `account_key` and a new
  address: allowed, reuses user row only if address unchanged — otherwise
  `address_taken`/new account per SPEC §1.2.
- **POST /v1/devices**: authenticated; verifies cert against the
  *account's* key; optional `ttl` seconds (clamped 1h–30d); replies with
  the new device's bearer token. Note: called by the *new* device with no
  token — accept unauthenticated **iff** cert verifies (the cert is the
  authorization).
- **DELETE /v1/devices/{id}**: own-account devices only; effects = §4.1.
- **keypackages publish**: replace-or-append up to
  `keypackages_per_device`; response `{ "unclaimed": <count> }` (pinned
  here; lets devices top-up without an extra endpoint). Packages older
  than 90 days are deleted lazily on claim/publish.
- **keypackage claim**: consent rule as in §5-welcome; one package per
  device of target, deleted on return; any device with zero → 409
  `keypackages_exhausted`, nothing consumed.
- **blobs**: stream body to `<blob_dir>/<id>` (random id), enforce
  `max_blob_mb` (413, partial file removed); GET streams with
  `immutable` cache headers; no auth on GET (capability id).
- **.well-known/qxp**: served by the binary itself; reverse proxy routes
  the path from the apex domain.

## 8. Jobs (tokio intervals)

- **Retention, hourly**: delete mailbox rows older than `mailbox_days`;
  delete `events` rows with no remaining mailbox reference; delete blob
  rows + files older than `mailbox_days`.
- **Eviction, daily**: devices where `ttl` expired or
  `last_active < now − device_idle_days` → delete device row (cascades
  KeyPackages), drop its mailbox; if its user now has zero devices →
  insert `member_deviceless` notice into the mailbox of every device of
  every co-member, per shared group.

## 9. Conformance suite (black-box, `tests/conformance/`)

Runs against a compiled binary on a temp dir. Cases (one test fn each):

`register_ok`, `register_bad_invite`, `register_dup_address`,
`register_bad_cert`, `login_ok`, `login_replay_window`,
`device_link_flow`, `device_revoke_effects`, `device_ttl_eviction`,
`account_delete_cascade`, `group_create`, `event_seq_monotonic`,
`commit_epoch_conflict`, `roster_requires_admin`,
`deviceless_remove_by_member`, `zero_admin_promotion`,
`ephemeral_not_stored`, `welcome_consent_invite`,
`welcome_consent_shared_group`, `keypackage_claim_exhausted`,
`keypackage_publish_count`, `sync_resume_lossless`,
`sync_ack_prunes_mailbox`, `mailbox_30d_retention`,
`mute_until_lazy_expiry`, `mute_account_level_all_devices`,
`push_muted_silent` (push via mock APNs endpoint), `blob_roundtrip`,
`blob_too_large`, `rate_limit_429`, `well_known_shape`,
plus invariant guards: `group_id_random_32`, `blob_url_absolute`,
`address_grammar`.

## 10. Milestones

| | Delivers (tests green) | Unblocks core phase |
|--|------------------------|--------------------|
| **S0** | skeleton: config, db, migrations; register/login/well-known; group create; event accept (steps 10-14 only); sync socket with cursor/ack | Phase 0 |
| **S1** | device endpoints + certs + ttl; invites (incl. `invite` CLI + zero-users bootstrap log); account delete; keypackages publish/claim; welcome routing + consent | Phases 1-2 |
| **S2** | full acceptance algorithm (roles, epoch conflict, deviceless remove, zero-admin promotion); notices; retention + eviction jobs | Phases 3, 5 |
| **S3** | blob store | Phase 4 |
| **S4** | push: APNs HTTP/2 (token auth, ES256 JWT), mute filtering, mock-APNs test mode (`QXP_PUSH_MOCK_URL` env) | Phase 6 |

Federation is not a milestone (`../FEDERATION.md` checklist activates it).

## 11. Deploy

Single static binary + systemd unit + the TOML; reverse proxy for TLS.
`scripts/backup.sh` = sqlite `VACUUM INTO` snapshot + blob dir rsync.
Ops runbook (`server/README.md`) due with S2.

## 12. Risks

1. APNs key in server config — fine while operator = vendor; extraction
   path documented (`../FEDERATION.md`), push module behind a trait.
2. SQLite write contention — single-writer pool + WAL from day one;
   measure at S2.
3. Single-server shortcuts — blocked by the invariant-guard tests (§9).
