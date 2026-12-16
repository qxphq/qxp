//! Key and paste dispatch, and the key docs: the hint line (`HINTS_*`) and
//! the `?` help (`HELP`). Every key is listed in `HELP` and in `guide.txt`.

use super::actions::{self, current_chat};
use super::pages::{self, Entry};
use super::{App, Focus, Popup, SideRow, View};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub const HINTS_SIDE: &[(&str, &str)] = &[("j/k", "move"), ("Enter", "open"), ("p", "pin"), ("m", "mute"), ("a", "archive"), ("?", "help"), ("q", "quit")];
pub const HINTS_CHAT: &[(&str, &str)] =
    &[("i", "write"), ("j/k", "select"), ("Enter", "actions"), ("r", "reply"), ("+", "react"), ("F", "file"), ("Esc", "back")];
pub const HINTS_COMPOSE: &[(&str, &str)] = &[("Enter", "send"), ("Alt+Enter", "new line"), ("^E", "editor"), ("^F", "file"), ("Esc", "messages")];
pub const HINTS_PAGE: &[(&str, &str)] = &[("j/k", "move"), ("Enter", "choose"), ("Esc", "back"), ("?", "help"), ("q", "quit")];

pub const HELP: &[(&str, &str)] = &[
    ("", "Everywhere"),
    ("Tab", "next pane: chats, page, composer"),
    ("?", "this help"),
    ("q, Ctrl+C", "quit (Ctrl+C in the composer)"),
    ("", "Chat list"),
    ("j/k ↓/↑", "move (shows the chat)"),
    ("g/G", "first / last"),
    ("Enter l →", "open: the composer of a chat"),
    ("p", "pin or unpin"),
    ("m", "mute or unmute"),
    ("a", "archive or unarchive"),
    ("A", "show or hide archived chats"),
    (".", "chat menu: contact, members, leave"),
    ("", "Messages"),
    ("i", "write (the composer)"),
    ("j/k ↓/↑", "select a message; Esc: back to the newest"),
    ("Enter", "the selected message's actions"),
    ("r e d", "reply, edit, delete (own)"),
    ("+", "react"),
    ("y", "copy the text"),
    ("f", "forward"),
    ("o / s", "open / save its file"),
    ("F", "send a file"),
    ("C", "send a contact card"),
    ("g", "load older messages"),
    ("", "Composer"),
    ("Enter", "send"),
    ("Alt+Enter", "new line"),
    ("Ctrl+E", "write in $EDITOR"),
    ("Ctrl+F", "send a file, the text as its caption"),
    ("Ctrl+U/W", "delete to the start / a word"),
    ("Esc", "cancel the reply or edit, then leave"),
    ("↑", "on an empty draft: select the last message"),
    ("", "Popups"),
    ("j/k Enter", "choose; 1-9 picks a menu item"),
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
    let res = match app.focus {
        Focus::Compose => compose(app, k),
        _ if k.code == KeyCode::Char('q') => {
            app.quit = true;
            Ok(())
        }
        _ if k.code == KeyCode::Char('?') => {
            app.popup = Some(Popup::Help(0));
            Ok(())
        }
        _ if k.code == KeyCode::Tab => {
            next_focus(app);
            Ok(())
        }
        Focus::Side => side(app, k),
        Focus::Main => main(app, k),
    };
    if let Err(e) = res {
        app.error(e);
    }
}

fn next_focus(app: &mut App) {
    if app.p.is_none() {
        return;
    }
    app.focus = match (app.focus, app.view) {
        (Focus::Side, _) => Focus::Main,
        (Focus::Main, View::Chat(_)) => Focus::Compose,
        _ => Focus::Side,
    };
    app.mark_read();
}

