//! qxp relay (`SPEC.md` §2): mailboxes, send tokens, the mailbox log, blobs
//! (§2.4), inactivity (§2.5), request inboxes (§3.4) and push (§6), stored
//! in SQLite. Serves plain HTTP; TLS terminates in front of it. `router`
//! maps each route to its handler; each handler checks capabilities and calls
//! a `Relay` method that runs the SQL (a handler may check the capability
//! before its `Relay` method, as `put_blob` does). The push sender lives in
//! `main.rs`.

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use qxp_protocol::blob::{self, BlobId};
use qxp_protocol::relay::{Capability, MailboxId, cap_hash};
use qxp_protocol::types::*;
use qxp_protocol::{b64, bounds, cbor};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, mpsc};

/// Milliseconds since the Unix epoch.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock after 1970").as_millis() as u64)
}

pub const DEFAULT_LIMITS: Limits = Limits { max_ttl: 7 * DAY_MS, max_packet: bounds::PACKET as u64 };

/// Read responses keep this much room for everything but the items.
const READ_OVERHEAD: usize = 32;
/// Upper bound on an item's encoding beyond its packet bytes.
const ITEM_OVERHEAD: usize = 80;
pub const MAX_WAIT_SECS: u64 = 25;
/// A device with a read in progress, or that ended one within this long, is
/// open (§6): its mailbox gets no pushes. Covers the moment between long polls.
pub const PUSH_GRACE_MS: u64 = 5_000;
/// At most one push per device this often.
pub const PUSH_EVERY_MS: u64 = 30_000;
/// Push services the relay sends to (§6); others are refused.
const PUSH_HOSTS: [&str; 4] = ["fcm.googleapis.com", ".push.services.mozilla.com", ".push.apple.com", ".notify.windows.com"];

/// Failure statuses of §2. No body. 405 is outside `Fail`: the router
/// answers a wrong method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    BadRequest,
    Unauthorized,
    NotFound,
    Conflict,
    TooLarge,
    /// The mailbox was deleted for inactivity (§2.5).
    Gone,
    Internal,
}

impl From<rusqlite::Error> for Fail {
    fn from(_: rusqlite::Error) -> Self {
        Fail::Internal
    }
}

impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        match self {
            Fail::BadRequest => StatusCode::BAD_REQUEST,
            Fail::Unauthorized => StatusCode::UNAUTHORIZED,
            Fail::NotFound => StatusCode::NOT_FOUND,
            Fail::Conflict => StatusCode::CONFLICT,
            Fail::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Fail::Gone => StatusCode::GONE,
            Fail::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
        .into_response()
    }
}

type R<T> = Result<T, Fail>;

// Run at every start. `CREATE ... IF NOT EXISTS` never changes a table that
// exists: a new column on a live relay needs its own `ALTER TABLE` here too.
// Deploys keep the database (scripts/deploy-relay.sh).
const SCHEMA: &str = "
-- Capabilities by hash (§2.1): never the capabilities themselves.
CREATE TABLE IF NOT EXISTS caps (
  hash    BLOB PRIMARY KEY,
  kind    TEXT NOT NULL,     -- invite | owner | send
  mailbox BLOB,              -- invite: the mailbox it created, once consumed
  active  INTEGER NOT NULL   -- 0: used (invite) or revoked (send token)
);
CREATE INDEX IF NOT EXISTS caps_mailbox ON caps (mailbox, kind);
-- `active_at` and `inactive_after` (NULL: the default): inactivity (§2.5).
CREATE TABLE IF NOT EXISTS mailboxes (
  id             BLOB PRIMARY KEY,
  owner_hash     BLOB NOT NULL,
  last           INTEGER NOT NULL, -- the newest packet's position (§2.3)
  active_at      INTEGER NOT NULL DEFAULT 0,
  inactive_after INTEGER
);
-- Mailboxes deleted for inactivity: their IDs answer 410 until the owner
-- re-creates them with the same owner capability (§2.5).
CREATE TABLE IF NOT EXISTS gone (
  id         BLOB PRIMARY KEY,
  deleted_at INTEGER NOT NULL,
  owner_hash BLOB
);
CREATE TABLE IF NOT EXISTS packets (
  mailbox     BLOB NOT NULL,
  position    INTEGER NOT NULL,
  packet      BLOB NOT NULL,
  accepted_at INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL,
  request     INTEGER NOT NULL DEFAULT 0, -- 1: in the request inbox (§3.4)
  PRIMARY KEY (mailbox, position)
);
CREATE INDEX IF NOT EXISTS packets_expiry ON packets (expires_at);
-- Blobs (§2.4), by ID; they expire by TTL only.
CREATE TABLE IF NOT EXISTS blobs (
  id         BLOB PRIMARY KEY,
  data       BLOB NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS blobs_expiry ON blobs (expires_at);
-- For the operator (qxp-relay mailboxes, ban): who registered each member
-- invite. A member's inviter is its consumed invite's issuer, through caps.
CREATE TABLE IF NOT EXISTS invites_issued (
  hash   BLOB PRIMARY KEY,
  issuer BLOB NOT NULL
);
-- Push (§6): each device's push endpoint, and when it was last pushed.
CREATE TABLE IF NOT EXISTS push (
  mailbox   BLOB NOT NULL,
  device_id BLOB NOT NULL,
  endpoint  TEXT NOT NULL,
  last_push INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (mailbox, device_id)
);
-- The relay's own values: its push signing key ('vapid_key').
CREATE TABLE IF NOT EXISTS settings (
  name  TEXT PRIMARY KEY,
  value BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS members (
  mailbox   BLOB PRIMARY KEY,
  joined_at INTEGER,
  banned    INTEGER NOT NULL DEFAULT 0
);
";

/// Brings an existing database to the current schema.
fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let columns =
        |table: &str| -> rusqlite::Result<Vec<String>> { conn.prepare(&format!("PRAGMA table_info({table})"))?.query_map([], |r| r.get(1))?.collect() };
    let gone = columns("gone")?;
    if !gone.iter().any(|c| c == "owner_hash") {
        conn.execute("ALTER TABLE gone ADD COLUMN owner_hash BLOB", [])?;
    }
    let members = columns("members")?;
    if members.iter().any(|c| c == "invited_by") {
        conn.execute("ALTER TABLE members DROP COLUMN invited_by", [])?;
    }
    let blobs = columns("blobs")?;
    if blobs.iter().any(|c| c == "mailbox") {
        conn.execute("DROP INDEX IF EXISTS blobs_mailbox", [])?;
        conn.execute("ALTER TABLE blobs DROP COLUMN mailbox", [])?;
    }
    Ok(())
}

/// A mailbox as the operator sees it.
#[derive(Debug, PartialEq, Eq)]
pub struct Member {
    pub mailbox: MailboxId,
    /// None for mailboxes created before the relay recorded it.
    pub joined_at: Option<u64>,
    pub invited_by: Option<MailboxId>,
    pub banned: bool,
}

pub struct Relay {
    db: Mutex<Connection>,
    limits: Limits,
    clock: Clock,
    /// Wakes long-polling readers after every accepted packet.
    appended: Notify,
    push: Option<Push>,
    /// Devices reading now: open reads, and when the last one ended. In
    /// memory only: a restart ends every read.
    reading: Mutex<HashMap<(MailboxId, [u8; 32]), Reading>>,
    /// Reads waiting now, with or without a device ID.
    waits: std::sync::atomic::AtomicUsize,
}

#[derive(Default)]
struct Reading {
    open: u32,
    ended: u64,
}

/// A read in progress for its device, until dropped: when the read answers,
/// or its client goes away.
struct ReadGuard<'a> {
    relay: &'a Relay,
    key: (MailboxId, [u8; 32]),
}

