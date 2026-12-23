//! Key and paste dispatch. By topic: `popup` (keys in a popup), `line`
//! (line editing), `help` (the `?` help and the bottom lines, which list
//! every key, as `guide.txt` does).
//!
//! In a chat, the message box has the keys while it has the focus: they
//! type. Outside it, on a selected message or a page row, keys are
//! shortcuts. Tab and Shift+Tab switch sidebar items everywhere.

use super::actions::{self, current_chat};
use super::pages::{self};
use super::{App, Focus, Popup, View};
use crate::store::Kind;
use qxp_protocol::types::GroupStatus;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub mod help;
mod line;
mod popup;

use line::{edit_line, insert};
use popup::on_popup;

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
        return app.switch_item(k.code == KeyCode::Tab);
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

/// Keys on the open item's page outside the message box.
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
    match k.code {
        KeyCode::Char('j') | KeyCode::Down => {
            let next = c.sel.and_then(|i| (i + 1..c.rows.len()).find(|&n| c.rows[n].notice.is_none()));
            if let Some(n) = next {
                c.sel = Some(n);
            } else {
                to_compose(app);
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            c.sel = match c.sel {
                None => (0..c.rows.len()).rev().find(|&n| c.rows[n].notice.is_none()),
                Some(0) if c.more => {
                    c.limit += super::sidebar::PAGE;
                    let keep = c.rows.first().map(|r| r.message_id);
                    app.load_chat();
                    let c = app.chat.as_mut().expect("open");
                    c.sel = keep.and_then(|m| c.rows.iter().position(|r| r.message_id == m)).map(|i| i.saturating_sub(1));
                    return Ok(());
                }
                Some(i) => (0..i).rev().find(|&n| c.rows[n].notice.is_none()).or(Some(i.saturating_sub(1))),
            }
        }
        KeyCode::Char('g') | KeyCode::Home => {
            if c.more {
                c.limit = usize::MAX / 2;
                app.load_chat();
            }
            let c = app.chat.as_mut().expect("open");
            c.sel = (0..c.rows.len()).find(|&n| c.rows[n].notice.is_none());
        }
        KeyCode::Char('G') | KeyCode::End | KeyCode::Esc | KeyCode::Char('i') => to_compose(app),
        KeyCode::Enter if c.sel.is_none() => to_compose(app),
        KeyCode::Enter | KeyCode::Char('r') => actions::message::reply(app),
        KeyCode::Char('e') => actions::message::edit(app),
        KeyCode::Char('d') => actions::message::delete(app),
        KeyCode::Char('+') => actions::message::react(app),
        KeyCode::Char('y') => actions::message::copy_text(app),
        KeyCode::Char('f') => actions::message::forward(app),
        KeyCode::Char('o') => actions::files::save_file(app, true)?,
        KeyCode::Char('s') => actions::files::save_file(app, false)?,
        KeyCode::Char('F') => actions::files::attach(app),
        KeyCode::Char('C') => actions::message::share_contact(app)?,
        KeyCode::Char('c') => actions::message::add_contact(app)?,
        KeyCode::Char('t') => actions::message::transcribe(app)?,
        KeyCode::Char('p') => actions::chat::toggle_pin(app)?,
        KeyCode::Char('m') => actions::chat::mute(app),
        KeyCode::Char('a') => actions::chat::toggle_archive(app)?,
        KeyCode::Char(c) => {
            actions::chat::chat_key(app, c)?;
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
        KeyCode::Enter => actions::rows::page_enter(app)?,
        KeyCode::Char(c) => actions::rows::page_key(app, c)?,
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
    // Shift+Enter too: terminals that report it.
    let newline = k.modifiers.contains(KeyModifiers::ALT) || k.modifiers.contains(KeyModifiers::SHIFT);
    let d = app.drafts.entry(conv).or_default();
    let first_line = !d.text.chars().take(d.cursor).any(|c| c == '\n');
    match k.code {
        KeyCode::Enter if newline => insert(&mut d.text, &mut d.cursor, "\n"),
        KeyCode::Char('j') if ctrl => insert(&mut d.text, &mut d.cursor, "\n"),
        KeyCode::Enter => return actions::message::send_draft(app),
        KeyCode::Esc if d.reply.is_some() || d.edit.is_some() => {
            if d.edit.is_some() {
                *d = Default::default();
            }
            d.reply = None;
        }
        KeyCode::Esc => to_messages(app),
        KeyCode::Up if first_line => to_messages(app),
        KeyCode::Char('e') if ctrl => actions::message::draft_in_editor(app),
        KeyCode::Char('f') if ctrl => actions::files::attach(app),
        _ => {
            if edit_line(&mut d.text, &mut d.cursor, k) {
                app.typing(conv);
            }
        }
    }
    Ok(())
}

/// Out of the message box, onto the newest message.
fn to_messages(app: &mut App) {
    app.focus = Focus::Main;
    if let Some(c) = app.chat.as_mut() {
        c.sel = c.rows.len().checked_sub(1);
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
