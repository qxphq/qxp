//! Applying what happened: every core call goes through `App::step`, which
//! handles the effects it left (`effect`), rebuilds what the screen shows,
//! and sends what got queued; `done` applies what a network thread did.

use super::net::Done;
use super::text::{copy, summary};
use super::{App, Popup, View, actions};
use crate::store;
use qxp_cli::{Res, err};
use qxp_client_core::state::Id;
use qxp_client_core::{Core, Effect, Env, GroupChange, RefusedKind};
use std::time::Instant;

impl App {
    /// Runs one core call, then handles its effects, refreshes the screen's
    /// data, and sends what got queued.
    pub fn step<T>(&mut self, f: impl FnOnce(&mut Core, &mut Env) -> T) -> Res<T> {
        let out = self.p_mut().step(f)?;
        self.after_step();
        Ok(out)
    }

    pub(super) fn after_step(&mut self) {
        let effects = std::mem::take(&mut self.p_mut().events);
        let mut changed = false;
        for e in effects {
            changed |= self.effect(e);
        }
        for (conv, sender, target, read) in std::mem::take(&mut self.receipts) {
            let _ = self.step(|c, env| c.receipt(env, conv, sender, target, read));
        }
        if changed {
            self.refresh();
        }
        let ready = self.p.as_ref().is_some_and(|p| p.core.state().relay.as_ref().is_some_and(|r| r.ready));
        if let Some(inv) = self.invite.take_if(|_| ready)
            && let Err(e) = self.step(|c, env| c.accept_invite(env, &inv)).and_then(|r| r.map_err(err))
        {
            self.error(e);
        }
        let p = self.p.as_ref().expect("a profile"); // borrows only `p`, not `net`
        self.net.pump(&p.core);
        self.net.poll(&p.core);
    }

    /// Shows one effect; true if stored data changed.
    pub(super) fn effect(&mut self, e: Effect) -> bool {
        let me = self.me();
        match e {
            Effect::Message(m) => {
                if let Some(f) = &m.text.file {
                    self.want_transcript(f);
                }
                if m.sender != me {
                    self.notify_message(&m.conversation, &m.sender, &summary(&m.text));
                    let open = self.view == View::Chat(m.conversation);
                    if !open {
                        // Delivered, not read: sent after the effects, as a courtesy.
                        self.receipts.push((m.conversation, m.sender, m.message_id, false));
                    }
                    self.typing.remove(&(m.conversation, m.sender));
                }
                true
            }
            Effect::Change(_) => true,
            Effect::Receipt(r) => {
                if r.sender == me && r.read {
                    let p = self.p();
                    if let Ok(at) = p.receipt_at(&r.conversation, &me, true) {
                        let _ = store::read_up_to(p, &r.conversation, at);
                    }
                }
                true
            }
            Effect::Typing { conversation, sender } => {
                self.typing.insert((conversation, sender), Instant::now());
                false
            }
            Effect::Presence { sender, online, at } => {
                // The newest wins (§5.4).
                if self.seen.get(&sender).is_none_or(|(_, t)| at >= *t) {
                    self.seen.insert(sender, (online, at));
                    let _ = store::save_seen(self.p(), &self.seen);
                }
                false
            }
            Effect::Seen { sender, at } => {
                let e = self.seen.entry(sender).or_insert((false, at));
                if at > e.1 {
                    e.1 = at;
                    let _ = store::save_seen(self.p(), &self.seen);
                }
                false
            }
            Effect::InviteReady(inv) => {
                let text = qxp_protocol::b64::encode(&inv);
                copy(&text);
                let info = format!("Copied. Send it to one person you trust; it works once.\n\n{text}");
                self.popup = Some(Popup::Info { title: "Invitation".into(), text: info, copy: Some(text) });
                false
            }
            Effect::GroupInvite(gid) => {
                let name = self.p().group_name(&gid);
                self.info(format!("Invited to the group {name}: People to join"));
                self.notify("Group invitation", &name);
                true
            }
            Effect::ContactRequest(k) => {
                let name = self.p().core.state().requests.get(&k).and_then(|r| r.hello.name.clone()).unwrap_or_else(|| "Someone".into());
                self.info(format!("Contact request from {name}: People to answer"));
                self.notify("Contact request", &name);
                true
            }
            Effect::GroupNotice { conversation, changes, .. } => {
                let p = self.p();
                let group = p.group_name(&conversation);
                let what: Vec<String> = changes
                    .into_iter()
                    .map(|c| match c {
                        GroupChange::Name(Some(n)) => format!("named {n}"),
                        GroupChange::Name(None) => "name removed".into(),
                        GroupChange::Avatar(set) => if set { "picture changed" } else { "picture removed" }.into(),
                        GroupChange::Added(k) => format!("{} added", p.peer_name(&k)),
                        GroupChange::Joined(k) => format!("{} joined", p.peer_name(&k)),
                        GroupChange::Gone(k) => format!("{} left", p.peer_name(&k)),
                    })
                    .collect();
                self.info(format!("{group}: {}", what.join(", ")));
                true
            }
            Effect::ReadFailed { status, body } => {
                let detail: String = String::from_utf8_lossy(&body).trim().chars().take(120).collect();
                let detail = if detail.is_empty() { String::new() } else { format!(": {detail}") };
                self.error(format!("The relay refused a read ({status}{detail})"));
                false
            }
            Effect::RequestFailed { request, status, body, kind } => {
                let body = String::from_utf8_lossy(&body);
                let body = body.trim();
                let detail: String = body.chars().take(120).collect();
                let detail = if detail.is_empty() { String::new() } else { format!(": {detail}") };
                let what = match (kind, status) {
                    (RefusedKind::Invitation, 409) => "This invitation was used already — ask for a new one".into(),
                    (RefusedKind::Invitation, 401) => "This invitation is no longer valid — ask for a new one".into(),
                    _ => format!("The relay refused a request to {}", request.dest.url),
                };
                self.error(format!("{what} ({status}{detail})"));
                true
            }
            Effect::HistoryRequest { .. } => {
                self.info("Another device asks for this one's messages: Settings".into());
                false
            }
            Effect::HistoryAnswer { accepted, bytes, files, .. } => {
                if accepted {
                    self.info(format!("History coming: {}, {files} files", qxp_cli::size(bytes)));
                } else {
                    self.error("The other device declined to send its messages".into());
                }
                false
            }
            Effect::History { parts, .. } => {
                self.jobs += 1;
                self.info("Fetching history…".into());
                self.net.history(parts);
                false
            }
        }
    }

