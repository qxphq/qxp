//! qxp command line client, for people and for agents: one-shot commands
//! that print compact lines, over the adapter in `lib.rs`.
//!
//! Every command loads the profile, runs its action, then syncs: it sends the
//! queued requests and reads the mailbox until nothing changes; `unread` also
//! syncs before it waits, and `save-file` (a local write) and `create` do not
//! sync at all. Effects the store does not keep are reported at the end
//! (`report`).

use qxp_cli::*;
use qxp_client_core::state::Id;
use qxp_client_core::{Core, Effect};
use qxp_protocol::b64;
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::{ProfileKey, parse_recovery_phrase};
use qxp_protocol::types::{Contact, Destination, FileRef, TextBody};
use std::io::Read;

const USAGE: &str = "usage: qxp-cli [--dir DIR] COMMAND    (agents: run `qxp-cli skill` first)
DIR: the profile (--dir may appear anywhere; -h or --help before COMMAND prints this,
     -V or --version the client and protocol versions);
     default $QXP_DIR, else $XDG_DATA_HOME/qxp-cli (or ~/.local/share/qxp-cli).
CHAT, PEER, GROUP: a name, or a key or ID prefix (at least 4 characters) from `peers` or `groups`.
ID: a message's ID as listed (its first 8 characters). TEXT: words, or - for stdin.
Setup order: create (or recover), then provision RECORD, then sync.

read
  unread [--wait SECS] [CHAT]  new messages from others, then marked read;
                               --wait: wait up to SECS for one
  messages [CHAT] [--last N]   history, oldest first (default: last 50); marks
                               what it prints read, as `unread` does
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
  invite | accept INVITE       print an invitation, or use one (- for stdin)
  add-contact ID               send a contact request to a card in message ID
  add-contact KEY ORIGIN MAILBOX [NAME]
  accept-request PEER | decline-request PEER
  block PEER | unblock PEER | remove PEER
  group-create NAME PEER... | group-members GROUP PEER... (owner: all members)
  group-rename GROUP [NAME]    (owner; no NAME clears the name)
  group-join GROUP | group-leave GROUP
profile  (order: create or recover -> provision -> sync)
  create                       new profile; prints the recovery phrase
  recover ORIGIN               restore a profile from the phrase on stdin; if
                               the relay has no mailbox yet, provision it first
  provision RECORD             create the mailbox from a provisioning record or
                               an invitation (- for stdin; also adds the inviter);
                               if already provisioned, moves to that relay
  move-relay RECORD            move to a new relay (record or invitation)
  profile [--name N] [--bio B] [--avatar FILE]
                               set all three (a JPEG or WebP avatar of at most
                               48 KiB); omitted ones are cleared
  sync                         send and receive
  skill                        instructions for AI agents (SKILL.md)

QXP_PLAIN_HTTP=1 sends https:// origins over plain http (local testing).";

/// What `qxp-cli skill` prints: an Agent Skills file, for an agent to load.
const SKILL: &str = "---
name: qxp
description: Chat with people over qxp with the `qxp-cli` command line client. Use it to read and answer qxp messages, wait for new ones, send files, and manage contacts and groups.
---

# qxp

qxp is end-to-end encrypted chat for small groups. `qxp-cli` is its client
for the command line: every command does its work, syncs with the relay,
and exits. Run `qxp-cli --help` for all commands.

## Setup

Order: `qxp-cli create` (or `qxp-cli recover ORIGIN` with the phrase on
stdin), then `qxp-cli provision -` (an invitation or an operator's
provisioning record) to create the mailbox, then `qxp-cli sync`. `accept`
needs a provisioned mailbox.

## The loop

```sh
qxp-cli unread --wait 60      # wait up to 60 s for new messages
qxp-cli send alice 'On it.' --reply Ab3dE5fG
qxp-cli typing alice          # before a long task, so they see you work
```

