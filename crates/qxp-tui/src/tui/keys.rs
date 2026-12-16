//! Key and paste dispatch, and the key docs: the bottom lines (`hints`) and
//! the `?` help (`HELP`). Every key is listed in `HELP` and in `guide.txt`.
//!
//! In a chat, the message box has the keys while it has the focus: they
//! type. Outside it, on a selected message or a page row, keys are
//! shortcuts, and ←/→ switch tabs.

use super::actions::{self, current_chat};
use super::pages::{self, Entry, Target};
use super::{App, Focus, Popup, View};
use crate::store::Kind;
use qxp_protocol::types::GroupStatus;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub const HELP: &[(&str, &str)] = &[
    ("", "Everywhere"),
    ("Tab Shift+Tab", "next / previous tab"),
    ("?", "this help (not while writing)"),
    ("q, Ctrl+C", "quit (Ctrl+C while writing)"),
    ("", "Tabs: People, Settings, then each chat"),
    ("←/→ h/l", "previous / next tab (not while writing)"),
    ("A", "show or hide archived chats"),
    ("", "A chat"),
    ("p m a", "pin, mute, archive"),
    ("I", "info: a contact's bio and key, a group's members"),
    ("b / X", "contact: block or unblock / remove"),
    ("M / L", "group: change members (owner) / leave"),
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
    ("t", "transcribe a voice message (Settings: Transcription)"),
    ("F", "send a file"),
    ("C", "send a contact card"),
    ("g", "load older messages"),
    ("", "The message box (keys type)"),
    ("Enter", "send"),
    ("Alt+Enter", "new line"),
    ("Ctrl+E", "write in $EDITOR"),
    ("Ctrl+F", "send a file, the text as its caption"),
    ("Ctrl+U/W", "delete to the start / a word"),
    ("↑", "on the first line: the messages, the newest selected"),
    ("Esc", "cancel the reply or edit, then the messages"),
    ("", "People and Settings"),
    ("↑/↓ k/j", "move"),
    ("Enter", "the row's main action"),
    ("x", "decline, remove (as the bottom line shows)"),
    ("b y h", "contact: block, copy key; device: ask for its messages"),
    ("", "Popups"),
    ("j/k Enter", "choose; 1-9 picks"),
    ("Space", "mark a person, where several can be"),
    ("Esc", "close"),
];

pub fn on_key(app: &mut App, k: KeyEvent) {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    if app.popup.is_some() {
        return on_popup(app, k);
    }
    if ctrl && k.code == KeyCode::Char('c') {
        app.quit = true;
        return;
    }
    if app.p.is_some() && matches!(k.code, KeyCode::Tab | KeyCode::BackTab) {
        return app.switch_tab(k.code == KeyCode::Tab);
    }
    let res = match app.focus {
        Focus::Compose => compose(app, k),
        Focus::Main => main(app, k),
    };
    if let Err(e) = res {
        app.error(e);
    }
}

/// Into the open chat's message box, if it takes messages.
pub fn to_compose(app: &mut App) {
    let writable = current_chat(app).and_then(|id| app.chat_by_id(&id)).is_some_and(|c| !c.inactive && c.kind != Kind::Group(GroupStatus::Pending));
    if writable {
        if let Some(c) = app.chat.as_mut() {
            c.sel = None;
        }
        app.focus = Focus::Compose;
    }
}