    /// Applies what a network thread did.
    pub(super) fn done(&mut self, d: Done) -> Res<()> {
        match d {
            Done::Response(id, out) => {
                self.net.responded(id, &out);
                self.step(|c, env| c.on_response(env, id, out))?;
            }
            Done::Read(origin, out) => {
                self.net.read_done(&out);
                self.step(|c, env| c.on_read(env, &origin, out))?;
            }
            Done::Uploaded(conv, body) => {
                self.jobs -= 1;
                let body = body?;
                self.step(|c, env| c.send_text(env, conv, body))?.map_err(err)?;
                self.info("Sent".into());
            }
            Done::Saved(path, open) => {
                self.jobs -= 1;
                let path = path?;
                if open {
                    let _ = std::process::Command::new("xdg-open").arg(&path).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                }
                self.info(format!("Saved to {}", path.display()));
            }
            Done::History(entries) => {
                self.jobs -= 1;
                let n = store::merge_history(self.p_mut(), entries?)?;
                self.refresh();
                self.info(format!("{n} messages added from history"));
            }
            Done::Picture(file, img) => self.images.insert(&file, img),
            Done::HistoryFiles(request, uploaded) => {
                let res = self.history_parts(request, uploaded);
                if res.is_err() {
                    self.jobs -= 1;
                }
                res?;
            }
            Done::HistoryParts(request, parts) => {
                self.jobs -= 1;
                let parts = parts?;
                self.step(|c, env| c.send_history(env, &request, parts))?.map_err(err)?;
                self.info("Messages sent to the other device".into());
            }
            Done::Models(ids) => {
                self.jobs -= 1;
                actions::settings::pick_model(self, ids?);
            }
            Done::Transcript(file, text) => {
                self.stt_busy = false;
                self.transcribing.remove(&file);
                match text {
                    Ok(text) => store::set_transcript(self.p(), &file, &text)?,
                    Err(e) => _ = self.stt_failed.insert(file, e),
                }
                self.next_transcript();
            }
            Done::Backup(res) => {
                self.jobs -= 1;
                let (path, files, missing) = res?;
                let gone = if missing > 0 { format!(" ({missing} no relay has any more)") } else { String::new() };
                self.info(format!("Backed up with {files} files{gone} to {}", path.display()));
            }
            Done::Restored(ok, n) => {
                self.jobs -= 1;
                self.info(format!("{ok} of {n} files of the backup are on your relay again"));
            }
        }
        Ok(())
    }

    /// Sending history (§5.5), once the files are on this profile's relay:
    /// packs the messages, pointing files that are there to it, seals the
    /// parts, and uploads them.
    pub(super) fn history_parts(&mut self, request: Id, uploaded: std::collections::HashSet<Id>) -> Res<()> {
        let p = self.p_mut();
        let since = p.core.state().history_requests.get(&request).ok_or("This request is gone.")?.since;
        let origin = p.core.state().relay.as_ref().ok_or("no relay")?.origin.clone();
        let (mut entries, _) = store::history_entries(p, since)?;
        for e in entries.iter_mut() {
            if let Some(f) = e.body.file.as_mut().filter(|f| uploaded.contains(&f.id)) {
                f.url = origin.clone();
            }
        }
        let mut parts = vec![];
        for plain in qxp_client_core::pack_history(entries, qxp_client_core::HISTORY_PART).map_err(err)? {
            let key = p.step(|_, env| (env.random)())?;
            let (id, ct) = qxp_protocol::blob::seal(&plain, &key).map_err(err)?;
            let (url, req) = p.core.blob_upload(&id).map_err(err)?;
            parts.push((qxp_protocol::types::HistoryPart { id, key, url, size: plain.len() as u64 }, req, ct));
        }
        self.net.history_parts(request, parts);
        Ok(())
    }
}
