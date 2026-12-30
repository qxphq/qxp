//! The TUI's own behaviour, on a profile in a temporary folder drawn into
//! an in-memory terminal: what the screens show, and what keys, the mouse,
//! and the composer do to them. The core's rules are tested in the core.

use super::*;
use crate::config::{Config, IconSet};
use crate::store;
use qxp_cli::rusqlite::params;
use qxp_client_core::GroupChange;
use qxp_client_core::state::{Peer, RelayState, State};
use qxp_protocol::b64;
use qxp_protocol::cbor::{self, Value};
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::ProfileKeys;
use qxp_protocol::types::{Destination, PeerInvite, TextBody};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// A relay nobody answers on: sends fail at once and are retried later.
const ORIGIN: &str = "https://127.0.0.1:9";

fn key(seed: u8) -> ProfileKey {
    ProfileKeys::from_seed([seed; 16]).profile_key
}

fn peer(name: &str) -> Peer {
    Peer {
        relay: Some(Destination { v: 0, url: ORIGIN.into(), mailbox_id: [9; 32] }),
        send_token: Some([8; 32]),
        name: Some(name.into()),
        ..Default::default()
    }
}

struct Fixture {
    app: App,
    /// The chat with Alice.
    conv: Id,
    alice: ProfileKey,
    bob: ProfileKey,
    me: ProfileKey,
    _dir: TempDir,
}

