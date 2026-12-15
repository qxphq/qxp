//! qxp command line client, for people and for agents: a thin adapter
//! around `qxp-client-core` with SQLite storage, a blocking HTTP client,
//! and one-shot commands that print compact lines.
//!
//! Each command loads the profile, runs its action, then syncs: it sends the
//! queued requests and reads the mailbox until nothing changes.
//!
//! What another adapter copies (qxp-client-core's contract):
//! - `App::step`: every core call, then `persist`: the state and the
//!   drained effects in one transaction. A failed save ends the command, so
//!   the next one starts from the last good save.
//! - `App::sync`: each lane's head (`pending`), then one read, until a round
//!   changes nothing.
//! - `App::upload`: a file is sealed and uploaded before the message that
//!   names it is sent (§2.4).

use qxp_client_core::net::blob_url;
use qxp_client_core::net::{HttpRequest, Outcome};
use qxp_client_core::state::Id;
use qxp_client_core::{ChangeKind, Core, Effect, Env, GroupChange};
use qxp_protocol::blob;
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::{ProfileKey, parse_recovery_phrase};
use qxp_protocol::types::{Contact, Destination, FileRef, TextBody};
use qxp_protocol::{b64, bounds, cbor};
use rusqlite::{Connection, OptionalExtension, params};
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: qxp [--dir DIR] COMMAND      (agents: run `qxp skill` first)
DIR: the profile; default $QXP_DIR, else ~/.local/share/qxp-cli.
CHAT, PEER, GROUP: a name, or a key or ID prefix from `peers` or `groups`.
ID: a message's ID as listed (its first 8 characters). TEXT: words, or - for stdin.

read
  unread [--wait SECS] [CHAT]  new messages from others, then marked read;
                               --wait: wait up to SECS for one
  messages [CHAT] [--last N]   history, oldest first (default: last 50)
  peers | groups | requests | whoami
write
  send CHAT TEXT [--reply ID]  prints the new message's ID
  send-file CHAT FILE [--type T] [--voice] [--reply ID] [CAPTION...]
  react ID EMOJI               \"\" removes the reaction
  edit ID TEXT | delete ID     own messages only
  typing CHAT                  shows \"typing\" to the others for a few seconds
  save-file ID PATH            a received file
  share-contact CHAT PEER|me   a contact card
contacts and groups
  invite | accept INVITE       print an invitation, or use one
  add-contact ID               send a contact request to a card in message ID
  add-contact KEY ORIGIN MAILBOX [NAME]
  accept-request PEER | decline-request PEER
  block PEER | unblock PEER | remove PEER
  group-create NAME PEER... | group-members GROUP PEER... (owner: all members)
  group-join GROUP | group-leave GROUP
profile
  create                       new profile; prints the recovery phrase
  recover ORIGIN               restore from the phrase on stdin
  provision RECORD             create the mailbox from a provisioning record or
                               an invitation (which also adds the inviter)
  move-relay RECORD            move to a new relay (record or invitation)
  profile [--name N] [--bio B] [--avatar FILE]
                               set all three (a JPEG or WebP avatar of at most
                               16 KiB); omitted ones are cleared
  sync                         send and receive
  skill                        instructions for AI agents (SKILL.md)

QXP_PLAIN_HTTP=1 sends https:// origins over plain http (local testing).";

/// What `qxp skill` prints: an Agent Skills file, for an agent to load.
const SKILL: &str = "---
name: qxp
description: Chat with people over qxp with the `qxp` command line client. Use it to read and answer qxp messages, wait for new ones, send files, and manage contacts and groups.
---

# qxp

qxp is end-to-end encrypted chat for small groups. `qxp` is its client for
the command line: every command does its work, syncs with the relay, and
exits. Run `qxp --help` for all commands.

## The loop

```sh
qxp unread --wait 60          # wait up to 60 s for new messages
qxp send alice 'On it.' --reply Ab3dE5fG
qxp typing alice              # before a long task, so they see you work
```

`unread` prints each new message once and marks it read (the sender sees
it read). Nothing new: no output. Several chats can have new messages at
once; answer each in its own chat. Wait at most what the tool call allows.

## Lines

One line per item; newlines in text are written `\\n`, backslashes `\\\\`.

```
Ab3dE5fG 2026-12-15 14:02 alice: hi\\nhow are you?
Hx9kLm2P 2026-12-15 14:03 club/bob: lunch? (reply to Ab3dE5fG) {👍 alice}
Qr7tUv1W 2026-12-15 14:04 me → alice: done (edited) [file report.pdf application/pdf 81 KB]
```

