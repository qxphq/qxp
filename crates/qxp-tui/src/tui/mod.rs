//! The terminal UI: app state (`App` and its types) and the run loop. The
//! behaviour is split over child modules, which share `App`'s fields:
//!
//! - `net`: HTTP threads · `pages`: the rows of the People, Settings, and
//!   setup pages · `actions`: what keys do · `keys`: key dispatch and key
//!   docs · `draw`: rendering
//!
//! Invariants: only this thread touches the core and the database; every
//! core call goes through `App::step`, which then handles the effects,
//! refreshes what the screen shows, and sends what got queued. Every change
//! sets a status message; `$EDITOR` runs with the terminal handed over.

mod actions;
mod draw;
mod images;
mod keys;
mod mouse;
mod net;
mod pages;
#[cfg(test)]
mod tests;

use crate::config::Config;
use crate::store::{self, Chat};
use net::{Done, Net};
use qxp_cli::{Res, Row, err, now_ms};
use qxp_client_core::state::Id;
use qxp_client_core::{Core, Effect, Env, GroupChange};
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::FileRef;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture, Event, KeyEventKind,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use std::collections::HashMap;
use std::io::Write;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// How long a status message stays (or until the next key).
const STATUS: Duration = Duration::from_secs(5);
/// How long "typing" shows after the last typing event (§5.4).
const TYPING: Duration = Duration::from_secs(6);
/// How often this device tells others it is typing.
const TYPING_EVERY: Duration = Duration::from_secs(4);
/// Messages loaded when a chat opens, and added per "load more".
const PAGE: usize = 300;
/// A voice message or other recording, which can be transcribed.
pub fn is_audio(f: &qxp_protocol::types::FileRef) -> bool {
    f.voice || f.r#type.starts_with("audio/")
}

/// Online while used this recently (§5.4).
const ACTIVE: Duration = Duration::from_secs(60);
/// How often an online heartbeat goes (§5.4).
const HEARTBEAT: Duration = Duration::from_secs(30);
/// A contact's heartbeat says online this long (§5.4).
const ONLINE_FOR: u64 = 60_000;

/// More notifications than this at once are sent as one.
const GROUP_NOTES: usize = 5;
/// The notifications' icon, from the freedesktop icon names.
const NOTE_ICON: &str = "mail-message-new";

/// Notifications to send: as they are, or more than `GROUP_NOTES` as one
/// that counts them and shows the first three.
fn group_notes(notes: Vec<(String, String)>) -> Vec<(String, String)> {
    if notes.len() <= GROUP_NOTES {
        return notes;
    }
    let mut body: Vec<String> = notes.iter().take(3).map(|(t, b)| format!("{t}: {b}")).collect();
    body.push("…".into());
    vec![(format!("{} new messages", notes.len()), body.join("\n"))]
}

/// How often old messages are deleted, past what this device keeps.
const CLEANUP_EVERY: Duration = Duration::from_secs(3600);
/// This device's settings (`store::pref`).
pub const PREF_RECEIPTS: &str = "receipts";
pub const PREF_NOTIFY: &str = "notify";
pub const PREF_KEEP: &str = "keep";
pub const PREF_STT_URL: &str = "stt-url";
pub const PREF_STT_KEY: &str = "stt-key";
pub const PREF_STT_MODEL: &str = "stt-model";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    /// The open tab's page: a chat's messages, People, or Settings.
    Main,
    /// A chat's composer.
    Compose,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// No profile yet: restore or create one.
    Setup,
    Chat(Id),
    People,
    Settings,
}

/// A tab, in order; all but `Header` and `Blank` are tabs, which mark where
/// the chats and the archived chats start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SideRow {
    People,
    Settings,
    Header(&'static str),
    Blank,
    /// An index into `App::chats`.
    Chat(usize),
}

impl SideRow {
    pub fn is_tab(&self) -> bool {
        matches!(self, SideRow::People | SideRow::Settings | SideRow::Chat(_))
    }
}

/// The open chat's loaded messages.
pub struct ChatView {
    pub id: Id,
    pub rows: Vec<Row>,
    pub reactions: HashMap<Id, Vec<(String, ProfileKey)>>,
    /// The selected message (index into `rows`); none: the newest is shown.
    pub sel: Option<usize>,
    pub limit: usize,
    /// More messages than loaded exist.
    pub more: bool,
    /// First visible line, kept across frames.
    pub top: usize,
}

/// A chat's composer.
#[derive(Default, Clone)]
pub struct Draft {
    pub text: String,
    /// Cursor position in chars.
    pub cursor: usize,
    pub reply: Option<Id>,
    /// Editing this own message instead of sending a new one.
    pub edit: Option<Id>,
}

