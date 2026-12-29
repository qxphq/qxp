//! The key docs: the `?` help (`HELP`) and the bottom lines (`hints`).
//! Every key is listed in `HELP` and in `guide.txt`; a test pins the two.

use crate::store::Kind;
use crate::tui::actions::current_chat;
use crate::tui::pages::{self, Target};
use crate::tui::{App, Focus, View};
use qxp_protocol::types::GroupStatus;

pub const HELP: &[(&str, &str)] = &[
    ("", "Everywhere"),
    ("Tab Shift+Tab", "next / previous item: People, Settings, a chat"),
    ("?", "this help (not while writing)"),
    ("q", "quit (Ctrl+C while writing)"),
    ("", "Sidebar"),
    ("A", "show or hide archived chats (after the chats)"),
    ("", "A chat"),
    ("p m a", "pin, mute, archive"),
    ("I", "info: a contact's bio and key, a group's members"),
    ("b / X", "contact: block or unblock / remove"),
    ("M / N / L", "group: change members (owner) / rename (owner) / leave"),
    ("J / X", "group invitation: join / decline"),
    ("", "Messages"),
    ("↑/↓ k/j", "select a message; ↓ past the newest: the message box"),
    ("i Esc", "the message box"),
    ("Enter r", "reply to the selected message"),
    ("e d", "edit, delete for everyone (own)"),
    ("+", "react"),
    ("y", "copy the text"),
    ("f", "forward"),
    ("o / s", "open / save its file"),
    ("c", "add the contact on its card"),
    ("t", "transcribe a voice message again"),
    ("F", "send a file"),
    ("C", "send a contact card"),
    ("g Home", "load older messages, or select the oldest"),
    ("G End", "the message box"),
    ("", "The message box (keys type)"),
    ("Enter", "send"),
    ("Alt+Enter Shift+Enter", "new line (Ctrl+J too)"),
    ("Ctrl+E", "write in $EDITOR"),
    ("Ctrl+F", "send a file, the text as its caption"),
    ("Ctrl+A", "to the start of the line"),
    ("Ctrl+U Ctrl+W", "delete to the start / a word"),
    ("↑", "on the first line: the messages, the newest selected"),
    ("Esc", "cancel the reply or edit, then the messages"),
    ("", "People and Settings"),
    ("↑/↓ k/j", "move"),
    ("Enter", "the row's main action"),
    ("x", "decline, remove (as the bottom line shows)"),
    ("b y h", "contact: block, copy profile key; device: ask for its messages"),
    ("", "Mouse"),
    ("click", "select an item; select a message or a row; click a row again to choose it"),
    ("wheel", "move the selection; over the sidebar, switch items"),
    ("drag", "select text in a pane; release copies it (OSC 52)"),
    ("", "Popups"),
    ("j/k Enter", "choose; 1-9 picks directly (menus)"),
    ("Space", "mark a person, where several can be"),
    ("y", "copy the text shown"),
    ("Esc", "close"),
];