ID, time (UTC), then who: `alice` in a direct chat, `club/bob` in group
`club`, `me → alice` for this profile's own. Then the text, and what
applies: `(reply to ID)`, `(edited)`, `(deleted)`, `(forwarded)`,
`[file NAME TYPE SIZE]`, `[voice ...]`, `[contact NAME]`, `[place LAT,LON]`,
`[gif]`, `{EMOJI WHO, ...}` for reactions.

## Names

CHAT, PEER and GROUP take a name, or the key or ID prefix that `peers` and
`groups` print first (needed when two share a name). ID takes the first
characters a message line shows.

## Writing

- Text with quotes or several lines: `qxp send alice -` reads stdin.
- Files: `qxp send-file alice ./report.pdf here it is`; received ones:
  `qxp save-file ID ./path`.
- `react ID 👍`, `edit ID new text`, `delete ID`: edit and delete only
  your own messages.

## Contacts

- `requests` lists contact requests; `accept-request PEER` or
  `decline-request PEER` answers. New ones are also reported on stderr.
- A message with `[contact NAME]`: `add-contact ID` sends that person a
  contact request.
- Group invitations show in `groups` as `pending`: `group-join GROUP`.

Only chat with people your user expects. Never print or share the recovery
phrase (`create`, `recover`).
";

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
    PRIMARY KEY (sender, message_id)
);
-- The latest reaction per sender and message; an empty emoji is none.
CREATE TABLE IF NOT EXISTS reactions (
    message_id BLOB NOT NULL,
    sender BLOB NOT NULL,
    emoji TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (message_id, sender)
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
];

/// Long enough for a sync to settle, short enough to stop on a stuck relay.
const MAX_ROUNDS: usize = 100;
/// The longest a relay holds a read (SPEC.md §2.3: `wait` up to 25).
const LONG_POLL_SECS: u64 = 25;
/// How long a command waits for another one on the same profile.
const BUSY_TIMEOUT: Duration = Duration::from_secs(120);
/// The length of an ID or key as shown: 6 bytes, unique enough to name it.
const SHORT: usize = 8;

fn main() {
    if let Err(e) = run() {
        eprintln!("qxp: {e}");
        std::process::exit(1);
    }
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("clock after 1970").as_millis() as u64
}

/// A stored message, with its edits and deletion applied.
struct Row {
    sender: ProfileKey,
    message_id: Id,
    conversation: Id,
    created_at: u64,
    body: TextBody,
    edited: bool,
    deleted: bool,
}

const ROW_COLUMNS: &str = "sender, message_id, conversation, created_at, text, reply_to, file, body, edited_at, deleted";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let blob32 = |i: usize| -> rusqlite::Result<[u8; 32]> {
        let v: Vec<u8> = r.get(i)?;
        v.try_into().map_err(|_| rusqlite::Error::InvalidColumnType(i, "32 bytes".into(), rusqlite::types::Type::Blob))
    };
    let text: String = r.get(4)?;
    let body = match r.get::<_, Option<Vec<u8>>>(7)?.and_then(|b| cbor::from_slice::<TextBody>(&b, bounds::OBJECT).ok()) {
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
        edited: r.get::<_, Option<i64>>(8)?.is_some(),
        deleted: r.get::<_, i64>(9)? != 0,
    })
}

struct App {
    db: Connection,
    core: Core,
    http: ureq::Agent,
    plain_http: bool,
    urandom: std::fs::File,
}

impl App {
    fn open(dir: &str) -> Res<(Connection, Option<Vec<u8>>)> {
        std::fs::create_dir_all(dir).map_err(err)?;
        // The database holds the seed: only this user may enter the folder.
        #[cfg(unix)]
        std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).map_err(err)?;
        let db = Connection::open(format!("{dir}/qxp.db")).map_err(err)?;
        // One command per profile at a time; another waits its turn.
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