/// A folder removed when the test ends.
struct TempDir(std::path::PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Me with contacts Alice and Bob (pinned); Alice sent two messages, the
/// second unread, and I answered the first.
fn fixture() -> Fixture {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("qxp-tui-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let seed = [1; 16];
    let (me, alice, bob) = (key(1), key(2), key(3));
    let bob_chat = dm_conversation_id(&me, &bob);
    let settings = Value::Map(vec![(Value::Text("pinned".into()), Value::Text(b64::encode(&bob_chat)))]);
    let mut state = State { seed, relay: Some(RelayState { origin: ORIGIN.into(), cursor: 0, ready: true, max_ttl: 0, max_blob: 0 }), ..Default::default() };
    state.me.settings = Some(cbor::to_vec(&settings));
    state.peers.insert(alice, peer("Alice"));
    state.peers.insert(bob, peer("Bob"));
    let (db, _) = qxp_cli::App::open(dir.to_str().unwrap()).unwrap();
    let p = qxp_cli::App::new(db, Core::load(&cbor::to_vec(&state)).unwrap()).unwrap();
    let conv = dm_conversation_id(&me, &alice);
    let msg = |sender: &ProfileKey, id: u8, at: u64, text: &str, reply: Option<Id>, reported: bool| {
        let body = TextBody { text: text.into(), file: None, reply_to: reply, forwarded: false, location: None, gif: None, contact: None };
        p.db.execute(
            "INSERT INTO messages (sender, message_id, conversation, created_at, text, body, reported) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![sender, [id; 32], conv, at as i64, text, cbor::to_vec(&body), reported],
        )
        .unwrap();
    };
    let t = 1_700_000_000_000;
    msg(&alice, 1, t, "hello there", None, true);
    msg(&me, 2, t + 1000, "hi Alice", Some([1; 32]), true);
    msg(&alice, 3, t + 2000, "are you around?", None, false);
    p.db.execute("UPDATE messages SET edited_at = 1 WHERE message_id = ?1", [&[2u8; 32][..]]).unwrap();
    p.db.execute("INSERT INTO reactions VALUES (?1, ?2, '👍', 5)", params![[1u8; 32], me]).unwrap();
    let cfg = Config { icons: IconSet::Plain, notify: false, pictures: false, download_dir: dir.join("downloads"), ..Config::default() };
    let app = App::new(cfg, dir.to_string_lossy().into_owned(), Some(p)).unwrap();
    Fixture { app, conv, alice, bob, me, _dir: TempDir(dir) }
}

/// The screen as text, one line per row.
fn screen(app: &mut App, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw::draw(f, app)).unwrap();
    let buf = term.backend().buffer();
    (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
}

fn press(app: &mut App, code: KeyCode) {
    keys::on_key(app, KeyEvent::new(code, KeyModifiers::NONE));
}

fn typed(app: &mut App, text: &str) {
    text.chars().for_each(|c| press(app, KeyCode::Char(c)));
}

fn click(app: &mut App, kind: MouseEventKind, x: u16, y: u16) {
    mouse::on_mouse(app, MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE });
}

fn row_of(screen: &str, text: &str) -> u16 {
    screen.lines().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{text:?} not on screen:\n{screen}")) as u16
}

#[test]
fn sidebar_lists_people_settings_then_chats_pinned_first() {
    let mut f = fixture();
    let s = screen(&mut f.app, 110, 26);
    let side = |s: &str| s.lines().map(|l| l.chars().take(20).collect::<String>()).collect::<Vec<_>>().join("\n");
    let side = side(&s);
    assert!(side.contains("People") && side.contains("Settings"), "the pages:\n{s}");
    let bob = side.lines().position(|l| l.contains("Bob")).unwrap();
    let alice = side.lines().position(|l| l.contains("Alice")).unwrap();
    assert!(bob < alice, "pinned first:\n{s}");
    assert!(side.lines().nth(alice).unwrap().contains('1'), "one unread:\n{s}");
}

#[test]
fn chat_shows_senders_replies_edits_and_reactions() {
    let mut f = fixture();
    let conv = f.conv;
    actions::chat::open_chat(&mut f.app, conv);
    let s = screen(&mut f.app, 110, 26);
    let head_of = |text: &str| {
        let lines: Vec<&str> = s.lines().collect();
        let i = lines.iter().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{text:?} not on screen:\n{s}"));
        // The sender head is the nearest line in the pane that is not indented.
        lines[..i]
            .iter()
            .rev()
            .find_map(|l| {
                let r = l.split_once('│').map_or("", |(_, r)| r).strip_prefix(' ')?;
                (!r.starts_with(' ') && !r.trim().is_empty()).then(|| r.trim().to_string())
            })
            .unwrap()
    };
    assert!(head_of("hello there").ends_with("Alice") && head_of("hi Alice").ends_with("You"), "sender lines:\n{s}");
    assert!(s.contains("↪ Alice: hello there"), "reply quote:\n{s}");
    assert!(s.contains("hi Alice (edited)"), "edited:\n{s}");
    // A wide emoji's second cell reads as a space here. One reaction has no count.
    assert!(s.contains("👍") && !s.contains("👍  1"), "reaction:\n{s}");
    let mut f2 = fixture();
    f2.app.p.as_ref().unwrap().db.execute("INSERT INTO reactions VALUES (?1, ?2, '👍', 5)", params![[1u8; 32], f2.alice]).unwrap();
    actions::chat::open_chat(&mut f2.app, f2.conv);
    let s = screen(&mut f2.app, 110, 26);
    assert!(s.contains("👍  2"), "two reactions:\n{s}");
    assert!(s.contains("─ Tue 14 Nov 2023 ─") || s.contains("Nov 2023"), "day divider:\n{s}");
}

#[test]
fn typing_shows_under_the_last_message_not_in_the_title() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    assert!(!screen(&mut f.app, 110, 26).contains("typing…"), "nobody typing yet");
    f.app.typing.insert((f.conv, f.alice), Instant::now());
    let s = screen(&mut f.app, 110, 26);
    let last = row_of(&s, "are you around?");
    let typing = row_of(&s, "typing…");
    assert!(typing > last, "typing line below the last message:\n{s}");
    assert!(!s.lines().next().unwrap().contains("typing"), "the title stays as it was:\n{s}");
    f.app.typing.insert((f.conv, f.bob), Instant::now());
    assert_eq!(f.app.typing_line(f.conv, true).as_deref(), Some("Alice and Bob are typing…"));
    assert_eq!(f.app.typing_line(f.conv, false).as_deref(), Some("typing…"));
    f.app.typing.clear();
    f.app.typing.insert((f.conv, f.alice), Instant::now() - presence::TYPING);
    assert_eq!(f.app.typing_line(f.conv, false), None, "gone after six seconds");
}

#[test]
fn opening_a_chat_marks_it_read() {
    let mut f = fixture();
    let conv = f.conv;
    assert_eq!(f.app.chat_by_id(&conv).unwrap().unread, 1);
    actions::chat::open_chat(&mut f.app, conv);
    assert_eq!(f.app.focus, Focus::Compose);
    assert_eq!(f.app.chat_by_id(&conv).unwrap().unread, 0);
}

#[test]
fn composer_sends_and_the_message_shows_as_sent() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    typed(&mut f.app, "on my way");
    assert!(screen(&mut f.app, 110, 26).contains("› on my way"));
    press(&mut f.app, KeyCode::Enter);
    let s = screen(&mut f.app, 110, 26);
    let sent = s.lines().find(|l| l.contains("on my way")).unwrap_or_else(|| panic!("sent message not on screen:\n{s}"));
    assert!(sent.trim_end().ends_with('·'), "sent, not yet delivered:\n{s}");
    assert!(!s.contains("› on my way"), "draft cleared:\n{s}");
}

