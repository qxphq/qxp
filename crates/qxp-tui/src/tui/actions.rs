//! What keys do: setup, the People and Settings rows, chats, messages, and
//! the composer. Each action either changes the core through `App::step`
//! or opens a popup whose closure does.

use super::pages::Target;
use super::{Act, App, Draft, Focus, Input, Menu, Pick, Popup, Tab, Then, View, copy};
use crate::config::expand;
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
    app.popup = Some(Popup::Input(Input { title: title.into(), hint: hint.into(), text: text.into(), cursor: text.chars().count(), path: false, then }));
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
        let text = format!("Write it down and keep it safe: it restores this profile, and anyone with it can read your chats.\n\n{phrase}");
        info(app, "Recovery phrase", text, Some(phrase));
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
            app.step(|c, env| c.accept_request(env, &k))?.map_err(err)?;
            app.info("Accepted".into());
        }
        Target::GroupInvite(id) => join_group(app, id)?,
        Target::Contact(k) => open_chat(app, qxp_protocol::event::dm_conversation_id(&app.me(), &k)),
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
            info(app, "Recovery phrase", phrase.clone(), Some(phrase));
            Ok(())
        }),
        Target::Device(id) => rename_device(app, id),
        Target::HistoryAsk(id) => send_history(app, id)?,
        Target::Photo => input_path(app, "Photo", "a picture file · empty removes the photo", |app, path| {
            let me = app.p().core.state().me.clone();
            let avatar = if path.as_os_str().is_empty() { None } else { Some(avatar_from(&path)?) };
            app.step(|c, env| c.set_profile(env, me.name, me.bio, avatar))?.map_err(err)?;
            app.info("Saved. Your contacts get the update.".into());
            Ok(())
        }),
        Target::Notify => {
            let v = if app.notifies() { "off" } else { "on" };
            store::set_pref(app.p(), super::PREF_NOTIFY, Some(v))?;
        }
        Target::Receipts => {
            let v = if app.receipts() { "off" } else { "on" };
            store::set_pref(app.p(), super::PREF_RECEIPTS, Some(v))?;
        }
        Target::Keep => {
            let items = super::pages::KEEPS.iter().map(|&(label, ms)| (label.to_string(), act(move |app| set_keep(app, ms)))).collect();
            menu(app, "Keep messages on this device", items);
        }
        Target::Export => {
            let text = store::export_text(app.p(), &app.chats)?;
            let path = app.cfg.download_dir.join(format!("qxp-chats-{}.txt", chrono::Local::now().format("%Y-%m-%d")));
            std::fs::create_dir_all(&app.cfg.download_dir).map_err(err)?;
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            app.info(format!("Exported to {}", path.display()));
        }
        Target::Backup => backup(app)?,
        Target::RestoreBackup => input_path(app, "Restore a backup", "the .tar file", restore_backup),
        Target::SttUrl => {
            let cur = app.pref(super::PREF_STT_URL).unwrap_or_default();
            input(app, "Transcription server", "such as llm.example.ts.net or localhost:8000 · empty removes it", &cur, |app, url| {
                let url = url.trim();
                if !url.is_empty() {
                    crate::stt::base(url)?;
                }
                store::set_pref(app.p(), super::PREF_STT_URL, Some(url).filter(|u| !u.is_empty()))?;
                app.stt_changed();
                Ok(())
            });
        }
        Target::SttKey => input(app, "API key", "sent to the server as a bearer token · empty removes it", "", |app, key| {
            store::set_pref(app.p(), super::PREF_STT_KEY, Some(key.trim()).filter(|k| !k.is_empty()))?;
            app.stt_changed();
            Ok(())
        }),
        Target::SttModel => {
            let url = app.pref(super::PREF_STT_URL).ok_or("Set the server address first.")?;
            app.jobs += 1;
            app.net.models(url, app.pref(super::PREF_STT_KEY).unwrap_or_default());
        }
        Target::Away => {
            let items = super::pages::AWAY
                .iter()
                .map(|&(label, ms)| {
                    (
                        label.to_string(),
                        act(move |app| {
                            app.step(|c, _| c.set_expiry(ms))?.map_err(err)?;
                            app.info(format!("The relay deletes the account after {label} unused."));
                            Ok(())
                        }),
                    )
                })
                .collect();
            menu(app, "Delete the account if away for", items);
        }
    }
    Ok(())
}