pub type Then = Box<dyn FnOnce(&mut App, String) -> Res<()>>;
pub type Act = Box<dyn FnOnce(&mut App) -> Res<()>>;
pub type Picked = Box<dyn FnOnce(&mut App, Vec<ProfileKey>) -> Res<()>>;

pub struct Input {
    pub title: String,
    pub hint: String,
    pub text: String,
    pub cursor: usize,
    pub then: Then,
}

pub struct Menu {
    pub title: String,
    pub items: Vec<(String, Act)>,
    pub sel: usize,
}

/// Choosing people, for a group or a contact card.
pub struct Pick {
    pub title: String,
    pub items: Vec<(ProfileKey, String, bool)>,
    pub sel: usize,
    /// Several may be chosen (Space), else Enter takes the selected one.
    pub multi: bool,
    pub then: Picked,
}

pub enum Popup {
    Help(u16),
    Input(Input),
    Confirm(String, Act),
    Menu(Menu),
    Pick(Pick),
    /// Text to read, such as an invitation or the recovery phrase.
    Info {
        title: String,
        text: String,
    },
}

pub struct App {
    pub cfg: Config,
    pub dir: String,
    /// The profile; none until setup.
    pub p: Option<qxp_cli::App>,
    net: Net,
    rx: Receiver<Done>,
    pub chats: Vec<Chat>,
    pub side: Vec<SideRow>,
    pub side_sel: usize,
    pub side_off: usize,
    pub focus: Focus,
    pub view: View,
    pub chat: Option<ChatView>,
    pub page_sel: usize,
    pub page_off: usize,
    pub popup: Option<Popup>,
    pub status: Option<(String, bool, Instant)>,
    pub typing: HashMap<(Id, ProfileKey), Instant>,
    /// Contacts' presence (§5.4): online, and when.
    pub seen: HashMap<ProfileKey, (bool, u64)>,
    pub show_archived: bool,
    pub drafts: HashMap<Id, Draft>,
    pub quit: bool,
    /// The terminal has the focus (when it reports it).
    pub focused: bool,
    /// Text to edit in `$EDITOR`, and what to do with the result.
    pub editor: Option<(String, Then)>,
    typing_sent: Option<(Id, Instant)>,
    /// The invitation a new profile was made with: its inviter is added
    /// once the mailbox exists.
    pub invite: Option<Vec<u8>>,
    /// Background jobs running: uploads, saves, history.
    pub jobs: usize,
    /// When old messages were last deleted (`cleanup`).
    cleaned: Instant,
    /// Voice messages waiting for a transcript, in order (`want_transcript`).
    stt_queue: std::collections::VecDeque<FileRef>,
    /// Those waiting or being transcribed, by blob ID.
    pub transcribing: std::collections::HashSet<Id>,
    /// A transcription is running: one at a time.
    stt_busy: bool,
    /// Why transcribing a voice message failed, by blob ID; `t` retries.
    pub stt_failed: HashMap<Id, String>,
    /// Notifications to send (`flush_notes`): title and text.
    notes: Vec<(String, String)>,
    /// The user's last key, click, or paste.
    pub active: Instant,
    /// When the last online heartbeat went (§5.4); none while offline.
    online: Option<Instant>,
    pub images: images::Images,
    pub hits: mouse::Hits,
    /// Mouse selection; any key or a scroll ends it.
    pub selection: Option<mouse::Selection>,
    /// Text of the selection as last drawn; copied on release.
    pub selected_text: String,
}

pub fn run(cfg: Config, dir: String) -> Result<(), String> {
    let (db, saved) = qxp_cli::App::open(&dir)?;
    let p = match saved {
        Some(state) => Some(qxp_cli::App::new(db, Core::load(&state).map_err(err)?)?),
        None => {
            drop(db);
            None
        }
    };
    let mut app = App::new(cfg, dir, p)?;

    enable_raw_mode().map_err(err)?;
    let mut out = std::io::stdout();
    execute!(out, EnterAlternateScreen, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture).map_err(err)?;
    let mut term = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(out)).map_err(err)?;
    let res = app.run_loop(&mut term);
    app.stop();
    disable_raw_mode().ok();
    execute!(std::io::stdout(), DisableMouseCapture, DisableFocusChange, DisableBracketedPaste, LeaveAlternateScreen).ok();
    term.show_cursor().ok();
    res
}