#[test]
fn reply_and_edit_from_the_selected_message() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    press(&mut f.app, KeyCode::Up); // empty draft: select the last message
    assert_eq!(f.app.focus, Focus::Main);
    press(&mut f.app, KeyCode::Char('r'));
    assert!(screen(&mut f.app, 110, 26).contains("Replying to Alice: are you around?"));
    press(&mut f.app, KeyCode::Esc); // cancels the reply
    press(&mut f.app, KeyCode::Esc); // back to the messages
    press(&mut f.app, KeyCode::Char('k'));
    press(&mut f.app, KeyCode::Char('e'));
    let s = screen(&mut f.app, 110, 26);
    assert!(s.contains("Editing: hi Alice") && s.contains("› hi Alice"), "edit loads the text:\n{s}");
}

#[test]
fn the_bottom_line_lists_the_keys_for_the_selected_message() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    press(&mut f.app, KeyCode::BackTab);
    press(&mut f.app, KeyCode::Esc); // Bob's chat: out of the box
    press(&mut f.app, KeyCode::Tab); // Alice's again, no message selected
    let last = |s: &str| s.lines().rev().take(2).collect::<Vec<_>>().join("\n");
    let s = screen(&mut f.app, 110, 26);
    assert!(last(&s).contains("I info") && last(&s).contains("b block"), "chat keys:\n{s}");
    press(&mut f.app, KeyCode::Char('k'));
    let s = screen(&mut f.app, 110, 26);
    assert!(last(&s).contains("r reply") && !last(&s).contains("e edit"), "someone else's message:\n{s}");
    press(&mut f.app, KeyCode::Char('k'));
    let s = screen(&mut f.app, 110, 26);
    assert!(last(&s).contains("e edit") && last(&s).contains("d delete"), "own message:\n{s}");
    press(&mut f.app, KeyCode::Enter);
    assert!(f.app.popup.is_none(), "no menus");
    assert_eq!(f.app.focus, Focus::Compose, "Enter replies");
    let s = screen(&mut f.app, 110, 26);
    assert!(s.contains("Replying to"), "{s}");
}

#[test]
fn chat_info_and_contact_keys() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    press(&mut f.app, KeyCode::Esc);
    press(&mut f.app, KeyCode::Char('I'));
    let s = screen(&mut f.app, 110, 26);
    assert!(s.contains("Profile key") && s.contains(&b64::encode(&f.alice)), "info:\n{s}");
    press(&mut f.app, KeyCode::Esc);
    press(&mut f.app, KeyCode::Char('b'));
    assert!(screen(&mut f.app, 110, 26).contains("Alice  blocked"));
}

#[test]
fn tab_switches_sidebar_items() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    typed(&mut f.app, "ab");
    press(&mut f.app, KeyCode::Left);
    assert_eq!(f.app.view, View::Chat(f.conv), "in the box, ← moves the cursor");
    assert_eq!(f.app.drafts[&f.conv].cursor, 1);
    press(&mut f.app, KeyCode::Up);
    assert_eq!(f.app.focus, Focus::Main, "↑ on the first line: the messages");
    assert_eq!(f.app.chat.as_ref().unwrap().sel, Some(2), "the newest selected");
    press(&mut f.app, KeyCode::Left);
    assert_eq!(f.app.view, View::Chat(f.conv), "plain ← does not switch");
    press(&mut f.app, KeyCode::BackTab);
    assert!(matches!(f.app.view, View::Chat(c) if c != f.conv), "Shift+Tab opens the item before: Bob");
    press(&mut f.app, KeyCode::BackTab);
    assert_eq!(f.app.view, View::Settings);
    press(&mut f.app, KeyCode::Tab);
    press(&mut f.app, KeyCode::Tab);
    assert_eq!(f.app.view, View::Chat(f.conv));
    press(&mut f.app, KeyCode::Down);
    assert_eq!(f.app.focus, Focus::Compose, "↓ past the newest: the box");
    assert!(screen(&mut f.app, 110, 26).contains("› ab"), "the draft is kept");
}

#[test]
fn people_and_settings_pages() {
    let mut f = fixture();
    f.app.side_sel = 0;
    f.app.open_selected();
    f.app.focus = Focus::Main;
    let s = screen(&mut f.app, 110, 26);
    assert!(s.contains("Invite someone") && s.contains("Alice") && s.contains(&qxp_cli::short(&f.bob)), "people:\n{s}");
    press(&mut f.app, KeyCode::Char('j'));
    f.app.side_sel = 1;
    f.app.open_selected();
    let s = screen(&mut f.app, 110, 60);
    assert!(s.contains("Profile key") && s.contains(&b64::encode(&f.me)), "settings:\n{s}");
    assert!(s.contains("Terminal") && s.contains("this device"), "this device listed:\n{s}");
}