/// The model list came: choose one, the likely speech to text one first.
pub fn pick_model(app: &mut App, ids: Vec<String>) {
    if ids.is_empty() {
        return app.error("The server lists no models.".into());
    }
    let mut ids = ids;
    if let Some(i) = ids.iter().position(|id| ["whisper", "stt", "transcri", "speech"].iter().any(|w| id.to_lowercase().contains(w))) {
        let guess = ids.remove(i);
        ids.insert(0, guess);
    }
    let items = ids
        .into_iter()
        .map(|id| {
            let label = id.clone();
            (
                label,
                act(move |app| {
                    store::set_pref(app.p(), super::PREF_STT_MODEL, Some(&id))?;
                    app.stt_changed();
                    Ok(())
                }),
            )
        })
        .collect();
    menu(app, "Speech to text model", items);
}

/// Keeps messages on this device for `ms` (0: for good), asking first if
/// that deletes some now.
fn set_keep(app: &mut App, ms: u64) -> Res<()> {
    let n = if ms > 0 { store::count_older(app.p(), now_ms().saturating_sub(ms))? } else { 0 };
    let apply = move |app: &mut App| {
        store::set_pref(app.p(), super::PREF_KEEP, Some(&ms.to_string()))?;
        app.cleanup()
    };
    if n == 0 {
        return apply(app);
    }
    confirm(app, &format!("Delete {n} messages older than that on this device now? Export or back up first to keep a copy."), apply);
    Ok(())
}

/// A profile photo from a picture file: a square, at most 512 pixels, as a
/// JPEG small enough for the protocol (§0.2), as the web client makes it.
fn avatar_from(path: &std::path::Path) -> Res<Vec<u8>> {
    let img = image::ImageReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(err)?
        .decode()
        .map_err(|_| "That is not a picture qxp can read.")?;
    let side = img.width().min(img.height());
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let small = square.resize_exact(side.min(512), side.min(512), image::imageops::FilterType::Lanczos3).to_rgb8();
    for (quality, scale) in [(85, 512), (60, 512), (40, 512), (40, 256)] {
        let pic =
            if scale < 512 { image::imageops::resize(&small, scale.min(side), scale.min(side), image::imageops::FilterType::Lanczos3) } else { small.clone() };
        let mut out = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&pic).map_err(err)?;
        if out.len() <= qxp_protocol::bounds::AVATAR {
            return Ok(out);
        }
    }
    Err("That picture could not be made small enough.".into())
}

/// Backs up every message, and every file a relay still has, to the
/// download folder (qxp_client_core::backup); files are fetched first,
/// as this device keeps none.
fn backup(app: &mut App) -> Res<()> {
    let entries = store::history_entries(app.p(), 0)?;
    let files = files_of(&entries);
    let chats = app.chats.iter().map(|c| qxp_client_core::backup::ChatTitle { id: b64::encode(&c.id), title: c.name.clone() }).collect();
    let n = entries.len();
    let doc = qxp_client_core::backup::messages_json(entries, chats, now_ms());
    std::fs::create_dir_all(&app.cfg.download_dir).map_err(err)?;
    let dest = app.cfg.download_dir.join(format!("qxp-backup-{}.tar", chrono::Local::now().format("%Y-%m-%d")));
    app.jobs += 1;
    app.net.backup(dest, doc, files.clone());
    app.info(format!("Backing up {n} messages and fetching {} files…", files.len()));
    Ok(())
}

/// The files the messages name, each once. Deleted messages name none
/// (`store::history_entries`).
fn files_of(entries: &[qxp_protocol::types::HistoryEntry]) -> Vec<qxp_protocol::types::FileRef> {
    let mut seen = std::collections::HashSet::new();
    entries.iter().filter_map(|e| e.body.file.clone()).filter(|f| seen.insert(f.id)).collect()
}