impl Drop for ReadGuard<'_> {
    fn drop(&mut self) {
        let now = (self.relay.clock)();
        let mut reading = self.relay.reading.lock().unwrap();
        let r = reading.entry(self.key).or_default();
        r.open -= 1;
        r.ended = now;
    }
}

/// A push to send: the device, and its endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushJob {
    pub mailbox: MailboxId,
    pub device_id: [u8; 32],
    pub endpoint: String,
}

struct Push {
    key: SigningKey,
    jobs: mpsc::UnboundedSender<PushJob>,
}

/// Whether the relay sends pushes to `endpoint`: https at a known push
/// service, so the relay cannot be made to call anything else.
pub fn is_push_endpoint(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("https://") else { return false };
    let host = rest.split('/').next().expect("split yields one");
    endpoint.len() <= 1024 && !host.contains(['@', ':']) && PUSH_HOSTS.iter().any(|h| if h.starts_with('.') { host.ends_with(h) } else { host == *h })
}

/// The `Authorization` header of a Web Push (RFC 8292): a JWT for the
/// endpoint's origin, valid 12 hours, signed with the relay's key.
pub fn vapid_header(key: &SigningKey, subject: &str, endpoint: &str, now_ms: u64) -> String {
    let rest = endpoint.strip_prefix("https://").expect("push endpoints are https");
    let aud = format!("https://{}", rest.split('/').next().expect("split yields one"));
    let header = b64::encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = b64::encode(format!(r#"{{"aud":"{aud}","exp":{},"sub":"{subject}"}}"#, now_ms / 1000 + 12 * 3600).as_bytes());
    let unsigned = format!("{header}.{claims}");
    let sig: Signature = key.sign(unsigned.as_bytes());
    let public = key.verifying_key().to_encoded_point(false);
    format!("vapid t={unsigned}.{}, k={}", b64::encode(&sig.to_bytes()), b64::encode(public.as_bytes()))
}

impl Relay {
    /// `limits.max_packet` must be at least 66560 (§2.1) and small enough
    /// that one item always fits in a read response.
    pub fn open(conn: Connection, limits: Limits, clock: Clock) -> rusqlite::Result<Self> {
        assert!(limits.max_packet >= bounds::PACKET as u64, "max_packet below 66560");
        assert!(limits.max_packet as usize <= bounds::READ_BODY - READ_OVERHEAD - ITEM_OVERHEAD, "max_packet does not fit a read response");
        assert!(limits.max_ttl > 0, "max_ttl must be positive");
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Relay { db: Mutex::new(conn), limits, clock, appended: Notify::new(), push: None, reading: Mutex::default(), waits: Default::default() })
    }

    /// Turns on pushes (§6), with the VAPID key kept in the database (made
    /// from `random` the first time). The caller sends the returned jobs.
    pub fn enable_push(&mut self, random: [u8; 32]) -> rusqlite::Result<mpsc::UnboundedReceiver<PushJob>> {
        let db = self.db.get_mut().unwrap_or_else(|e| e.into_inner());
        db.execute("INSERT OR IGNORE INTO settings (name, value) VALUES ('vapid_key', ?1)", [&random[..]])?;
        let secret: Vec<u8> = db.query_row("SELECT value FROM settings WHERE name = 'vapid_key'", [], |r| r.get(0))?;
        let key = SigningKey::from_slice(&secret).expect("a valid P-256 key");
        let (jobs, rx) = mpsc::unbounded_channel();
        self.push = Some(Push { key, jobs });
        Ok(rx)
    }

    /// The VAPID signing key, if pushes are on.
    pub fn push_signing_key(&self) -> Option<&SigningKey> {
        self.push.as_ref().map(|p| &p.key)
    }

    /// `GET /v0/push-key` (§6).
    pub fn push_key(&self) -> R<PushKey> {
        let p = self.push.as_ref().ok_or(Fail::NotFound)?;
        Ok(PushKey { key: p.key.verifying_key().to_encoded_point(false).as_bytes().to_vec() })
    }

    /// `PUT .../push` (§6).
    pub fn set_push(&self, mailbox: &MailboxId, owner_cap: &Capability, reg: &PushRegistration) -> R<()> {
        if self.push.is_none() {
            return Err(Fail::NotFound);
        }
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        match (&reg.provider, &reg.token) {
            (None, None) => {
                db.execute("DELETE FROM push WHERE mailbox = ?1 AND device_id = ?2", params![mailbox, reg.device_id])?;
            }
            (Some(p), Some(endpoint)) if p == "webpush" && is_push_endpoint(endpoint) => {
                db.execute(
                    "INSERT INTO push (mailbox, device_id, endpoint) VALUES (?1, ?2, ?3)
                     ON CONFLICT (mailbox, device_id) DO UPDATE SET endpoint = ?3",
                    params![mailbox, reg.device_id, endpoint],
                )?;
            }
            _ => return Err(Fail::BadRequest),
        }
        Ok(())
    }

    /// Forgets a device whose push service said it is gone.
    pub fn drop_push(&self, job: &PushJob) -> R<()> {
        self.db().execute("DELETE FROM push WHERE mailbox = ?1 AND device_id = ?2 AND endpoint = ?3", params![job.mailbox, job.device_id, job.endpoint])?;
        Ok(())
    }

    /// Queues a push to each registered device of `mailbox` that was not
    /// pushed recently, unless one of its devices is open.
    fn push_mailbox(&self, db: &Connection, mailbox: &MailboxId) -> R<()> {
        let Some(push) = &self.push else { return Ok(()) };
        let now = (self.clock)();
        if self.is_open(mailbox, now) {
            return Ok(());
        }
        let due: Vec<(Vec<u8>, String)> = db
            .prepare_cached("SELECT device_id, endpoint FROM push WHERE mailbox = ?1 AND last_push <= ?2")?
            .query_map(params![mailbox, now.saturating_sub(PUSH_EVERY_MS)], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, endpoint) in due {
            let device_id: [u8; 32] = id.try_into().expect("push device IDs are 32 bytes");
            db.prepare_cached("UPDATE push SET last_push = ?3 WHERE mailbox = ?1 AND device_id = ?2")?.execute(params![mailbox, device_id, now])?;
            let _ = push.jobs.send(PushJob { mailbox: *mailbox, device_id, endpoint });
        }
        Ok(())
    }

    /// How many reads are in progress now (§2.3, §6).
    pub fn open_reads(&self) -> usize {
        self.reading.lock().unwrap().values().map(|r| r.open as usize).sum()
    }

    /// How many reads are waiting at the relay now, with or without a
    /// device ID. For tests of long polling.
    pub fn waits(&self) -> usize {
        self.waits.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Whether a device of `mailbox` is open: a read in progress, or one
    /// just ended (§6). Forgets devices of any mailbox that are not.
    fn is_open(&self, mailbox: &MailboxId, now: u64) -> bool {
        let mut reading = self.reading.lock().unwrap();
        reading.retain(|_, r| r.open > 0 || now.saturating_sub(r.ended) < PUSH_GRACE_MS);
        reading.keys().any(|(m, _)| m == mailbox)
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Admin: stores a provisioning invite.
    pub fn add_invite(&self, invite_cap: &Capability) -> R<()> {
        let n = self.db().execute("INSERT OR IGNORE INTO caps (hash, kind, mailbox, active) VALUES (?1, 'invite', NULL, 1)", params![cap_hash(invite_cap)])?;
        if n == 0 { Err(Fail::Conflict) } else { Ok(()) }
    }

    /// `POST .../invites` (§2.1): a mailbox owner adds an invite, known by its
    /// hash. Adding it again, even after it was used, changes nothing.
    pub fn add_member_invite(&self, mailbox: &MailboxId, owner_cap: &Capability, hash: &[u8; 32]) -> R<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        self.check_owner(&tx, mailbox, owner_cap)?;
        let kind: Option<String> = tx.query_row("SELECT kind FROM caps WHERE hash = ?1", [hash], |r| r.get(0)).optional()?;
        match kind.as_deref() {
            None => {
                tx.execute("INSERT INTO caps (hash, kind, mailbox, active) VALUES (?1, 'invite', NULL, 1)", [hash])?;
                tx.execute("INSERT OR IGNORE INTO invites_issued (hash, issuer) VALUES (?1, ?2)", params![hash, mailbox])?;
            }
            Some("invite") => {}
            Some(_) => return Err(Fail::Conflict),
        }
        tx.commit()?;
        Ok(())
    }

    /// `POST /v0/mailboxes` (§2.1).
    pub fn create_mailbox(&self, cap: &Capability, req: &CreateMailbox) -> R<CreateMailboxResponse> {
        let invite = cap_hash(cap);
        let mut db = self.db();
        let tx = db.transaction()?;
        // A mailbox the operator removed is not made again (§2.1).
        if tx.query_row("SELECT 1 FROM members WHERE mailbox = ?1 AND banned = 1", [&req.mailbox_id], |_| Ok(())).optional()?.is_some() {
            return Err(Fail::Conflict);
        }
        // A mailbox deleted for inactivity is re-created by its owner's
        // capability (§2.5); any other capability gets 410.
        let tomb: Option<Option<Vec<u8>>> = tx.query_row("SELECT owner_hash FROM gone WHERE id = ?1", [&req.mailbox_id], |r| r.get(0)).optional()?;
        if let Some(hash) = tomb {
            let matches = hash.as_deref() == Some(&cap_hash(cap)[..]) && hash.as_deref() == Some(&req.owner_cap_hash[..]);
            if !matches {
                return Err(Fail::Gone);
            }
            let hash_used = tx.query_row("SELECT 1 FROM caps WHERE hash = ?1", [&req.owner_cap_hash], |_| Ok(())).optional()?.is_some();
            if hash_used {
                return Err(Fail::Conflict);
            }
            tx.execute(
                "INSERT INTO mailboxes (id, owner_hash, last, active_at) VALUES (?1, ?2, 0, ?3)",
                params![req.mailbox_id, req.owner_cap_hash, (self.clock)()],
            )?;
            tx.execute("INSERT INTO caps (hash, kind, mailbox, active) VALUES (?1, 'owner', ?2, 1)", params![req.owner_cap_hash, req.mailbox_id])?;
            tx.execute("INSERT OR REPLACE INTO members (mailbox, joined_at, banned) VALUES (?1, ?2, 0)", params![req.mailbox_id, (self.clock)()])?;
            tx.execute("DELETE FROM gone WHERE id = ?1", [&req.mailbox_id])?;
            tx.commit()?;
            return Ok(CreateMailboxResponse { limits: self.limits });
        }
        let row: Option<(Option<Vec<u8>>, bool)> =
            tx.query_row("SELECT mailbox, active FROM caps WHERE hash = ?1 AND kind = 'invite'", [&invite], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let owner: Option<Vec<u8>> = tx.query_row("SELECT owner_hash FROM mailboxes WHERE id = ?1", [&req.mailbox_id], |r| r.get(0)).optional()?;
        match row {
            None => return Err(Fail::Unauthorized),
            // Consumed: only a retry of the creation it did succeeds.
            Some((Some(mb), false)) => {
                if mb != req.mailbox_id || owner.as_deref() != Some(&req.owner_cap_hash[..]) {
                    return Err(Fail::Conflict);
                }
            }
            Some((_, true)) => {
                let hash_used = tx.query_row("SELECT 1 FROM caps WHERE hash = ?1", [&req.owner_cap_hash], |_| Ok(())).optional()?.is_some();
                if owner.is_some() || hash_used {
                    return Err(Fail::Conflict);
                }
                tx.execute(
                    "INSERT INTO mailboxes (id, owner_hash, last, active_at) VALUES (?1, ?2, 0, ?3)",
                    params![req.mailbox_id, req.owner_cap_hash, (self.clock)()],
                )?;
                tx.execute("INSERT INTO caps (hash, kind, mailbox, active) VALUES (?1, 'owner', ?2, 1)", params![req.owner_cap_hash, req.mailbox_id])?;
                tx.execute("UPDATE caps SET active = 0, mailbox = ?2 WHERE hash = ?1", params![invite, req.mailbox_id])?;
                tx.execute("INSERT OR REPLACE INTO members (mailbox, joined_at, banned) VALUES (?1, ?2, 0)", params![req.mailbox_id, (self.clock)()])?;
            }
            // Withdrawn before use: its issuer was banned.
            Some((None, false)) => return Err(Fail::Unauthorized),
        }
        tx.commit()?;
        Ok(CreateMailboxResponse { limits: self.limits })
    }

    /// Operator: every mailbox, oldest first.
    pub fn members(&self) -> R<Vec<Member>> {
        let db = self.db();
        let mut stmt = db.prepare(
            "SELECT m.id, s.joined_at, COALESCE(s.banned, 0),
                    (SELECT i.issuer FROM caps c JOIN invites_issued i ON i.hash = c.hash
                     WHERE c.mailbox = m.id AND c.kind = 'invite')
             FROM mailboxes m LEFT JOIN members s ON s.mailbox = m.id
             ORDER BY COALESCE(s.joined_at, 0), m.id",
        )?;
        let rows = stmt.query_map([], |r| {
            let id: Vec<u8> = r.get(0)?;
            let by: Option<Vec<u8>> = r.get(3)?;
            Ok(Member {
                mailbox: id.try_into().expect("mailbox IDs are 32 bytes"),
                joined_at: r.get(1)?,
                invited_by: by.map(|b| b.try_into().expect("mailbox IDs are 32 bytes")),
                banned: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Operator: removes a mailbox for good. Its packets go, its owner
    /// capability and send tokens stop working, and invites it registered
    /// but nobody used yet are withdrawn. The mailbox ID stays taken, so the
    /// same profile cannot come back at this relay. Blobs expire by TTL only
    /// (§2.4). False if unknown.
    pub fn ban(&self, mailbox: &MailboxId) -> R<bool> {
        let mut db = self.db();
        let tx = db.transaction()?;
        if tx.query_row("SELECT 1 FROM mailboxes WHERE id = ?1", [mailbox], |_| Ok(())).optional()?.is_none() {
            return Ok(false);
        }
        tx.execute("DELETE FROM packets WHERE mailbox = ?1", [mailbox])?;
        tx.execute("DELETE FROM push WHERE mailbox = ?1", [mailbox])?;
        tx.execute("DELETE FROM caps WHERE mailbox = ?1 AND kind IN ('owner', 'send')", [mailbox])?;
        tx.execute(
            "UPDATE caps SET active = 0 WHERE kind = 'invite' AND active = 1 AND mailbox IS NULL
             AND hash IN (SELECT hash FROM invites_issued WHERE issuer = ?1)",
            [mailbox],
        )?;
        tx.execute("INSERT INTO members (mailbox, banned) VALUES (?1, 1) ON CONFLICT (mailbox) DO UPDATE SET banned = 1", [mailbox])?;
        tx.commit()?;
        Ok(true)
    }

    /// Checks the owner capability; a request with it is activity (§2.5),
    /// noted at most hourly.
    fn check_owner(&self, db: &Connection, mailbox: &MailboxId, owner_cap: &Capability) -> R<()> {
        db.query_row("SELECT 1 FROM caps WHERE hash = ?1 AND kind = 'owner' AND mailbox = ?2", params![cap_hash(owner_cap), mailbox], |_| Ok(()))
            .optional()?
            .ok_or_else(|| Self::refused(db, mailbox))?;
        let now = (self.clock)();
        db.prepare_cached("UPDATE mailboxes SET active_at = ?2 WHERE id = ?1 AND active_at < ?3")?.execute(params![
            mailbox,
            now,
            now.saturating_sub(3_600_000)
        ])?;
        Ok(())
    }

    /// Why a capability for `mailbox` fails: 410 once the mailbox was
    /// deleted for inactivity, else 401 (§2.5).
    fn refused(db: &Connection, mailbox: &MailboxId) -> Fail {
        match db.query_row("SELECT 1 FROM gone WHERE id = ?1", [mailbox], |_| Ok(())).optional() {
            Ok(Some(())) => Fail::Gone,
            Ok(None) => Fail::Unauthorized,
            Err(_) => Fail::Internal,
        }
    }

    /// `GET .../expiry` (§2.5).
    pub fn expiry(&self, mailbox: &MailboxId, owner_cap: &Capability) -> R<ExpiryResponse> {
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        let (active_at, after): (u64, Option<u64>) =
            db.query_row("SELECT active_at, inactive_after FROM mailboxes WHERE id = ?1", [mailbox], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(ExpiryResponse { active_at, inactive_after: after.unwrap_or(INACTIVE_DEFAULT) })
    }

    /// `PUT .../expiry` (§2.5).
    pub fn set_expiry(&self, mailbox: &MailboxId, owner_cap: &Capability, req: &ExpiryRequest) -> R<()> {
        if !(INACTIVE_MIN..=INACTIVE_MAX).contains(&req.inactive_after) {
            return Err(Fail::BadRequest);
        }
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        db.execute("UPDATE mailboxes SET inactive_after = ?2 WHERE id = ?1", params![mailbox, req.inactive_after])?;
        Ok(())
    }

    /// `POST .../send-tokens` (§2.2).
    pub fn register(&self, mailbox: &MailboxId, owner_cap: &Capability, token: &Capability) -> R<()> {
        let hash = cap_hash(token);
        let mut db = self.db();
        let tx = db.transaction()?;
        self.check_owner(&tx, mailbox, owner_cap)?;
        let row: Option<(String, Option<Vec<u8>>)> =
            tx.query_row("SELECT kind, mailbox FROM caps WHERE hash = ?1", [&hash], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        match row {
            None => {
                tx.execute("INSERT INTO caps (hash, kind, mailbox, active) VALUES (?1, 'send', ?2, 1)", params![hash, mailbox])?;
            }
            Some((kind, Some(mb))) if kind == "send" && mb == mailbox => {
                tx.execute("UPDATE caps SET active = 1 WHERE hash = ?1", [&hash])?;
            }
            Some(_) => return Err(Fail::Conflict),
        }
        tx.commit()?;
        Ok(())
    }

    /// `POST .../send-tokens/revoke` (§2.2).
    pub fn revoke(&self, mailbox: &MailboxId, owner_cap: &Capability, token: &Capability) -> R<()> {
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        db.execute("UPDATE caps SET active = 0 WHERE hash = ?1 AND kind = 'send' AND mailbox = ?2", params![cap_hash(token), mailbox])?;
        Ok(())
    }

    /// `POST .../packets` (§2.3).
    pub fn submit(&self, mailbox: &MailboxId, send_token: &Capability, req: &SubmitPacket) -> R<SubmitResponse> {
        if req.ttl == 0 {
            return Err(Fail::BadRequest);
        }
        if req.packet.len() as u64 > self.limits.max_packet {
            return Err(Fail::TooLarge);
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.query_row(
            "SELECT 1 FROM caps WHERE hash = ?1 AND kind = 'send' AND mailbox = ?2 AND active = 1",
            params![cap_hash(send_token), mailbox],
            |_| Ok(()),
        )
        .optional()?
        .ok_or_else(|| Self::refused(&tx, mailbox))?;
        let last: u64 = tx.query_row("SELECT last FROM mailboxes WHERE id = ?1", [mailbox], |r| r.get(0))?;
        let accepted_at = (self.clock)();
        let out = SubmitResponse { position: last + 1, accepted_at, expires_at: accepted_at + req.ttl.min(self.limits.max_ttl) };
        tx.execute(
            "INSERT INTO packets (mailbox, position, packet, accepted_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![mailbox, out.position, req.packet, out.accepted_at, out.expires_at],
        )?;
        tx.execute("UPDATE mailboxes SET last = ?2 WHERE id = ?1", params![mailbox, out.position])?;
        tx.commit()?;
        if !req.quiet {
            self.push_mailbox(&db, mailbox)?;
        }
        drop(db);
        self.appended.notify_waiters();
        Ok(out)
    }

    /// `POST .../requests` (§3.4): no capability, at most 7 held at once.
    pub fn submit_request(&self, mailbox: &MailboxId, req: &SubmitRequest) -> R<()> {
        if req.packet.len() as u64 > self.limits.max_packet {
            return Err(Fail::TooLarge);
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        // A removed mailbox keeps its row but takes nothing (§2.1).
        let Some(last) = tx
            .query_row("SELECT last FROM mailboxes WHERE id = ?1 AND id NOT IN (SELECT mailbox FROM members WHERE banned = 1)", [mailbox], |r| {
                r.get::<_, u64>(0)
            })
            .optional()?
        else {
            return Err(Self::refused(&tx, mailbox));
        };
        let accepted_at = (self.clock)();
        let held: u64 =
            tx.query_row("SELECT count(*) FROM packets WHERE mailbox = ?1 AND request = 1 AND expires_at > ?2", params![mailbox, accepted_at], |r| r.get(0))?;
        if held >= bounds::REQUESTS as u64 {
            return Err(Fail::Conflict);
        }
        tx.execute(
            "INSERT INTO packets (mailbox, position, packet, accepted_at, expires_at, request) VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![mailbox, last + 1, req.packet, accepted_at, accepted_at + REQUEST_TTL],
        )?;
        tx.execute("UPDATE mailboxes SET last = ?2 WHERE id = ?1", params![mailbox, last + 1])?;
        tx.commit()?;
        self.push_mailbox(&db, mailbox)?;
        drop(db);
        self.appended.notify_waiters();
        Ok(())
    }

    /// `POST .../requests/release` (§3.4): deletes a request, freeing its place.
    pub fn release_request(&self, mailbox: &MailboxId, owner_cap: &Capability, req: &ReleaseRequest) -> R<()> {
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        // No position exceeds i64::MAX (SQLite's integer range).
        db.execute("DELETE FROM packets WHERE mailbox = ?1 AND position = ?2 AND request = 1", params![mailbox, req.position.min(i64::MAX as u64)])?;
        Ok(())
    }

    /// `GET .../packets` without waiting (§2.3).
    pub fn read(&self, mailbox: &MailboxId, owner_cap: &Capability, after: u64) -> R<ReadResponse> {
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        let last: u64 = db.query_row("SELECT last FROM mailboxes WHERE id = ?1", [mailbox], |r| r.get(0))?;
        let mut stmt = db.prepare_cached(
            "SELECT position, packet, accepted_at, expires_at, request FROM packets
             WHERE mailbox = ?1 AND position > ?2 AND expires_at > ?3
             ORDER BY position LIMIT ?4",
        )?;
        let mut rows = stmt.query(params![mailbox, after, (self.clock)(), bounds::READ_ITEMS as u64])?;
        let mut items = Vec::new();
        let mut budget = bounds::READ_BODY - READ_OVERHEAD;
        while let Some(r) = rows.next()? {
            let packet: Vec<u8> = r.get(1)?;
            let Some(rest) = budget.checked_sub(packet.len() + ITEM_OVERHEAD) else { break };
            budget = rest;
            items.push(ReadItem { packet, position: r.get(0)?, accepted_at: r.get(2)?, expires_at: r.get(3)?, request: r.get(4)? });
        }
        Ok(ReadResponse { last, items })
    }

    /// Counts `device` as reading until the guard drops, so it gets no
    /// push meanwhile (§2.3, §6).
    fn start_reading(&self, mailbox: &MailboxId, device: [u8; 32]) -> ReadGuard<'_> {
        let key = (*mailbox, device);
        self.reading.lock().unwrap().entry(key).or_default().open += 1;
        ReadGuard { relay: self, key }
    }

    /// `GET .../packets`, long-polling up to `wait`. `device` is the reader's
    /// push ID, if it gave one.
    pub async fn read_wait(&self, mailbox: &MailboxId, owner_cap: &Capability, after: u64, wait: Duration, device: Option<[u8; 32]>) -> R<ReadResponse> {
        // Reading while this runs; dropped with it if the client goes away.
        let _reading = match device {
            Some(d) => {
                self.check_owner(&self.db(), mailbox, owner_cap)?;
                Some(self.start_reading(mailbox, d))
            }
            None => None,
        };
        self.read_wait_inner(mailbox, owner_cap, after, wait).await
    }

    async fn read_wait_inner(&self, mailbox: &MailboxId, owner_cap: &Capability, after: u64, wait: Duration) -> R<ReadResponse> {
        struct Wait<'a>(&'a std::sync::atomic::AtomicUsize);
        impl Drop for Wait<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
        self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let _waiting = Wait(&self.waits);
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let notified = self.appended.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let res = self.read(mailbox, owner_cap, after)?;
            if !res.items.is_empty() || tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Ok(res);
            }
        }
    }

    /// `PUT .../blobs/{blob_id}` (§2.4). Storing it again moves its expiry
    /// later.
    pub fn put_blob(&self, mailbox: &MailboxId, owner_cap: &Capability, id: &BlobId, data: &[u8]) -> R<BlobResponse> {
        if data.len() > bounds::BLOB {
            return Err(Fail::TooLarge);
        }
        if blob::blob_id(data) != *id {
            return Err(Fail::BadRequest);
        }
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        let expires_at = (self.clock)() + self.limits.max_ttl;
        // The ID is the data's hash, so a stored blob already has these bytes.
        db.execute(
            "INSERT INTO blobs (id, data, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (id) DO UPDATE SET expires_at = max(expires_at, ?3)",
            params![id, data, expires_at],
        )?;
        Ok(BlobResponse { expires_at })
    }

    /// `GET /v0/blobs/{blob_id}` (§2.4): no capability.
    pub fn get_blob(&self, id: &BlobId) -> R<Vec<u8>> {
        self.db()
            .query_row("SELECT data FROM blobs WHERE id = ?1 AND expires_at > ?2", params![id, (self.clock)()], |r| r.get(0))
            .optional()?
            .ok_or(Fail::NotFound)
    }

    /// Deletes expired packets and blobs, and mailboxes unused for longer
    /// than their period (§2.5). Reads already skip expired items.
    pub fn purge_expired(&self) -> R<usize> {
        let mut db = self.db();
        let now = (self.clock)();
        let n = db.execute("DELETE FROM packets WHERE expires_at <= ?1", [now])? + db.execute("DELETE FROM blobs WHERE expires_at <= ?1", [now])?;
        let unused: Vec<(Vec<u8>, Vec<u8>)> = db
            // A removed mailbox stays removed (401, 409), not gone (410).
            .prepare(
                "SELECT id, owner_hash FROM mailboxes WHERE active_at + COALESCE(inactive_after, ?2) <= ?1
                 AND id NOT IN (SELECT mailbox FROM members WHERE banned = 1)",
            )?
            .query_map(params![now, INACTIVE_DEFAULT], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, owner_hash) in &unused {
            let tx = db.transaction()?;
            for table in ["packets", "push"] {
                tx.execute(&format!("DELETE FROM {table} WHERE mailbox = ?1"), [id])?;
            }
            tx.execute("DELETE FROM caps WHERE mailbox = ?1 AND kind IN ('owner', 'send')", [id])?;
            tx.execute("DELETE FROM mailboxes WHERE id = ?1", [id])?;
            tx.execute("INSERT OR REPLACE INTO gone (id, deleted_at, owner_hash) VALUES (?1, ?2, ?3)", params![id, now, owner_hash])?;
            tx.commit()?;
        }
        Ok(n + unused.len())
    }
}

// --- HTTP --------------------------------------------------------------------

pub fn router(relay: Arc<Relay>) -> Router {
    Router::new()
        // §2.1: an invite capability creates; the owner capability adds invites.
        .route("/v0/mailboxes", post(create_mailbox))
        .route("/v0/mailboxes/{id}/invites", post(add_member_invite))
        // §2.2: owner capability.
        .route("/v0/mailboxes/{id}/send-tokens", post(register))
        .route("/v0/mailboxes/{id}/send-tokens/revoke", post(revoke))
        // §2.3: a send token submits, the owner capability reads.
        .route("/v0/mailboxes/{id}/packets", post(submit).get(read))
        // §3.4: no capability submits; the owner capability releases.
        .route("/v0/mailboxes/{id}/requests", post(submit_request))
        .route("/v0/mailboxes/{id}/requests/release", post(release_request))
        // §6: owner capability; the key needs none.
        .route("/v0/mailboxes/{id}/push", put(set_push))
        .route("/v0/push-key", get(push_key))
        // §2.5: owner capability.
        .route("/v0/mailboxes/{id}/expiry", put(set_expiry).get(get_expiry))
        // §2.4: the owner capability uploads; fetching needs none.
        .route("/v0/mailboxes/{id}/blobs/{blob}", put(put_blob))
        .route("/v0/blobs/{blob}", get(get_blob))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(DefaultBodyLimit::max(bounds::SUBMIT_BODY))
        .layer(middleware::from_fn(cors))
        .with_state(relay)
}

/// §2: any web origin may call the relay; preflights need no capability.
async fn cors(req: axum::extract::Request, next: Next) -> Response {
    let mut resp = if req.method() == Method::OPTIONS {
        let mut r = StatusCode::NO_CONTENT.into_response();
        let h = r.headers_mut();
        h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, PUT"));
        h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("Authorization, Content-Type"));
        h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("86400"));
        r
    } else {
        next.run(req).await
    };
    let h = resp.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    resp
}

fn ok<T: serde::Serialize>(v: &T) -> Response {
    ([(header::CONTENT_TYPE, "application/cbor")], cbor::to_vec(v)).into_response()
}

fn auth(headers: &HeaderMap) -> R<Capability> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let Some(v) = values.next() else { return Err(Fail::Unauthorized) };
    if values.next().is_some() {
        return Err(Fail::BadRequest);
    }
    let token = v.to_str().ok().and_then(|s| s.strip_prefix("qxp ")).ok_or(Fail::BadRequest)?;
    b64::decode32(token).ok_or(Fail::BadRequest)
}

fn mailbox(id: &str) -> R<MailboxId> {
    b64::decode32(id).ok_or(Fail::BadRequest)
}

fn body<T: serde::de::DeserializeOwned>(b: &[u8], max: usize) -> R<T> {
    if b.len() > max {
        return Err(Fail::TooLarge);
    }
    cbor::from_slice(b, max).map_err(|_| Fail::BadRequest)
}

/// `after`, `wait`, and `device` (§2.3). Other parameters are ignored;
/// repeats are not.
fn read_params(query: Option<&str>) -> R<(u64, u64, Option<[u8; 32]>)> {
    let (mut after, mut wait, mut device) = (None, None, None);
    for kv in query.unwrap_or("").split('&').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        if k == "device" {
            if device.is_some() {
                return Err(Fail::BadRequest);
            }
            device = Some(b64::decode32(v).ok_or(Fail::BadRequest)?);
            continue;
        }
        let slot = match k {
            "after" => &mut after,
            "wait" => &mut wait,
            _ => continue,
        };
        if slot.is_some() || v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()) {
            return Err(Fail::BadRequest);
        }
        *slot = Some(v.parse::<u64>().map_err(|_| Fail::BadRequest)?);
    }
    let wait = wait.unwrap_or(0);
    if wait > MAX_WAIT_SECS {
        return Err(Fail::BadRequest);
    }
    // No position exceeds i64::MAX (SQLite's integer range).
    Ok((after.unwrap_or(0).min(i64::MAX as u64), wait, device))
}

async fn create_mailbox(State(relay): State<Arc<Relay>>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let req: CreateMailbox = body(&b, bounds::OBJECT)?;
    Ok(ok(&relay.create_mailbox(&auth(&headers)?, &req)?))
}

async fn add_member_invite(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: InviteBody = body(&b, bounds::OBJECT)?;
    relay.add_member_invite(&mb, &cap, &req.invite_cap_hash)?;
    Ok(ok(&Empty {}))
}

async fn register(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: SendTokenBody = body(&b, bounds::OBJECT)?;
    relay.register(&mb, &cap, &req.send_token)?;
    Ok(ok(&Empty {}))
}

async fn revoke(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: SendTokenBody = body(&b, bounds::OBJECT)?;
    relay.revoke(&mb, &cap, &req.send_token)?;
    Ok(ok(&Empty {}))
}

async fn submit(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: SubmitPacket = body(&b, bounds::SUBMIT_BODY)?;
    Ok(ok(&relay.submit(&mb, &cap, &req)?))
}

async fn submit_request(State(relay): State<Arc<Relay>>, Path(id): Path<String>, b: Bytes) -> R<Response> {
    let mb = mailbox(&id)?;
    let req: SubmitRequest = body(&b, bounds::SUBMIT_BODY)?;
    relay.submit_request(&mb, &req)?;
    Ok(ok(&Empty {}))
}

async fn release_request(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: ReleaseRequest = body(&b, bounds::OBJECT)?;
    relay.release_request(&mb, &cap, &req)?;
    Ok(ok(&Empty {}))
}

async fn read(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, RawQuery(q): RawQuery) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let (after, wait, device) = read_params(q.as_deref())?;
    Ok(ok(&relay.read_wait(&mb, &cap, after, Duration::from_secs(wait), device).await?))
}

async fn set_push(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: PushRegistration = body(&b, bounds::OBJECT)?;
    relay.set_push(&mb, &cap, &req)?;
    Ok(ok(&Empty {}))
}

async fn get_expiry(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    Ok(ok(&relay.expiry(&mb, &cap)?))
}

async fn set_expiry(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: ExpiryRequest = body(&b, bounds::OBJECT)?;
    relay.set_expiry(&mb, &cap, &req)?;
    Ok(ok(&Empty {}))
}

async fn push_key(State(relay): State<Arc<Relay>>) -> R<Response> {
    Ok(ok(&relay.push_key()?))
}

/// Checks the capability before reading the body: a stranger cannot make
/// the relay hold 64 MiB.
async fn put_blob(State(relay): State<Arc<Relay>>, Path((id, blob)): Path<(String, String)>, headers: HeaderMap, body: Body) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let blob = b64::decode32(&blob).ok_or(Fail::BadRequest)?;
    relay.check_owner(&relay.db(), &mb, &cap)?;
    let b = axum::body::to_bytes(body, bounds::BLOB).await.map_err(|_| Fail::TooLarge)?;
    Ok(ok(&relay.put_blob(&mb, &cap, &blob, &b)?))
}

async fn get_blob(State(relay): State<Arc<Relay>>, Path(blob): Path<String>) -> R<Response> {
    let blob = b64::decode32(&blob).ok_or(Fail::BadRequest)?;
    let data = relay.get_blob(&blob)?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream")], data).into_response())
}