#[test]
fn archiving_moves_the_chat_out_of_the_sidebar() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    press(&mut f.app, KeyCode::Esc);
    press(&mut f.app, KeyCode::Char('a'));
    let side = |app: &mut App| screen(app, 110, 26).lines().map(|l| l.chars().take(20).collect::<String>()).collect::<Vec<_>>().join("\n");
    assert!(!side(&mut f.app).contains("Alice"), "archived chats are hidden");
    assert_ne!(f.app.view, View::Chat(f.conv), "the item before opens");
    press(&mut f.app, KeyCode::Char('A'));
    let s = side(&mut f.app);
    assert!(s.contains("Archived") && s.contains("Alice"), "{s}");
}

#[test]
fn mouse_selects_sidebar_items_messages_and_copies_a_drag() {
    let mut f = fixture();
    let s = screen(&mut f.app, 110, 26);
    let y = s.lines().position(|l| l.chars().take(20).collect::<String>().contains("Alice")).unwrap() as u16;
    click(&mut f.app, MouseEventKind::Down(MouseButton::Left), 2, y);
    click(&mut f.app, MouseEventKind::Up(MouseButton::Left), 2, y);
    assert_eq!(f.app.view, View::Chat(f.conv));
    assert_eq!(f.app.focus, Focus::Compose, "a chat item opens in the box");
    let s = screen(&mut f.app, 110, 26);
    let y = row_of(&s, "are you around?");
    let line = s.lines().nth(y as usize).unwrap();
    let x = line[..line.find("are").unwrap()].chars().count() as u16;
    click(&mut f.app, MouseEventKind::Down(MouseButton::Left), x, y);
    assert_eq!(f.app.chat.as_ref().unwrap().sel, Some(2), "a click selects the message");
    click(&mut f.app, MouseEventKind::Drag(MouseButton::Left), x + 6, y);
    screen(&mut f.app, 110, 26);
    assert_eq!(f.app.selected_text, "are you");
}

#[test]
fn setup_without_a_profile() {
    let dir = TempDir(std::env::temp_dir().join(format!("qxp-tui-test-setup-{}", std::process::id())));
    let cfg = Config { notify: false, pictures: false, ..Config::default() };
    let mut app = App::new(cfg, dir.0.to_string_lossy().into_owned(), None).unwrap();
    let s = screen(&mut app, 110, 26);
    assert!(s.contains("Restore") && s.contains("New profile") && !s.contains("Chats"), "{s}");
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "not a phrase");
    press(&mut app, KeyCode::Enter);
    assert!(app.status.as_ref().is_some_and(|s| s.1 && s.0.contains("not a recovery phrase")));
}

/// Applies what background jobs hand back until `jobs` is done.
fn wait_jobs(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.jobs > 0 && std::time::Instant::now() < deadline {
        if let Ok(d) = app.rx.recv_timeout(std::time::Duration::from_millis(50))
            && let Err(e) = app.done(d)
        {
            panic!("{e}");
        }
    }
    assert_eq!(app.jobs, 0, "jobs finished");
}

fn open_settings(app: &mut App) {
    app.side_sel = app.side.iter().position(|r| *r == SideRow::Settings).unwrap();
    app.open_selected();
    app.focus = Focus::Main;
}

/// Selects the Settings row labelled `label`.
fn select_row(app: &mut App, label: &str) {
    let entries = pages::entries(app);
    let rows = pages::selectable(&entries);
    app.page_sel =
        rows.iter().position(|&i| matches!(&entries[i], pages::Entry::Item { label: l, .. } if l == label)).unwrap_or_else(|| panic!("no row {label}"));
}

#[test]
fn settings_has_what_a_device_needs() {
    let mut f = fixture();
    open_settings(&mut f.app);
    let s = screen(&mut f.app, 120, 60);
    for row in [
        "Photo",
        "Notifications",
        "Receipts and typing",
        "Keep messages",
        "Export all chats",
        "Back up",
        "Restore a backup",
        "Server address",
        "Model",
        "Delete if away for",
    ] {
        assert!(s.contains(row), "{row}:\n{s}");
    }
    select_row(&mut f.app, "Receipts and typing");
    assert!(f.app.receipts().unwrap());
    press(&mut f.app, KeyCode::Enter);
    assert!(!f.app.receipts().unwrap(), "switched off, over the config file");
    assert_eq!(store::pref(f.app.p(), prefs::PREF_RECEIPTS).unwrap().as_deref(), Some("off"));
}

