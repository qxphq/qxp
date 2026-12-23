//! The adapter shared by the `qxp-cli` command line client and `qxp`: it
//! runs `qxp-client-core` with SQLite storage and a blocking HTTP client.
//!
//! What another adapter copies (qxp-client-core's contract):
//! - `App::step`: every core call, then `persist`: the state and the
//!   drained effects in one transaction. A failed save ends the caller's
//!   work, so the next run starts from the last good save.
//! - `App::sync`: each lane's head (`pending`), then one read, until a round
//!   changes nothing.
//! - `App::upload`: a file is sealed and uploaded before the message that
//!   names it is sent (§2.4).
//!
//! Nothing here prints: effects the store does not keep are left in
//! `App::events` for the caller to show.

use qxp_client_core::net::blob_url;
use qxp_client_core::net::{HttpRequest, Outcome};
use qxp_client_core::state::Id;
use qxp_client_core::{Change, ChangeKind, Core, Effect, Env, GroupChange, RefusedKind};
use qxp_protocol::blob;
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::{Destination, FileRef, TextBody};
use qxp_protocol::{b64, bounds, cbor};
use rusqlite::{Connection, OptionalExtension, params};
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use rusqlite;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS core (id INTEGER PRIMARY KEY CHECK (id = 0), state BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS messages (
    sender BLOB NOT NULL,
    message_id BLOB NOT NULL,
    conversation BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    text TEXT NOT NULL,        -- the latest text, after edits
    reply_to BLOB,
    file BLOB,                 -- CBOR of the text body's `file`, if any
    notice BLOB,               -- CBOR of a group notice's changes (§5.3), else NULL
    PRIMARY KEY (sender, message_id)
);
-- The latest reaction per sender and message; an empty emoji is none.
CREATE TABLE IF NOT EXISTS reactions (
    message_id BLOB NOT NULL,
    sender BLOB NOT NULL,
    emoji TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (message_id, sender)
);
-- How far each sender's receipts reach in a conversation: `at` is the
-- latest `created_at` of a message they had (read = 0) or read (read = 1).
-- From this profile's own devices, it is what the user has read.
CREATE TABLE IF NOT EXISTS receipts (
    conversation BLOB NOT NULL,
    sender BLOB NOT NULL,
    read INTEGER NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (conversation, sender, read)
);";

/// Columns added since the first version, with how existing rows start.
const MIGRATIONS: &[(&str, &str)] = &[
    ("file", "ALTER TABLE messages ADD COLUMN file BLOB"),
    // The whole text body, CBOR; older rows have only text, reply_to, file.
    ("body", "ALTER TABLE messages ADD COLUMN body BLOB"),
    ("edited_at", "ALTER TABLE messages ADD COLUMN edited_at INTEGER"),
    ("deleted", "ALTER TABLE messages ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0"),
    // Shown by `unread` or `messages`; messages stored before count as shown.
    ("reported", "ALTER TABLE messages ADD COLUMN reported INTEGER NOT NULL DEFAULT 0; UPDATE messages SET reported = 1"),
    // When it first reached one of the profile's devices (kept by history, §5.5).
    ("received_at", "ALTER TABLE messages ADD COLUMN received_at INTEGER NOT NULL DEFAULT 0; UPDATE messages SET received_at = created_at"),
    // A group notice kept as a message row (§5.3); NULL for ordinary messages.
    ("notice", "ALTER TABLE messages ADD COLUMN notice BLOB"),
];

/// Long enough for a sync to settle, short enough to stop on a stuck relay.
const MAX_ROUNDS: usize = 100;
/// The longest a relay holds a read (SPEC.md §2.3: `wait` up to 25).
pub const LONG_POLL_SECS: u64 = 25;
/// The remedy when this profile's mailbox does not exist yet.
pub const NOT_REGISTERED: &str = "mailbox not registered — run `provision <record>` first";
/// How long a command waits for another one on the same profile.
const BUSY_TIMEOUT: Duration = Duration::from_secs(120);
/// The length of an ID or key as shown: 6 bytes, unique enough to name it.
pub const SHORT: usize = 8;

pub type Res<T> = Result<T, String>;

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// An action's error as the user should see it: the bare core errors name
/// the remedy.
pub fn aerr(e: qxp_client_core::ActionError) -> String {
    use qxp_client_core::ActionError;
    match e {
        ActionError::NoRelay => NOT_REGISTERED.into(),
        ActionError::Unsynced => "this device has no profile data yet — run `sync` while another device is online, or set it with `profile --name`".into(),
        ActionError::AlreadyProvisioned => "this profile already has a mailbox on that relay".into(),
        ActionError::UnknownPeer => "no such contact — add them with an invitation (`requests`, `accept-request`)".into(),
        ActionError::UnknownGroup => "no such group — see `groups`".into(),
        ActionError::Unreachable => "cannot reach them yet: they have no relay or token, the handshake is unfinished, or they are blocked".into(),
        ActionError::NotOwner => "only the group's owner can change its members".into(),
        ActionError::IsOwner => "the owner cannot leave — hand the group to another member first".into(),
        ActionError::NotMember => "you are not a member of that group".into(),
        ActionError::Invalid(what) => format!("not allowed: {what}"),
        ActionError::Protocol(e) => err(e),
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock after 1970").as_millis() as u64
}

/// A stored message, with its edits and deletion applied.
#[derive(Clone, Debug)]
pub struct Row {
    pub sender: ProfileKey,
    pub message_id: Id,
    pub conversation: Id,
    pub created_at: u64,
    pub body: TextBody,
    pub edited: bool,
    /// `created_at` of the latest edit applied; none if never edited.
    pub edited_at: Option<u64>,
    pub deleted: bool,
    /// Shown to the user (by `unread`, `messages`, or an open chat).
    pub reported: bool,
    /// A group notice's changes (§5.3): the row is a line in the chat, not a
    /// message anyone sent. Never sent as history or exported.
    pub notice: Option<Vec<GroupChange>>,
}

const ROW_COLUMNS: &str = "sender, message_id, conversation, created_at, text, reply_to, file, body, edited_at, deleted, reported, notice";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let blob32 = |i: usize| -> rusqlite::Result<[u8; 32]> {
        let v: Vec<u8> = r.get(i)?;
        v.try_into().map_err(|_| rusqlite::Error::InvalidColumnType(i, "32 bytes".into(), rusqlite::types::Type::Blob))
    };
    let text: String = r.get(4)?;
    let body = match r
        .get::<_, Option<Vec<u8>>>(7)?
        .map(|b| {
            cbor::from_slice::<TextBody>(&b, bounds::OBJECT).map_err(|_| rusqlite::Error::InvalidColumnType(7, "body".into(), rusqlite::types::Type::Blob))
        })
        .transpose()?
    {
        Some(b) => TextBody { text, ..b },
        None => TextBody {
            file: r.get::<_, Option<Vec<u8>>>(6)?.and_then(|f| cbor::from_slice(&f, bounds::OBJECT).ok()),
            text,
            reply_to: r.get::<_, Option<Vec<u8>>>(5)?.and_then(|v| v.try_into().ok()),
            forwarded: false,
            location: None,
            gif: None,
            contact: None,
        },
    };
    Ok(Row {
        sender: blob32(0)?,
        message_id: blob32(1)?,
        conversation: blob32(2)?,
        created_at: r.get::<_, i64>(3)? as u64,
        body,
        edited_at: r.get::<_, Option<i64>>(8)?.map(|t| t as u64),
        edited: r.get::<_, Option<i64>>(8)?.is_some(),
        deleted: r.get::<_, i64>(9)? != 0,
        reported: r.get::<_, i64>(10)? != 0,
        notice: r
            .get::<_, Option<Vec<u8>>>(11)?
            .map(|b| {
                cbor::from_slice::<Vec<GroupChange>>(&b, bounds::OBJECT)
                    .map_err(|_| rusqlite::Error::InvalidColumnType(11, "notice".into(), rusqlite::types::Type::Blob))
            })
            .transpose()?,
    })
}

/// Applies one change to its stored message with the core's rule (§5.4).
fn apply_change_db(tx: &rusqlite::Transaction, c: &Change) -> rusqlite::Result<()> {
    use qxp_client_core::messages::{Reaction, StoredMessage, apply_change};
    let Some(r) = tx
        .query_row(&format!("SELECT {ROW_COLUMNS} FROM messages WHERE message_id = ?1 AND conversation = ?2"), params![c.target, c.conversation], row)
        .optional()?
    else {
        return Ok(());
    };
    let mut m = StoredMessage {
        conversation: r.conversation,
        sender: r.sender,
        message_id: r.message_id,
        created_at: r.created_at,
        text: r.body,
        edited_at: r.edited_at,
        deleted: r.deleted,
        reactions: Default::default(),
    };
    // The sender's own reaction: the only one the rule reads or writes.
    if let Some((emoji, at)) = tx
        .query_row("SELECT emoji, created_at FROM reactions WHERE message_id = ?1 AND sender = ?2", params![c.target, c.sender], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
        })
        .optional()?
    {
        m.reactions.insert(c.sender, Reaction { emoji, at });
    }
    if !apply_change(&mut m, c) {
        return Ok(());
    }
    tx.execute(
        "UPDATE messages SET text = ?1, reply_to = ?2, file = ?3, body = ?4, edited_at = ?5, deleted = ?6 WHERE sender = ?7 AND message_id = ?8",
        params![
            m.text.text,
            m.text.reply_to.map(|r| r.to_vec()),
            m.text.file.as_ref().map(cbor::to_vec),
            cbor::to_vec(&m.text),
            m.edited_at.map(|t| t as i64),
            m.deleted,
            m.sender,
            m.message_id
        ],
    )?;
    match &c.kind {
        ChangeKind::React(_) => match m.reactions.get(&c.sender) {
            Some(r) if !r.emoji.is_empty() => _ = tx.execute(
                "INSERT INTO reactions VALUES (?1, ?2, ?3, ?4) ON CONFLICT (message_id, sender) DO UPDATE SET emoji = excluded.emoji, created_at = excluded.created_at",
                params![c.target, c.sender, r.emoji, r.at as i64],
            )?,
            _ => _ = tx.execute("DELETE FROM reactions WHERE message_id = ?1 AND sender = ?2", params![c.target, c.sender])?,
        },
        ChangeKind::Delete => _ = tx.execute("DELETE FROM reactions WHERE message_id = ?1", [&c.target[..]])?,
        ChangeKind::Edit(_) => {}
    }
    Ok(())
}