/// Keys on a tab's page outside the message box.
fn main(app: &mut App, k: KeyEvent) -> qxp_cli::Res<()> {
    match k.code {
        KeyCode::Char('q') => {
            app.quit = true;
            return Ok(());
        }
        KeyCode::Char('?') => {
            app.popup = Some(Popup::Help(0));
            return Ok(());
        }
        KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('l') | KeyCode::Right if app.p.is_some() => {
            app.switch_tab(matches!(k.code, KeyCode::Char('l') | KeyCode::Right));
            return Ok(());
        }
        KeyCode::Char('A') if app.p.is_some() => {
            app.show_archived = !app.show_archived;
            app.refresh();
            let n = app.chats.iter().filter(|c| c.archived).count();
            app.info(if app.show_archived { format!("{n} archived chats shown") } else { "Archived chats hidden".into() });
            return Ok(());
        }
        _ => {}
    }
    let View::Chat(_) = app.view else { return page(app, k) };
    let Some(c) = app.chat.as_mut() else { return Ok(()) };
    let last = c.rows.len().checked_sub(1);
    match k.code {
        KeyCode::Char('j') | KeyCode::Down => match c.sel {
            Some(i) if Some(i) < last => c.sel = Some(i + 1),
            _ => to_compose(app),
        },
        KeyCode::Char('k') | KeyCode::Up => {
            c.sel = match c.sel {
                None => last,
                Some(0) if c.more => {
                    c.limit += super::PAGE;
                    let keep = c.rows.first().map(|r| r.message_id);
                    app.load_chat();
                    let c = app.chat.as_mut().expect("open");
                    c.sel = keep.and_then(|m| c.rows.iter().position(|r| r.message_id == m)).map(|i| i.saturating_sub(1));
                    return Ok(());
                }
                Some(i) => Some(i.saturating_sub(1)),
            }
        }
        KeyCode::Char('g') | KeyCode::Home => {
            if c.more {
                c.limit = usize::MAX / 2;
                app.load_chat();
            }
            let c = app.chat.as_mut().expect("open");
            c.sel = (!c.rows.is_empty()).then_some(0);
        }
        KeyCode::Char('G') | KeyCode::End | KeyCode::Esc | KeyCode::Char('i') => to_compose(app),
        KeyCode::Enter if c.sel.is_none() => to_compose(app),
        KeyCode::Enter | KeyCode::Char('r') => actions::reply(app),
        KeyCode::Char('e') => actions::edit(app),
        KeyCode::Char('d') => actions::delete(app),
        KeyCode::Char('+') => actions::react(app),
        KeyCode::Char('y') => actions::copy_text(app),
        KeyCode::Char('f') => actions::forward(app),
        KeyCode::Char('o') => actions::save_file(app, true)?,
        KeyCode::Char('s') => actions::save_file(app, false)?,
        KeyCode::Char('F') => actions::attach(app),
        KeyCode::Char('C') => actions::share_contact(app)?,
        KeyCode::Char('c') => actions::add_contact(app)?,
        KeyCode::Char('t') => actions::transcribe(app)?,
        KeyCode::Char('p') => actions::toggle_pin(app)?,
        KeyCode::Char('m') => actions::mute(app),
        KeyCode::Char('a') => actions::toggle_archive(app)?,
        KeyCode::Char(c) => {
            actions::chat_key(app, c)?;
        }
        _ => {}
    }
    Ok(())
}

/// Keys on the setup, People, and Settings pages.
fn page(app: &mut App, k: KeyEvent) -> qxp_cli::Res<()> {
    let n = pages::selectable(&pages::entries(app)).len();
    match k.code {
        KeyCode::Char('j') | KeyCode::Down => app.page_sel = (app.page_sel + 1).min(n.saturating_sub(1)),
        KeyCode::Char('k') | KeyCode::Up => app.page_sel = app.page_sel.saturating_sub(1),
        KeyCode::Char('g') | KeyCode::Home => app.page_sel = 0,
        KeyCode::Char('G') | KeyCode::End => app.page_sel = n.saturating_sub(1),
        KeyCode::Enter => actions::page_enter(app)?,
        KeyCode::Char(c) => actions::page_key(app, c)?,
        _ => {}
    }
    Ok(())
}

/// Keys in the message box: they type, but for these.
fn compose(app: &mut App, k: KeyEvent) -> qxp_cli::Res<()> {
    let View::Chat(conv) = app.view else {
        app.focus = Focus::Main;
        return Ok(());
    };
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT) || k.modifiers.contains(KeyModifiers::SHIFT);
    let d = app.drafts.entry(conv).or_default();
    let first_line = !d.text.chars().take(d.cursor).any(|c| c == '\n');
    match k.code {
        KeyCode::Enter if alt => insert(&mut d.text, &mut d.cursor, "\n"),
        KeyCode::Char('j') if ctrl => insert(&mut d.text, &mut d.cursor, "\n"),
        KeyCode::Enter => return actions::send_draft(app),
        KeyCode::Esc if d.reply.is_some() || d.edit.is_some() => {
            if d.edit.is_some() {
                *d = Default::default();
            }
            d.reply = None;
        }
        KeyCode::Esc | KeyCode::Up if k.code == KeyCode::Esc || first_line => {
            app.focus = Focus::Main;
            if let Some(c) = app.chat.as_mut() {
                c.sel = c.rows.len().checked_sub(1);
            }
        }
        KeyCode::Char('e') if ctrl => actions::draft_in_editor(app),
        KeyCode::Char('f') if ctrl => actions::attach(app),
        _ => {
            if edit_line(&mut d.text, &mut d.cursor, k) {
                app.typing(conv);
            }
        }
    }
    Ok(())
}