/// Restores a backup from any qxp app: merges its messages like history
/// (§5.5), then puts its files on this profile's relay, pointing the
/// messages there, as this device keeps no files.
fn restore_backup(app: &mut App, path: std::path::PathBuf) -> Res<()> {
    use qxp_client_core::backup::{self, TarItem};
    use std::io::{Read, Seek, SeekFrom};
    let mut tar = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (mut doc, mut files) = (None, std::collections::HashMap::new());
    let mut at = 0u64;
    loop {
        let mut head = [0u8; 512];
        if tar.read_exact(&mut head).is_err() {
            break;
        }
        let TarItem::Entry { name, size, file } = backup::tar_read(&head).map_err(|_| "This is not a qxp backup.")? else { break };
        if file && name == backup::MESSAGES {
            let mut text = String::new();
            (&mut tar).take(size).read_to_string(&mut text).map_err(|_| "This is not a qxp backup.")?;
            doc = Some(text);
        } else if let Some(id) = backup::file_id(&name).filter(|_| file) {
            files.insert(id, (at + 512, size));
        }
        at += 512 + size + backup::tar_padding(size) as u64;
        tar.seek(SeekFrom::Start(at)).map_err(err)?;
    }
    let mut entries = backup::read_messages(&doc.ok_or("This is not a qxp backup.")?).map_err(|_| "This is not a qxp backup.")?;
    let p = app.p_mut();
    let origin = p.core.state().relay.as_ref().ok_or("no relay")?.origin.clone();
    let mut jobs = vec![];
    for e in entries.iter_mut() {
        let Some(f) = e.body.file.as_mut() else { continue };
        let Some(&(offset, _)) = files.get(&f.id).filter(|(_, size)| *size == f.size) else { continue };
        if !jobs.iter().any(|(x, _, _): &(qxp_protocol::types::FileRef, u64, _)| x.id == f.id) {
            let (_, req) = p.core.blob_upload(&f.id).map_err(err)?;
            jobs.push((f.clone(), offset, req));
        }
        f.url = origin.clone();
    }
    let n = store::merge_history(p, entries)?;
    app.refresh();
    if !jobs.is_empty() {
        app.jobs += 1;
        app.net.restore_files(path, jobs);
    }
    app.info(format!("{n} messages restored"));
    Ok(())
}

/// A letter key on a People or Settings row: what the row's note lists.
pub fn page_key(app: &mut App, key: char) -> Res<()> {
    let Some(t) = super::pages::target(app) else { return Ok(()) };
    match (t, key) {
        (Target::Request(k), 'x') => app.step(|c, _| c.decline_request(&k))?.map_err(err)?,
        (Target::GroupInvite(id), 'x') => decline_group(app, id),
        (Target::Contact(k), 'y') => {
            copy(&b64::encode(&k));
            app.info("Profile key copied".into());
        }
        (Target::Contact(k), 'b') => toggle_block(app, k)?,
        (Target::Contact(k), 'x') => remove_contact(app, k),
        (Target::Device(id), 'h') => ask_history(app, id)?,
        (Target::Device(id), 'x') => remove_device(app, id)?,
        (Target::HistoryAsk(id), 'x') => app.step(|c, env| c.answer_history(env, &id, false, 0, 0))?.map_err(err)?,
        _ => {}
    }
    Ok(())
}

/// Answers a history request with yes (§5.5): says how much comes, then
/// puts the files on this profile's relay; the parts follow (`App::done`).
fn send_history(app: &mut App, request: Id) -> Res<()> {
    let p = app.p();
    let since = p.core.state().history_requests.get(&request).ok_or("This request is gone.")?.since;
    let entries = store::history_entries(p, since)?;
    let files = files_of(&entries);
    let total = entries.iter().map(|e| qxp_protocol::cbor::to_vec(e).len() as u64).sum::<u64>() + files.iter().map(|f| f.size + 16).sum::<u64>();
    let jobs = files.iter().map(|f| p.core.blob_upload(&f.id).map(|(_, req)| (f.clone(), req)).map_err(err)).collect::<Res<Vec<_>>>()?;
    let n = files.len() as u64;
    app.step(|c, env| c.answer_history(env, &request, true, total, n))?.map_err(err)?;
    app.jobs += 1;
    app.net.history_files(request, jobs);
    app.info(format!("Sending {} messages and {n} files…", entries.len()));
    Ok(())
}