    fn new(db: Connection, core: Core) -> Res<Self> {
        let http = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(60))).build().into();
        let plain_http = std::env::var("QXP_PLAIN_HTTP").is_ok_and(|v| v == "1");
        let urandom = std::fs::File::open("/dev/urandom").map_err(err)?;
        let mut app = App { db, core, http, plain_http, urandom };
        app.persist(vec![])?;
        Ok(app)
    }

    /// Runs one core call, then stores the state and its effects in one
    /// transaction. Requests and invitations are reported on stderr.
    fn step<T>(&mut self, f: impl FnOnce(&mut Core, &mut Env) -> T) -> Res<T> {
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
                        "INSERT OR IGNORE INTO messages (sender, message_id, conversation, created_at, text, reply_to, file, body, reported) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            m.sender,
                            m.message_id,
                            m.conversation,
                            m.created_at as i64,
                            m.text.text,
                            m.text.reply_to.map(|r| r.to_vec()),
                            m.text.file.as_ref().map(cbor::to_vec),
                            cbor::to_vec(&m.text),
                            m.sender == me
                        ],
                    )
                    .map_err(err)?;
                }
                // Edits and deletes only of the sender's own message; the
                // latest change wins.
                Effect::Change(c) => match &c.kind {
                    ChangeKind::Edit(text) => _ = tx
                        .execute(
                            "UPDATE messages SET text = ?1, edited_at = ?2 WHERE sender = ?3 AND message_id = ?4 AND deleted = 0 AND (edited_at IS NULL OR edited_at < ?2)",
                            params![text, c.created_at as i64, c.sender, c.target],
                        )
                        .map_err(err)?,
                    ChangeKind::Delete => _ = tx
                        .execute("UPDATE messages SET text = '', deleted = 1 WHERE sender = ?1 AND message_id = ?2", params![c.sender, c.target])
                        .map_err(err)?,
                    ChangeKind::React(emoji) => _ = tx
                        .execute(
                            "INSERT INTO reactions VALUES (?1, ?2, ?3, ?4) ON CONFLICT (message_id, sender) DO UPDATE SET emoji = excluded.emoji, created_at = excluded.created_at WHERE excluded.created_at > reactions.created_at",
                            params![c.target, c.sender, emoji, c.created_at as i64],
                        )
                        .map_err(err)?,
                },
                _ => {}
            }
        }
        tx.commit().map_err(err)?;
        for e in effects {
            match e {
                // Receipts, typing, and presence are for people watching a screen.
                Effect::Message(_) | Effect::Change(_) | Effect::Receipt(_) | Effect::Typing { .. } | Effect::Presence { .. } | Effect::Seen { .. } => {}
                // The CLI lists no device of its own, so no history is asked of it (§5.5).
                Effect::HistoryRequest { .. } | Effect::HistoryAnswer { .. } | Effect::History { .. } => {}
                Effect::InviteReady(inv) => println!("{}", b64::encode(&inv)),
                Effect::GroupInvite(gid) => eprintln!("group invitation: {} {} (group-join to accept)", short(&gid), self.group_name(&gid)),
                Effect::ContactRequest(k) => eprintln!("contact request: {} (see requests)", short(&k)),
                Effect::GroupNotice { conversation, changes, .. } => {
                    let group = self.group_name(&conversation);
                    for c in changes {
                        let what = match c {
                            GroupChange::Name(Some(n)) => format!("named \"{n}\""),
                            GroupChange::Name(None) => "name removed".into(),
                            GroupChange::Avatar(set) => if set { "picture changed" } else { "picture removed" }.into(),
                            GroupChange::Added(k) => format!("{} added", self.peer_name(&k)),
                            GroupChange::Joined(k) => format!("{} joined", self.peer_name(&k)),
                            GroupChange::Gone(k) => format!("{} no longer in the group", self.peer_name(&k)),
                        };
                        eprintln!("group {group}: {what}");
                    }
                }
                Effect::RequestFailed { request, status } => {
                    eprintln!("relay refused a request to {} ({status})", request.dest.url)
                }
            }
        }
        Ok(())
    }

    fn url(&self, url: &str) -> String {
        match url.strip_prefix("https://") {
            Some(rest) if self.plain_http => format!("http://{rest}"),
            _ => url.to_owned(),
        }
    }

    /// Seals a file, uploads its blob to this profile's relay, and returns
    /// the `file` for a text body (§2.4).
    fn upload(&mut self, data: &[u8], r#type: String, name: Option<String>, voice: bool) -> Res<FileRef> {
        let key = self.step(|_, env| (env.random)())?;
        let (id, ct) = blob::seal(data, &key).map_err(|_| "file larger than 64 MiB")?;
        let (origin, req) = self.core.blob_upload(&id).map_err(err)?;
        let res = self
            .http
            .put(&self.url(&req.url))
            .header("authorization", &req.authorization)
            .header("content-type", "application/octet-stream")
            .send(&ct[..])
            .map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("relay refused the upload ({})", res.status().as_u16()));
        }
        let file = FileRef { id, key, url: origin, name, size: data.len() as u64, r#type, thumb: None, voice, width: None, height: None, duration: None };
        file.validate().map_err(err)?;
        Ok(file)
    }

    /// Fetches and decrypts a file's blob (§2.4).
    fn download(&self, file: &FileRef) -> Res<Vec<u8>> {
        let mut res = self.http.get(&self.url(&blob_url(file))).call().map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("relay {} does not have the file ({})", file.url, res.status().as_u16()));
        }
        let ct = res.body_mut().with_config().limit(bounds::BLOB as u64).read_to_vec().map_err(err)?;
        blob::open(&ct, &file.key, file.size).map_err(|_| "the fetched file is corrupt".to_string())
    }

    fn send(&self, req: &HttpRequest) -> Outcome {
        let url = self.url(&req.url);
        let res = match (req.method, &req.body) {
            ("GET", _) => self.http.get(&url).header("authorization", &req.authorization).call(),
            ("PUT", Some(body)) => self.http.put(&url).header("authorization", &req.authorization).header("content-type", "application/cbor").send(&body[..]),
            (_, Some(body)) => self.http.post(&url).header("authorization", &req.authorization).header("content-type", "application/cbor").send(&body[..]),
            ("PUT", None) => self.http.put(&url).header("authorization", &req.authorization).send_empty(),
            (_, None) => self.http.post(&url).header("authorization", &req.authorization).send_empty(),
        };
        let Ok(mut res) = res else { return Outcome::Retry };
        let status = res.status().as_u16();
        match res.body_mut().with_config().limit(bounds::READ_BODY as u64).read_to_vec() {
            Ok(body) => Outcome::from_status(status, body),
            Err(_) => Outcome::Retry,
        }
    }

    /// One read of the mailbox, held by the relay up to `wait` seconds.
    fn read(&mut self, wait: u64) -> Res<()> {
        if let Some(req) = self.core.read_request(wait, None) {
            let origin = self.core.state().relay.as_ref().expect("ready").origin.clone();
            let out = self.send(&req);
            self.step(|c, env| c.on_read(env, &origin, out))?;
        }
        Ok(())
    }

    /// Sends queued requests and reads the mailbox until a round changes
    /// nothing (or the relay keeps failing).
    fn sync(&mut self) -> Res<()> {
        let mark = |c: &Core| {
            let s = c.state();
            (s.relay.clone(), s.outbox.len(), s.next_request)
        };
        for _ in 0..MAX_ROUNDS {
            let before = mark(&self.core);
            for (id, req) in self.core.pending() {
                let out = self.send(&req);
                self.step(|c, env| c.on_response(env, id, out))?;
            }
            self.read(0)?;
            if mark(&self.core) == before {
                break;
            }
        }
        if !self.core.state().outbox.is_empty() {
            eprintln!("{} request(s) still queued; the relay may be unreachable", self.core.state().outbox.len());
        }
        Ok(())
    }

    // --- messages ------------------------------------------------------------

    fn rows(&self, filter: &str, args: impl rusqlite::Params) -> Res<Vec<Row>> {
        let sql = format!("SELECT {ROW_COLUMNS} FROM messages {filter}");
        let mut stmt = self.db.prepare(&sql).map_err(err)?;
        let rows = stmt.query_map(args, row).map_err(err)?.collect::<Result<Vec<_>, _>>().map_err(err)?;
        Ok(rows)
    }

    /// A stored message by its ID or the ID's first 8 characters.
    fn message(&self, s: &str) -> Res<Row> {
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

    fn reactions(&self, message_id: &Id) -> Res<Vec<(String, ProfileKey)>> {
        let mut stmt = self.db.prepare("SELECT emoji, sender FROM reactions WHERE message_id = ?1 AND emoji != '' ORDER BY created_at").map_err(err)?;
        let rows = stmt
            .query_map([&message_id[..]], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))
            .map_err(err)?
            .filter_map(|r| r.ok().and_then(|(e, k)| Some((e, k.try_into().ok()?))))
            .collect();
        Ok(rows)
    }

    /// Prints messages and marks them read: shown once by `unread`, and
    /// read receipts to their senders (§5.4).
    fn show(&mut self, rows: &[Row]) -> Res<()> {
        for r in rows {
            println!("{}", self.line(r)?);
        }
        let me = self.core.profile_key();
        let mut latest: std::collections::BTreeMap<(Id, ProfileKey), &Row> = Default::default();
        for r in rows.iter().filter(|r| r.sender != me) {
            self.db.execute("UPDATE messages SET reported = 1 WHERE sender = ?1 AND message_id = ?2", params![r.sender, r.message_id]).map_err(err)?;
            let e = latest.entry((r.conversation, r.sender)).or_insert(r);
            if r.created_at >= e.created_at {
                *e = r;
            }
        }
        for ((conv, author), r) in latest {
            // A group left since, or a removed contact: no receipt.
            self.step(|c, env| c.receipt(env, conv, author, r.message_id, true))?.ok();
        }
        self.sync()
    }

    fn line(&self, r: &Row) -> Res<String> {
        let me = self.core.profile_key();
        let who = if let Some(g) = self.core.state().groups.get(&r.conversation) {
            format!("{}/{}", g.state.name.as_deref().unwrap_or("group"), self.peer_name(&r.sender))
        } else if r.sender == me {
            let peer = self.core.state().peers.keys().find(|k| dm_conversation_id(&me, k) == r.conversation);
            format!("me → {}", peer.map_or("?".into(), |k| self.peer_name(k)))
        } else {
            self.peer_name(&r.sender)
        };
        let b = &r.body;
        let mut out = format!("{} {} {who}: ", short(&r.message_id), time(r.created_at));
        if r.deleted {
            out.push_str("(deleted)");
            return Ok(out);
        }
        out.push_str(&escape(&b.text));
        if let Some(id) = &b.reply_to {
            out.push_str(&format!(" (reply to {})", short(id)));
        }
        if r.edited {
            out.push_str(" (edited)");
        }
        if b.forwarded {
            out.push_str(" (forwarded)");
        }
        if let Some(f) = &b.file {
            let kind = if f.voice { "voice" } else { "file" };
            let name = f.name.as_deref().map(|n| format!("{} ", escape(n))).unwrap_or_default();
            out.push_str(&format!(" [{kind} {name}{} {}]", f.r#type, size(f.size)));
        }
        if let Some(c) = &b.contact {
            out.push_str(&format!(" [contact {}]", escape(c.name.as_deref().unwrap_or("unnamed"))));
        }
        if let Some(l) = &b.location {
            let (lat, lon) = l.degrees();
            out.push_str(&format!(" [place {lat:.5},{lon:.5}]"));
        }
        if b.gif.is_some() {
            out.push_str(" [gif]");
        }
        let reactions = self.reactions(&r.message_id)?;
        if !reactions.is_empty() {
            let list: Vec<_> = reactions.iter().map(|(e, k)| format!("{e} {}", self.peer_name(k))).collect();
            out.push_str(&format!(" {{{}}}", list.join(", ")));
        }
        Ok(out)
    }

    /// Prints new messages from others, waiting up to `wait` seconds for
    /// the first.
    fn unread(&mut self, chat: Option<Id>, wait: u64) -> Res<()> {
        let deadline = now_ms() + wait * 1000;
        let me = self.core.profile_key();
        loop {
            let rows: Vec<Row> = self
                .rows("WHERE reported = 0 AND sender != ?1 ORDER BY created_at, rowid", [&me[..]])?
                .into_iter()
                .filter(|r| chat.is_none_or(|c| c == r.conversation))
                .collect();
            let left = deadline.saturating_sub(now_ms()) / 1000;
            if !rows.is_empty() || left == 0 {
                return self.show(&rows);
            }
            self.read(left.min(LONG_POLL_SECS))?;
            self.sync()?;
        }
    }

    // --- names ---------------------------------------------------------------

    fn peer_name(&self, k: &ProfileKey) -> String {
        if *k == self.core.profile_key() {
            return "me".into();
        }
        match self.core.state().peers.get(k).and_then(|p| p.name.clone()) {
            Some(n) => n,
            None => short(k),
        }
    }

    fn group_name(&self, gid: &Id) -> String {
        self.core.state().groups.get(gid).and_then(|g| g.state.name.clone()).unwrap_or_default()
    }

    fn peer(&self, s: &str) -> Res<ProfileKey> {
        if let Some(k) = b64::decode32(s) {
            return Ok(k);
        }
        let peers = self.core.state().peers.iter().filter(|(_, p)| !p.removed).map(|(k, p)| (*k, p.name.as_deref()));
        pick(peers, s, "peer")
    }

    fn group(&self, s: &str) -> Res<Id> {
        let groups = self.core.state().groups.iter().map(|(k, g)| (*k, g.state.name.as_deref()));
        pick(groups, s, "group")
    }

    fn request(&self, s: &str) -> Res<ProfileKey> {
        let requests = self.core.state().requests.iter().map(|(k, r)| (*k, r.hello.name.as_deref()));
        pick(requests, s, "contact request")
    }

    /// A group, or the direct conversation with a peer.
    fn conversation(&self, s: &str) -> Res<Id> {
        self.group(s).or_else(|_| Ok(dm_conversation_id(&self.core.profile_key(), &self.peer(s)?)))
    }
}

/// The one of `items` named `s`, or whose key starts with `s`.
fn pick<'a>(items: impl Iterator<Item = ([u8; 32], Option<&'a str>)> + Clone, s: &str, what: &str) -> Res<[u8; 32]> {
    let by_name: Vec<_> = items.clone().filter(|(_, n)| *n == Some(s)).map(|(k, _)| k).collect();
    let found = if by_name.is_empty() && s.len() >= 4 { items.filter(|(k, _)| b64::encode(k).starts_with(s)).map(|(k, _)| k).collect() } else { by_name };
    match found[..] {
        [k] => Ok(k),
        [] => Err(format!("no {what} {s}")),
        _ => Err(format!("several: {s}; use a longer key or ID")),
    }
}

