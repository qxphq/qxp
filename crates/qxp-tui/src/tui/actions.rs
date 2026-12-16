//! What keys do: setup, the People and Settings rows, chats, messages, and
//! the composer. Each action either changes the core through `App::step`
//! or opens a popup whose closure does.

use super::pages::Target;
use super::{Act, App, Draft, Focus, Input, Menu, Pick, Popup, SideRow, Then, View, copy};
use crate::store::{self, Kind};
use qxp_cli::{Res, err, now_ms};
use qxp_client_core::state::Id;
use qxp_client_core::{Core, settings};
use qxp_protocol::b64;
use qxp_protocol::keys::{ProfileKey, parse_recovery_phrase};
use qxp_protocol::types::{GroupStatus, TextBody};

/// Quick reactions, as the web client offers them first.
const REACTIONS: &[&str] = &["👍", "❤️", "😂", "😮", "😢", "🙏"];

pub fn input(app: &mut App, title: &str, hint: &str, text: &str, then: impl FnOnce(&mut App, String) -> Res<()> + 'static) {
    let then: Then = Box::new(then);
    app.popup = Some(Popup::Input(Input { title: title.into(), hint: hint.into(), text: text.into(), cursor: text.chars().count(), then }));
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

// --- setup ----------------------------------------------------------------------

fn restore(app: &mut App) {
    input(app, "Recovery phrase", "the 12 words · Enter next · Esc cancel", "", |app, phrase| {
        let seed = parse_recovery_phrase(phrase.trim()).map_err(|_| "That is not a recovery phrase.")?;
        input(app, "Relay", "the address of your relay, such as https://relay.example", "https://", move |app, origin| {
            let core = Core::recover(seed, origin.trim()).map_err(|_| "That is not a relay address (https://…).")?;
            become_profile(app, core)?;
            app.info("Restored. Settings → Devices: ask another device for your messages.".into());
            Ok(())
        });
        Ok(())
    });
}

fn create(app: &mut App) {
    input(app, "New profile", "paste an invitation or a provisioning record", "", |app, text| {
        let rec = qxp_cli::decode(&text)?;
        become_profile(app, Core::create(qxp_cli::random_seed()?))?;
        if app.step(|c, env| c.provision(env, &rec))?.map_err(err)?.is_some() {
            // An invitation also adds the inviter, once the mailbox exists.
            app.invite = Some(rec);
        }
        let phrase = app.p().core.recovery_phrase();
        app.popup = Some(Popup::Info {
            title: "Recovery phrase".into(),
            text: format!("Write it down and keep it safe: it restores this profile, and anyone with it can read your chats.\n\n{phrase}"),
        });
        Ok(())
    });
}

fn become_profile(app: &mut App, core: Core) -> Res<()> {
    let (db, saved) = qxp_cli::App::open(&app.dir)?;
    if saved.is_some() {
        return Err(format!("{} already holds a profile", app.dir));
    }
    app.p = Some(qxp_cli::App::new(db, core)?);
    app.start()
}

// --- People and Settings rows ---------------------------------------------------

pub fn page_enter(app: &mut App) -> Res<()> {
    let Some(t) = super::pages::target(app) else { return Ok(()) };
    match t {
        Target::Restore => restore(app),
        Target::Create => create(app),
        Target::Invite => {
            app.step(|c, env| c.create_invite(env))?.map_err(err)?;
            app.info("Making an invitation…".into());
        }
        Target::AcceptInvite => input(app, "Add from invitation", "paste the invitation you were sent", "", |app, text| {
            let inv = qxp_cli::decode(&text)?;
            app.step(|c, env| c.accept_invite(env, &inv))?.map_err(err)?;
            app.info("Added. They show as waiting until their app answers.".into());
            Ok(())
        }),
        Target::NewGroup => input(app, "New group", "its name", "", |app, name| {
            let name = Some(name.trim().to_string()).filter(|n| !n.is_empty());
            pick_people(app, "Members", true, vec![], move |app, members| {
                let id = app.step(|c, env| c.create_group(env, name, &members))?.map_err(err)?;
                open_chat(app, id);
                app.info("Group created".into());
                Ok(())
            })
        }),
        Target::Request(k) => {
            let name = app.p().core.state().requests.get(&k).and_then(|r| r.hello.name.clone()).unwrap_or_else(|| "Someone".into());
            menu(
                app,
                &format!("{name} asks to be a contact"),
                vec![
                    ("Accept".into(), act(move |app| app.step(|c, env| c.accept_request(env, &k))?.map_err(err))),
                    ("Decline".into(), act(move |app| app.step(|c, _| c.decline_request(&k))?.map_err(err))),
                ],
            );
        }
        Target::GroupInvite(id) => group_answer(app, id),
        Target::Contact(k) => contact_menu(app, k),
        Target::Name | Target::Bio => {
            let me = app.p().core.state().me.clone();
            let (title, cur) = if t == Target::Name { ("Name", me.name.clone()) } else { ("Bio", me.bio.clone()) };
            input(app, title, "your contacts see it · empty removes it", cur.as_deref().unwrap_or(""), move |app, v| {
                let v = Some(v.trim().to_string()).filter(|v| !v.is_empty());
                let (name, bio) = if t == Target::Name { (v, me.bio) } else { (me.name, v) };
                app.step(|c, env| c.set_profile(env, name, bio, me.avatar))?.map_err(err)?;
                app.info("Saved. Your contacts get the update.".into());
                Ok(())
            });
        }
        Target::Key => {
            copy(&b64::encode(&app.me()));
            app.info("Profile key copied".into());
        }
        Target::Relay => input(app, "Move to another relay", "paste a provisioning record or an invitation for the new relay", "", |app, text| {
            let rec = qxp_cli::decode(&text)?;
            app.step(|c, env| c.move_relay(env, &rec))?.map_err(err)?;
            app.info("Moving. Your contacts get the new address.".into());
            Ok(())
        }),
        Target::Presence => {
            let value = app.shares_presence().then(|| qxp_protocol::cbor::Value::Text("off".into()));
            app.step(|c, env| c.set_setting(env, settings::PRESENCE, value))?.map_err(err)?;
        }
        Target::Phrase => confirm(app, "Show the recovery phrase? Anyone who sees it can take over this profile.", |app| {
            let phrase = app.p().core.recovery_phrase();
            app.popup = Some(Popup::Info { title: "Recovery phrase".into(), text: phrase });
            Ok(())
        }),
        Target::Device(id) => device_menu(app, id),
        Target::HistoryAsk(id) => menu(
            app,
            "Send this device's messages?",
            vec![
                ("Send them".into(), act(move |app| send_history(app, id))),
                ("Decline".into(), act(move |app| app.step(|c, env| c.answer_history(env, &id, false, 0, 0))?.map_err(err))),
            ],
        ),
    }
    Ok(())
}

/// Answers a history request with yes (§5.5): says how much comes, then
/// puts the files on this profile's relay; the parts follow (`App::done`).
fn send_history(app: &mut App, request: Id) -> Res<()> {
    let p = app.p();
    let since = p.core.state().history_requests.get(&request).ok_or("This request is gone.")?.since;
    let entries = store::history_entries(p, since)?;
    let mut files: Vec<qxp_protocol::types::FileRef> = vec![];
    for f in entries.iter().filter_map(|e| e.body.file.as_ref()) {
        if !files.iter().any(|x| x.id == f.id) {
            files.push(f.clone());
        }
    }
    let total = entries.iter().map(|e| qxp_protocol::cbor::to_vec(e).len() as u64).sum::<u64>() + files.iter().map(|f| f.size + 16).sum::<u64>();
    let jobs = files.iter().map(|f| p.core.blob_upload(&f.id).map(|(_, req)| (f.clone(), req)).map_err(err)).collect::<Res<Vec<_>>>()?;
    let n = files.len() as u64;
    app.step(|c, env| c.answer_history(env, &request, true, total, n))?.map_err(err)?;
    app.jobs += 1;
    app.net.history_files(request, jobs);
    app.info(format!("Sending {} messages and {n} files…", entries.len()));
    Ok(())
}

fn group_answer(app: &mut App, id: Id) {
    let name = app.p().group_name(&id);
    menu(
        app,
        &format!("Join {name}?"),
        vec![
            (
                "Join".into(),
                act(move |app| {
                    app.step(|c, env| c.join_group(env, &id))?.map_err(err)?;
                    open_chat(app, id);
                    Ok(())
                }),
            ),
            ("Decline".into(), act(move |app| app.step(|c, env| c.leave_group(env, &id))?.map_err(err))),
        ],
    );
}

fn contact_menu(app: &mut App, k: ProfileKey) {
    let p = app.p();
    let name = p.peer_name(&k);
    let blocked = p.core.state().peers.get(&k).is_some_and(|p| p.blocked);
    let conv = qxp_protocol::event::dm_conversation_id(&app.me(), &k);
    let mut items: Vec<(String, Act)> = vec![
        (
            "Message".into(),
            act(move |app| {
                open_chat(app, conv);
                Ok(())
            }),
        ),
        (
            "Copy profile key".into(),
            act(move |app| {
                copy(&b64::encode(&k));
                app.info("Copied".into());
                Ok(())
            }),
        ),
    ];
    if let Some(bio) = p.core.state().peers.get(&k).and_then(|p| p.bio.clone()) {
        items.insert(0, (format!("Bio: {}", bio.replace('\n', " ")), act(|_| Ok(()))));
    }
    items.push((
        if blocked { "Unblock" } else { "Block" }.into(),
        act(move |app| {
            app.step(|c, env| c.set_blocked(env, &k, !blocked))?.map_err(err)?;
            app.info(if blocked { "Unblocked" } else { "Blocked: nothing from them reaches you" }.into());
            Ok(())
        }),
    ));
    items.push((
        "Remove contact".into(),
        act(move |app| {
            confirm(app, &format!("Remove {name}? Their chat goes too, on all your devices."), move |app| {
                app.step(|c, env| c.remove_peer(env, &k))?.map_err(err)
            });
            Ok(())
        }),
    ));
    let title = app.p().peer_name(&k);
    menu(app, &title, items);
}

fn device_menu(app: &mut App, id: Id) {
    let s = app.p().core.state();
    let this = s.device == Some(id);
    let name = s.devices.get(&id).and_then(|d| d.name.clone()).unwrap_or_default();
    let mut items: Vec<(String, Act)> = vec![(
        "Rename".into(),
        act(move |app| {
            input(app, "Device name", "", &name, move |app, n| app.step(|c, env| c.rename_device(env, &id, n.trim()))?.map_err(err));
            Ok(())
        }),
    )];
    if !this {
        items.push((
            "Ask it for all its messages".into(),
            act(move |app| {
                app.step(|c, env| c.request_history(env, &id, 0))?.map_err(err)?;
                app.info("Asked. Accept on that device; the messages then arrive here.".into());
                Ok(())
            }),
        ));
        items.push(("Remove from the list (a lost device)".into(), act(move |app| app.step(|c, env| c.remove_device(env, &id))?.map_err(err))));
    }
    menu(app, "Device", items);
}

/// Choosing contacts that can be reached.
fn pick_people(app: &mut App, title: &str, multi: bool, chosen: Vec<ProfileKey>, then: impl FnOnce(&mut App, Vec<ProfileKey>) -> Res<()> + 'static) -> Res<()> {
    let p = app.p();
    let mut items: Vec<_> =
        p.core.state().peers.iter().filter(|(_, x)| x.is_active() && x.send_token.is_some()).map(|(k, _)| (*k, p.peer_name(k), chosen.contains(k))).collect();
    items.sort_by_key(|(_, n, _)| n.to_lowercase());
    if items.is_empty() {
        return Err("Add contacts first.".into());
    }
    app.popup = Some(Popup::Pick(Pick { title: title.into(), items, sel: 0, multi, then: Box::new(then) }));
    Ok(())
}

// --- chats --------------------------------------------------------------------

/// Shows a chat, selecting it in the sidebar.
pub fn open_chat(app: &mut App, id: Id) {
    app.refresh();
    if let Some(i) = app.side.iter().position(|r| matches!(r, SideRow::Chat(i) if app.chats[*i].id == id)) {
        app.side_sel = i;
    } else if app.chat_by_id(&id).is_some_and(|c| c.archived) {
        app.show_archived = true;
        return open_chat(app, id);
    }
    app.view = View::Chat(id);
    app.chat = None;
    app.load_chat();
    app.focus = Focus::Compose;
    app.mark_read();
}

/// The chat the keys act on: the open one, or the one selected in the sidebar.
pub fn current_chat(app: &App) -> Option<Id> {
    match (app.focus, app.side.get(app.side_sel)) {
        (Focus::Side, Some(SideRow::Chat(i))) => Some(app.chats[*i].id),
        _ => match app.view {
            View::Chat(id) => Some(id),
            _ => None,
        },
    }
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

/// The chat's menu: info and what can be done with it.
pub fn chat_menu(app: &mut App) {
    let Some(id) = current_chat(app) else { return };
    let Some(chat) = app.chat_by_id(&id).cloned() else { return };
    let mut items: Vec<(String, Act)> = vec![];
    match chat.kind {
        Kind::Direct(k) => {
            return contact_menu(app, k);
        }
        Kind::Group(status) => {
            let p = app.p();
            let g = &p.core.state().groups[&id];
            let owner = g.state.owner == app.me();
            let members: Vec<String> = g.state.members.iter().map(|m| p.peer_name(&m.profile)).collect();
            items.push((format!("Members: {}", members.join(", ")), act(|_| Ok(()))));
            if status == GroupStatus::Pending {
                return group_answer(app, id);
            }
            if owner && status == GroupStatus::Joined {
                let current: Vec<ProfileKey> = g.state.members.iter().map(|m| m.profile).collect();
                items.push((
                    "Change members".into(),
                    act(move |app| {
                        pick_people(app, "Members", true, current, move |app, members| {
                            app.step(|c, env| c.set_group_members(env, &id, &members))?.map_err(err)?;
                            app.info("Members changed".into());
                            Ok(())
                        })
                    }),
                ));
            }
            if status == GroupStatus::Joined {
                let name = chat.name.clone();
                items.push((
                    "Leave group".into(),
                    act(move |app| {
                        confirm(app, &format!("Leave {name}?"), move |app| app.step(|c, env| c.leave_group(env, &id))?.map_err(err));
                        Ok(())
                    }),
                ));
            }
        }
    }
    let title = chat.name.clone();
    menu(app, &title, items);
}

// --- messages -------------------------------------------------------------------

/// The selected message of the open chat.
fn selected(app: &App) -> Option<qxp_cli::Row> {
    let c = app.chat.as_ref()?;
    c.rows.get(c.sel?).cloned()
}

pub fn message_menu(app: &mut App) {
    let Some(m) = selected(app) else { return };
    let own = m.sender == app.me();
    let mut items: Vec<(String, Act)> = vec![(
        "Reply".into(),
        act(|app| {
            reply(app);
            Ok(())
        }),
    )];
    if !m.deleted {
        items.push((
            "React".into(),
            act(|app| {
                react(app);
                Ok(())
            }),
        ));
        items.push((
            "Copy text".into(),
            act(|app| {
                copy_text(app);
                Ok(())
            }),
        ));
        items.push((
            "Forward".into(),
            act(|app| {
                forward(app);
                Ok(())
            }),
        ));
    }
    if m.body.file.is_some() && !m.deleted {
        items.push(("Open file".into(), act(|app| save_file(app, true))));
        items.push(("Save file".into(), act(|app| save_file(app, false))));
    }
    if m.body.contact.is_some() {
        items.push(("Add contact".into(), act(add_contact)));
    }
    if own && !m.deleted {
        items.push((
            "Edit".into(),
            act(|app| {
                edit(app);
                Ok(())
            }),
        ));
        items.push((
            "Delete for everyone".into(),
            act(|app| {
                delete(app);
                Ok(())
            }),
        ));
    }
    menu(app, "Message", items);
}

pub fn reply(app: &mut App) {
    let (Some(m), Some(View::Chat(id))) = (selected(app), Some(app.view)) else { return };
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

pub fn copy_text(app: &mut App) {
    let Some(m) = selected(app) else { return };
    copy(&m.body.text);
    app.info("Copied".into());
}

pub fn forward(app: &mut App) {
    let Some(m) = selected(app) else { return };
    let body = TextBody { reply_to: None, forwarded: true, ..m.body };
    let targets: Vec<(Id, String)> =
        app.chats.iter().filter(|c| !c.inactive && !matches!(c.kind, Kind::Group(GroupStatus::Pending))).map(|c| (c.id, c.name.clone())).collect();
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

pub fn save_file(app: &mut App, open: bool) -> Res<()> {
    let Some(m) = selected(app) else { return Ok(()) };
    let Some(file) = m.body.file.clone() else { return Err("That message has no file.".into()) };
    let name = file.name.clone().map(|n| n.replace('/', "_")).unwrap_or_else(|| format!("qxp-{}", qxp_cli::short(&m.message_id)));
    let dest = app.cfg.download_dir.join(name);
    app.jobs += 1;
    app.net.save(file, dest, open);
    Ok(())
}

fn add_contact(app: &mut App) -> Res<()> {
    let Some(card) = selected(app).and_then(|m| m.body.contact) else { return Ok(()) };
    app.step(|c, env| c.send_request(env, &card))?.map_err(err)?;
    app.info("Contact request sent".into());
    Ok(())
}

/// Sends a contact card to the open chat.
pub fn share_contact(app: &mut App) -> Res<()> {
    let View::Chat(conv) = app.view else { return Ok(()) };
    pick_people(app, "Share contact", false, vec![], move |app, picked| {
        let Some(k) = picked.first() else { return Ok(()) };
        let card = app.p().core.contact_card(k).map_err(err)?;
        let body = TextBody { text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact: Some(card), file: None };
        app.step(|c, env| c.send_text(env, conv, body))?.map_err(err)?;
        Ok(())
    })
}

/// Sends a file from disk to the open chat, with the composer's text as its caption.
pub fn attach(app: &mut App) {
    let View::Chat(conv) = app.view else { return };
    input(app, "Send a file", "its path · Tab completes", "", move |app, path| {
        let path = expand(path.trim());
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let mut sealed = app.p.as_mut().ok_or("no profile")?.seal(&data, qxp_cli::guess_type(&path.to_string_lossy()).into(), name, false)?;
        // A picture's size lets other clients lay it out before it loads.
        if sealed.file.r#type.starts_with("image/")
            && let Ok((w, h)) =
                image::ImageReader::new(std::io::Cursor::new(&data)).with_guessed_format().map_err(err).and_then(|r| r.into_dimensions().map_err(err))
        {
            (sealed.file.width, sealed.file.height) = (Some(w as u64), Some(h as u64));
        }
        let d = app.drafts.remove(&conv).unwrap_or_default();
        let body = TextBody {
            text: d.text.trim().to_string(),
            reply_to: d.reply,
            forwarded: false,
            location: None,
            gif: None,
            contact: None,
            file: Some(sealed.file),
        };
        app.jobs += 1;
        app.net.upload(conv, sealed.req, sealed.sealed, body);
        app.info("Uploading…".into());
        Ok(())
    });
}

pub fn expand(p: &str) -> std::path::PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
        None => p.into(),
    }
}

/// Completes a path in the file prompt: the longest common start of the matches.
pub fn complete_path(text: &str) -> String {
    let (dir, prefix) = match text.rfind('/') {
        Some(i) => (&text[..=i], &text[i + 1..]),
        None => ("", text),
    };
    let Ok(read) = std::fs::read_dir(if dir.is_empty() { std::path::PathBuf::from(".") } else { expand(dir) }) else { return text.into() };
    let names: Vec<String> = read
        .filter_map(|e| {
            let e = e.ok()?;
            let mut n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with(prefix) || (n.starts_with('.') && !prefix.starts_with('.')) {
                return None;
            }
            if e.file_type().ok()?.is_dir() {
                n.push('/');
            }
            Some(n)
        })
        .collect();
    let Some(first) = names.first() else { return text.into() };
    let mut common = first.clone();
    for n in &names[1..] {
        while !n.starts_with(&common) {
            common.pop();
        }
    }
    format!("{dir}{common}")
}

// --- composer -------------------------------------------------------------------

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
        let body = TextBody { text, reply_to: d.reply, forwarded: false, location: None, gif: None, contact: None, file: None };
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