/// The keys to show in the bottom line: those that apply to what is selected.
pub fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![];
    match (app.focus, app.view) {
        (Focus::Compose, _) => {
            out.extend([("Enter", "send"), ("Alt+Enter", "new line"), ("^E", "editor"), ("^F", "file"), ("↑", "messages"), ("Tab ⇧Tab", "items")])
        }
        (Focus::Main, View::Chat(_)) => {
            let writable = current_chat(app).is_some_and(|id| {
                crate::tui::actions::inactive_reason(app, &id).is_none()
                    && !matches!(app.chat_by_id(&id).map(|c| &c.kind), Some(Kind::Group(GroupStatus::Pending)))
            });
            let sel = app.chat.as_ref().and_then(|c| c.rows.get(c.sel?)).filter(|r| r.notice.is_none());
            match sel {
                Some(m) => {
                    out.extend([("↑/↓", "select"), ("r", "reply")]);
                    if !m.deleted {
                        out.extend([("+", "react"), ("y", "copy"), ("f", "forward")]);
                    }
                    if let Some(f) = m.body.file.as_ref().filter(|_| !m.deleted) {
                        out.extend([("o", "open"), ("s", "save")]);
                        if crate::tui::transcribe::is_audio(f) {
                            out.push(("t", "transcribe again"));
                        }
                    }
                    if m.body.contact.is_some() {
                        out.push(("c", "add contact"));
                    }
                    if m.sender == app.me() && !m.deleted {
                        out.extend([("e", "edit"), ("d", "delete")]);
                    }
                    if writable {
                        out.push(("Esc", "write"));
                    }
                }
                None => {
                    out.extend([("Tab ⇧Tab", "items"), ("↑", "select")]);
                    if writable {
                        out.extend([("i", "write"), ("F", "file"), ("C", "contact card")]);
                    }
                    chat_hints(app, &mut out);
                }
            }
        }
        _ => {
            if app.p.is_some() {
                out.push(("Tab ⇧Tab", "items"));
            }
            out.extend([("↑/↓", "move")]);
            match pages::target(app) {
                Some(Target::Request(_)) => out.extend([("Enter", "accept"), ("x", "decline")]),
                Some(Target::GroupInvite(_)) => out.extend([("Enter", "join"), ("x", "decline")]),
                Some(Target::Contact(_)) => out.extend([("Enter", "message"), ("y", "copy key"), ("b", "block/unblock"), ("x", "remove")]),
                Some(Target::Device(id)) if app.p.as_ref().is_some_and(|p| p.core.state().device == Some(id)) => out.push(("Enter", "rename")),
                Some(Target::Device(_)) => out.extend([("Enter", "rename"), ("h", "ask for its messages"), ("x", "remove (lost)")]),
                Some(Target::HistoryAsk(_)) => out.extend([("Enter", "send them"), ("x", "decline")]),
                Some(_) => out.push(("Enter", "choose")),
                None => {}
            }
            out.extend([("?", "help"), ("q", "quit")]);
        }
    }
    out
}

/// Keys for the open or selected chat, by its kind.
pub(super) fn chat_hints(app: &App, out: &mut Vec<(&'static str, &'static str)>) {
    let Some(c) = current_chat(app).and_then(|id| app.chat_by_id(&id)) else { return };
    out.extend([("p", "pin"), ("m", "mute"), ("a", "archive"), ("I", "info")]);
    match c.kind {
        crate::store::Kind::Direct(_) => out.extend([("b", "block/unblock"), ("X", "remove")]),
        crate::store::Kind::Group(GroupStatus::Pending) => out.extend([("J", "join"), ("X", "decline")]),
        crate::store::Kind::Group(GroupStatus::Joined) => {
            if app.p.as_ref().is_some_and(|p| p.core.state().groups.get(&c.id).is_some_and(|g| g.state.owner == app.me())) {
                out.push(("M", "members"));
                out.push(("N", "rename"));
            }
            out.push(("L", "leave"));
        }
        crate::store::Kind::Group(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn tokens(text: &str) -> BTreeSet<String> {
        text.split(|c: char| c.is_whitespace() || c == '/' || c == ',').filter(|t| !t.is_empty()).map(str::to_string).collect()
    }

    /// `?` and `--help` list the same keys.
    #[test]
    fn guide_lists_the_same_keys() {
        let help: BTreeSet<String> = HELP.iter().flat_map(|(k, _)| tokens(k)).collect();
        let guide = include_str!("../../guide.txt");
        let keys = guide.split("\nKEYS\n").nth(1).expect("KEYS section").split("\nPEOPLE\n").next().expect("end");
        let listed: BTreeSet<String> =
            keys.lines().filter(|l| l.len() - l.trim_start().len() == 4).flat_map(|l| tokens(l.trim().split("  ").next().unwrap_or(""))).collect();
        assert_eq!(help, listed);
    }
}