#[test]
fn keeping_messages_shorter_deletes_older_ones_after_asking() {
    let mut f = fixture();
    open_settings(&mut f.app);
    select_row(&mut f.app, "Keep messages");
    press(&mut f.app, KeyCode::Enter);
    press(&mut f.app, KeyCode::Char('2')); // 1 day
    assert!(screen(&mut f.app, 110, 26).contains("Delete 3 messages older than that"));
    press(&mut f.app, KeyCode::Char('y'));
    assert_eq!(f.app.keep_ms().unwrap(), 86_400_000);
    assert!(f.app.p().rows("", []).unwrap().is_empty());
}

#[test]
fn deleting_old_messages_deletes_their_transcripts() {
    let mut f = fixture();
    let file = voice_file([6; 32], "https://127.0.0.1:9");
    let body = TextBody { text: String::new(), file: Some(file), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    f.app
        .p()
        .db
        .execute(
            "INSERT INTO messages (sender, message_id, conversation, created_at, text, body, reported) VALUES (?1, ?2, ?3, 1, '', ?4, 1)",
            params![f.alice, [9u8; 32], f.conv, cbor::to_vec(&body)],
        )
        .unwrap();
    store::set_transcript(f.app.p(), &[6; 32], "hello").unwrap();
    store::delete_older(f.app.p_mut(), qxp_cli::now_ms()).unwrap();
    assert_eq!(store::transcript(f.app.p(), &[6; 32]).unwrap(), None);
}

/// A voice message's file, at `url`.
fn voice_file(id: Id, url: &str) -> qxp_protocol::types::FileRef {
    qxp_protocol::types::FileRef {
        id,
        key: [5; 32],
        url: url.into(),
        name: None,
        size: 15,
        r#type: "audio/ogg".into(),
        thumb: None,
        voice: true,
        width: None,
        height: None,
        duration: Some(3),
    }
}

#[test]
fn export_writes_the_chats_as_text() {
    let mut f = fixture();
    open_settings(&mut f.app);
    select_row(&mut f.app, "Export all chats");
    press(&mut f.app, KeyCode::Enter);
    let file = std::fs::read_dir(&f.app.cfg.download_dir).unwrap().next().unwrap().unwrap().path();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains("# Alice") && text.contains("You: hi Alice (edited)") && text.contains("Alice: are you around?"), "{text}");
}

const PASS: &str = "correct horse battery staple";

fn make_backup(app: &mut App, passphrase: &str, confirmation: &str) {
    open_settings(app);
    select_row(app, "Back up");
    press(app, KeyCode::Enter);
    typed(app, passphrase);
    press(app, KeyCode::Enter);
    typed(app, confirmation);
    press(app, KeyCode::Enter);
}

fn restore(app: &mut App, path: &std::path::Path, passphrase: &str) {
    open_settings(app);
    select_row(app, "Restore a backup");
    press(app, KeyCode::Enter);
    typed(app, path.to_str().unwrap());
    press(app, KeyCode::Enter);
    let Popup::Input(input) = app.popup.as_ref().expect("passphrase prompt") else { panic!("passphrase prompt") };
    assert!(input.secret && input.title == "Backup passphrase");
    typed(app, passphrase);
    press(app, KeyCode::Enter);
}

#[test]
fn backup_asks_for_a_nonempty_confirmed_masked_passphrase() {
    let mut f = fixture();
    open_settings(&mut f.app);
    select_row(&mut f.app, "Back up");
    press(&mut f.app, KeyCode::Enter);
    let Popup::Input(input) = f.app.popup.as_ref().unwrap() else { panic!("passphrase prompt") };
    assert!(input.secret && input.title == "Back up");
    press(&mut f.app, KeyCode::Enter);
    assert!(f.app.status.as_ref().is_some_and(|s| s.1 && s.0.contains("passphrase is required")));
    assert!(std::fs::read_dir(&f.app.cfg.download_dir).is_err(), "nothing written");
    make_backup(&mut f.app, PASS, "different");
    assert!(f.app.status.as_ref().is_some_and(|s| s.1 && s.0.contains("do not match")));
    assert!(f.app.jobs == 0, "no backup started");
    open_settings(&mut f.app);
    select_row(&mut f.app, "Back up");
    press(&mut f.app, KeyCode::Enter);
    typed(&mut f.app, PASS);
    press(&mut f.app, KeyCode::Enter);
    let Popup::Input(input) = f.app.popup.as_ref().unwrap() else { panic!("confirmation prompt") };
    assert!(input.secret);
    typed(&mut f.app, PASS);
    assert!(!screen(&mut f.app, 110, 30).contains(PASS), "passphrase is masked");
    press(&mut f.app, KeyCode::Enter);
    wait_jobs(&mut f.app);
    let path = std::fs::read_dir(&f.app.cfg.download_dir).unwrap().next().unwrap().unwrap().path();
    assert_eq!(path.extension().unwrap(), "qxp-backup");
    let bytes = std::fs::read(path).unwrap();
    assert!(!bytes.windows(PASS.len()).any(|w| w == PASS.as_bytes()));
    assert!(!bytes.windows(b"hello there".len()).any(|w| w == b"hello there"));
}

