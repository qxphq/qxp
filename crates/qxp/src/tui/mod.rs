//! The terminal UI: `App` and its types, the run loop, start and stop.
//! `App` lives here so its child modules, which add to it by topic, share
//! its fields:
//!
//! - `sync`: `App::step`, effects, network outcomes · `sidebar`: the
//!   sidebar and the open chat · `prefs`: this device's settings, cleanup · `presence`:
//!   online and typing · `notify`: desktop notifications · `transcribe`:
//!   voice messages to text · `text`: one-line summaries, times, clipboard
//! - `net`: HTTP threads · `pages`: the rows of the People, Settings, and
//!   setup pages · `actions/`: what keys do · `keys/`: key dispatch, line
//!   editing, help · `mouse` · `images`: pictures · `draw/`: rendering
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
mod notify;
mod pages;
mod prefs;
mod presence;
mod sidebar;
mod sync;
#[cfg(test)]
mod tests;
mod text;
mod transcribe;

use crate::config::Config;
use crate::store::{self, Chat};
use net::{Done, Net};
use qxp_cli::{Res, Row, err, now_ms};
use qxp_client_core::Core;
use qxp_client_core::state::Id;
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    /// The open item's page: a chat's messages, People, or Settings.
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

/// A sidebar row; all but `Header` and `Blank` are selectable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SideRow {
    People,
    Settings,
    Header(&'static str),
    Note(&'static str),
    Blank,
    Chat(Id),
}

impl SideRow {
    pub fn selectable(&self) -> bool {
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
    /// A path: Tab completes it.
    pub path: bool,
    /// Hide the text, for a passphrase.
    pub secret: bool,
    pub then: Then,
    /// Esc: what to do instead of closing, where closing would skip a step.
    pub cancel: Option<Act>,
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
    /// Text to read, such as an invitation or the recovery phrase; `y`
    /// copies `copy`.
    Info {
        title: String,
        text: String,
        copy: Option<String>,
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
    /// The selected item, an index into `side`.
    pub side_sel: usize,
    /// The first sidebar row shown, kept across frames.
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
    /// For a relay move invitation, the origin that must become ready first.
    pub invite_origin: Option<String>,
    /// Delivery receipts to send after this step's effects (§5.4).
    pub(super) receipts: Vec<(Id, ProfileKey, Id, bool)>,
    /// Background jobs running: uploads, saves, history.
    pub jobs: usize,
    /// A backup restore waiting for its files before merging its messages.
    pub pending_restore: Option<Vec<qxp_protocol::types::HistoryEntry>>,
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
            invite_origin: None,
            receipts: vec![],
            hits: Default::default(),
            selection: None,
            selected_text: String::new(),
            jobs: 0,
            pending_restore: None,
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
            self.typing.retain(|_, at| at.elapsed() < presence::TYPING);
            if self.cleaned.elapsed() > prefs::CLEANUP_EVERY
                && let Err(e) = self.cleanup()
            {
                self.error(e);
            }
        }
        Ok(())
    }

    /// The profile is ready: name this device, say it is here, and connect.
    fn start(&mut self) -> Res<()> {
        store::init(self.p())?;
        self.seen = store::load_seen(self.p());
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

    /// Leaving: says so to contacts and sends what is queued, briefly, for
    /// up to 3 seconds; the UI is gone, so its effects are dropped.
    fn stop(&mut self) {
        if self.online.take().is_some() {
            let _ = self.step(|c, env| c.presence(env, false));
        }
        let Some(p) = self.p.as_ref() else { return };
        if p.core.pending().is_empty() {
            return;
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        self.net.pump(&p.core);
        while Instant::now() < deadline {
            let wait = deadline.saturating_duration_since(Instant::now());
            let Ok(d) = self.rx.recv_timeout(wait) else { break };
            let _ = self.done(d);
            let Some(p) = self.p.as_ref() else { return };
            if p.core.pending().is_empty() {
                break;
            }
            self.net.pump(&p.core);
        }
    }

    /// The profile: every page but setup has one.
    pub fn p(&self) -> &qxp_cli::App {
        self.p.as_ref().expect("a profile")
    }

    pub fn p_mut(&mut self) -> &mut qxp_cli::App {
        self.p.as_mut().expect("a profile")
    }

    pub fn me(&self) -> ProfileKey {
        self.p().core.profile_key()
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
}

/// Hands the terminal to `$VISUAL`/`$EDITOR` to edit `text`.
/// The file is new and only the user's (a draft may be private).
fn edit_in_editor(term: &mut ratatui::DefaultTerminal, text: &str) -> Res<String> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(format!("qxp-tui-{}-{}.txt", std::process::id(), now_ms()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(text.as_bytes()).map_err(err)?;
    drop(file);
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
