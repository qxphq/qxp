//! What keys do. Each action either changes the core through `App::step`
//! or opens a popup whose closure does. This file: the popups' helpers and
//! what the actions share; by topic:
//!
//! - `setup`: restore or make a profile · `rows`: Enter and letters on a
//!   People, Settings, or setup row · `people`: contacts, groups, devices,
//!   history requests · `settings`: model, keeping, photo · `files`: send,
//!   save, back up, restore · `chat`: a chat as a whole · `message`: the
//!   selected message and the message box

pub(super) mod chat;
pub(super) mod files;
pub(super) mod message;
pub(super) mod people;
pub(super) mod rows;
pub(super) mod settings;
pub(super) mod setup;

use super::{Act, App, Input, Menu, Popup, Then, View};
use crate::config::expand;
use qxp_cli::Res;
use qxp_client_core::state::Id;

pub fn input(app: &mut App, title: &str, hint: &str, text: &str, then: impl FnOnce(&mut App, String) -> Res<()> + 'static) {
    let then: Then = Box::new(then);
    app.popup = Some(Popup::Input(Input {
        title: title.into(),
        hint: hint.into(),
        text: text.into(),
        cursor: text.chars().count(),
        path: false,
        secret: false,
        then,
        cancel: None,
    }));
}

/// Asks for a passphrase without displaying it.
pub fn input_secret(app: &mut App, title: &str, hint: &str, then: impl FnOnce(&mut App, String) -> Res<()> + 'static) {
    input(app, title, hint, "", then);
    if let Some(Popup::Input(i)) = app.popup.as_mut() {
        i.secret = true;
    }
}

/// Asks for a path, which Tab completes; `~/` is expanded.
fn input_path(app: &mut App, title: &str, hint: &str, then: impl FnOnce(&mut App, std::path::PathBuf) -> Res<()> + 'static) {
    input(app, title, &format!("{hint} · Tab completes"), "", move |app, path| then(app, expand(path.trim())));
    if let Some(Popup::Input(i)) = app.popup.as_mut() {
        i.path = true;
    }
}

fn info(app: &mut App, title: &str, text: String, copy: Option<String>) {
    app.popup = Some(Popup::Info { title: title.into(), text, copy });
}

pub fn menu(app: &mut App, title: &str, items: Vec<(String, Act)>) {
    app.popup = Some(Popup::Menu(Menu { title: title.into(), items, sel: 0 }));
}

fn act(f: impl FnOnce(&mut App) -> Res<()> + 'static) -> Act {
    Box::new(f)
}

fn confirm(app: &mut App, text: &str, f: impl FnOnce(&mut App) -> Res<()> + 'static) {
    app.popup = Some(Popup::Confirm(text.into(), act(f)));
}

/// The chat the keys act on: the open one's.
pub fn current_chat(app: &App) -> Option<Id> {
    match app.view {
        View::Chat(id) => Some(id),
        _ => None,
    }
}

/// Why the chat takes no message: the group was left, or the contact is gone.
pub fn inactive_reason(app: &App, conv: &Id) -> Option<&'static str> {
    let c = app.chat_by_id(conv)?;
    if !c.inactive {
        return None;
    }
    Some(if matches!(c.kind, crate::store::Kind::Group(_)) { "You left this group." } else { "You cannot message this contact." })
}

/// The selected message of the open chat; a group notice is a line, not a
/// message, and has no actions.
fn selected(app: &App) -> Option<qxp_cli::Row> {
    let c = app.chat.as_ref()?;
    c.rows.get(c.sel?).filter(|r| r.notice.is_none()).cloned()
}
