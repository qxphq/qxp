//! Contacts, groups, devices, and history requests (§5.5), from their rows.

use super::chat::open_chat;
use super::files::files_of;
use super::{confirm, input};
use crate::store::{self};
use crate::tui::{App, Pick, Popup};
use qxp_cli::{Res, err};
use qxp_client_core::state::Id;
use qxp_protocol::keys::ProfileKey;

/// Answers a history request with yes (§5.5): says how much comes, then
/// puts the files on this profile's relay; the parts follow (`App::done`).
pub(super) fn send_history(app: &mut App, request: Id) -> Res<()> {
    let p = app.p();
    let since = p.core.state().history_requests.get(&request).ok_or("This request is gone.")?.since;
    let (entries, dropped) = store::history_entries(p, since)?;
    // Only files this relay takes: a larger blob would be refused (§2.1).
    let max_blob = p.core.max_blob();
    let files: Vec<_> = files_of(&entries).into_iter().filter(|f| f.size.saturating_add(16) <= max_blob).collect();
    let total = entries.iter().map(|e| qxp_protocol::cbor::to_vec(e).len() as u64).sum::<u64>() + files.iter().map(|f| f.size + 16).sum::<u64>();
    let jobs = files.iter().map(|f| p.core.blob_upload(&f.id).map(|(_, req)| (f.clone(), req)).map_err(err)).collect::<Res<Vec<_>>>()?;
    let n = files.len() as u64;
    app.step(|c, env| c.answer_history(env, &request, true, total, n))?.map_err(err)?;
    app.jobs += 1;
    app.net.history_files(request, jobs);
    let skipped = if dropped > 0 { format!(" ({dropped} skipped)") } else { String::new() };
    app.info(format!("Sending {} messages{skipped} and {n} files…", entries.len()));
    Ok(())
}

pub(super) fn join_group(app: &mut App, id: Id) -> Res<()> {
    app.step(|c, env| c.join_group(env, &id))?.map_err(err)?;
    open_chat(app, id);
    Ok(())
}

pub(super) fn decline_group(app: &mut App, id: Id) {
    let name = qxp_cli::escape(&app.p().group_name(&id));
    confirm(app, &format!("Decline {name}?"), move |app| app.step(|c, env| c.leave_group(env, &id))?.map_err(err));
}

pub(super) fn toggle_block(app: &mut App, k: ProfileKey) -> Res<()> {
    let blocked = app.p().core.state().peers.get(&k).is_some_and(|p| p.blocked);
    app.step(|c, env| c.set_blocked(env, &k, !blocked))?.map_err(err)?;
    app.info(if blocked { "Unblocked" } else { "Blocked: nothing from them reaches you" }.into());
    Ok(())
}

pub(super) fn remove_contact(app: &mut App, k: ProfileKey) {
    let name = qxp_cli::escape(&app.p().peer_name(&k));
    confirm(app, &format!("Remove {name}? Their chat goes too, on all your devices."), move |app| app.step(|c, env| c.remove_peer(env, &k))?.map_err(err));
}

pub(super) fn rename_device(app: &mut App, id: Id) {
    let name = app.p().core.state().devices.get(&id).and_then(|d| d.name.clone()).unwrap_or_default();
    input(app, "Device name", "", &name, move |app, n| app.step(|c, env| c.rename_device(env, &id, n.trim()))?.map_err(err));
}

pub(super) fn rename_group(app: &mut App, id: Id) -> Res<()> {
    let name = app.p().core.state().groups.get(&id).and_then(|g| g.state.name.clone()).unwrap_or_default();
    input(app, "Group name", "", &name, move |app, n| {
        app.step(|c, env| c.set_group_name(env, &id, Some(n.trim().to_string())))?.map_err(err)?;
        app.info("Name changed".into());
        Ok(())
    });
    Ok(())
}

pub(super) fn ask_history(app: &mut App, id: Id) -> Res<()> {
    if app.p().core.state().device == Some(id) {
        return Err("That is this device.".into());
    }
    app.step(|c, env| c.request_history(env, &id, 0))?.map_err(err)?;
    app.info("Asked. Accept on that device; the messages then arrive here.".into());
    Ok(())
}

pub(super) fn remove_device(app: &mut App, id: Id) -> Res<()> {
    if app.p().core.state().device == Some(id) {
        return Err("That is this device.".into());
    }
    let name = qxp_cli::escape(app.p().core.state().devices.get(&id).and_then(|d| d.name.as_deref()).unwrap_or("this device"));
    confirm(app, &format!("Remove {name} from the list? Only for a device you no longer have."), move |app| {
        app.step(|c, env| c.remove_device(env, &id))?.map_err(err)
    });
    Ok(())
}

/// Choosing contacts that can be reached.
pub(super) fn pick_people(
    app: &mut App,
    title: &str,
    multi: bool,
    chosen: Vec<ProfileKey>,
    then: impl FnOnce(&mut App, Vec<ProfileKey>) -> Res<()> + 'static,
) -> Res<()> {
    let p = app.p();
    let mut keys: Vec<ProfileKey> = p.core.state().peers.keys().filter(|k| p.core.can_add(k)).copied().collect();
    for k in &chosen {
        if !keys.contains(k) {
            keys.push(*k);
        }
    }
    let mut items: Vec<_> = keys.into_iter().map(|k| (k, qxp_cli::escape(&p.peer_name(&k)), chosen.contains(&k))).collect();
    items.sort_by_key(|(_, n, _)| n.to_lowercase());
    if items.is_empty() {
        return Err("Add contacts first.".into());
    }
    app.popup = Some(Popup::Pick(Pick { title: title.into(), items, sel: 0, multi, then: Box::new(then) }));
    Ok(())
}