/// A key or ID as shown: its first 8 base64url characters.
fn short(id: &[u8; 32]) -> String {
    b64::encode(id)[..SHORT].to_string()
}

/// One line per item: newlines and backslashes escaped.
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\r', "").replace('\n', "\\n")
}

fn size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1048576 => format!("{} KB", n.div_ceil(1024)),
        _ => format!("{:.1} MB", n as f64 / 1048576.0),
    }
}

/// Unix milliseconds as `YYYY-MM-DD HH:MM`, UTC.
fn time(ms: u64) -> String {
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

fn random_seed() -> Res<[u8; 16]> {
    let mut seed = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).map_err(err)?;
    Ok(seed)
}

fn decode(s: &str) -> Res<Vec<u8>> {
    b64::decode(s.trim()).ok_or_else(|| "not base64url".to_string())
}

/// Text from words, or from stdin when there are none or just `-`.
fn text_of(words: &[String]) -> Res<String> {
    if words.is_empty() || words == ["-"] {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(err)?;
        return Ok(s.trim_end_matches('\n').to_string());
    }
    Ok(words.join(" "))
}

/// The profile folder: --dir, else $QXP_DIR, else the user's data folder.
fn profile_dir(args: &mut Vec<String>) -> Res<String> {
    if args.first().map(String::as_str) == Some("--dir") {
        let dir = args.get(1).cloned().ok_or(USAGE)?;
        args.drain(..2);
        return Ok(dir);
    }
    if let Ok(d) = std::env::var("QXP_DIR") {
        return Ok(d);
    }
    let data = std::env::var("XDG_DATA_HOME").or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.local/share"))).map_err(|_| "set --dir or QXP_DIR")?;
    Ok(format!("{data}/qxp-cli"))
}

