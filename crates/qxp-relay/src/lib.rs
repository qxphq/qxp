//! qxp relay (`SPEC.md` §2): mailboxes, send tokens, and the packet log,
//! stored in SQLite. Serves plain HTTP; TLS terminates in front of it.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use qxp_protocol::relay::{Capability, MailboxId, cap_hash};
use qxp_protocol::types::*;
use qxp_protocol::{b64, bounds, cbor};
use rusqlite::{Connection, OptionalExtension, params};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// Milliseconds since the Unix epoch.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock after 1970").as_millis()
            as u64
    })
}

pub const DEFAULT_LIMITS: Limits = Limits { max_ttl: 604_800_000, max_packet: bounds::PACKET as u64 };

/// Read responses keep this much room for everything but the items.
const READ_OVERHEAD: usize = 32;
/// Upper bound on an item's encoding beyond its packet bytes.
const ITEM_OVERHEAD: usize = 80;
pub const MAX_WAIT_SECS: u64 = 25;

/// Failure statuses of §2. No body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    BadRequest,
    Unauthorized,
    Conflict,
    TooLarge,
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
            Fail::Conflict => StatusCode::CONFLICT,
            Fail::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Fail::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
        .into_response()
    }
}

type R<T> = Result<T, Fail>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS caps (
  hash    BLOB PRIMARY KEY,
  kind    TEXT NOT NULL,     -- invite | owner | send
  mailbox BLOB,              -- invite: the mailbox it created, once consumed
  active  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS caps_mailbox ON caps (mailbox, kind);
CREATE TABLE IF NOT EXISTS mailboxes (
  id         BLOB PRIMARY KEY,
  owner_hash BLOB NOT NULL,
  last       INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS packets (
  mailbox     BLOB NOT NULL,
  position    INTEGER NOT NULL,
  packet      BLOB NOT NULL,
  accepted_at INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL,
  PRIMARY KEY (mailbox, position)
);
CREATE INDEX IF NOT EXISTS packets_expiry ON packets (expires_at);
-- For the operator (qxp-relay mailboxes, ban): who registered each member
-- invite, and when each mailbox joined and through whose invite.
CREATE TABLE IF NOT EXISTS invites_issued (
  hash   BLOB PRIMARY KEY,
  issuer BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS members (
  mailbox    BLOB PRIMARY KEY,
  joined_at  INTEGER,
  invited_by BLOB,           -- NULL: an operator's provisioning record
  banned     INTEGER NOT NULL DEFAULT 0
);
";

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
}

impl Relay {
    /// `limits.max_packet` must be at least 66560 (§2.1) and small enough
    /// that one item always fits in a read response.
    pub fn open(conn: Connection, limits: Limits, clock: Clock) -> rusqlite::Result<Self> {
        assert!(limits.max_packet >= bounds::PACKET as u64, "max_packet below 66560");
        assert!(
            limits.max_packet as usize <= bounds::READ_BODY - READ_OVERHEAD - ITEM_OVERHEAD,
            "max_packet does not fit a read response"
        );
        assert!(limits.max_ttl > 0, "max_ttl must be positive");
        conn.execute_batch(SCHEMA)?;
        Ok(Relay { db: Mutex::new(conn), limits, clock, appended: Notify::new() })
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Admin: stores a provisioning invite.
    pub fn add_invite(&self, invite_cap: &Capability) -> R<()> {
        let n = self.db().execute(
            "INSERT OR IGNORE INTO caps (hash, kind, mailbox, active) VALUES (?1, 'invite', NULL, 1)",
            params![cap_hash(invite_cap)],
        )?;
        if n == 0 { Err(Fail::Conflict) } else { Ok(()) }
    }

    /// `POST .../invites` (§2.1): a mailbox owner adds an invite, known by its
    /// hash. Adding it again, even after it was used, changes nothing.
    pub fn add_member_invite(&self, mailbox: &MailboxId, owner_cap: &Capability, hash: &[u8; 32]) -> R<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        Self::check_owner(&tx, mailbox, owner_cap)?;
        let kind: Option<String> =
            tx.query_row("SELECT kind FROM caps WHERE hash = ?1", [hash], |r| r.get(0)).optional()?;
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
    pub fn create_mailbox(&self, invite_cap: &Capability, req: &CreateMailbox) -> R<CreateMailboxResponse> {
        let invite = cap_hash(invite_cap);
        let mut db = self.db();
        let tx = db.transaction()?;
        let row: Option<(Option<Vec<u8>>, bool)> = tx
            .query_row("SELECT mailbox, active FROM caps WHERE hash = ?1 AND kind = 'invite'", [&invite], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let owner: Option<Vec<u8>> = tx
            .query_row("SELECT owner_hash FROM mailboxes WHERE id = ?1", [&req.mailbox_id], |r| r.get(0))
            .optional()?;
        match row {
            None => return Err(Fail::Unauthorized),
            // Consumed: only a retry of the creation it did succeeds.
            Some((Some(mb), false)) => {
                if mb != req.mailbox_id || owner.as_deref() != Some(&req.owner_cap_hash[..]) {
                    return Err(Fail::Conflict);
                }
            }
            Some((_, true)) => {
                let hash_used = tx
                    .query_row("SELECT 1 FROM caps WHERE hash = ?1", [&req.owner_cap_hash], |_| Ok(()))
                    .optional()?
                    .is_some();
                if owner.is_some() || hash_used {
                    return Err(Fail::Conflict);
                }
                tx.execute(
                    "INSERT INTO mailboxes (id, owner_hash, last) VALUES (?1, ?2, 0)",
                    params![req.mailbox_id, req.owner_cap_hash],
                )?;
                tx.execute(
                    "INSERT INTO caps (hash, kind, mailbox, active) VALUES (?1, 'owner', ?2, 1)",
                    params![req.owner_cap_hash, req.mailbox_id],
                )?;
                tx.execute("UPDATE caps SET active = 0, mailbox = ?2 WHERE hash = ?1", params![invite, req.mailbox_id])?;
                let issuer: Option<Vec<u8>> = tx
                    .query_row("SELECT issuer FROM invites_issued WHERE hash = ?1", [&invite], |r| r.get(0))
                    .optional()?;
                tx.execute(
                    "INSERT OR REPLACE INTO members (mailbox, joined_at, invited_by, banned) VALUES (?1, ?2, ?3, 0)",
                    params![req.mailbox_id, (self.clock)(), issuer],
                )?;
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
            "SELECT m.id, s.joined_at, s.invited_by, COALESCE(s.banned, 0) FROM mailboxes m
             LEFT JOIN members s ON s.mailbox = m.id ORDER BY COALESCE(s.joined_at, 0), m.id",
        )?;
        let rows = stmt.query_map([], |r| {
            let id: Vec<u8> = r.get(0)?;
            let by: Option<Vec<u8>> = r.get(2)?;
            Ok(Member {
                mailbox: id.try_into().unwrap_or_default(),
                joined_at: r.get(1)?,
                invited_by: by.and_then(|b| b.try_into().ok()),
                banned: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Operator: removes a mailbox for good. Its packets go, its owner
    /// capability and send tokens stop working, and invites it registered
    /// but nobody used yet are withdrawn. The mailbox ID stays taken, so the
    /// same profile cannot come back at this relay. False if unknown.
    pub fn ban(&self, mailbox: &MailboxId) -> R<bool> {
        let mut db = self.db();
        let tx = db.transaction()?;
        if tx.query_row("SELECT 1 FROM mailboxes WHERE id = ?1", [mailbox], |_| Ok(())).optional()?.is_none() {
            return Ok(false);
        }
        tx.execute("DELETE FROM packets WHERE mailbox = ?1", [mailbox])?;
        tx.execute("DELETE FROM caps WHERE mailbox = ?1 AND kind IN ('owner', 'send')", [mailbox])?;
        tx.execute(
            "UPDATE caps SET active = 0 WHERE kind = 'invite' AND active = 1 AND mailbox IS NULL
             AND hash IN (SELECT hash FROM invites_issued WHERE issuer = ?1)",
            [mailbox],
        )?;
        tx.execute(
            "INSERT INTO members (mailbox, banned) VALUES (?1, 1) ON CONFLICT (mailbox) DO UPDATE SET banned = 1",
            [mailbox],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn check_owner(db: &Connection, mailbox: &MailboxId, owner_cap: &Capability) -> R<()> {
        db.query_row(
            "SELECT 1 FROM caps WHERE hash = ?1 AND kind = 'owner' AND mailbox = ?2",
            params![cap_hash(owner_cap), mailbox],
            |_| Ok(()),
        )
        .optional()?
        .ok_or(Fail::Unauthorized)
    }

    /// `POST .../send-tokens` (§2.2).
    pub fn register(&self, mailbox: &MailboxId, owner_cap: &Capability, token: &Capability) -> R<()> {
        let hash = cap_hash(token);
        let mut db = self.db();
        let tx = db.transaction()?;
        Self::check_owner(&tx, mailbox, owner_cap)?;
        let row: Option<(String, Option<Vec<u8>>)> = tx
            .query_row("SELECT kind, mailbox FROM caps WHERE hash = ?1", [&hash], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        match row {
            None => {
                tx.execute(
                    "INSERT INTO caps (hash, kind, mailbox, active) VALUES (?1, 'send', ?2, 1)",
                    params![hash, mailbox],
                )?;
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
        Self::check_owner(&db, mailbox, owner_cap)?;
        db.execute(
            "UPDATE caps SET active = 0 WHERE hash = ?1 AND kind = 'send' AND mailbox = ?2",
            params![cap_hash(token), mailbox],
        )?;
        Ok(())
    }

    /// `POST .../send-tokens/revoke-all` (§2.2).
    pub fn revoke_all(&self, mailbox: &MailboxId, owner_cap: &Capability) -> R<()> {
        let db = self.db();
        Self::check_owner(&db, mailbox, owner_cap)?;
        db.execute("UPDATE caps SET active = 0 WHERE kind = 'send' AND mailbox = ?1", [mailbox])?;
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
        .ok_or(Fail::Unauthorized)?;
        let last: u64 = tx.query_row("SELECT last FROM mailboxes WHERE id = ?1", [mailbox], |r| r.get(0))?;
        let accepted_at = (self.clock)();
        let out = SubmitResponse {
            position: last + 1,
            accepted_at,
            expires_at: accepted_at + req.ttl.min(self.limits.max_ttl),
        };
        tx.execute(
            "INSERT INTO packets (mailbox, position, packet, accepted_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![mailbox, out.position, req.packet, out.accepted_at, out.expires_at],
        )?;
        tx.execute("UPDATE mailboxes SET last = ?2 WHERE id = ?1", params![mailbox, out.position])?;
        tx.commit()?;
        drop(db);
        self.appended.notify_waiters();
        Ok(out)
    }

    /// `GET .../packets` without waiting (§2.3).
    pub fn read(&self, mailbox: &MailboxId, owner_cap: &Capability, after: u64) -> R<ReadResponse> {
        let db = self.db();
        Self::check_owner(&db, mailbox, owner_cap)?;
        let last: u64 = db.query_row("SELECT last FROM mailboxes WHERE id = ?1", [mailbox], |r| r.get(0))?;
        let mut stmt = db.prepare_cached(
            "SELECT position, packet, accepted_at, expires_at FROM packets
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
            items.push(ReadItem { packet, position: r.get(0)?, accepted_at: r.get(2)?, expires_at: r.get(3)? });
        }
        Ok(ReadResponse { last, items })
    }

    /// `GET .../packets`, long-polling up to `wait`.
    pub async fn read_wait(&self, mailbox: &MailboxId, owner_cap: &Capability, after: u64, wait: Duration) -> R<ReadResponse> {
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

    /// Deletes expired packets. Reads already skip them.
    pub fn purge_expired(&self) -> R<usize> {
        Ok(self.db().execute("DELETE FROM packets WHERE expires_at <= ?1", [(self.clock)()])?)
    }
}

// --- HTTP --------------------------------------------------------------------

pub fn router(relay: Arc<Relay>) -> Router {
    Router::new()
        .route("/v0/mailboxes", post(create_mailbox))
        .route("/v0/mailboxes/{id}/invites", post(add_invite))
        .route("/v0/mailboxes/{id}/send-tokens", post(register))
        .route("/v0/mailboxes/{id}/send-tokens/revoke", post(revoke))
        .route("/v0/mailboxes/{id}/send-tokens/revoke-all", post(revoke_all))
        .route("/v0/mailboxes/{id}/packets", post(submit).get(read))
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
    h.insert(header::ACCESS_CONTROL_EXPOSE_HEADERS, HeaderValue::from_static("Retry-After"));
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

/// `after` and `wait` (§2.3). Other parameters are ignored; repeats are not.
fn read_params(query: Option<&str>) -> R<(u64, u64)> {
    let (mut after, mut wait) = (None, None);
    for kv in query.unwrap_or("").split('&').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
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
    Ok((after.unwrap_or(0).min(i64::MAX as u64), wait))
}

async fn create_mailbox(State(relay): State<Arc<Relay>>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let req: CreateMailbox = body(&b, bounds::OBJECT)?;
    Ok(ok(&relay.create_mailbox(&auth(&headers)?, &req)?))
}

async fn add_invite(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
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

async fn revoke_all(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap) -> R<Response> {
    relay.revoke_all(&mailbox(&id)?, &auth(&headers)?)?;
    Ok(ok(&Empty {}))
}

async fn submit(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, b: Bytes) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let req: SubmitPacket = body(&b, bounds::SUBMIT_BODY)?;
    Ok(ok(&relay.submit(&mb, &cap, &req)?))
}

async fn read(State(relay): State<Arc<Relay>>, Path(id): Path<String>, headers: HeaderMap, RawQuery(q): RawQuery) -> R<Response> {
    let (mb, cap) = (mailbox(&id)?, auth(&headers)?);
    let (after, wait) = read_params(q.as_deref())?;
    Ok(ok(&relay.read_wait(&mb, &cap, after, Duration::from_secs(wait)).await?))
}
