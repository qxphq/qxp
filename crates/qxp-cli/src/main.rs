//! qxp reference client: a thin adapter around `qxp-client-core` with SQLite
//! storage, a blocking HTTP client, and a one-shot command line.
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
use qxp_client_core::{Core, Effect, Env, GroupChange, Message};
use qxp_protocol::blob;
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::{ProfileKey, parse_recovery_phrase};
use qxp_protocol::types::{Contact, Destination, FileRef, TextBody};
use qxp_protocol::{b64, bounds, cbor};
use rusqlite::{Connection, OptionalExtension, params};
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: qxp --dir DIR COMMAND
  create                       new profile; prints the recovery phrase
  recover ORIGIN               restore from the phrase on stdin
  provision RECORD             create the mailbox from a provisioning record or
                               an invitation (which also adds the inviter)
  move-relay RECORD            move to a new relay (record or invitation)
  whoami                       profile key, relay, name, bio
  profile [--name N] [--bio B] [--avatar FILE]
                               set name, bio, and avatar (a JPEG or WebP of
                               at most 16 KiB); omitted ones are cleared
  invite                       print a new invitation
  accept INVITE                scan an invitation
  peers                        list peers
  block PEER | unblock PEER
  remove PEER                  remove a contact on all this profile's devices
  send TARGET TEXT             TARGET is a peer or a group
  share-contact TARGET PEER    send a contact card of PEER, or of me
  add-contact KEY ORIGIN MAILBOX [NAME]
                               send a contact request (base64url key and
                               mailbox ID)
  requests                     list contact requests waiting for an answer
  accept-request KEY | decline-request KEY
  send-file TARGET FILE [--type T] [--voice] [CAPTION...]
                               send a file of at most 64 MiB; the media type
                               is guessed from the extension unless given
  save-file MESSAGE_ID PATH    fetch, decrypt, and save a received file
  group-create NAME PEER...
  group-members GROUP PEER...  owner: replace the member list
  group-join GROUP | group-leave GROUP
  groups                       list groups
  messages [TARGET]            list stored messages, files with their
                               MESSAGE_ID
  sync                         send and receive

PEER and GROUP are a base64url key or ID, or a unique name.
QXP_PLAIN_HTTP=1 sends https:// origins over plain http (local testing).";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS core (id INTEGER PRIMARY KEY CHECK (id = 0), state BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS messages (
    sender BLOB NOT NULL,
    message_id BLOB NOT NULL,
    conversation BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    text TEXT NOT NULL,
    reply_to BLOB,
    file BLOB,                 -- CBOR of the text body's `file`, if any
    PRIMARY KEY (sender, message_id)
);";