#[test]
fn an_encrypted_backup_restores_on_another_device() {
    let mut f = fixture();
    make_backup(&mut f.app, PASS, PASS);
    wait_jobs(&mut f.app);
    let path = std::fs::read_dir(&f.app.cfg.download_dir).unwrap().next().unwrap().unwrap().path();
    let mut g = fixture();
    g.app.p().db.execute("DELETE FROM messages", []).unwrap();
    restore(&mut g.app, &path, PASS);
    let texts: Vec<String> = g.app.p().rows("ORDER BY created_at", []).unwrap().into_iter().map(|r| r.body.text).collect();
    assert_eq!(texts, ["hello there", "hi Alice", "are you around?"]);
    assert!(g.app.status.as_ref().is_some_and(|s| s.0 == "3 messages restored"));
}

#[test]
fn restore_rejects_wrong_passphrases_and_plaintext_backups() {
    let mut f = fixture();
    make_backup(&mut f.app, PASS, PASS);
    wait_jobs(&mut f.app);
    let path = std::fs::read_dir(&f.app.cfg.download_dir).unwrap().next().unwrap().unwrap().path();
    let valid = std::fs::read(&path).unwrap();
    let mut tampered = valid.clone();
    *tampered.last_mut().unwrap() ^= 1;
    let truncated = valid[..valid.len() - 1].to_vec();
    for (name, bytes, passphrase) in [
        ("wrong", valid.clone(), "wrong passphrase"),
        ("tampered", tampered, PASS),
        ("truncated", truncated, PASS),
        ("plain", br#"{"qxp_backup":1,"exported_at":0,"messages":[]}"#.to_vec(), PASS),
    ] {
        let mut g = fixture();
        let plain = g.app.cfg.download_dir.join(format!("{name}.qxp-backup"));
        std::fs::create_dir_all(plain.parent().unwrap()).unwrap();
        std::fs::write(&plain, bytes).unwrap();
        restore(&mut g.app, &plain, passphrase);
        assert!(g.app.p().rows("", []).unwrap().len() == 3, "nothing merged for {name}");
        assert!(g.app.status.as_ref().is_some_and(|s| s.1 && s.0.contains("not an encrypted qxp backup")), "{name}: {:?}", g.app.status);
        assert_eq!(g.app.jobs, 0);
    }
}

/// A local relay that saves one uploaded blob.
fn blob_upload() -> (String, std::sync::mpsc::Receiver<Vec<u8>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut line, mut first, mut len) = (String::new(), String::new(), 0);
        while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
            if first.is_empty() {
                first = line.clone();
            }
            if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
            line.clear();
        }
        assert!(first.starts_with("PUT "), "{first}");
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        tx.send(body).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    (format!("http://{addr}"), rx)
}

#[test]
fn restore_files_decrypts_multiple_records_and_uploads_the_same_blob() {
    // Over three encrypted data records, so the second pass really streams it.
    let data: Vec<u8> = (0..200_000).map(|n| (n % 251) as u8).collect();
    let key = [5; 32];
    let (id, sealed) = qxp_protocol::blob::seal(&data, &key).unwrap();
    let file = qxp_protocol::types::FileRef {
        id,
        key,
        url: ORIGIN.into(),
        name: Some("notes.bin".into()),
        size: data.len() as u64,
        r#type: "application/octet-stream".into(),
        thumb: None,
        voice: false,
        width: None,
        height: None,
        duration: None,
    };
    let mut writer = qxp_client_core::backup::Writer::new(vec![], PASS, &[1; 16], &[2; 12]).unwrap();
    writer.entry_data(qxp_client_core::backup::MESSAGES, b"{\"qxp_backup\":2,\"exported_at\":0,\"messages\":[]}").unwrap();
    writer.entry_data(&qxp_client_core::backup::file_path(&id, file.name.as_deref()), &data).unwrap();
    writer.finish().unwrap();
    let mut f = fixture();
    std::fs::create_dir_all(&f.app.cfg.download_dir).unwrap();
    let path = f.app.cfg.download_dir.join("file.qxp-backup");
    std::fs::write(&path, writer.into_inner()).unwrap();
    let (url, uploaded) = blob_upload();
    let req = qxp_client_core::net::HttpRequest { method: "PUT", url, authorization: None, body: None };
    f.app.jobs += 1;
    f.app.net.restore_files(path, PASS.into(), vec![(file, req)]);
    wait_jobs(&mut f.app);
    assert_eq!(uploaded.recv_timeout(Duration::from_secs(10)).unwrap(), sealed, "the same sealed file went back");
    assert!(f.app.status.as_ref().is_some_and(|s| s.0 == "1 of 1 files of the backup are on your relay again"));
}