/// The relay's HTTP client; cheap to clone into another thread.
#[derive(Clone)]
pub struct Http {
    agent: ureq::Agent,
    plain_http: bool,
}

impl Http {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(60))).build().into();
        let plain_http = std::env::var("QXP_PLAIN_HTTP").is_ok_and(|v| v == "1");
        Http { agent, plain_http }
    }

    fn url(&self, url: &str) -> String {
        match url.strip_prefix("https://") {
            Some(rest) if self.plain_http => format!("http://{rest}"),
            _ => url.to_owned(),
        }
    }

    /// Sends one request the core queued, or a read.
    pub fn send(&self, req: &HttpRequest) -> Outcome {
        let url = self.url(&req.url);
        // A contact request carries no Authorization header (§3.4).
        let res = match (req.method, &req.body) {
            ("GET", _) => {
                let r = self.agent.get(&url);
                let r = match &req.authorization {
                    Some(a) => r.header("authorization", a),
                    None => r,
                };
                r.call()
            }
            ("PUT", Some(body)) => {
                let r = self.agent.put(&url).header("content-type", "application/cbor");
                let r = match &req.authorization {
                    Some(a) => r.header("authorization", a),
                    None => r,
                };
                r.send(&body[..])
            }
            (_, Some(body)) => {
                let r = self.agent.post(&url).header("content-type", "application/cbor");
                let r = match &req.authorization {
                    Some(a) => r.header("authorization", a),
                    None => r,
                };
                r.send(&body[..])
            }
            ("PUT", None) => {
                let r = self.agent.put(&url);
                let r = match &req.authorization {
                    Some(a) => r.header("authorization", a),
                    None => r,
                };
                r.send_empty()
            }
            (_, None) => {
                let r = self.agent.post(&url);
                let r = match &req.authorization {
                    Some(a) => r.header("authorization", a),
                    None => r,
                };
                r.send_empty()
            }
        };
        let Ok(mut res) = res else { return Outcome::Retry };
        let status = res.status().as_u16();
        match res.body_mut().with_config().limit(bounds::READ_BODY as u64).read_to_vec() {
            Ok(body) => Outcome::from_status(status, body),
            Err(e) => Outcome::Rejected(status, format!("unreadable response body: {e}").into_bytes()),
        }
    }

    /// Uploads a sealed blob with the request `Core::blob_upload` made.
    pub fn put_blob(&self, req: &HttpRequest, sealed: &[u8]) -> Res<()> {
        let r = self.agent.put(&self.url(&req.url)).header("content-type", "application/octet-stream");
        let r = match &req.authorization {
            Some(a) => r.header("authorization", a),
            None => r,
        };
        let res = r.send(sealed).map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("relay refused the upload ({})", res.status().as_u16()));
        }
        Ok(())
    }

    /// Fetches and decrypts a file's blob (§2.4).
    pub fn download(&self, file: &FileRef) -> Res<Vec<u8>> {
        let mut res = self.agent.get(&self.url(&blob_url(file))).call().map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("relay {} does not have the file ({})", file.url, res.status().as_u16()));
        }
        let ct = res.body_mut().with_config().limit(bounds::BLOB as u64).read_to_vec().map_err(err)?;
        blob::open(&ct, &file.key, file.size).map_err(|_| "the fetched file is corrupt".to_string())
    }
}