impl App {
    /// The app for a profile, started; with none, the setup page.
    fn new(cfg: Config, dir: String, p: Option<qxp_cli::App>) -> Res<App> {
        let (tx, rx) = channel();
        let mut app = App {
            images: images::Images::new(&cfg),
            cfg,
            dir,
            p,
            net: Net::new(tx),
            rx,
            chats: vec![],
            side: vec![],
            side_sel: 0,
            side_off: 0,
            focus: Focus::Main,
            view: View::Setup,
            chat: None,
            page_sel: 0,
            page_off: 0,
            popup: None,
            status: None,
            typing: HashMap::new(),
            seen: HashMap::new(),
            show_archived: false,
            drafts: HashMap::new(),
            quit: false,
            focused: true,
            editor: None,
            typing_sent: None,
            invite: None,
            hits: Default::default(),
            selection: None,
            selected_text: String::new(),
            jobs: 0,
            cleaned: Instant::now(),
            stt_queue: Default::default(),
            transcribing: Default::default(),
            stt_busy: false,
            stt_failed: HashMap::new(),
            notes: vec![],
            active: Instant::now(),
            online: None,
        };
        if app.p.is_some() {
            app.start()?;
        } else {
            app.focus = Focus::Main;
        }
        Ok(app)
    }

    fn run_loop(&mut self, term: &mut ratatui::DefaultTerminal) -> Result<(), String> {
        while !self.quit {
            term.draw(|f| draw::draw(f, self)).map_err(err)?;
            for f in std::mem::take(&mut self.images.queue) {
                self.net.picture(f);
            }
            if event::poll(Duration::from_millis(150)).map_err(err)? {
                let ev = event::read().map_err(err)?;
                if matches!(ev, Event::Key(_) | Event::Mouse(_) | Event::Paste(_)) {
                    self.active = Instant::now();
                }
                match ev {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        if self.status.as_ref().is_some_and(|s| s.2.elapsed() > Duration::from_millis(300)) {
                            self.status = None;
                        }
                        self.selection = None;
                        keys::on_key(self, k);
                    }
                    Event::Mouse(m) => mouse::on_mouse(self, m),
                    Event::Paste(s) => keys::on_paste(self, &s),
                    Event::FocusGained => {
                        self.focused = true;
                        self.mark_read();
                    }
                    Event::FocusLost => self.focused = false,
                    _ => {}
                }
            }
            while let Ok(d) = self.rx.try_recv() {
                if let Err(e) = self.done(d) {
                    self.error(e);
                }
            }
            self.flush_notes();
            if let Err(e) = self.presence() {
                self.error(e);
            }
            if let Some((text, then)) = self.editor.take() {
                let edited = edit_in_editor(term, &text);
                if let Err(e) = edited.and_then(|t| then(self, t)) {
                    self.error(e);
                }
            }
            if self.status.as_ref().is_some_and(|s| s.2.elapsed() > STATUS) {
                self.status = None;
            }
            self.typing.retain(|_, at| at.elapsed() < TYPING);
            if self.cleaned.elapsed() > CLEANUP_EVERY
                && let Err(e) = self.cleanup()
            {
                self.error(e);
            }
        }
        Ok(())
    }

    /// Online status (§5.4), as the web client's for a visible tab: online
    /// while the terminal has the focus and the user used it within
    /// `ACTIVE`, with a heartbeat every `HEARTBEAT`; offline when that ends.
    fn presence(&mut self) -> Res<()> {
        let here = self.focused && self.active.elapsed() < ACTIVE && self.shares_presence();
        match (here, self.online) {
            (true, Some(at)) if at.elapsed() < HEARTBEAT => {}
            (true, _) => {
                self.online = Some(Instant::now());
                self.step(|c, env| c.presence(env, true))?.map_err(err)?;
            }
            (false, Some(_)) => {
                self.online = None;
                self.step(|c, env| c.presence(env, false))?.map_err(err)?;
            }
            (false, None) => {}
        }
        Ok(())
    }

    /// Transcribes a voice message when a server is set up (Settings), as
    /// the web client does: queued, one at a time, kept on this device. A
    /// failed one waits for `t`.
    pub fn want_transcript(&mut self, file: &FileRef) {
        if !is_audio(file) || self.transcribing.contains(&file.id) || self.stt_failed.contains_key(&file.id) || self.stt().is_none() {
            return;
        }
        if self.p.as_ref().is_none_or(|p| store::transcript(p, &file.id).is_some()) {
            return;
        }
        self.transcribing.insert(file.id);
        self.stt_queue.push_back(file.clone());
        self.next_transcript();
    }

    /// The server changed: failures may not repeat, and the open chat's voice
    /// messages are tried.
    pub fn stt_changed(&mut self) {
        self.stt_failed.clear();
        self.load_chat();
    }

    /// Starts the next queued transcription if none runs.
    fn next_transcript(&mut self) {
        if self.stt_busy {
            return;
        }
        let Some(server) = self.stt() else {
            self.stt_queue.clear();
            self.transcribing.clear();
            return;
        };
        if let Some(file) = self.stt_queue.pop_front() {
            self.stt_busy = true;
            self.net.transcribe(server, file);
        }
    }

    /// A setting of this device: its own (Settings), else none.
    pub fn pref(&self, key: &str) -> Option<String> {
        self.p.as_ref().and_then(|p| store::pref(p, key))
    }

    /// Sends read receipts and typing (Settings, else the config file).
    pub fn receipts(&self) -> bool {
        self.pref(PREF_RECEIPTS).map_or(self.cfg.receipts, |v| v == "on")
    }

    /// Notifies of new messages (Settings, else the config file).
    pub fn notifies(&self) -> bool {
        self.pref(PREF_NOTIFY).map_or(self.cfg.notify, |v| v == "on")
    }

    /// How long this device keeps messages, in ms; 0 for good.
    pub fn keep_ms(&self) -> u64 {
        self.pref(PREF_KEEP).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    /// The speech to text server (address, key, model), if set up.
    pub fn stt(&self) -> Option<crate::stt::Server> {
        let url = self.pref(PREF_STT_URL)?;
        let model = self.pref(PREF_STT_MODEL)?;
        Some(crate::stt::Server { url, key: self.pref(PREF_STT_KEY).unwrap_or_default(), model })
    }

    /// Deletes messages older than this device keeps them.
    pub fn cleanup(&mut self) -> Res<()> {
        self.cleaned = Instant::now();
        let keep = self.keep_ms();
        let Some(p) = self.p.as_mut() else { return Ok(()) };
        if keep > 0 && store::delete_older(p, now_ms().saturating_sub(keep))? > 0 {
            self.refresh();
            if self.chat.is_some() {
                self.chat = None;
                self.load_chat();
            }
        }
        Ok(())
    }

    /// The profile is ready: name this device, say it is here, and connect.
    fn start(&mut self) -> Res<()> {
        store::init(self.p())?;
        self.cleanup()?;
        let _ = self.step(|c, _| c.fetch_expiry())?;
        let name = self.cfg.device_name.clone();
        self.step(|c, env| c.start_device(env, &name))?;
        if self.view == View::Setup {
            self.view = View::Settings;
        }
        self.refresh();
        self.side_sel = self.side.iter().position(|r| matches!(r, SideRow::Chat(_))).unwrap_or(0);
        self.open_selected();
        self.focus = if matches!(self.view, View::Chat(_)) { Focus::Compose } else { Focus::Main };
        Ok(())
    }

    /// Leaving: says so to contacts and sends what is queued, briefly.
    fn stop(&mut self) {
        if self.online.take().is_some() {
            let _ = self.step(|c, env| c.presence(env, false));
        }
        let Some(p) = self.p.as_mut() else { return };
        let deadline = Instant::now() + Duration::from_secs(3);
        for (id, req) in p.core.pending() {
            if Instant::now() > deadline {
                break;
            }
            let out = p.http.send(&req);
            let _ = p.step(|c, env| c.on_response(env, id, out));
        }
    }

    pub fn p(&self) -> &qxp_cli::App {
        self.p.as_ref().expect("a profile")
    }

    pub fn me(&self) -> ProfileKey {
        self.p().core.profile_key()
    }

    pub fn shares_presence(&self) -> bool {
        self.p.as_ref().is_some_and(|p| p.core.state().relay.as_ref().is_some_and(|r| r.ready) && p.core.shares_presence())
    }

    /// Runs one core call, then handles its effects, refreshes the screen's
    /// data, and sends what got queued.
    pub fn step<T>(&mut self, f: impl FnOnce(&mut Core, &mut Env) -> T) -> Res<T> {
        let p = self.p.as_mut().ok_or("no profile")?;
        let out = p.step(f)?;
        self.after_step();
        Ok(out)
    }

    fn after_step(&mut self) {
        let effects = std::mem::take(&mut self.p.as_mut().expect("a profile").events);
        let mut changed = false;
        for e in effects {
            changed |= self.effect(e);
        }
        if changed {
            self.refresh();
        }
        let ready = self.p.as_ref().is_some_and(|p| p.core.state().relay.as_ref().is_some_and(|r| r.ready));
        if let Some(inv) = self.invite.take_if(|_| ready)
            && let Err(e) = self.step(|c, env| c.accept_invite(env, &inv)).and_then(|r| r.map_err(err))
        {
            self.error(e);
        }
        let p = self.p.as_ref().expect("a profile");
        self.net.pump(&p.core);
        self.net.poll(&p.core);
    }

    /// Shows one effect; true if stored data changed.
    fn effect(&mut self, e: Effect) -> bool {
        let me = self.me();
        match e {
            Effect::Message(m) => {
                if let Some(f) = &m.text.file {
                    self.want_transcript(f);
                }
                if m.sender != me {
                    self.notify_message(&m.conversation, &m.sender, &summary(&m.text));
                    let open = self.view == View::Chat(m.conversation);
                    if !open {
                        // Delivered, not read: a courtesy, so failures are ignored.
                        let _ = self.step(|c, env| c.receipt(env, m.conversation, m.sender, m.message_id, false));
                    }
                    self.typing.remove(&(m.conversation, m.sender));
                }
                true
            }
            Effect::Change(_) => true,
            Effect::Receipt(r) => {
                if r.sender == me && r.read {
                    let p = self.p();
                    if let Ok(at) = p.receipt_at(&r.conversation, &me, true) {
                        let _ = store::read_up_to(p, &r.conversation, at);
                    }
                }
                true
            }
            Effect::Typing { conversation, sender } => {
                self.typing.insert((conversation, sender), Instant::now());
                false
            }
            Effect::Presence { sender, online, at } => {
                // The newest wins (§5.4).
                if self.seen.get(&sender).is_none_or(|(_, t)| at >= *t) {
                    self.seen.insert(sender, (online, at));
                }
                false
            }
            Effect::Seen { sender, at } => {
                let e = self.seen.entry(sender).or_insert((false, at));
                e.1 = e.1.max(at);
                false
            }
            Effect::InviteReady(inv) => {
                let text = qxp_protocol::b64::encode(&inv);
                copy(&text);
                self.popup =
                    Some(Popup::Info { title: "Invitation".into(), text: format!("Copied. Send it to one person you trust; it works once.\n\n{text}") });
                false
            }
            Effect::GroupInvite(gid) => {
                let name = self.p().group_name(&gid);
                self.info(format!("Invited to the group {name}: People to join"));
                self.notify("Group invitation", &name);
                true
            }
            Effect::ContactRequest(k) => {
                let name = self.p().core.state().requests.get(&k).and_then(|r| r.hello.name.clone()).unwrap_or_else(|| "Someone".into());
                self.info(format!("Contact request from {name}: People to answer"));
                self.notify("Contact request", &name);
                true
            }
            Effect::GroupNotice { conversation, changes, .. } => {
                let p = self.p();
                let group = p.group_name(&conversation);
                let what: Vec<String> = changes
                    .into_iter()
                    .map(|c| match c {
                        GroupChange::Name(Some(n)) => format!("named {n}"),
                        GroupChange::Name(None) => "name removed".into(),
                        GroupChange::Avatar(set) => if set { "picture changed" } else { "picture removed" }.into(),
                        GroupChange::Added(k) => format!("{} added", p.peer_name(&k)),
                        GroupChange::Joined(k) => format!("{} joined", p.peer_name(&k)),
                        GroupChange::Gone(k) => format!("{} left", p.peer_name(&k)),
                    })
                    .collect();
                self.info(format!("{group}: {}", what.join(", ")));
                true
            }
            Effect::RequestFailed { request, status } => {
                self.error(format!("The relay refused a request to {} ({status})", request.dest.url));
                true
            }
            Effect::HistoryRequest { .. } => {
                self.info("Another device asks for this one's messages: Settings".into());
                false
            }
            Effect::HistoryAnswer { accepted, bytes, files, .. } => {
                if accepted {
                    self.info(format!("History coming: {}, {files} files", qxp_cli::size(bytes)));
                } else {
                    self.error("The other device declined to send its messages".into());
                }
                false
            }
            Effect::History { parts, .. } => {
                self.jobs += 1;
                self.info("Fetching history…".into());
                self.net.history(parts);
                false
            }
        }
    }

    /// Applies what a network thread did.
    fn done(&mut self, d: Done) -> Res<()> {
        match d {
            Done::Response(id, out) => {
                self.net.responded(id, &out);
                self.step(|c, env| c.on_response(env, id, out))?;
            }
            Done::Read(origin, out) => {
                self.net.read_done(&out);
                self.step(|c, env| c.on_read(env, &origin, out))?;
            }
            Done::Uploaded(conv, body) => {
                self.jobs -= 1;
                let body = body?;
                self.step(|c, env| c.send_text(env, conv, body))?.map_err(err)?;
                self.info("Sent".into());
            }
            Done::Saved(path, open) => {
                self.jobs -= 1;
                let path = path?;
                if open {
                    let _ = std::process::Command::new("xdg-open").arg(&path).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                }
                self.info(format!("Saved to {}", path.display()));
            }
            Done::History(entries) => {
                self.jobs -= 1;
                let n = store::merge_history(self.p.as_mut().ok_or("no profile")?, entries?)?;
                self.refresh();
                self.info(format!("{n} messages added from history"));
            }
            Done::Picture(file, img) => self.images.insert(&file, img),
            Done::HistoryFiles(request, uploaded) => {
                let res = self.history_parts(request, uploaded);
                if res.is_err() {
                    self.jobs -= 1;
                }
                res?;
            }
            Done::HistoryParts(request, parts) => {
                self.jobs -= 1;
                let parts = parts?;
                self.step(|c, env| c.send_history(env, &request, parts))?.map_err(err)?;
                self.info("Messages sent to the other device".into());
            }
            Done::Models(ids) => {
                self.jobs -= 1;
                actions::pick_model(self, ids?);
            }
            Done::Transcript(file, text) => {
                self.stt_busy = false;
                self.transcribing.remove(&file);
                match text {
                    Ok(text) => store::set_transcript(self.p(), &file, &text)?,
                    Err(e) => _ = self.stt_failed.insert(file, e),
                }
                self.next_transcript();
            }
            Done::Backup(res) => {
                self.jobs -= 1;
                let (path, files, missing) = res?;
                let gone = if missing > 0 { format!(" ({missing} no relay has any more)") } else { String::new() };
                self.info(format!("Backed up with {files} files{gone} to {}", path.display()));
            }
            Done::Restored(ok, n) => {
                self.jobs -= 1;
                self.info(format!("{ok} of {n} files of the backup are on your relay again"));
            }
        }
        Ok(())
    }

    /// Sending history (§5.5), once the files are on this profile's relay:
    /// packs the messages, pointing files that are there to it, seals the
    /// parts, and uploads them.
    fn history_parts(&mut self, request: Id, uploaded: std::collections::HashSet<Id>) -> Res<()> {
        let p = self.p.as_mut().ok_or("no profile")?;
        let since = p.core.state().history_requests.get(&request).ok_or("This request is gone.")?.since;
        let origin = p.core.state().relay.as_ref().ok_or("no relay")?.origin.clone();
        let mut entries = store::history_entries(p, since)?;
        for e in entries.iter_mut() {
            if let Some(f) = e.body.file.as_mut().filter(|f| uploaded.contains(&f.id)) {
                f.url = origin.clone();
            }
        }
        let mut parts = vec![];
        for plain in qxp_client_core::pack_history(entries, qxp_client_core::HISTORY_PART).map_err(err)? {
            let key = p.step(|_, env| (env.random)())?;
            let (id, ct) = qxp_protocol::blob::seal(&plain, &key).map_err(err)?;
            let (url, req) = p.core.blob_upload(&id).map_err(err)?;
            parts.push((qxp_protocol::types::HistoryPart { id, key, url, size: plain.len() as u64 }, req, ct));
        }
        self.net.history_parts(request, parts);
        Ok(())
    }

    /// Rebuilds the chat list, the tabs, and the open chat from storage.
    pub fn refresh(&mut self) {
        let Some(p) = self.p.as_ref() else { return };
        let selected = self.side.get(self.side_sel).copied().map(|r| self.side_key(r));
        match store::chats(p) {
            Ok(c) => self.chats = c,
            Err(e) => return self.error(e),
        }
        let mut side = vec![SideRow::People, SideRow::Settings, SideRow::Blank, SideRow::Header("Chats")];
        side.extend((0..self.chats.len()).filter(|&i| !self.chats[i].archived).map(SideRow::Chat));
        let archived: Vec<_> = (0..self.chats.len()).filter(|&i| self.chats[i].archived).collect();
        if self.show_archived && !archived.is_empty() {
            side.push(SideRow::Blank);
            side.push(SideRow::Header("Archived"));
            side.extend(archived.into_iter().map(SideRow::Chat));
        }
        self.side = side;
        // Keep the same tab open when chats move; if it went (archived), the
        // one before it.
        match selected.and_then(|key| self.side.iter().position(|r| self.side_key(*r) == key)) {
            Some(i) => self.side_sel = i,
            None => {
                self.side_sel = self.side_sel.min(self.side.len().saturating_sub(1));
                while self.side_sel > 0 && !self.side[self.side_sel].is_tab() {
                    self.side_sel -= 1;
                }
                self.open_selected();
            }
        }
        self.load_chat();
        self.mark_read();
    }

    /// What a tab stands for, stable across refreshes.
    fn side_key(&self, r: SideRow) -> Option<Id> {
        match r {
            SideRow::Chat(i) => self.chats.get(i).map(|c| c.id),
            SideRow::People => Some([1; 32]),
            SideRow::Settings => Some([2; 32]),
            _ => None,
        }
    }

    /// Reloads the open chat's messages, keeping the selection.
    pub fn load_chat(&mut self) {
        let View::Chat(id) = self.view else {
            self.chat = None;
            return;
        };
        let p = self.p();
        let keep = self.chat.as_ref().filter(|c| c.id == id);
        let limit = keep.map_or(PAGE, |c| c.limit);
        let sel_id = keep.and_then(|c| c.sel.and_then(|i| c.rows.get(i)).map(|r| r.message_id));
        let top = keep.map_or(usize::MAX, |c| c.top);
        let rows = match store::chat_rows(p, &id, limit + 1) {
            Ok(r) => r,
            Err(e) => return self.error(e),
        };
        let more = rows.len() > limit;
        let rows: Vec<Row> = rows.into_iter().skip(usize::from(more)).collect();
        let reactions = rows.iter().filter_map(|r| p.reactions(&r.message_id).ok().filter(|v| !v.is_empty()).map(|v| (r.message_id, v))).collect();
        let sel = sel_id.and_then(|m| rows.iter().position(|r| r.message_id == m));
        let audio: Vec<FileRef> = rows.iter().filter(|r| !r.deleted).filter_map(|r| r.body.file.clone()).filter(is_audio).collect();
        self.chat = Some(ChatView { id, rows, reactions, sel, limit, more, top });
        for f in audio {
            self.want_transcript(&f);
        }
    }

    /// Marks the open chat read when it is on screen, and tells the senders.
    pub fn mark_read(&mut self) {
        let Some(c) = self.chat.as_ref() else { return };
        if !self.focused {
            return;
        }
        let me = self.me();
        let new: Vec<&Row> = c.rows.iter().filter(|r| !r.reported && r.sender != me).collect();
        if new.is_empty() {
            return;
        }
        let mut latest: HashMap<ProfileKey, (u64, Id)> = HashMap::new();
        for r in &new {
            let e = latest.entry(r.sender).or_insert((r.created_at, r.message_id));
            if r.created_at >= e.0 {
                *e = (r.created_at, r.message_id);
            }
        }
        let conv = c.id;
        if let Err(e) = self.p().mark_reported(&new) {
            return self.error(e);
        }
        for r in self.chat.as_mut().expect("open").rows.iter_mut() {
            r.reported = true;
        }
        let read = self.receipts();
        for (author, (_, target)) in latest {
            let _ = self.step(|c, env| c.receipt(env, conv, author, target, read));
        }
        self.refresh_counts();
    }

    /// Updates the unread counts only.
    fn refresh_counts(&mut self) {
        let Some(p) = self.p.as_ref() else { return };
        for c in self.chats.iter_mut() {
            c.unread = store::unread(p, &c.id).unwrap_or(c.unread);
        }
    }

    /// Tells the chat's others this device is typing, at most every few seconds.
    pub fn typing(&mut self, conv: Id) {
        if !self.receipts() || self.typing_sent.is_some_and(|(c, at)| c == conv && at.elapsed() < TYPING_EVERY) {
            return;
        }
        self.typing_sent = Some((conv, Instant::now()));
        let _ = self.step(|c, env| c.typing(env, conv));
    }

    pub fn chat_by_id(&self, id: &Id) -> Option<&Chat> {
        self.chats.iter().find(|c| c.id == *id)
    }

    // --- status and notifications ---------------------------------------------

    pub fn info(&mut self, m: String) {
        self.status = Some((m, false, Instant::now()));
    }

    pub fn error(&mut self, m: String) {
        self.status = Some((m, true, Instant::now()));
    }

    fn notify_message(&mut self, conv: &Id, sender: &ProfileKey, text: &str) {
        let Some(chat) = self.chat_by_id(conv) else { return };
        if chat.muted || (self.focused && self.view == View::Chat(*conv)) {
            return;
        }
        let title = match chat.kind {
            store::Kind::Group(_) => format!("{} · {}", self.p().peer_name(sender), chat.name),
            store::Kind::Direct(_) => chat.name.clone(),
        };
        self.notify(&title, text);
    }

    /// Queues a notification; `flush_notes` sends what came in together.
    fn notify(&mut self, title: &str, body: &str) {
        self.notes.push((title.to_string(), body.to_string()));
    }

    /// Sends the queued notifications: each one, or
    /// past `GROUP_NOTES` (catching up after a while away) one that counts
    /// them and shows the first few. A bell marks the window (tmux too),
    /// even without notifications.
    fn flush_notes(&mut self) {
        let notes = std::mem::take(&mut self.notes);
        if notes.is_empty() {
            return;
        }
        print!("\x07");
        let _ = std::io::stdout().flush();
        if !self.notifies() {
            return;
        }
        let notes = group_notes(notes);
        // D-Bus round trips stay off the UI thread.
        std::thread::spawn(move || {
            for (title, body) in notes {
                let _ = notify_rust::Notification::new().appname("qxp").icon(NOTE_ICON).summary(&title).body(&body).show();
            }
        });
    }

    /// Opens the next tab (`forward`) or the one before; Compose stays in
    /// the composer of a chat, else the page has the keys.
    pub fn switch_tab(&mut self, forward: bool) {
        let n = self.side.len() as isize;
        let mut i = self.side_sel as isize;
        loop {
            i += if forward { 1 } else { -1 };
            if i < 0 || i >= n {
                return;
            }
            if self.side[i as usize].is_tab() {
                break;
            }
        }
        self.side_sel = i as usize;
        self.open_selected();
        if !matches!(self.view, View::Chat(_)) {
            self.focus = Focus::Main;
        }
        self.mark_read();
    }

    /// Opens what the selected tab stands for.
    pub fn open_selected(&mut self) {
        let view = match self.side.get(self.side_sel) {
            Some(SideRow::People) => View::People,
            Some(SideRow::Settings) => View::Settings,
            Some(SideRow::Chat(i)) => View::Chat(self.chats[*i].id),
            _ => return,
        };
        if view != self.view {
            self.view = view;
            self.page_sel = 0;
            self.page_off = 0;
            self.chat = None;
            self.load_chat();
            self.mark_read();
        }
    }
}