/// Options that take a value; `--voice` takes none.
const VALUED: &[&str] = &["--wait", "--last", "--reply", "--type", "--name", "--bio", "--avatar"];

/// Positional arguments, and the options' values.
struct Args {
    pos: Vec<String>,
    opts: Vec<(String, String)>,
    voice: bool,
}

impl Args {
    fn parse(raw: &[String]) -> Res<Args> {
        let mut a = Args { pos: vec![], opts: vec![], voice: false };
        let mut it = raw.iter();
        while let Some(s) = it.next() {
            if VALUED.contains(&s.as_str()) {
                a.opts.push((s.clone(), it.next().ok_or_else(|| format!("{s} needs a value"))?.clone()));
            } else if s == "--voice" {
                a.voice = true;
            } else {
                a.pos.push(s.clone());
            }
        }
        Ok(a)
    }

    fn arg(&self, i: usize) -> Res<&str> {
        self.pos.get(i).map(String::as_str).ok_or_else(|| USAGE.to_string())
    }

    fn opt(&self, name: &str) -> Option<String> {
        self.opts.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
    }

    fn num(&self, name: &str) -> Res<Option<u64>> {
        self.opt(name).map(|v| v.parse().map_err(|_| format!("{name} takes a number"))).transpose()
    }
}

fn run() -> Res<()> {
    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    match raw.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => {
            println!("{USAGE}");
            return Ok(());
        }
        Some("skill") => {
            print!("{SKILL}");
            return Ok(());
        }
        _ => {}
    }
    let dir = profile_dir(&mut raw)?;
    let cmd = raw.first().cloned().ok_or(USAGE)?;
    let args = Args::parse(&raw[1..])?;
    let (db, saved) = App::open(&dir)?;

    match (cmd.as_str(), saved) {
        ("create", None) => {
            let app = App::new(db, Core::create(random_seed()?))?;
            println!("{}", app.core.recovery_phrase());
            Ok(())
        }
        ("recover", None) => {
            let origin = args.arg(0)?;
            let mut phrase = String::new();
            std::io::stdin().read_to_string(&mut phrase).map_err(err)?;
            let seed = parse_recovery_phrase(phrase.trim()).map_err(|_| "invalid recovery phrase")?;
            let mut app = App::new(db, Core::recover(seed, origin).map_err(err)?)?;
            app.sync()?;
            println!("{}", b64::encode(&app.core.profile_key()));
            Ok(())
        }
        ("create" | "recover", Some(_)) => Err(format!("{dir} already holds a profile")),
        (_, None) => Err(format!("no profile in {dir}; run create or recover")),
        (_, Some(state)) => {
            let mut app = App::new(db, Core::load(&state).map_err(err)?)?;
            command(&mut app, &cmd, &args)
        }
    }
}