/// A sealed file ready to upload: `file` names it in a text body once
/// `sealed` is on the relay with `req`.
pub struct Sealed {
    pub file: FileRef,
    pub req: HttpRequest,
    pub sealed: Vec<u8>,
}

pub struct App {
    pub db: Connection,
    pub core: Core,
    pub http: Http,
    urandom: std::fs::File,
    /// Effects of the last steps, in order, for the caller to show.
    pub events: Vec<Effect>,
}

impl App {
    /// Opens the profile folder's database, with the saved state if any.
    pub fn open(dir: &str) -> Res<(Connection, Option<Vec<u8>>)> {
        std::fs::create_dir_all(dir).map_err(err)?;
        // The database holds the seed: only this user may enter the folder.
        #[cfg(unix)]
        std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).map_err(err)?;
        let db = Connection::open(format!("{dir}/qxp.db")).map_err(err)?;
        // One program per profile at a time; another waits its turn.
        db.busy_timeout(BUSY_TIMEOUT).map_err(err)?;
        db.pragma_update(None, "locking_mode", "EXCLUSIVE").map_err(err)?;
        db.execute_batch(SCHEMA).map_err(err)?;
        for (column, sql) in MIGRATIONS {
            let has: bool = db.query_row("SELECT count(*) FROM pragma_table_info('messages') WHERE name = ?1", [column], |r| r.get(0)).map_err(err)?;
            if !has {
                db.execute_batch(sql).map_err(err)?;
            }
        }
        let state = db.query_row("SELECT state FROM core", [], |r| r.get(0)).optional().map_err(err)?;
        Ok((db, state))
    }

    pub fn new(db: Connection, core: Core) -> Res<Self> {
        let urandom = std::fs::File::open("/dev/urandom").map_err(err)?;
        let mut app = App { db, core, http: Http::new(), urandom, events: vec![] };
        app.persist(vec![])?;
        Ok(app)
    }

    /// Runs one core call, then stores the state and its effects in one
    /// transaction.
    pub fn step<T>(&mut self, f: impl FnOnce(&mut Core, &mut Env) -> T) -> Res<T> {
        let mut rng = || {
            let mut b = [0u8; 32];
            self.urandom.read_exact(&mut b).expect("/dev/urandom");
            b
        };
        let mut env = Env { now: now_ms(), random: &mut rng };
        let out = f(&mut self.core, &mut env);
        let effects = self.core.take_effects();
        self.persist(effects)?;
        Ok(out)
    }

    fn persist(&mut self, effects: Vec<Effect>) -> Res<()> {
        let tx = self.db.transaction().map_err(err)?;
        tx.execute("INSERT OR REPLACE INTO core (id, state) VALUES (0, ?1)", [self.core.save()]).map_err(err)?;
        let me = self.core.profile_key();
        for e in &effects {
            match e {
                Effect::Message(m) => {
                    tx.execute(
                        "INSERT OR IGNORE INTO messages (sender, message_id, conversation, created_at, text, reply_to, file, body, reported, received_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                        params![
                            m.sender,
                            m.message_id,
                            m.conversation,
                            m.created_at as i64,
                            m.text.text,
                            m.text.reply_to.map(|r| r.to_vec()),
                            m.text.file.as_ref().map(cbor::to_vec),
                            cbor::to_vec(&m.text),
                            m.sender == me,
                            now_ms() as i64
                        ],
                    )
                    .map_err(err)?;
                }
                Effect::Change(c) => apply_change_db(&tx, c).map_err(err)?,
                // A group notice is a line in the chat, like the web client's
                // (§5.3): stored as a message row, from the owner's state
                // event, and never unread.
                Effect::GroupNotice { conversation, sender, message_id, created_at, changes } => {
                    let body = TextBody { text: String::new(), file: None, reply_to: None, forwarded: false, location: None, gif: None, contact: None };
                    tx.execute(
                        "INSERT OR IGNORE INTO messages (sender, message_id, conversation, created_at, text, reply_to, file, body, reported, received_at, notice)
                         VALUES (?1, ?2, ?3, ?4, '', NULL, NULL, ?5, 1, ?6, ?7)",
                        params![sender, message_id, conversation, *created_at as i64, cbor::to_vec(&body), now_ms() as i64, cbor::to_vec(&changes)],
                    )
                    .map_err(err)?;
                }
                // A receipt reaches as far as the message it names; one for
                // a message not stored here is dropped.
                Effect::Receipt(r) => {
                    _ = tx
                        .execute(
                            "INSERT INTO receipts SELECT ?1, ?2, ?3, created_at FROM messages WHERE message_id = ?4 AND conversation = ?1 LIMIT 1
                         ON CONFLICT (conversation, sender, read) DO UPDATE SET at = max(at, excluded.at)",
                            params![r.conversation, r.sender, r.read, r.target],
                        )
                        .map_err(err)?
                }
                _ => {}
            }
        }
        tx.commit().map_err(err)?;
        self.events.extend(effects);
        Ok(())
    }

    /// Seals a file and makes its upload request (§2.4).
    pub fn seal(&mut self, data: &[u8], r#type: String, name: Option<String>, voice: bool) -> Res<Sealed> {
        let key = self.step(|_, env| (env.random)())?;
        let (id, sealed) = blob::seal(data, &key).map_err(|_| "file larger than 64 MiB")?;
        let (origin, req) = self.core.blob_upload(&id).map_err(aerr)?;
        let file = FileRef { id, key, url: origin, name, size: data.len() as u64, r#type, thumb: None, voice, width: None, height: None, duration: None };
        file.validate().map_err(err)?;
        Ok(Sealed { file, req, sealed })
    }

    /// Seals a file, uploads its blob to this profile's relay, and returns
    /// the `file` for a text body (§2.4).
    pub fn upload(&mut self, data: &[u8], r#type: String, name: Option<String>, voice: bool) -> Res<FileRef> {
        let s = self.seal(data, r#type, name, voice)?;
        self.http.put_blob(&s.req, &s.sealed)?;
        Ok(s.file)
    }

    /// One read of the mailbox, held by the relay up to `wait` seconds.
    /// Returns whether a request was made: without a confirmed mailbox
    /// there is nothing to hold.
    pub fn read(&mut self, wait: u64) -> Res<bool> {
        if let Some(req) = self.core.read_request(wait, None) {
            let origin = self.core.state().relay.as_ref().expect("ready").origin.clone();
            let dest = self.core.own_destination().expect("read has a relay");
            let out = self.http.send(&req);
            let refused = match &out {
                Outcome::Rejected(status, body) => Some(self.refused(&dest, *status, body, RefusedKind::Mailbox)),
                _ => None,
            };
            self.step(|c, env| c.on_read(env, &origin, out))?;
            if let Some(e) = refused {
                return Err(e);
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// What a refused request means for the user: a remedy when it is this
    /// profile's own mailbox or an invitation, else the relay, its status,
    /// and any body.
    fn refused(&self, dest: &Destination, status: u16, body: &[u8], kind: RefusedKind) -> String {
        refused_text(self.core.is_own_mailbox(dest), dest, status, body, kind)
    }

    /// Sends queued requests and reads the mailbox until a round changes
    /// nothing (or the relay keeps failing). Requests left in the outbox
    /// mean the relay may be unreachable. A refused request is never retried
    /// (§2): it is an error, with the reason.
    pub fn sync(&mut self) -> Res<()> {
        let mark = |c: &Core| {
            let s = c.state();
            (s.relay.clone(), s.outbox.len(), s.next_request)
        };
        let events = self.events.len();
        for _ in 0..MAX_ROUNDS {
            let before = mark(&self.core);
            for (id, req) in self.core.pending() {
                let out = self.http.send(&req);
                self.step(|c, env| c.on_response(env, id, out))?;
            }
            self.read(0)?;
            if mark(&self.core) == before {
                break;
            }
        }
        if let Some(Effect::RequestFailed { request, status, body, kind }) = self.events[events..].iter().find(|e| matches!(e, Effect::RequestFailed { .. })) {
            return Err(self.refused(&request.dest, *status, body, *kind));
        }
        if self.unregistered() {
            return Err(NOT_REGISTERED.into());
        }
        Ok(())
    }

    /// Whether this profile has no confirmed mailbox and nothing in flight
    /// to confirm one.
    pub fn unregistered(&self) -> bool {
        self.core.unregistered()
    }

    // --- messages ------------------------------------------------------------

    /// Stored messages: `filter` is the SQL after `FROM messages`.
    pub fn rows(&self, filter: &str, args: impl rusqlite::Params) -> Res<Vec<Row>> {
        let sql = format!("SELECT {ROW_COLUMNS} FROM messages {filter}");
        let mut stmt = self.db.prepare(&sql).map_err(err)?;
        let rows = stmt.query_map(args, row).map_err(err)?.collect::<Result<Vec<_>, _>>().map_err(err)?;
        Ok(rows)
    }

    /// A stored message by its ID or the ID's first 8 characters.
    pub fn message(&self, s: &str) -> Res<Row> {
        let found = match (s.len(), b64::decode32(s), b64::decode(s)) {
            (_, Some(id), _) => self.rows("WHERE message_id = ?1", [&id[..]])?,
            (SHORT, _, Some(p)) => self.rows("WHERE substr(message_id, 1, 6) = ?1", [&p[..]])?,
            _ => return Err(format!("{s} is not a message ID")),
        };
        let mut found = found.into_iter();
        match (found.next(), found.next()) {
            (Some(r), None) => Ok(r),
            (None, _) => Err(format!("no message {s}")),
            _ => Err(format!("several messages {s}; use the whole ID")),
        }
    }

    /// The reactions to a message, oldest first.
    pub fn reactions(&self, message_id: &Id) -> Res<Vec<(String, ProfileKey)>> {
        let mut stmt = self.db.prepare("SELECT emoji, sender FROM reactions WHERE message_id = ?1 AND emoji != '' ORDER BY created_at").map_err(err)?;
        let rows = stmt
            .query_map([&message_id[..]], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))
            .map_err(err)?
            .filter_map(|r| r.ok().and_then(|(e, k)| Some((e, k.try_into().ok()?))))
            .collect();
        Ok(rows)
    }

    /// How far `sender`'s receipts reach in a conversation: the latest
    /// `created_at` they had (`read` false) or read (`read` true), 0 if none.
    pub fn receipt_at(&self, conversation: &Id, sender: &ProfileKey, read: bool) -> Res<u64> {
        let at: Option<i64> = self
            .db
            .query_row("SELECT at FROM receipts WHERE conversation = ?1 AND sender = ?2 AND read = ?3", params![conversation, sender, read], |r| r.get(0))
            .optional()
            .map_err(err)?;
        Ok(at.unwrap_or(0) as u64)
    }

    /// Marks messages as shown to the user.
    pub fn mark_reported(&self, rows: &[&Row]) -> Res<()> {
        for r in rows {
            self.db.execute("UPDATE messages SET reported = 1 WHERE sender = ?1 AND message_id = ?2", params![r.sender, r.message_id]).map_err(err)?;
        }
        Ok(())
    }

    // --- names ---------------------------------------------------------------

    pub fn peer_name(&self, k: &ProfileKey) -> String {
        if *k == self.core.profile_key() {
            return "me".into();
        }
        match self.core.state().peers.get(k).and_then(|p| p.name.clone()) {
            Some(n) => escape(&n),
            None => short(k),
        }
    }

    pub fn group_name(&self, gid: &Id) -> String {
        escape(&self.core.state().groups.get(gid).and_then(|g| g.state.name.clone()).unwrap_or_default())
    }

    /// A group notice's lines (§5.3), worded as the web client words them:
    /// one line per change, with the names known now.
    pub fn notice_lines(&self, sender: &ProfileKey, changes: &[GroupChange]) -> Vec<String> {
        let me = self.core.profile_key();
        let name = |k: &ProfileKey| if *k == me { "You".to_string() } else { self.peer_name(k) };
        let by = name(sender);
        changes
            .iter()
            .map(|c| match c {
                GroupChange::Name(Some(n)) => format!("{by} renamed the group to \"{}\"", escape(n)),
                GroupChange::Name(None) => format!("{by} removed the group name"),
                GroupChange::Avatar(true) => format!("{by} changed the group photo"),
                GroupChange::Avatar(false) => format!("{by} removed the group photo"),
                GroupChange::Added(k) => format!("{by} added {}", name(k)),
                GroupChange::Joined(k) => format!("{} joined", name(k)),
                GroupChange::Gone(k) if *k == me => "You are no longer in the group".into(),
                GroupChange::Gone(k) => format!("{} is no longer in the group", name(k)),
            })
            .collect()
    }

    pub fn peer(&self, s: &str) -> Res<ProfileKey> {
        if let Some(k) = b64::decode32(s) {
            return Ok(k);
        }
        let peers = self.core.state().peers.iter().filter(|(_, p)| !p.removed).map(|(k, p)| (*k, p.name.as_deref()));
        pick(peers, s, "peer")
    }

    pub fn group(&self, s: &str) -> Res<Id> {
        let groups = self.core.state().groups.iter().map(|(k, g)| (*k, g.state.name.as_deref()));
        pick(groups, s, "group")
    }

    pub fn request(&self, s: &str) -> Res<ProfileKey> {
        let requests = self.core.state().requests.iter().map(|(k, r)| (*k, r.hello.name.as_deref()));
        pick(requests, s, "contact request")
    }

    /// A group, or the direct conversation with a peer.
    pub fn conversation(&self, s: &str) -> Res<Id> {
        match self.group(s) {
            Ok(g) => Ok(g),
            Err(e) if e.starts_with("no group") => Ok(dm_conversation_id(&self.core.profile_key(), &self.peer(s)?)),
            Err(e) => Err(e),
        }
    }
}

/// The one of `items` named `s`, or whose key starts with `s`.
fn pick<'a>(items: impl Iterator<Item = ([u8; 32], Option<&'a str>)> + Clone, s: &str, what: &str) -> Res<[u8; 32]> {
    let by_name: Vec<_> = items.clone().filter(|(_, n)| *n == Some(s)).map(|(k, _)| k).collect();
    let found = if by_name.is_empty() && s.len() >= 4 { items.filter(|(k, _)| b64::encode(k).starts_with(s)).map(|(k, _)| k).collect() } else { by_name };
    match found[..] {
        [k] => Ok(k),
        [] if s.len() < 4 => Err(format!("no {what} {s} (nor a prefix: one takes at least 4 characters)")),
        [] => Err(format!("no {what} {s}")),
        _ => Err(format!("several: {s}; use a longer key or ID")),
    }
}

/// A key or ID as shown: its first 8 base64url characters.
pub fn short(id: &[u8; 32]) -> String {
    b64::encode(id)[..SHORT].to_string()
}

/// What a refused request means for the user: a remedy when it is this
/// profile's own mailbox or an invitation, else the relay, its status, and
/// any body.
pub fn refused_text(own_mailbox: bool, dest: &Destination, status: u16, body: &[u8], kind: RefusedKind) -> String {
    let text = String::from_utf8_lossy(body);
    let text: String = text.trim().chars().take(200).collect();
    let detail = if text.is_empty() { String::new() } else { format!(": {}", escape(&text)) };
    if kind == RefusedKind::Invitation {
        return match status {
            409 => format!("this invitation was used already — ask for a new one ({status}{detail})"),
            401 => format!("this invitation is no longer valid — ask for a new one ({status}{detail})"),
            _ => format!("relay refused a request to {} ({status}{detail})", dest.url),
        };
    }
    if own_mailbox {
        return match status {
            401 => format!("{NOT_REGISTERED} (relay answered {status}{detail})"),
            410 => format!("mailbox deleted for inactivity ({status}{detail})"),
            _ => format!("relay refused a request to {} ({status}{detail})", dest.url),
        };
    }
    format!("relay refused a request to {} ({status}{detail})", dest.url)
}

/// `dir/name`, or `dir/stem (n).ext` if that exists: a file's name never
/// replaces one of the user's files.
pub fn free_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let (stem, ext) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    std::iter::once(dir.join(name)).chain((1..).map(|n| dir.join(format!("{stem} ({n}){ext}")))).find(|p| !p.exists()).expect("a free name")
}