/// A message in one line, for lists and notifications.
pub fn summary(b: &qxp_protocol::types::TextBody) -> String {
    let text = b.text.replace('\n', " ");
    if b.location.is_some() {
        return format!("Location {text}").trim_end().into();
    }
    if b.gif.is_some() {
        return format!("GIF {text}").trim_end().into();
    }
    if let Some(c) = &b.contact {
        return format!("Contact: {}", c.name.as_deref().unwrap_or("Someone"));
    }
    match &b.file {
        Some(f) if f.voice => "Voice message".into(),
        Some(f) if text.is_empty() => format!("File: {}", f.name.as_deref().unwrap_or(&f.r#type)),
        Some(_) => format!("File: {text}"),
        None => text,
    }
}

/// Copies text to the clipboard through the terminal (OSC 52).
pub fn copy(s: &str) {
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", base64(s.as_bytes()));
    let _ = out.flush();
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Hands the terminal to `$VISUAL`/`$EDITOR` to edit `text`.
fn edit_in_editor(term: &mut ratatui::DefaultTerminal, text: &str) -> Res<String> {
    let path = std::env::temp_dir().join(format!("qxp-tui-{}.txt", std::process::id()));
    std::fs::write(&path, text).map_err(err)?;
    let editor = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "vi".into());
    disable_raw_mode().ok();
    execute!(std::io::stdout(), DisableMouseCapture, LeaveAlternateScreen).ok();
    let status = std::process::Command::new("sh").arg("-c").arg(format!("{editor} \"$1\"")).arg("sh").arg(&path).status();
    enable_raw_mode().ok();
    execute!(std::io::stdout(), EnterAlternateScreen, EnableMouseCapture).ok();
    term.clear().ok();
    let out = std::fs::read_to_string(&path).map_err(err);
    let _ = std::fs::remove_file(&path);
    match status {
        Ok(s) if s.success() => Ok(out?.trim_end_matches('\n').to_string()),
        _ => Err("the editor failed".into()),
    }
}

/// A contact's presence (§5.4): online while their newest heartbeat is
/// under a minute old, else when last seen.
pub fn last_seen(seen: Option<&(bool, u64)>) -> String {
    match seen {
        Some((true, at)) if qxp_cli::now_ms().saturating_sub(*at) < ONLINE_FOR => "online".into(),
        Some((_, at)) if *at == 0 => String::new(),
        Some((_, at)) => format!("last seen {}", when(*at)),
        None => String::new(),
    }
}

/// A time as the chat list shows it: the time today, else the date.
pub fn when(ms: u64) -> String {
    use chrono::{Local, TimeZone};
    let Some(t) = Local.timestamp_millis_opt(ms as i64).single() else { return String::new() };
    let now = Local::now();
    if t.date_naive() == now.date_naive() {
        t.format("%H:%M").to_string()
    } else if now.signed_duration_since(t).num_days() < 6 {
        t.format("%a").to_string()
    } else {
        t.format("%d.%m.%y").to_string()
    }
}