fn command(app: &mut App, cmd: &str, a: &Args) -> Res<()> {
    let reply = a.opt("--reply").map(|id| app.message(&id).map(|r| r.message_id)).transpose()?;
    let body = |text: String, file: Option<FileRef>, contact: Option<Contact>| TextBody {
        file,
        text,
        reply_to: reply,
        forwarded: false,
        location: None,
        gif: None,
        contact,
    };
    match cmd {
        "sync" => {}
        "provision" => {
            // An invitation also adds the inviter, once the mailbox exists.
            let rec = decode(a.arg(0)?)?;
            if app.step(|c, env| c.provision(env, &rec).map_err(err))??.is_some() {
                app.sync()?;
                app.step(|c, env| c.accept_invite(env, &rec).map_err(err))??;
            }
        }
        "move-relay" => {
            app.step(|c, env| c.move_relay(env, &decode(a.arg(0)?)?).map_err(err))??;
        }
        "profile" => {
            let avatar = a.opt("--avatar").map(std::fs::read).transpose().map_err(err)?;
            app.step(|c, env| c.set_profile(env, a.opt("--name"), a.opt("--bio"), avatar).map_err(err))??
        }
        "invite" => {
            app.step(|c, env| c.create_invite(env).map_err(err))??;
        }
        "accept" => {
            let inv = decode(a.arg(0)?)?;
            app.step(|c, env| c.accept_invite(env, &inv).map_err(err))??;
        }
        "block" | "unblock" => {
            let k = app.peer(a.arg(0)?)?;
            app.step(|c, env| c.set_blocked(env, &k, cmd == "block").map_err(err))??;
        }
        "remove" => {
            let k = app.peer(a.arg(0)?)?;
            app.step(|c, env| c.remove_peer(env, &k).map_err(err))??;
        }
        "send" => {
            let conv = app.conversation(a.arg(0)?)?;
            let text = body(text_of(&a.pos[1..])?, None, None);
            let id = app.step(|c, env| c.send_text(env, conv, text).map_err(err))??;
            println!("{}", short(&id));
        }
        "share-contact" => {
            let conv = app.conversation(a.arg(0)?)?;
            let k = if a.arg(1)? == "me" { app.core.profile_key() } else { app.peer(a.arg(1)?)? };
            let text = body(String::new(), None, Some(app.core.contact_card(&k).map_err(err)?));
            let id = app.step(|c, env| c.send_text(env, conv, text).map_err(err))??;
            println!("{}", short(&id));
        }
        "add-contact" => {
            let contact = if a.pos.len() == 1 {
                app.message(a.arg(0)?)?.body.contact.ok_or("that message has no contact card")?
            } else {
                let profile = b64::decode32(a.arg(0)?).ok_or("not a profile key")?;
                let mailbox_id = b64::decode32(a.arg(2)?).ok_or("not a mailbox ID")?;
                Contact { profile, relay: Destination { v: 0, url: a.arg(1)?.to_owned(), mailbox_id }, name: a.pos.get(3).cloned() }
            };
            app.step(|c, env| c.send_request(env, &contact).map_err(err))??;
        }
        "accept-request" | "decline-request" => {
            let k = app.request(a.arg(0)?)?;
            if cmd == "accept-request" {
                app.step(|c, env| c.accept_request(env, &k).map_err(err))??;
            } else {
                app.step(|c, _| c.decline_request(&k).map_err(err))??;
            }
        }
        "send-file" => {
            let conv = app.conversation(a.arg(0)?)?;
            let path = a.arg(1)?;
            let data = std::fs::read(path).map_err(err)?;
            let r#type = a.opt("--type").unwrap_or_else(|| guess_type(path).into());
            let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned());
            let file = app.upload(&data, r#type, name, a.voice)?;
            let text = body(a.pos[2..].join(" "), Some(file), None);
            let id = app.step(|c, env| c.send_text(env, conv, text).map_err(err))??;
            println!("{}", short(&id));
        }
        "save-file" => {
            let file = app.message(a.arg(0)?)?.body.file.ok_or("that message has no file")?;
            std::fs::write(a.arg(1)?, app.download(&file)?).map_err(err)?;
            return Ok(());
        }
        "react" | "edit" | "delete" => {
            let m = app.message(a.arg(0)?)?;
            if cmd != "react" && m.sender != app.core.profile_key() {
                return Err("only your own messages can be edited or deleted".into());
            }
            let (conv, target) = (m.conversation, m.message_id);
            match cmd {
                "react" => {
                    let emoji = a.arg(1)?.to_string();
                    app.step(|c, env| c.react(env, conv, target, emoji).map_err(err))??
                }
                "edit" => {
                    let text = text_of(&a.pos[1..])?;
                    app.step(|c, env| c.edit(env, conv, target, text).map_err(err))??
                }
                _ => app.step(|c, env| c.delete(env, conv, target).map_err(err))??,
            }
        }
        "typing" => {
            let conv = app.conversation(a.arg(0)?)?;
            app.step(|c, env| c.typing(env, conv).map_err(err))??;
        }
        "group-create" => {
            let members = a.pos.iter().skip(1).map(|p| app.peer(p)).collect::<Res<Vec<_>>>()?;
            let name = Some(a.arg(0)?.to_string());
            let gid = app.step(|c, env| c.create_group(env, name, &members).map_err(err))??;
            println!("{}", short(&gid));
        }
        "group-members" => {
            let gid = app.group(a.arg(0)?)?;
            let members = a.pos.iter().skip(1).map(|p| app.peer(p)).collect::<Res<Vec<_>>>()?;
            app.step(|c, env| c.set_group_members(env, &gid, &members).map_err(err))??;
        }
        "group-join" | "group-leave" => {
            let gid = app.group(a.arg(0)?)?;
            let join = cmd == "group-join";
            app.step(|c, env| if join { c.join_group(env, &gid) } else { c.leave_group(env, &gid) }.map_err(err))??;
        }
        "unread" => {
            let chat = a.pos.first().map(|t| app.conversation(t)).transpose()?;
            app.sync()?;
            return app.unread(chat, a.num("--wait")?.unwrap_or(0));
        }
        "whoami" | "peers" | "groups" | "requests" | "messages" => {}
        _ => return Err(USAGE.into()),
    }
    app.sync()?;
    match cmd {
        "whoami" => {
            let s = app.core.state();
            println!("profile {}", b64::encode(&app.core.profile_key()));
            println!("relay {}", s.relay.as_ref().map_or("-", |r| r.origin.as_str()));
            println!("name {}", s.me.name.as_deref().unwrap_or("-"));
            println!("bio {}", s.me.bio.as_deref().map_or("-".into(), escape));
            println!("avatar {}", s.me.avatar.as_ref().map_or("-".into(), |a| size(a.len() as u64)));
        }
        "peers" => {
            for (k, p) in app.core.state().peers.iter().filter(|(_, p)| !p.removed) {
                let flag = if p.blocked {
                    " (blocked)"
                } else if p.send_token.is_none() {
                    " (pending)"
                } else {
                    ""
                };
                println!("{} {}{flag}", short(k), p.name.as_deref().unwrap_or("-"));
            }
        }
        "groups" => {
            for (gid, g) in &app.core.state().groups {
                let members: Vec<_> = g.state.members.iter().map(|m| app.peer_name(&m.profile)).collect();
                let status = format!("{:?}", g.status).to_lowercase();
                println!("{} {status} {} [{}]", short(gid), g.state.name.as_deref().unwrap_or("-"), members.join(", "));
            }
        }
        "requests" => {
            for (k, r) in &app.core.state().requests {
                println!("{} {}", short(k), r.hello.name.as_deref().unwrap_or("-"));
            }
        }
        "messages" => {
            let conv = a.pos.first().map(|t| app.conversation(t)).transpose()?;
            let last = a.num("--last")?.unwrap_or(50) as usize;
            let mut rows: Vec<Row> = app.rows("ORDER BY created_at, rowid", [])?.into_iter().filter(|r| conv.is_none_or(|c| c == r.conversation)).collect();
            let rows = rows.split_off(rows.len().saturating_sub(last));
            app.show(&rows)?;
        }
        _ => {}
    }
    Ok(())
}

/// A media type from a file name's extension (§5.4 `type`).
fn guess_type(path: &str) -> &'static str {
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