/// One line of text safe for the terminal: backslashes and C0/C1 control
/// characters (newline included) are rendered as visible escapes (peers can
/// put them in text and names).
pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {
                let n = c as u32;
                if n < 0x7f {
                    out.push_str(&format!("\\x{n:02x}"));
                } else {
                    out.push_str(&format!("\\u{{{n:x}}}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

pub fn size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1048576 => format!("{} KB", n.div_ceil(1024)),
        _ => format!("{:.1} MB", n as f64 / 1048576.0),
    }
}

/// Unix milliseconds as `YYYY-MM-DD HH:MM`, UTC.
pub fn time(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86400) as i64, secs % 86400);
    // Howard Hinnant's days-to-civil.
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, rem % 3600 / 60)
}

pub fn random_seed() -> Res<[u8; 16]> {
    let mut seed = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).map_err(err)?;
    Ok(seed)
}

/// base64url text, as invitations and records are shared.
pub fn decode(s: &str) -> Res<Vec<u8>> {
    b64::decode(s.trim()).ok_or_else(|| "not base64url".to_string())
}

/// A media type from a file name's extension (§5.4 `type`).
pub fn guess_type(path: &str) -> &'static str {
    let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "json" => "application/json",
        "csv" => "text/csv",
        "html" => "text/html",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONV: Id = [1; 32];
    const ID: Id = [2; 32];
    const AUTHOR: ProfileKey = [3; 32];
    const OTHER: ProfileKey = [4; 32];

    /// An in-memory store with the schema and one message.
    fn db(text: &str, edited_at: Option<u64>, deleted: bool) -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        for (column, sql) in MIGRATIONS {
            let has: bool = db.query_row("SELECT count(*) FROM pragma_table_info('messages') WHERE name = ?1", [column], |r| r.get(0)).unwrap();
            if !has {
                db.execute_batch(sql).unwrap();
            }
        }
        let body = TextBody { text: text.into(), file: None, reply_to: None, forwarded: false, location: None, gif: None, contact: None };
        db.execute(
            "INSERT INTO messages (sender, message_id, conversation, created_at, text, body, edited_at, deleted, reported) VALUES (?1, ?2, ?3, 10, ?4, ?5, ?6, ?7, 1)",
            params![AUTHOR, ID, CONV, text, cbor::to_vec(&body), edited_at.map(|t| t as i64), deleted],
        )
        .unwrap();
        db
    }

    fn change(sender: ProfileKey, created_at: u64, kind: ChangeKind) -> Change {
        Change { conversation: CONV, sender, target: ID, created_at, kind }
    }

    #[test]
    fn a_reaction_or_edit_on_a_deleted_message_is_ignored() {
        let mut db = db("", None, true);
        let tx = db.transaction().unwrap();
        apply_change_db(&tx, &change(OTHER, 20, ChangeKind::React("👍".into()))).unwrap();
        apply_change_db(&tx, &change(AUTHOR, 20, ChangeKind::Edit("back".into()))).unwrap();
        tx.commit().unwrap();
        let n: i64 = db.query_row("SELECT count(*) FROM reactions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "no reaction is kept on a deleted message");
        let text: String = db.query_row("SELECT text FROM messages WHERE message_id = ?1", [ID], |r| r.get(0)).unwrap();
        assert_eq!(text, "", "nor an edit");
        let deleted: i64 = db.query_row("SELECT deleted FROM messages WHERE message_id = ?1", [ID], |r| r.get(0)).unwrap();
        assert_eq!(deleted, 1);
    }

    #[test]
    fn an_older_edit_does_not_replace_a_newer_one() {
        let mut db = db("second", Some(20), false);
        let tx = db.transaction().unwrap();
        apply_change_db(&tx, &change(AUTHOR, 10, ChangeKind::Edit("first".into()))).unwrap();
        tx.commit().unwrap();
        let (text, edited_at): (String, i64) =
            db.query_row("SELECT text, edited_at FROM messages WHERE message_id = ?1", [ID], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((text.as_str(), edited_at), ("second", 20));
    }

    #[test]
    fn a_change_to_an_unknown_message_does_nothing() {
        let mut db = db("kept", None, false);
        let tx = db.transaction().unwrap();
        let target = [9; 32];
        // The author's own edit and delete too: they would apply to a message
        // that existed.
        for kind in [ChangeKind::React("👍".into()), ChangeKind::Edit("changed".into()), ChangeKind::Delete] {
            apply_change_db(&tx, &Change { conversation: CONV, sender: AUTHOR, target, created_at: 20, kind }).unwrap();
        }
        tx.commit().unwrap();
        let n: i64 = db.query_row("SELECT count(*) FROM reactions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "nothing is stored for an unknown message");
        let text: String = db.query_row("SELECT text FROM messages WHERE message_id = ?1", [ID], |r| r.get(0)).unwrap();
        assert_eq!(text, "kept");
    }

    #[test]
    fn a_delete_removes_the_reactions_on_the_message() {
        let mut db = db("to delete", None, false);
        db.execute("INSERT INTO reactions VALUES (?1, ?2, ?3, 10)", params![ID, OTHER, "👍"]).unwrap();
        let tx = db.transaction().unwrap();
        apply_change_db(&tx, &change(AUTHOR, 20, ChangeKind::Delete)).unwrap();
        tx.commit().unwrap();
        let n: i64 = db.query_row("SELECT count(*) FROM reactions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "a deleted message keeps no reactions");
        let deleted: i64 = db.query_row("SELECT deleted FROM messages WHERE message_id = ?1", [ID], |r| r.get(0)).unwrap();
        assert_eq!(deleted, 1);
    }
}