#[test]
fn the_open_item_is_marked() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    let mut term = Terminal::new(TestBackend::new(110, 26)).unwrap();
    term.draw(|fr| draw::draw(fr, &mut f.app)).unwrap();
    let buf = term.backend().buffer();
    let s = screen(&mut f.app, 110, 26);
    let y = s.lines().position(|l| l.chars().take(20).collect::<String>().contains("Alice")).unwrap() as u16;
    assert_eq!(buf[(2, y)].bg, crate::tui::draw::ACCENT_BG, "the open item has the accent bar");
}

#[test]
fn online_while_focused_and_used_within_a_minute() {
    let mut f = fixture();
    let presence = |app: &App| app.p().core.state().outbox.len();
    let before = presence(&f.app);
    f.app.presence().unwrap();
    assert!(f.app.online.is_some() && presence(&f.app) > before, "a heartbeat to the contacts");
    let sent = presence(&f.app);
    f.app.presence().unwrap();
    assert_eq!(presence(&f.app), sent, "not again within 30 seconds");
    f.app.active = Instant::now() - Duration::from_secs(61);
    f.app.presence().unwrap();
    assert!(f.app.online.is_none() && presence(&f.app) > sent, "offline after a minute unused");
    f.app.active = Instant::now();
    f.app.focused = false;
    let sent = presence(&f.app);
    f.app.presence().unwrap();
    assert!(f.app.online.is_none() && presence(&f.app) == sent, "not while the terminal lacks the focus");
}

/// A local server for one voice message: its blob at `/v0/blobs/…`, and a
/// speech to text server that hears "hello there". Answers `n` requests.
fn voice_server(sealed: Vec<u8>, n: usize) -> String {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(n) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut line, mut first, mut len) = (String::new(), String::new(), 0);
            while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                if first.is_empty() {
                    first = line.clone();
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let (kind, answer) = if first.contains("/v0/blobs/") {
                ("application/octet-stream", sealed.clone())
            } else {
                assert!(first.starts_with("POST /v1/audio/transcriptions"), "{first}");
                assert!(String::from_utf8_lossy(&body).contains("name=\"model\"\r\n\r\nwhisper"));
                ("application/json", br#"{"text":" hello there "}"#.to_vec())
            };
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&answer).unwrap();
        }
    });
    format!("http://{addr}")
}

