//! Enter and the letter keys on a People, Settings, or setup row.

use super::chat::open_chat;
use super::files::{ask_restore, backup};
use super::people::{ask_history, decline_group, join_group, pick_people, remove_contact, remove_device, rename_device, send_history, toggle_block};
use super::settings::{avatar_from, set_keep};
use super::setup::{create, restore};
use super::{act, confirm, info, input, input_path, menu};
use crate::store::{self};
use crate::tui::App;
use crate::tui::pages::Target;
use crate::tui::text::copy;
use qxp_cli::{Res, err};
use qxp_client_core::settings;
use qxp_protocol::b64;

pub fn page_enter(app: &mut App) -> Res<()> {
    let Some(t) = crate::tui::pages::target(app) else { return Ok(()) };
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
            let origin = qxp_protocol::types::PeerInvite::decode(&rec).ok().map(|inv| inv.relay.url);
            if app.step(|c, env| c.move_relay(env, &rec))?.map_err(err)?.is_some() {
                app.invite = Some(rec);
                app.invite_origin = origin;
            }
            app.info("Moving. Your contacts get the new address.".into());
            Ok(())
        }),
        Target::Presence => {
            let value = app.shares_presence().then(|| qxp_protocol::cbor::Value::Text("off".into()));
            app.step(|c, env| c.set_setting(env, settings::PRESENCE, value))?.map_err(err)?;
            app.info(format!("Share when online: {}", if app.shares_presence() { "on" } else { "off" }));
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
            let v = if app.notifies()? { "off" } else { "on" };
            store::set_pref(app.p(), crate::tui::prefs::PREF_NOTIFY, Some(v))?;
            app.info(format!("Notifications: {v}"));
        }
        Target::Receipts => {
            let v = if app.receipts()? { "off" } else { "on" };
            store::set_pref(app.p(), crate::tui::prefs::PREF_RECEIPTS, Some(v))?;
            app.info(format!("Receipts and typing: {v}"));
        }
        Target::Keep => {
            let items = crate::tui::pages::KEEPS.iter().map(|&(label, ms)| (label.to_string(), act(move |app| set_keep(app, ms)))).collect();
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
        Target::RestoreBackup => ask_restore(app),
        Target::SttUrl => {
            let cur = app.pref(crate::tui::prefs::PREF_STT_URL)?.unwrap_or_default();
            input(app, "Transcription server", "such as llm.example.ts.net or localhost:8000 · empty removes it", &cur, |app, url| {
                let url = url.trim();
                if !url.is_empty() {
                    crate::stt::base(url)?;
                }
                store::set_pref(app.p(), crate::tui::prefs::PREF_STT_URL, Some(url).filter(|u| !u.is_empty()))?;
                app.stt_changed();
                Ok(())
            });
        }
        Target::SttKey => input(app, "API key", "sent to the server as a bearer token · empty removes it", "", |app, key| {
            store::set_pref(app.p(), crate::tui::prefs::PREF_STT_KEY, Some(key.trim()).filter(|k| !k.is_empty()))?;
            app.stt_changed();
            Ok(())
        }),
        Target::SttModel => {
            let url = app.pref(crate::tui::prefs::PREF_STT_URL)?.ok_or("Set the server address first.")?;
            app.jobs += 1;
            let key = app.pref(crate::tui::prefs::PREF_STT_KEY)?.unwrap_or_default();
            app.net.models(url, key);
        }
        Target::Away => {
            let items = crate::tui::pages::AWAY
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

/// A letter key on a People or Settings row: what the row's note lists.
pub fn page_key(app: &mut App, key: char) -> Res<()> {
    let Some(t) = crate::tui::pages::target(app) else { return Ok(()) };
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