fn side(app: &mut App, k: KeyEvent) -> qxp_cli::Res<()> {
    let selectable = |r: &SideRow| matches!(r, SideRow::People | SideRow::Settings | SideRow::Chat(_));
    let mv = |app: &mut App, down: bool| {
        let mut i = app.side_sel as isize;
        loop {
            i += if down { 1 } else { -1 };
            match app.side.get(i as usize) {
                _ if i < 0 => return,
                None => return,
                Some(r) if selectable(r) => break,
                _ => {}
            }
        }
        app.side_sel = i as usize;
        app.open_selected();
    };
    match k.code {
        KeyCode::Char('j') | KeyCode::Down => mv(app, true),
        KeyCode::Char('k') | KeyCode::Up => mv(app, false),
        KeyCode::Char('g') | KeyCode::Home => {
            app.side_sel = 0;
            app.open_selected();
        }
        KeyCode::Char('G') | KeyCode::End => {
            app.side_sel = app.side.iter().rposition(selectable).unwrap_or(0);
            app.open_selected();
        }
        KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
            app.open_selected();
            app.focus = if matches!(app.view, View::Chat(_)) && !app.chats.iter().any(|c| app.view == View::Chat(c.id) && c.inactive) {
                Focus::Compose
            } else {
                Focus::Main
            };
            app.mark_read();
        }
        KeyCode::Char('p') => actions::toggle_pin(app)?,
        KeyCode::Char('m') => actions::mute(app),
        KeyCode::Char('a') => actions::toggle_archive(app)?,
        KeyCode::Char('A') => {
            app.show_archived = !app.show_archived;
            app.refresh();
            let n = app.chats.iter().filter(|c| c.archived).count();
            app.info(if app.show_archived { format!("{n} archived chats shown") } else { "Archived chats hidden".into() });
        }
        KeyCode::Char('.') => actions::chat_menu(app),
        _ => {}
    }
    Ok(())
}

fn main(app: &mut App, k: KeyEvent) -> qxp_cli::Res<()> {
    if matches!(k.code, KeyCode::Char('h') | KeyCode::Left) || (k.code == KeyCode::Esc && !matches!(app.view, View::Chat(_))) {
        if app.p.is_some() {
            app.focus = Focus::Side;
        }
        return Ok(());
    }
    let View::Chat(_) = app.view else { return page(app, k) };
    let Some(c) = app.chat.as_mut() else { return Ok(()) };
    let last = c.rows.len().checked_sub(1);
    match k.code {
        KeyCode::Char('j') | KeyCode::Down => c.sel = c.sel.map(|i| i + 1).filter(|i| Some(*i) <= last),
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
        KeyCode::Char('G') | KeyCode::End | KeyCode::Esc => c.sel = None,
        KeyCode::Char('i') => app.focus = Focus::Compose,
        KeyCode::Enter if c.sel.is_none() => app.focus = Focus::Compose,
        KeyCode::Enter => actions::message_menu(app),
        KeyCode::Char('r') => actions::reply(app),
        KeyCode::Char('e') => actions::edit(app),
        KeyCode::Char('d') => actions::delete(app),
        KeyCode::Char('+') => actions::react(app),
        KeyCode::Char('y') => actions::copy_text(app),
        KeyCode::Char('f') => actions::forward(app),
        KeyCode::Char('o') => actions::save_file(app, true)?,
        KeyCode::Char('s') => actions::save_file(app, false)?,
        KeyCode::Char('F') => actions::attach(app),
        KeyCode::Char('C') => actions::share_contact(app)?,
        KeyCode::Char('.') => actions::chat_menu(app),
        KeyCode::Char('p') => actions::toggle_pin(app)?,
        KeyCode::Char('m') => actions::mute(app),
        KeyCode::Char('a') => actions::toggle_archive(app)?,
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
        KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => actions::page_enter(app)?,
        _ => {}
    }
    Ok(())
}

fn compose(app: &mut App, k: KeyEvent) -> qxp_cli::Res<()> {
    let View::Chat(conv) = app.view else {
        app.focus = Focus::Main;
        return Ok(());
    };
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT) || k.modifiers.contains(KeyModifiers::SHIFT);
    let d = app.drafts.entry(conv).or_default();
    match k.code {
        KeyCode::Enter if alt => insert(&mut d.text, &mut d.cursor, "\n"),
        KeyCode::Char('j') if ctrl => insert(&mut d.text, &mut d.cursor, "\n"),
        KeyCode::Enter => return actions::send_draft(app),
        KeyCode::Esc => {
            if d.reply.is_some() || d.edit.is_some() {
                if d.edit.is_some() {
                    *d = Default::default();
                }
                d.reply = None;
            } else {
                app.focus = Focus::Main;
            }
        }
        KeyCode::Tab => app.focus = Focus::Side,
        KeyCode::Up if d.text.is_empty() => {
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
            KeyCode::Tab if i.title == "Send a file" => {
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

/// The keys to show in the bottom line.
pub fn hints(app: &App) -> &'static [(&'static str, &'static str)] {
    match (app.focus, app.view) {
        (Focus::Compose, _) => HINTS_COMPOSE,
        (Focus::Side, _) if current_chat(app).is_some() => HINTS_SIDE,
        (Focus::Main, View::Chat(_)) => HINTS_CHAT,
        _ => HINTS_PAGE,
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