`unread` prints each new message once and marks it read (the sender sees
it read); `messages` does the same for what it prints. Nothing new: no output. Several chats can have new messages at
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

- Text with quotes or several lines: `qxp-cli send alice -` reads stdin.
- Files: `qxp-cli send-file alice ./report.pdf here it is`; received ones:
  `qxp-cli save-file ID ./path`.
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

/// What the CLI adds to the adapter: printing messages.
trait Cli {
    fn show(&mut self, rows: &[Row]) -> Res<()>;
    fn line(&self, r: &Row) -> Res<String>;
    fn unread(&mut self, chat: Option<Id>, wait: u64) -> Res<()>;
}

impl Cli for App {
    /// Prints messages and marks them read: both `unread` and `messages`
    /// call it, and a read receipt goes to each sender (§5.4).
    fn show(&mut self, rows: &[Row]) -> Res<()> {
        for r in rows {
            println!("{}", self.line(r)?);
        }
        let me = self.core.profile_key();
        let mut latest: std::collections::BTreeMap<(Id, ProfileKey), &Row> = Default::default();
        // A notice row is the chat's own line, not something to acknowledge.
        let theirs: Vec<&Row> = rows.iter().filter(|r| r.sender != me && r.notice.is_none()).collect();
        self.mark_reported(&theirs)?;
        for r in theirs {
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
            format!("{}/{}", escape(g.state.name.as_deref().unwrap_or("group")), escape(&self.peer_name(&r.sender)))
        } else if r.sender == me {
            let peer = self.core.state().peers.keys().find(|k| dm_conversation_id(&me, k) == r.conversation);
            format!("me → {}", peer.map_or("?".into(), |k| escape(&self.peer_name(k))))
        } else {
            escape(&self.peer_name(&r.sender))
        };
        let mut out = format!("{} {} {who}: ", short(&r.message_id), time(r.created_at));
        if let Some(changes) = &r.notice {
            out.push_str(&escape(&self.notice_lines(&r.sender, changes).join(". ")));
            return Ok(out);
        }
        let b = &r.body;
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
            out.push_str(&format!(" [{kind} {name}{} {}]", escape(&f.r#type), size(f.size)));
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
            let list: Vec<_> = reactions.iter().map(|(e, k)| format!("{} {}", escape(e), escape(&self.peer_name(k)))).collect();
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
            // No mailbox to long-poll: nothing can arrive, and without it
            // there is nothing to wait for.
            if self.unregistered() {
                return Err(NOT_REGISTERED.into());
            }
            if !self.read(left.min(LONG_POLL_SECS))? {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            self.sync()?;
        }
    }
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
    if let Some(i) = args.iter().position(|a| a == "--dir") {
        let dir = args.get(i + 1).cloned().ok_or(USAGE)?;
        args.drain(i..i + 2);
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

/// An argument value, or stdin when it is `-` (§3, secret off argv).
fn arg_stdin(v: &str) -> Res<String> {
    if v != "-" {
        return Ok(v.to_string());
    }
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).map_err(err)?;
    Ok(s.trim().to_string())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("qxp-cli: {e}");
        std::process::exit(1);
    }
}

/// Reports what the store did not keep: invitations on stdout, requests and
/// group changes on stderr. A refused request is an error from `sync`.
fn report(app: &mut App) {
    for e in std::mem::take(&mut app.events) {
        match e {
            Effect::InviteReady(inv) => println!("{}", b64::encode(&inv)),
            Effect::GroupInvite(gid) => eprintln!("group invitation: {} {} (group-join to accept)", short(&gid), escape(&app.group_name(&gid))),
            Effect::ContactRequest(k) => eprintln!("contact request: {} (see requests)", short(&k)),
            Effect::GroupNotice { conversation, sender, changes, .. } => {
                let group = escape(&app.group_name(&conversation));
                for line in app.notice_lines(&sender, &changes) {
                    eprintln!("group {group}: {}", escape(&line));
                }
            }
            Effect::ReadFailed { status, body } => {
                let detail: String = String::from_utf8_lossy(&body).trim().chars().take(120).collect();
                let detail = if detail.is_empty() { String::new() } else { format!(": {detail}") };
                eprintln!("The relay refused a read ({status}{detail})");
            }
            Effect::RequestFailed { .. } => {}
            // Messages and changes are stored; receipts, typing, and presence
            // are for people watching a screen. The CLI lists no device of
            // its own, so no history is asked of it (§5.5).
            _ => {}
        }
    }
    let queued = app.core.state().outbox.len();
    if queued > 0 {
        eprintln!("{queued} request(s) still queued; the relay may be unreachable");
    }
}

fn run() -> Res<()> {
    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    let mut peek = raw.clone();
    if let Some(i) = peek.iter().position(|a| a == "--dir") {
        if i + 1 == peek.len() {
            return Err(USAGE.into());
        }
        peek.drain(i..i + 2);
    }
    // `-h`/`--help` before COMMAND prints the usage; after it, it is text.
    // Help and `skill` need no profile and create nothing, wherever `--dir` is.
    if matches!(peek.first().map(String::as_str), Some("-h" | "--help")) {
        println!("{USAGE}");
        return Ok(());
    }
    if matches!(peek.first().map(String::as_str), Some("-V" | "--version")) {
        println!("qxp-cli {} (protocol {})", env!("CARGO_PKG_VERSION"), qxp_protocol::VERSION);
        return Ok(());
    }
    match peek.first().map(String::as_str) {
        None | Some("help") => {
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
            let mut app = App::new(db, Core::recover(seed, origin).map_err(aerr)?)?;
            let out = app.sync();
            report(&mut app);
            out?;
            println!("{}", b64::encode(&app.core.profile_key()));
            Ok(())
        }
        ("create" | "recover", Some(_)) => Err(format!("{dir} already holds a profile")),
        (_, None) => Err(format!("no profile in {dir}; run create or recover")),
        (_, Some(state)) => {
            let mut app = App::new(db, Core::load(&state).map_err(aerr)?)?;
            let out = command(&mut app, &cmd, &args);
            report(&mut app);
            out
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
        "sync" => {
            if app.core.state().relay.is_none() {
                return Err(NOT_REGISTERED.into());
            }
        }
        "provision" => {
            // An invitation also adds the inviter, once the mailbox exists.
            let rec = decode(&arg_stdin(a.arg(0)?)?)?;
            if app.step(|c, env| c.provision(env, &rec).map_err(aerr))??.is_some() {
                app.sync()?;
                app.step(|c, env| c.accept_invite(env, &rec).map_err(aerr))??;
            }
        }
        "move-relay" => {
            let rec = decode(&arg_stdin(a.arg(0)?)?)?;
            if app.step(|c, env| c.move_relay(env, &rec).map_err(aerr))??.is_some() {
                app.sync()?;
                app.step(|c, env| c.accept_invite(env, &rec).map_err(aerr))??;
            }
        }
        "profile" => {
            let avatar = a.opt("--avatar").map(std::fs::read).transpose().map_err(err)?;
            app.step(|c, env| c.set_profile(env, a.opt("--name"), a.opt("--bio"), avatar).map_err(aerr))??
        }
        "invite" => {
            app.step(|c, env| c.create_invite(env).map_err(aerr))??;
        }
        "accept" => {
            let inv = decode(&arg_stdin(a.arg(0)?)?)?;
            app.step(|c, env| c.accept_invite(env, &inv).map_err(aerr))??;
        }
        "block" | "unblock" => {
            let k = app.peer(a.arg(0)?)?;
            app.step(|c, env| c.set_blocked(env, &k, cmd == "block").map_err(aerr))??;
        }
        "remove" => {
            let k = app.peer(a.arg(0)?)?;
            app.step(|c, env| c.remove_peer(env, &k).map_err(aerr))??;
        }
        "send" => {
            let conv = app.conversation(a.arg(0)?)?;
            let text = body(text_of(&a.pos[1..])?, None, None);
            let id = app.step(|c, env| c.send_text(env, conv, text).map_err(aerr))??;
            println!("{}", short(&id));
        }
        "share-contact" => {
            let conv = app.conversation(a.arg(0)?)?;
            let k = if a.arg(1)? == "me" { app.core.profile_key() } else { app.peer(a.arg(1)?)? };
            let text = body(String::new(), None, Some(app.core.contact_card(&k).map_err(aerr)?));
            let id = app.step(|c, env| c.send_text(env, conv, text).map_err(aerr))??;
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
            app.step(|c, env| c.send_request(env, &contact).map_err(aerr))??;
        }
        "accept-request" | "decline-request" => {
            let k = app.request(a.arg(0)?)?;
            if cmd == "accept-request" {
                app.step(|c, env| c.accept_request(env, &k).map_err(aerr))??;
            } else {
                app.step(|c, _| c.decline_request(&k).map_err(aerr))??;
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
            let id = app.step(|c, env| c.send_text(env, conv, text).map_err(aerr))??;
            println!("{}", short(&id));
        }
        "save-file" => {
            let file = app.message(a.arg(0)?)?.body.file.ok_or("that message has no file")?;
            std::fs::write(a.arg(1)?, app.http.download(&file)?).map_err(err)?;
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
                    app.step(|c, env| c.react(env, conv, target, emoji).map_err(aerr))??
                }
                "edit" => {
                    let text = text_of(&a.pos[1..])?;
                    app.step(|c, env| c.edit(env, conv, target, text).map_err(aerr))??
                }
                _ => app.step(|c, env| c.delete(env, conv, target).map_err(aerr))??,
            }
        }
        "typing" => {
            let conv = app.conversation(a.arg(0)?)?;
            app.step(|c, env| c.typing(env, conv).map_err(aerr))??;
        }
        "group-create" => {
            let members = a.pos.iter().skip(1).map(|p| app.peer(p)).collect::<Res<Vec<_>>>()?;
            let name = Some(a.arg(0)?.to_string());
            let gid = app.step(|c, env| c.create_group(env, name, &members).map_err(aerr))??;
            println!("{}", short(&gid));
        }
        "group-members" => {
            let gid = app.group(a.arg(0)?)?;
            let members = a.pos.iter().skip(1).map(|p| app.peer(p)).collect::<Res<Vec<_>>>()?;
            app.step(|c, env| c.set_group_members(env, &gid, &members).map_err(aerr))??;
        }
        "group-rename" => {
            let gid = app.group(a.arg(0)?)?;
            // No name, or an empty one, clears it.
            let name = a.pos.get(1).filter(|n| !n.is_empty()).cloned();
            app.step(|c, env| c.set_group_name(env, &gid, name).map_err(aerr))??;
        }
        "group-join" | "group-leave" => {
            let gid = app.group(a.arg(0)?)?;
            let join = cmd == "group-join";
            app.step(|c, env| if join { c.join_group(env, &gid) } else { c.leave_group(env, &gid) }.map_err(aerr))??;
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
            println!("name {}", s.me.name.as_deref().map_or("-".into(), escape));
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
                println!("{} {}{flag}", short(k), p.name.as_deref().map_or("-".into(), escape));
            }
        }
        "groups" => {
            for (gid, g) in &app.core.state().groups {
                let members: Vec<_> = g.state.members.iter().map(|m| escape(&app.peer_name(&m.profile))).collect();
                let status = format!("{:?}", g.status).to_lowercase();
                println!("{} {status} {} [{}]", short(gid), g.state.name.as_deref().map_or("-".into(), escape), members.join(", "));
            }
        }
        "requests" => {
            for (k, r) in &app.core.state().requests {
                println!("{} {}", short(k), r.hello.name.as_deref().map_or("-".into(), escape));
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