/// Long enough for a sync to settle, short enough to stop on a stuck relay.
const MAX_ROUNDS: usize = 100;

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
        // One process per profile directory at a time.
        db.pragma_update(None, "locking_mode", "EXCLUSIVE").map_err(err)?;
        db.execute_batch(SCHEMA).map_err(err)?;
        // Databases made before files: add the column.
        let has_file: bool = db.query_row("SELECT count(*) FROM pragma_table_info('messages') WHERE name = 'file'", [], |r| r.get(0)).map_err(err)?;
        if !has_file {
            db.execute_batch("ALTER TABLE messages ADD COLUMN file BLOB").map_err(err)?;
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
    /// transaction. Non-message effects are printed.
    fn step<T>(&mut self, f: impl FnOnce(&mut Core, &mut Env) -> T) -> Res<T> {
        let mut rng = || {
            let mut b = [0u8; 32];
            self.urandom.read_exact(&mut b).expect("/dev/urandom");
            b
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock after 1970").as_millis() as u64;
        let mut env = Env { now, random: &mut rng };
        let out = f(&mut self.core, &mut env);
        let effects = self.core.take_effects();
        self.persist(effects)?;
        Ok(out)
    }

    fn persist(&mut self, effects: Vec<Effect>) -> Res<()> {
        let tx = self.db.transaction().map_err(err)?;
        tx.execute("INSERT OR REPLACE INTO core (id, state) VALUES (0, ?1)", [self.core.save()]).map_err(err)?;
        for e in &effects {
            if let Effect::Message(m) = e {
                tx.execute(
                    "INSERT OR IGNORE INTO messages VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        m.sender,
                        m.message_id,
                        m.conversation,
                        m.created_at as i64,
                        m.text.text,
                        m.text.reply_to.map(|r| r.to_vec()),
                        m.text.file.as_ref().map(cbor::to_vec)
                    ],
                )
                .map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        for e in effects {
            match e {
                // The CLI shows messages as received; it ignores reactions,
                // edits, deletes, receipts, and typing, and sends no receipts.
                Effect::Message(_) | Effect::Change(_) | Effect::Receipt(_) | Effect::Typing { .. } | Effect::Presence { .. } | Effect::Seen { .. } => {}
                Effect::InviteReady(inv) => println!("invite {}", b64::encode(&inv)),
                Effect::GroupInvite(gid) => eprintln!("group invitation: {} ({})", b64::encode(&gid), self.group_name(&gid)),
                Effect::ContactRequest(k) => eprintln!("contact request: {}", b64::encode(&k)),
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
            if let Some(req) = self.core.read_request(0, None) {
                let origin = self.core.state().relay.as_ref().expect("ready").origin.clone();
                let out = self.send(&req);
                self.step(|c, env| c.on_read(env, &origin, out))?;
            }
            if mark(&self.core) == before {
                break;
            }
        }
        if !self.core.state().outbox.is_empty() {
            eprintln!("{} request(s) still queued; the relay may be unreachable", self.core.state().outbox.len());
        }
        Ok(())
    }

    // --- names ---------------------------------------------------------------

    fn peer_name(&self, k: &ProfileKey) -> String {
        if *k == self.core.profile_key() {
            return "me".into();
        }
        match self.core.state().peers.get(k).and_then(|p| p.name.clone()) {
            Some(n) => n,
            None => b64::encode(k),
        }
    }

    fn group_name(&self, gid: &Id) -> String {
        self.core.state().groups.get(gid).and_then(|g| g.state.name.clone()).unwrap_or_default()
    }

    fn peer(&self, s: &str) -> Res<ProfileKey> {
        let peers = &self.core.state().peers;
        if let Some(k) = b64::decode32(s) {
            return Ok(k);
        }
        let found: Vec<_> = peers.iter().filter(|(_, p)| p.name.as_deref() == Some(s)).map(|(k, _)| *k).collect();
        match found[..] {
            [k] => Ok(k),
            [] => Err(format!("no peer named {s}")),
            _ => Err(format!("several peers named {s}; use the key")),
        }
    }

    fn group(&self, s: &str) -> Res<Id> {
        let groups = &self.core.state().groups;
        if let Some(g) = b64::decode32(s).filter(|g| groups.contains_key(g)) {
            return Ok(g);
        }
        let found: Vec<_> = groups.iter().filter(|(_, g)| g.state.name.as_deref() == Some(s)).map(|(k, _)| *k).collect();
        match found[..] {
            [g] => Ok(g),
            [] => Err(format!("no group {s}")),
            _ => Err(format!("several groups named {s}; use the ID")),
        }
    }

    /// A group ID, or the direct conversation with a peer.
    fn conversation(&self, s: &str) -> Res<Id> {
        self.group(s).or_else(|_| Ok(dm_conversation_id(&self.core.profile_key(), &self.peer(s)?)))
    }

    fn print_message(&self, m: &Message) {
        let file = m.text.file.as_ref().map_or(String::new(), |f| {
            let kind = if f.voice { "voice message" } else { "file" };
            let name = f.name.as_deref().map(|n| format!(" {n}")).unwrap_or_default();
            format!(" [{kind} {}{name} {} {} bytes]", b64::encode(&m.message_id), f.r#type, f.size)
        });
        println!("{} {}: {}{file}", m.created_at, self.peer_name(&m.sender), m.text.text);
    }
}

fn random_seed() -> Res<[u8; 16]> {
    let mut seed = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).map_err(err)?;
    Ok(seed)
}

fn decode(s: &str) -> Res<Vec<u8>> {
    b64::decode(s.trim()).ok_or_else(|| "not base64url".to_string())
}

fn run() -> Res<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("--dir") || args.len() < 3 {
        return Err(USAGE.into());
    }
    let dir = args[1].clone();
    args.drain(..2);
    let cmd = args.remove(0);
    let (db, saved) = App::open(&dir)?;

    match (cmd.as_str(), saved) {
        ("create", None) => {
            let app = App::new(db, Core::create(random_seed()?))?;
            println!("{}", app.core.recovery_phrase());
            Ok(())
        }
        ("recover", None) => {
            let origin = args.first().ok_or(USAGE)?;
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

fn command(app: &mut App, cmd: &str, args: &[String]) -> Res<()> {
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or_else(|| USAGE.to_string());
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    match cmd {
        "sync" => {}
        "provision" => {
            // An invitation also adds the inviter, once the mailbox exists.
            let rec = decode(arg(0)?)?;
            if app.step(|c, env| c.provision(env, &rec).map_err(err))??.is_some() {
                app.sync()?;
                app.step(|c, env| c.accept_invite(env, &rec).map_err(err))??;
            }
        }
        "move-relay" => {
            app.step(|c, env| c.move_relay(env, &decode(arg(0)?)?).map_err(err))??;
        }
        "profile" => {
            let avatar = opt("--avatar").map(std::fs::read).transpose().map_err(err)?;
            app.step(|c, env| c.set_profile(env, opt("--name"), opt("--bio"), avatar).map_err(err))??
        }
        "invite" => {
            app.step(|c, env| c.create_invite(env).map_err(err))??;
        }
        "accept" => {
            let inv = decode(arg(0)?)?;
            app.step(|c, env| c.accept_invite(env, &inv).map_err(err))??;
        }
        "block" | "unblock" => {
            let k = app.peer(arg(0)?)?;
            app.step(|c, env| c.set_blocked(env, &k, cmd == "block").map_err(err))??;
        }
        "remove" => {
            let k = app.peer(arg(0)?)?;
            app.step(|c, env| c.remove_peer(env, &k).map_err(err))??;
        }
        "send" => {
            let conv = app.conversation(arg(0)?)?;
            let text = TextBody { file: None, text: args[1..].join(" "), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
            app.step(|c, env| c.send_text(env, conv, text).map_err(err))??;
        }
        "share-contact" => {
            let conv = app.conversation(arg(0)?)?;
            let k = if arg(1)? == "me" { app.core.profile_key() } else { app.peer(arg(1)?)? };
            let contact = Some(app.core.contact_card(&k).map_err(err)?);
            let text = TextBody { file: None, text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact };
            app.step(|c, env| c.send_text(env, conv, text).map_err(err))??;
        }
        "add-contact" => {
            let profile = b64::decode32(arg(0)?).ok_or("not a profile key")?;
            let mailbox_id = b64::decode32(arg(2)?).ok_or("not a mailbox ID")?;
            let relay = Destination { v: 0, url: arg(1)?.to_owned(), mailbox_id };
            let contact = Contact { profile, relay, name: args.get(3).cloned() };
            app.step(|c, env| c.send_request(env, &contact).map_err(err))??;
        }
        "requests" => {
            for (k, r) in &app.core.state().requests {
                println!("{} {}", b64::encode(k), r.hello.name.as_deref().unwrap_or("-"));
            }
        }
        "accept-request" | "decline-request" => {
            let k = b64::decode32(arg(0)?).ok_or("not a profile key")?;
            if cmd == "accept-request" {
                app.step(|c, env| c.accept_request(env, &k).map_err(err))??;
            } else {
                app.step(|c, _| c.decline_request(&k).map_err(err))??;
            }
        }
        "send-file" => {
            let conv = app.conversation(arg(0)?)?;
            let path = arg(1)?;
            let data = std::fs::read(path).map_err(err)?;
            let voice = args.iter().any(|a| a == "--voice");
            let r#type = opt("--type").unwrap_or_else(|| guess_type(path).into());
            let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned());
            let mut caption = vec![];
            let mut rest = args[2..].iter();
            while let Some(a) = rest.next() {
                match a.as_str() {
                    "--voice" => {}
                    "--type" => _ = rest.next(),
                    _ => caption.push(a.as_str()),
                }
            }
            let file = app.upload(&data, r#type, name, voice)?;
            let text = TextBody { file: Some(file), text: caption.join(" "), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
            app.step(|c, env| c.send_text(env, conv, text).map_err(err))??;
        }
        "save-file" => {
            let id = b64::decode32(arg(0)?).ok_or("MESSAGE_ID is not base64url")?;
            let file: Option<Vec<u8>> =
                app.db.query_row("SELECT file FROM messages WHERE message_id = ?1 AND file IS NOT NULL", [&id[..]], |r| r.get(0)).optional().map_err(err)?;
            let file: FileRef = cbor::from_slice(&file.ok_or("no file with that MESSAGE_ID")?, bounds::OBJECT).map_err(err)?;
            std::fs::write(arg(1)?, app.download(&file)?).map_err(err)?;
            return Ok(());
        }
        "group-create" => {
            let members = args.iter().skip(1).map(|p| app.peer(p)).collect::<Res<Vec<_>>>()?;
            let name = Some(arg(0)?.to_string());
            let gid = app.step(|c, env| c.create_group(env, name, &members).map_err(err))??;
            println!("{}", b64::encode(&gid));
        }
        "group-members" => {
            let gid = app.group(arg(0)?)?;
            let members = args.iter().skip(1).map(|p| app.peer(p)).collect::<Res<Vec<_>>>()?;
            app.step(|c, env| c.set_group_members(env, &gid, &members).map_err(err))??;
        }
        "group-join" | "group-leave" => {
            let gid = app.group(arg(0)?)?;
            let join = cmd == "group-join";
            app.step(|c, env| if join { c.join_group(env, &gid) } else { c.leave_group(env, &gid) }.map_err(err))??;
        }
        "whoami" | "peers" | "groups" | "messages" => {}
        _ => return Err(USAGE.into()),
    }
    app.sync()?;
    match cmd {
        "whoami" => {
            let s = app.core.state();
            println!("profile {}", b64::encode(&app.core.profile_key()));
            println!("relay {}", s.relay.as_ref().map_or("-", |r| r.origin.as_str()));
            println!("name {}", s.me.name.as_deref().unwrap_or("-"));
            println!("bio {}", s.me.bio.as_deref().unwrap_or("-"));
            println!("avatar {}", s.me.avatar.as_ref().map_or("-".into(), |a| format!("{} bytes", a.len())));
        }
        "peers" => {
            for (k, p) in app.core.state().peers.iter().filter(|(_, p)| !p.removed) {
                let flag = if p.blocked {
                    " blocked"
                } else if p.send_token.is_none() {
                    " pending"
                } else {
                    ""
                };
                let avatar = p.avatar.as_ref().map(|a| format!(" (avatar {} bytes)", a.len())).unwrap_or_default();
                println!("{} {}{flag}{avatar}", b64::encode(k), p.name.as_deref().unwrap_or("-"));
            }
        }
        "groups" => {
            for (gid, g) in &app.core.state().groups {
                let members: Vec<_> = g.state.members.iter().map(|m| app.peer_name(&m.profile)).collect();
                let status = format!("{:?}", g.status).to_lowercase();
                println!("{} {status} {} [{}]", b64::encode(gid), g.state.name.as_deref().unwrap_or("-"), members.join(", "));
            }
        }
        "messages" => {
            let conv = args.first().map(|t| app.conversation(t)).transpose()?;
            let mut stmt = app
                .db
                .prepare("SELECT sender, message_id, conversation, created_at, text, file FROM messages ORDER BY created_at, sender, message_id")
                .map_err(err)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(Message {
                        sender: r.get(0)?,
                        message_id: r.get(1)?,
                        conversation: r.get(2)?,
                        created_at: r.get::<_, i64>(3)? as u64,
                        text: TextBody {
                            file: r.get::<_, Option<Vec<u8>>>(5)?.and_then(|f| cbor::from_slice(&f, bounds::OBJECT).ok()),
                            text: r.get(4)?,
                            reply_to: None,
                            forwarded: false,
                            location: None,
                            gif: None,
                            contact: None,
                        },
                    })
                })
                .map_err(err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(err)?;
            drop(stmt);
            for m in rows.iter().filter(|m| conv.is_none_or(|c| c == m.conversation)) {
                app.print_message(m);
            }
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
        _ => "application/octet-stream",
    }
}