fn on_popup(app: &mut App, k: KeyEvent) {
    let Some(popup) = app.popup.take() else { return };
    let res = match popup {
        Popup::Help(scroll) => {
            app.popup = match k.code {
                KeyCode::Char('j') | KeyCode::Down => Some(Popup::Help(scroll + 1)),
                KeyCode::Char('k') | KeyCode::Up => Some(Popup::Help(scroll.saturating_sub(1))),
                _ => None,
            };
            Ok(())
        }
        Popup::Info { title, text } => {
            match k.code {
                KeyCode::Char('y') => {
                    super::copy(text.rsplit("\n\n").next().unwrap_or(&text));
                    app.info("Copied".into());
                }
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') => {}
                _ => app.popup = Some(Popup::Info { title, text }),
            }
            Ok(())
        }
        Popup::Confirm(text, then) => match k.code {
            KeyCode::Char('y') | KeyCode::Enter => then(app),
            KeyCode::Char('n') | KeyCode::Esc => Ok(()),
            _ => {
                app.popup = Some(Popup::Confirm(text, then));
                Ok(())
            }
        },
        Popup::Menu(mut m) => {
            let digit = match k.code {
                KeyCode::Char(c) => c.to_digit(10).filter(|d| (1..=m.items.len() as u32).contains(d)),
                _ => None,
            };
            match k.code {
                _ if digit.is_some() => {
                    let (_, act) = m.items.swap_remove(digit.expect("checked") as usize - 1);
                    act(app)
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    m.sel = (m.sel + 1).min(m.items.len().saturating_sub(1));
                    app.popup = Some(Popup::Menu(m));
                    Ok(())
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    m.sel = m.sel.saturating_sub(1);
                    app.popup = Some(Popup::Menu(m));
                    Ok(())
                }
                KeyCode::Enter | KeyCode::Char('l') if !m.items.is_empty() => {
                    let (_, act) = m.items.swap_remove(m.sel);
                    act(app)
                }
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('h') => Ok(()),
                _ => {
                    app.popup = Some(Popup::Menu(m));
                    Ok(())
                }
            }
        }
        Popup::Pick(mut p) => match k.code {
            KeyCode::Char('j') | KeyCode::Down => {
                p.sel = (p.sel + 1).min(p.items.len().saturating_sub(1));
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
            KeyCode::Char('k') | KeyCode::Up => {
                p.sel = p.sel.saturating_sub(1);
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
            KeyCode::Char(' ') if p.multi => {
                if let Some(it) = p.items.get_mut(p.sel) {
                    it.2 = !it.2;
                }
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
            KeyCode::Enter => {
                let chosen: Vec<_> =
                    if p.multi { p.items.iter().filter(|i| i.2).map(|i| i.0).collect() } else { p.items.get(p.sel).map(|i| i.0).into_iter().collect() };
                (p.then)(app, chosen)
            }
            KeyCode::Esc => Ok(()),
            _ => {
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
        },
        Popup::Input(mut i) => match k.code {
            KeyCode::Enter => (i.then)(app, i.text),
            KeyCode::Esc => Ok(()),
            KeyCode::Tab if i.hint.contains("Tab completes") => {
                i.text = actions::complete_path(&i.text);
                i.cursor = i.text.chars().count();
                app.popup = Some(Popup::Input(i));
                Ok(())
            }
            _ => {
                edit_line(&mut i.text, &mut i.cursor, k);
                app.popup = Some(Popup::Input(i));
                Ok(())
            }
        },
    };
    if let Err(e) = res {
        app.error(e);
    }
}

pub fn on_paste(app: &mut App, s: &str) {
    match (&mut app.popup, app.focus, app.view) {
        (Some(Popup::Input(i)), _, _) => insert(&mut i.text, &mut i.cursor, s.trim_end_matches('\n')),
        (None, Focus::Compose, View::Chat(conv)) => {
            let d = app.drafts.entry(conv).or_default();
            insert(&mut d.text, &mut d.cursor, &s.replace("\r\n", "\n"));
        }
        _ => {}
    }
}

fn byte_at(s: &str, chars: usize) -> usize {
    s.char_indices().nth(chars).map_or(s.len(), |(i, _)| i)
}

fn insert(text: &mut String, cursor: &mut usize, s: &str) {
    text.insert_str(byte_at(text, *cursor), s);
    *cursor += s.chars().count();
}

/// Line editing keys; true if the text changed.
pub fn edit_line(text: &mut String, cursor: &mut usize, k: KeyEvent) -> bool {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let n = text.chars().count();
    *cursor = (*cursor).min(n);
    match k.code {
        KeyCode::Char('a') if ctrl => *cursor = 0,
        KeyCode::Char('u') if ctrl => {
            text.replace_range(..byte_at(text, *cursor), "");
            *cursor = 0;
            return true;
        }
        KeyCode::Char('w') if ctrl => {
            let chars: Vec<char> = text.chars().collect();
            let mut i = *cursor;
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            while i > 0 && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
            text.replace_range(byte_at(text, i)..byte_at(text, *cursor), "");
            *cursor = i;
            return true;
        }
        KeyCode::Char(c) if !ctrl => {
            insert(text, cursor, &c.to_string());
            return true;
        }
        KeyCode::Backspace if *cursor > 0 => {
            *cursor -= 1;
            text.replace_range(byte_at(text, *cursor)..byte_at(text, *cursor + 1), "");
            return true;
        }
        KeyCode::Delete if *cursor < n => {
            text.replace_range(byte_at(text, *cursor)..byte_at(text, *cursor + 1), "");
            return true;
        }
        KeyCode::Left => *cursor = cursor.saturating_sub(1),
        KeyCode::Right => *cursor = (*cursor + 1).min(n),
        KeyCode::Home => *cursor = 0,
        KeyCode::End => *cursor = n,
        _ => {}
    }
    false
}

/// The keys to show in the bottom line: those that apply to what is selected.
pub fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![];
    match (app.focus, app.view) {
        (Focus::Compose, _) => {
            out.extend([("Enter", "send"), ("Alt+Enter", "new line"), ("^E", "editor"), ("^F", "file"), ("↑", "messages"), ("Tab", "next chat")])
        }
        (Focus::Main, View::Chat(_)) => {
            let sel = app.chat.as_ref().and_then(|c| c.rows.get(c.sel?));
            match sel {
                Some(m) => {
                    out.extend([("↑/↓", "select"), ("r", "reply")]);
                    if !m.deleted {
                        out.extend([("+", "react"), ("y", "copy"), ("f", "forward")]);
                    }
                    if let Some(f) = m.body.file.as_ref().filter(|_| !m.deleted) {
                        out.extend([("o", "open"), ("s", "save")]);
                        if super::is_audio(f) {
                            out.push(("t", "transcribe"));
                        }
                    }
                    if m.body.contact.is_some() {
                        out.push(("c", "add contact"));
                    }
                    if m.sender == app.me() && !m.deleted {
                        out.extend([("e", "edit"), ("d", "delete")]);
                    }
                    out.push(("Esc", "write"));
                }
                None => {
                    out.extend([("←/→", "tabs"), ("i", "write"), ("↑", "select"), ("F", "file"), ("C", "contact card")]);
                    chat_hints(app, &mut out);
                }
            }
        }
        _ => {
            if app.p.is_some() {
                out.push(("←/→", "tabs"));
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
fn chat_hints(app: &App, out: &mut Vec<(&'static str, &'static str)>) {
    let Some(c) = current_chat(app).and_then(|id| app.chat_by_id(&id)) else { return };
    out.extend([("p", "pin"), ("m", "mute"), ("a", "archive"), ("I", "info")]);
    match c.kind {
        crate::store::Kind::Direct(_) => out.extend([("b", "block"), ("X", "remove")]),
        crate::store::Kind::Group(GroupStatus::Pending) => out.extend([("J", "join"), ("X", "decline")]),
        crate::store::Kind::Group(GroupStatus::Joined) => {
            if app.p.as_ref().is_some_and(|p| p.core.state().groups.get(&c.id).is_some_and(|g| g.state.owner == app.me())) {
                out.push(("M", "members"));
            }
            out.push(("L", "leave"));
        }
        crate::store::Kind::Group(_) => {}
    }
}

/// Whether the page row `i` of `entries` is the selected one.
pub fn page_selected(app: &App, entries: &[Entry], i: usize) -> bool {
    let sel = pages::selectable(entries);
    sel.get(app.page_sel.min(sel.len().saturating_sub(1))) == Some(&i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn line_editing() {
        let (mut t, mut c) = (String::new(), 0);
        for ch in "héllo wörld".chars() {
            edit_line(&mut t, &mut c, key(KeyCode::Char(ch)));
        }
        edit_line(&mut t, &mut c, key(KeyCode::Left));
        edit_line(&mut t, &mut c, key(KeyCode::Backspace));
        assert_eq!((t.as_str(), c), ("héllo wörd", 9));
        edit_line(&mut t, &mut c, KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!((t.as_str(), c), ("héllo d", 6));
        edit_line(&mut t, &mut c, KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!((t.as_str(), c), ("d", 0));
    }
}