#[test]
fn voice_messages_are_transcribed_by_themselves_and_kept() {
    let mut f = fixture();
    let audio = b"OggS fake audio".to_vec();
    let key = [5u8; 32];
    let (id, sealed) = qxp_protocol::blob::seal(&audio, &key).unwrap();
    let url = voice_server(sealed, 2);
    let file = qxp_protocol::types::FileRef { key, size: audio.len() as u64, ..voice_file(id, &url) };
    let body = TextBody { text: String::new(), file: Some(file), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    f.app
        .p()
        .db
        .execute(
            "INSERT INTO messages (sender, message_id, conversation, created_at, text, body, reported) VALUES (?1, ?2, ?3, ?4, '', ?5, 1)",
            params![f.alice, [9u8; 32], f.conv, 1_700_000_100_000i64, cbor::to_vec(&body)],
        )
        .unwrap();
    store::set_pref(f.app.p(), prefs::PREF_STT_URL, Some(&url)).unwrap();
    store::set_pref(f.app.p(), prefs::PREF_STT_MODEL, Some("whisper")).unwrap();
    actions::chat::open_chat(&mut f.app, f.conv);
    assert!(screen(&mut f.app, 110, 30).contains("transcribing…"), "started when shown");
    let deadline = Instant::now() + Duration::from_secs(10);
    while f.app.transcribing.contains(&id) && Instant::now() < deadline {
        if let Ok(d) = f.app.rx.recv_timeout(Duration::from_millis(50)) {
            f.app.done(d).unwrap();
        }
    }
    assert_eq!(store::transcript(f.app.p(), &id).unwrap().as_deref(), Some("hello there"), "kept on this device");
    assert!(screen(&mut f.app, 110, 30).contains("hello there"));
    // Shown again: from the device, not the server (it answers no more).
    f.app.load_chat();
    assert!(!f.app.transcribing.contains(&id));
}

#[test]
fn group_notice_is_a_chat_line_never_unread_or_history() {
    let mut f = fixture();
    let (me, alice, bob, conv) = (f.me, f.alice, f.bob, f.conv);
    let changes = vec![GroupChange::Added(alice), GroupChange::Gone(bob)];
    let body = TextBody { text: String::new(), file: None, reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    f.app
        .p()
        .db
        .execute(
            "INSERT INTO messages (sender, message_id, conversation, created_at, text, body, reported, received_at, notice)
             VALUES (?1, ?2, ?3, 1700000003000, '', ?4, 1, 1700000003000, ?5)",
            params![me, [9u8; 32], conv, cbor::to_vec(&body), cbor::to_vec(&changes)],
        )
        .unwrap();
    let p = f.app.p();
    // The fixture has one unread message; the notice adds none.
    assert_eq!(store::unread(p, &conv).unwrap(), 1, "a notice is never unread");
    let (entries, _) = store::history_entries(p, 0).unwrap();
    assert!(entries.iter().all(|e| e.message_id != [9u8; 32]), "a notice is never sent as history");
    let chats = store::chats(p).unwrap();
    assert!(!store::export_text(p, &chats).unwrap().contains("You added Alice"), "nor exported");
    let rows = store::chat_rows(p, &conv, 10).unwrap();
    assert!(rows.iter().any(|r| r.notice.as_ref().is_some_and(|c| c.len() == 2)), "kept in the chat");
    actions::chat::open_chat(&mut f.app, conv);
    let s = screen(&mut f.app, 110, 30);
    assert!(s.contains("You added Alice") && s.contains("Bob is no longer in the group"), "{s}");
}

#[test]
fn a_message_shows_its_local_time() {
    let mut f = fixture();
    actions::chat::open_chat(&mut f.app, f.conv);
    let s = screen(&mut f.app, 110, 26);
    use chrono::TimeZone;
    let want = chrono::Local.timestamp_millis_opt(1_700_000_002_000).single().unwrap().format("%H:%M").to_string();
    assert!(s.contains(&want), "the newest message carries its time {want}: {s}");
}

#[test]
fn dragging_a_wrapped_message_copies_it_joined() {
    let mut f = fixture();
    // Long enough to wrap in a narrow pane.
    let text = "this message is long enough to wrap over rows in a narrow chat pane";
    let body = TextBody { text: text.into(), file: None, reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    f.app
        .p()
        .db
        .execute(
            "INSERT INTO messages (sender, message_id, conversation, created_at, text, body, reported) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)",
            params![f.alice, [9u8; 32], f.conv, 1_700_000_003_000i64, text, cbor::to_vec(&body)],
        )
        .unwrap();
    actions::chat::open_chat(&mut f.app, f.conv);
    let s = screen(&mut f.app, 40, 30);
    let y = row_of(&s, "this message is long");
    let next = s.lines().nth(y as usize + 1).unwrap();
    assert!(next.contains("over rows"), "it wraps: {s}");
    let line = s.lines().nth(y as usize).unwrap();
    let x = line[..line.find("this").unwrap()].chars().count() as u16;
    click(&mut f.app, MouseEventKind::Down(MouseButton::Left), x, y);
    click(&mut f.app, MouseEventKind::Drag(MouseButton::Left), x + 20, y + 1);
    screen(&mut f.app, 40, 30);
    let got = &f.app.selected_text;
    assert!(got.contains(' ') && !got.contains('\n'), "rows of one message join with a space: {got:?}");
}

#[test]
fn a_move_invitation_waits_for_the_new_relay() {
    let mut f = fixture();
    let inviter = key(4);
    let invite = PeerInvite {
        v: 0,
        bio: None,
        name: Some("Carol".into()),
        r#type: PeerInvite::TYPE.into(),
        relay: Destination { v: 0, url: "https://relay.two".into(), mailbox_id: [7; 32] },
        secret: [5; 32],
        profile: inviter,
        send_token: [6; 32],
    };
    f.app.invite = Some(cbor::to_vec(&invite));
    f.app.invite_origin = Some(invite.relay.url.clone());
    f.app.after_step();
    assert!(!f.app.p().core.state().peers.contains_key(&inviter), "accepted on the old relay");
}
