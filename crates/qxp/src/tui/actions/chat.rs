//! A chat as a whole: opening it, pin, mute, archive, its info, and its
//! contact or group keys.

use super::people::{decline_group, join_group, pick_people, remove_contact, rename_group, toggle_block};
use super::{act, confirm, current_chat, info, menu};
use crate::store::Kind;
use crate::tui::{App, Focus, SideRow};
use qxp_cli::{Res, err, now_ms};
use qxp_client_core::settings;
use qxp_client_core::state::Id;
use qxp_protocol::b64;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::GroupStatus;

/// Opens a chat in the sidebar, in its message box.
pub fn open_chat(app: &mut App, id: Id) {
    app.refresh();
    if let Some(i) = app.side.iter().position(|r| *r == SideRow::Chat(id)) {
        app.side_sel = i;
    } else if app.chat_by_id(&id).is_some_and(|c| c.archived) {
        app.show_archived = true;
        return open_chat(app, id);
    }
    app.open_selected();
    app.focus = Focus::Compose;
    app.mark_read();
}

pub fn toggle_pin(app: &mut App) -> Res<()> {
    let Some(id) = current_chat(app) else { return Ok(()) };
    let on = !app.chat_by_id(&id).is_some_and(|c| c.pinned);
    app.step(|c, env| c.set_chat_listed(env, settings::PINNED, &id, on.then_some("")))?.map_err(err)?;
    app.refresh();
    app.info(if on { "Pinned" } else { "Unpinned" }.into());
    Ok(())
}

pub fn toggle_archive(app: &mut App) -> Res<()> {
    let Some(id) = current_chat(app) else { return Ok(()) };
    let on = !app.chat_by_id(&id).is_some_and(|c| c.archived);
    app.step(|c, env| c.set_chat_listed(env, settings::ARCHIVED, &id, on.then_some("")))?.map_err(err)?;
    app.refresh();
    app.info(if on { "Archived (A shows archived chats)" } else { "Unarchived" }.into());
    Ok(())
}

pub fn mute(app: &mut App) {
    let Some(id) = current_chat(app) else { return };
    let muted = app.chat_by_id(&id).is_some_and(|c| c.muted);
    let set = move |until: Option<String>, msg: &'static str| {
        act(move |app: &mut App| {
            app.step(|c, env| c.set_chat_listed(env, settings::MUTED, &id, until.as_deref()))?.map_err(err)?;
            app.refresh();
            app.info(msg.into());
            Ok(())
        })
    };
    let hour = 3_600_000;
    let items = if muted {
        vec![("Unmute".into(), set(None, "Unmuted"))]
    } else {
        vec![
            ("For 1 hour".into(), set(Some((now_ms() + hour).to_string()), "Muted for an hour")),
            ("For 8 hours".into(), set(Some((now_ms() + 8 * hour).to_string()), "Muted for 8 hours")),
            ("For a week".into(), set(Some((now_ms() + 168 * hour).to_string()), "Muted for a week")),
            ("Always".into(), set(Some(String::new()), "Muted")),
        ]
    };
    menu(app, "Mute", items);
}

/// A key on the open chat, beyond pin, mute and archive: `I`
/// info, and for a contact `b` block and `X` remove; for a group `M`
/// members, `N` rename, `L` leave, and while invited `J` join and `X` decline.
/// False if the key does nothing here.
pub fn chat_key(app: &mut App, key: char) -> Res<bool> {
    let Some(id) = current_chat(app) else { return Ok(false) };
    let Some(chat) = app.chat_by_id(&id).cloned() else { return Ok(false) };
    match (chat.kind, key) {
        (_, 'I') => chat_info(app, id),
        (Kind::Direct(k), 'b') => toggle_block(app, k)?,
        (Kind::Direct(k), 'X') => remove_contact(app, k),
        (Kind::Group(GroupStatus::Pending), 'J') => join_group(app, id)?,
        (Kind::Group(GroupStatus::Pending), 'X') => decline_group(app, id),
        (Kind::Group(GroupStatus::Joined), 'N') => {
            if app.p().core.state().groups[&id].state.owner != app.me() {
                return Err("Only the group's owner renames it.".into());
            }
            rename_group(app, id)?;
        }
        (Kind::Group(GroupStatus::Joined), 'M') => {
            let g = &app.p().core.state().groups[&id];
            if g.state.owner != app.me() {
                return Err("Only the group's owner changes its members.".into());
            }
            // A removed contact is no peer any more and drops out of the next state.
            let p = app.p();
            let current: Vec<ProfileKey> =
                g.state.members.iter().map(|m| m.profile).filter(|k| *k == app.me() || p.core.state().peers.get(k).is_some_and(|x| !x.removed)).collect();
            pick_people(app, "Members", true, current, move |app, members| {
                app.step(|c, env| c.set_group_members(env, &id, &members))?.map_err(err)?;
                app.info("Members changed".into());
                Ok(())
            })?;
        }
        (Kind::Group(GroupStatus::Joined), 'L') => {
            let name = qxp_cli::escape(&chat.name);
            confirm(app, &format!("Leave {name}?"), move |app| app.step(|c, env| c.leave_group(env, &id))?.map_err(err));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// About a chat: a contact's bio and key, or a group's owner and members.
pub(super) fn chat_info(app: &mut App, id: Id) {
    let Some(chat) = app.chat_by_id(&id).cloned() else { return };
    let p = app.p();
    let (text, copy) = match chat.kind {
        Kind::Direct(k) => {
            let bio = p.core.state().peers.get(&k).and_then(|x| x.bio.clone());
            let key = b64::encode(&k);
            (format!("{}Profile key\n\n{key}", bio.map(|b| format!("{b}\n\n")).unwrap_or_default()), Some(key))
        }
        Kind::Group(_) => {
            let g = &p.core.state().groups[&id];
            let members: Vec<String> =
                g.state.members.iter().map(|m| if m.profile == app.me() { "You".into() } else { qxp_cli::escape(&p.peer_name(&m.profile)) }).collect();
            let owner = if g.state.owner == app.me() { "You".into() } else { qxp_cli::escape(&p.peer_name(&g.state.owner)) };
            (format!("Owner: {owner}\n\nMembers: {}", members.join(", ")), None)
        }
    };
    info(app, &qxp_cli::escape(&chat.name), text, copy);
}
