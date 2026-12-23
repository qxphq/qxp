//! The selected message, and the message box.

use super::people::pick_people;
use super::{act, confirm, input, menu, selected};
use crate::store::{self, Kind};
use crate::tui::text::copy;
use crate::tui::{Act, App, Draft, Focus, View};
use qxp_cli::{Res, err};
use qxp_client_core::state::Id;
use qxp_protocol::types::{GroupStatus, TextBody};

/// Quick reactions, as the web client offers them first.
pub(super) const REACTIONS: &[&str] = &["👍", "❤️", "😂", "😮", "😢", "🙏"];

pub fn reply(app: &mut App) {
    let (Some(m), View::Chat(id)) = (selected(app), app.view) else { return };
    let d = app.drafts.entry(id).or_default();
    d.reply = Some(m.message_id);
    d.edit = None;
    app.focus = Focus::Compose;
}

pub fn edit(app: &mut App) {
    let (Some(m), View::Chat(id)) = (selected(app), app.view) else { return };
    if m.sender != app.me() || m.deleted {
        return app.error("Only your own messages can be edited.".into());
    }
    let text = m.body.text.clone();
    app.drafts.insert(id, Draft { cursor: text.chars().count(), text, reply: None, edit: Some(m.message_id) });
    app.focus = Focus::Compose;
}

pub fn delete(app: &mut App) {
    let Some(m) = selected(app) else { return };
    if m.sender != app.me() || m.deleted {
        return app.error("Only your own messages can be deleted.".into());
    }
    let (conv, target) = (m.conversation, m.message_id);
    confirm(app, "Delete this message for everyone?", move |app| app.step(|c, env| c.delete(env, conv, target))?.map_err(err));
}

pub fn react(app: &mut App) {
    let Some(m) = selected(app) else { return };
    if m.deleted {
        return;
    }
    let (conv, target) = (m.conversation, m.message_id);
    let me = app.me();
    let mine = app.chat.as_ref().and_then(|c| c.reactions.get(&target)).and_then(|v| v.iter().find(|(_, k)| *k == me).map(|(e, _)| e.clone()));
    let send = move |emoji: String| act(move |app: &mut App| app.step(|c, env| c.react(env, conv, target, emoji))?.map_err(err));
    let mut items: Vec<(String, Act)> = REACTIONS.iter().map(|e| (e.to_string(), send(e.to_string()))).collect();
    items.push((
        "Other…".into(),
        act(move |app| {
            input(app, "React", "an emoji", "", move |app, e| app.step(|c, env| c.react(env, conv, target, e.trim().to_string()))?.map_err(err));
            Ok(())
        }),
    ));
    if let Some(e) = mine {
        items.push((format!("Remove {e}"), send(String::new())));
    }
    menu(app, "React", items);
}

/// Transcribes the selected voice message again, after a failure, or
/// anew: voice messages are transcribed by themselves once a server is set
/// up (`App::want_transcript`).
pub fn transcribe(app: &mut App) -> Res<()> {
    let Some(file) = selected(app).and_then(|m| m.body.file).filter(crate::tui::transcribe::is_audio) else {
        return Err("That is not a voice message.".into());
    };
    app.stt()?.ok_or("Set up transcription first: Settings, Transcription.")?;
    app.stt_failed.remove(&file.id);
    store::delete_transcript(app.p(), &file.id)?;
    app.want_transcript(&file);
    Ok(())
}

pub fn copy_text(app: &mut App) {
    let Some(m) = selected(app) else { return };
    copy(&m.body.text);
    app.info("Copied".into());
}

pub fn forward(app: &mut App) {
    let Some(m) = selected(app) else { return };
    let body = TextBody { reply_to: None, forwarded: true, ..m.body };
    let targets: Vec<(Id, String)> =
        app.chats.iter().filter(|c| !c.inactive && !matches!(c.kind, Kind::Group(GroupStatus::Pending))).map(|c| (c.id, qxp_cli::escape(&c.name))).collect();
    let items = targets
        .into_iter()
        .map(|(id, name)| {
            let body = body.clone();
            (
                name,
                act(move |app| {
                    app.step(|c, env| c.send_text(env, id, body))?.map_err(err)?;
                    app.info("Forwarded".into());
                    Ok(())
                }),
            )
        })
        .collect();
    menu(app, "Forward to", items);
}

pub fn add_contact(app: &mut App) -> Res<()> {
    let Some(card) = selected(app).and_then(|m| m.body.contact) else { return Err("That message has no contact card.".into()) };
    app.step(|c, env| c.send_request(env, &card))?.map_err(err)?;
    app.info("Contact request sent".into());
    Ok(())
}

/// Sends a contact card to the open chat.
pub fn share_contact(app: &mut App) -> Res<()> {
    let View::Chat(conv) = app.view else { return Ok(()) };
    if app.chat_by_id(&conv).is_some_and(|c| c.inactive) {
        return Err(if app.chat_by_id(&conv).is_some_and(|c| matches!(&c.kind, Kind::Group(_))) {
            "You left this group."
        } else {
            "You cannot message this contact."
        }
        .into());
    }
    pick_people(app, "Share contact", false, vec![], move |app, picked| {
        let Some(k) = picked.first() else { return Ok(()) };
        let card = app.p().core.contact_card(k).map_err(err)?;
        let body = TextBody { contact: Some(card), ..text_body(String::new(), None) };
        app.step(|c, env| c.send_text(env, conv, body))?.map_err(err)?;
        Ok(())
    })
}

/// A plain message body.
pub(super) fn text_body(text: String, reply_to: Option<Id>) -> TextBody {
    TextBody { text, reply_to, forwarded: false, location: None, gif: None, contact: None, file: None }
}

/// Sends the open chat's draft, or saves the edit it holds.
pub fn send_draft(app: &mut App) -> Res<()> {
    let View::Chat(conv) = app.view else { return Ok(()) };
    let d = app.drafts.get(&conv).cloned().unwrap_or_default();
    let text = d.text.trim().to_string();
    if text.is_empty() {
        return Ok(());
    }
    if let Some(target) = d.edit {
        app.step(|c, env| c.edit(env, conv, target, text))?.map_err(err)?;
    } else {
        let body = text_body(text, d.reply);
        app.step(|c, env| c.send_text(env, conv, body))?.map_err(err)?;
    }
    app.drafts.remove(&conv);
    if let Some(c) = app.chat.as_mut() {
        c.sel = None;
    }
    Ok(())
}

/// Edits the open chat's draft in `$EDITOR`.
pub fn draft_in_editor(app: &mut App) {
    let View::Chat(conv) = app.view else { return };
    let text = app.drafts.get(&conv).map(|d| d.text.clone()).unwrap_or_default();
    app.editor = Some((
        text,
        Box::new(move |app, t| {
            let d = app.drafts.entry(conv).or_default();
            d.cursor = t.chars().count();
            d.text = t;
            Ok(())
        }),
    ));
}