fn join_group(app: &mut App, id: Id) -> Res<()> {
    app.step(|c, env| c.join_group(env, &id))?.map_err(err)?;
    open_chat(app, id);
    Ok(())
}

fn decline_group(app: &mut App, id: Id) {
    let name = app.p().group_name(&id);
    confirm(app, &format!("Decline {name}?"), move |app| app.step(|c, env| c.leave_group(env, &id))?.map_err(err));
}

fn toggle_block(app: &mut App, k: ProfileKey) -> Res<()> {
    let blocked = app.p().core.state().peers.get(&k).is_some_and(|p| p.blocked);
    app.step(|c, env| c.set_blocked(env, &k, !blocked))?.map_err(err)?;
    app.info(if blocked { "Unblocked" } else { "Blocked: nothing from them reaches you" }.into());
    Ok(())
}

fn remove_contact(app: &mut App, k: ProfileKey) {
    let name = app.p().peer_name(&k);
    confirm(app, &format!("Remove {name}? Their chat goes too, on all your devices."), move |app| app.step(|c, env| c.remove_peer(env, &k))?.map_err(err));
}

fn rename_device(app: &mut App, id: Id) {
    let name = app.p().core.state().devices.get(&id).and_then(|d| d.name.clone()).unwrap_or_default();
    input(app, "Device name", "", &name, move |app, n| app.step(|c, env| c.rename_device(env, &id, n.trim()))?.map_err(err));
}

fn ask_history(app: &mut App, id: Id) -> Res<()> {
    if app.p().core.state().device == Some(id) {
        return Err("That is this device.".into());
    }
    app.step(|c, env| c.request_history(env, &id, 0))?.map_err(err)?;
    app.info("Asked. Accept on that device; the messages then arrive here.".into());
    Ok(())
}

fn remove_device(app: &mut App, id: Id) -> Res<()> {
    if app.p().core.state().device == Some(id) {
        return Err("That is this device.".into());
    }
    let name = app.p().core.state().devices.get(&id).and_then(|d| d.name.clone()).unwrap_or_else(|| "this device".into());
    confirm(app, &format!("Remove {name} from the list? Only for a device you no longer have."), move |app| {
        app.step(|c, env| c.remove_device(env, &id))?.map_err(err)
    });
    Ok(())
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

/// Opens a chat's tab, in its message box.
pub fn open_chat(app: &mut App, id: Id) {
    app.refresh();
    if let Some(i) = app.tabs.iter().position(|t| *t == Tab::Chat(id)) {
        app.tab = i;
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

/// The chat the keys act on: the open tab's.
pub fn current_chat(app: &App) -> Option<Id> {
    match app.view {
        View::Chat(id) => Some(id),
        _ => None,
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

/// A key on the open or selected chat, beyond pin, mute and archive: `I`
/// info, and for a contact `b` block and `X` remove; for a group `M`
/// members, `L` leave, and while invited `J` join and `X` decline. False
/// if the key does nothing here.
pub fn chat_key(app: &mut App, key: char) -> Res<bool> {
    let Some(id) = current_chat(app) else { return Ok(false) };
    let Some(chat) = app.chat_by_id(&id).cloned() else { return Ok(false) };
    match (chat.kind, key) {
        (_, 'I') => chat_info(app, id),
        (Kind::Direct(k), 'b') => toggle_block(app, k)?,
        (Kind::Direct(k), 'X') => remove_contact(app, k),
        (Kind::Group(GroupStatus::Pending), 'J') => join_group(app, id)?,
        (Kind::Group(GroupStatus::Pending), 'X') => decline_group(app, id),
        (Kind::Group(GroupStatus::Joined), 'M') => {
            let g = &app.p().core.state().groups[&id];
            if g.state.owner != app.me() {
                return Err("Only the group's owner changes its members.".into());
            }
            let current: Vec<ProfileKey> = g.state.members.iter().map(|m| m.profile).collect();
            pick_people(app, "Members", true, current, move |app, members| {
                app.step(|c, env| c.set_group_members(env, &id, &members))?.map_err(err)?;
                app.info("Members changed".into());
                Ok(())
            })?;
        }
        (Kind::Group(GroupStatus::Joined), 'L') => {
            let name = chat.name.clone();
            confirm(app, &format!("Leave {name}?"), move |app| app.step(|c, env| c.leave_group(env, &id))?.map_err(err));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// About a chat: a contact's bio and key, or a group's owner and members.
fn chat_info(app: &mut App, id: Id) {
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
            let members: Vec<String> = g.state.members.iter().map(|m| if m.profile == app.me() { "You".into() } else { p.peer_name(&m.profile) }).collect();
            let owner = if g.state.owner == app.me() { "You".into() } else { p.peer_name(&g.state.owner) };
            (format!("Owner: {owner}\n\nMembers: {}", members.join(", ")), None)
        }
    };
    info(app, &chat.name, text, copy);
}

// --- messages -------------------------------------------------------------------

/// The selected message of the open chat.
fn selected(app: &App) -> Option<qxp_cli::Row> {
    let c = app.chat.as_ref()?;
    c.rows.get(c.sel?).cloned()
}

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
    let Some(file) = selected(app).and_then(|m| m.body.file).filter(super::is_audio) else { return Err("That is not a voice message.".into()) };
    app.stt().ok_or("Set up transcription first: Settings, Transcription.")?;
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
    let name =
        file.name.clone().map(|n| n.replace('/', "_")).filter(|n| !n.starts_with('.')).unwrap_or_else(|| format!("qxp-{}", qxp_cli::short(&m.message_id)));
    let dest = free_path(&app.cfg.download_dir, &name);
    app.jobs += 1;
    app.net.save(file, dest, open);
    Ok(())
}

/// `dir/name`, or `dir/stem (n).ext` if that exists: a sender's file
/// name never replaces one of the user's files.
fn free_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let (stem, ext) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    std::iter::once(dir.join(name)).chain((1..).map(|n| dir.join(format!("{stem} ({n}){ext}")))).find(|p| !p.exists()).expect("a free name")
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
    pick_people(app, "Share contact", false, vec![], move |app, picked| {
        let Some(k) = picked.first() else { return Ok(()) };
        let card = app.p().core.contact_card(k).map_err(err)?;
        let body = TextBody { contact: Some(card), ..text_body(String::new(), None) };
        app.step(|c, env| c.send_text(env, conv, body))?.map_err(err)?;
        Ok(())
    })
}

/// Sends a file from disk to the open chat, with the composer's text as its caption.
pub fn attach(app: &mut App) {
    let View::Chat(conv) = app.view else { return };
    input_path(app, "Send a file", "its path", move |app, path| {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let mut sealed = app.p_mut().seal(&data, qxp_cli::guess_type(&path.to_string_lossy()).into(), name, false)?;
        // A picture's size lets other clients lay it out before it loads.
        if sealed.file.r#type.starts_with("image/")
            && let Ok((w, h)) =
                image::ImageReader::new(std::io::Cursor::new(&data)).with_guessed_format().map_err(err).and_then(|r| r.into_dimensions().map_err(err))
        {
            (sealed.file.width, sealed.file.height) = (Some(w as u64), Some(h as u64));
        }
        let d = app.drafts.remove(&conv).unwrap_or_default();
        let body = TextBody { file: Some(sealed.file), ..text_body(d.text.trim().to_string(), d.reply) };
        app.jobs += 1;
        app.net.upload(conv, sealed.req, sealed.sealed, body);
        app.info("Uploading…".into());
        Ok(())
    });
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

/// A plain message body.
fn text_body(text: String, reply_to: Option<Id>) -> TextBody {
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

#[cfg(test)]
mod tests {
    #[test]
    fn saved_files_never_replace_others() {
        let dir = std::env::temp_dir().join(format!("qxp-tui-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::free_path(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "").unwrap();
        assert_eq!(super::free_path(&dir, "a.txt"), dir.join("a (1).txt"));
        std::fs::write(dir.join("b"), "").unwrap();
        assert_eq!(super::free_path(&dir, "b"), dir.join("b (1)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
