//! Device records (§5.2) and message history (§5.5). The core keeps the
//! records and the requests waiting for the user; the adapter packs,
//! uploads, fetches, and merges the history itself.

use crate::state::{HistoryAsk, Id};
use crate::{ActionError, Core, Effect, Env, Result};
use qxp_protocol::bounds;
use qxp_protocol::event::{Event, kind};
use qxp_protocol::types::{DAY_MS, DeviceRecord, HistoryAnswer, HistoryBody, HistoryEntry, HistoryFile, HistoryPart, HistoryRequest, SyncRecord};

const DAY: u64 = DAY_MS;
/// A history request waits this long for the user (§5.5).
const REQUEST_LIFE: u64 = 7 * DAY;

impl Core {
    /// Gives this device its ID, once, and a name if it has none yet
    /// (`name`, such as "Firefox · Linux"). Its record goes out with the
    /// next mailbox read. Call on every start.
    pub fn start_device(&mut self, env: &mut Env, name: &str) {
        let id = *self.state.device.get_or_insert_with(|| (env.random)());
        let d = self.state.devices.entry(id).or_default();
        if d.name.is_none() && !name.is_empty() {
            d.name = Some(truncate(name, bounds::NAME));
        }
    }

    /// Renames one of the profile's devices.
    pub fn rename_device(&mut self, env: &mut Env, id: &Id, name: &str) -> Result<()> {
        self.ready_creds()?;
        let d = self.state.devices.get_mut(id).ok_or(ActionError::Invalid("unknown device"))?;
        d.name = Some(truncate(name, bounds::NAME));
        d.updated_at = env.now;
        let record = self.device_record(id).expect("known");
        self.sync_now(env, vec![record])
    }

    /// Removes a lost device from the list; not this one.
    pub fn remove_device(&mut self, env: &mut Env, id: &Id) -> Result<()> {
        self.ready_creds()?;
        if self.state.device == Some(*id) {
            return Err(ActionError::Invalid("this device"));
        }
        let d = self.state.devices.get_mut(id).ok_or(ActionError::Invalid("unknown device"))?;
        d.removed = true;
        d.updated_at = env.now;
        let record = self.device_record(id).expect("known");
        self.sync_now(env, vec![record])
    }

    /// Asks device `to` for its messages from `since` on (§5.5). Returns
    /// the request's ID, which its answer and history name.
    pub fn request_history(&mut self, env: &mut Env, to: &Id, since: u64) -> Result<Id> {
        self.ready_creds()?;
        let from = self.state.device.ok_or(ActionError::Invalid("no device ID"))?;
        if *to == from || !self.state.devices.get(to).is_some_and(|d| !d.removed) {
            return Err(ActionError::Invalid("unknown device"));
        }
        let to_self = [self.self_recipient()?];
        let body = HistoryRequest { to: *to, from, since };
        let (ev, reqs) = self.event_to(env, qxp_protocol::event::self_conversation_id(&self.me()), kind::HISTORY_REQUEST, &body, &to_self)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));
        Ok(ev.message_id)
    }

    /// The user's answer to a waiting request: `bytes` and `files` will be
    /// uploaded. Declined, the request goes.
    pub fn answer_history(&mut self, env: &mut Env, request: &Id, accepted: bool, bytes: u64, files: u64) -> Result<()> {
        self.ready_creds()?;
        let ask = self.state.history_requests.get_mut(request).ok_or(ActionError::Invalid("unknown request"))?;
        ask.accepted = accepted;
        if !accepted {
            self.state.history_requests.remove(request);
        }
        let (bytes, files) = if accepted { (bytes, files) } else { (0, 0) };
        let reqs = self.self_event(env, kind::HISTORY_ANSWER, &HistoryAnswer { bytes, files, request: *request, accepted })?;
        reqs.into_iter().for_each(|r| self.enqueue(r));
        Ok(())
    }

    /// Sends the uploaded history for an accepted request, which then goes.
    pub fn send_history(&mut self, env: &mut Env, request: &Id, parts: Vec<HistoryPart>) -> Result<()> {
        self.ready_creds()?;
        if !self.state.history_requests.get(request).is_some_and(|a| a.accepted) {
            return Err(ActionError::Invalid("no accepted request"));
        }
        let body = HistoryBody { parts, request: *request };
        body.validate()?;
        let reqs = self.self_event(env, kind::HISTORY, &body)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));
        self.state.history_requests.remove(request);
        Ok(())
    }

    pub(crate) fn device_record(&self, id: &Id) -> Option<SyncRecord> {
        let d = self.state.devices.get(id)?;
        Some(SyncRecord::Device(DeviceRecord {
            id: *id,
            name: d.name.clone(),
            r#type: DeviceRecord::TYPE.into(),
            removed: d.removed,
            seen_at: d.seen_at,
            updated_at: d.updated_at,
        }))
    }

    /// After a read: sends this device's record if it has not been sent yet;
    /// drops requests nobody answered in time.
    pub(crate) fn touch_device(&mut self, env: &mut Env) {
        let now = env.now;
        self.state.history_requests.retain(|_, a| now.saturating_sub(a.at) < REQUEST_LIFE);
        let Some(id) = self.state.device else { return };
        let d = self.state.devices.entry(id).or_default();
        if d.seen_at != 0 {
            return;
        }
        d.seen_at = now;
        let record = self.device_record(&id).expect("known");
        let _ = self.sync_now(env, vec![record]);
    }

    /// A device record from another device (§5.2).
    pub(crate) fn on_device_record(&mut self, env: &mut Env, r: DeviceRecord) {
        let now = env.now;
        let known = self.state.devices.contains_key(&r.id);
        let d = self.state.devices.entry(r.id).or_default();
        let at = r.updated_at.min(now);
        let own = self.state.device == Some(r.id);
        // A device's own record about itself wins a tie (§5.2).
        if !known || at > d.updated_at || (own && at == d.updated_at && !r.removed) {
            (d.name, d.removed, d.updated_at) = (r.name, r.removed, at);
        }
        d.seen_at = d.seen_at.max(r.seen_at.min(now));
        // Removed while it still runs: it is not lost. The reply is dated past
        // the removal, even if that is ahead of this device's clock.
        if own && d.removed {
            d.removed = false;
            d.updated_at = d.updated_at.max(r.updated_at.saturating_add(1)).max(now);
            let record = self.device_record(&r.id).expect("known");
            let _ = self.sync_now(env, vec![record]);
        }
    }

    /// The history kinds in the self conversation (§5.5).
    pub(crate) fn on_history(&mut self, ev: &Event, at: u64) {
        match ev.kind.as_str() {
            kind::HISTORY_REQUEST => {
                let Ok(r) = ev.body_as::<HistoryRequest>() else { return };
                if self.state.device != Some(r.to) || r.from == r.to {
                    return;
                }
                self.state.history_requests.insert(ev.message_id, HistoryAsk { from: r.from, since: r.since, at, accepted: false });
                self.effects.push(Effect::HistoryRequest { request: ev.message_id });
            }
            kind::HISTORY_ANSWER => {
                let Ok(a) = ev.body_as::<HistoryAnswer>() else { return };
                self.effects.push(Effect::HistoryAnswer { request: a.request, accepted: a.accepted, bytes: a.bytes, files: a.files });
            }
            kind::HISTORY => {
                let Ok(h) = ev.body_as::<HistoryBody>() else { return };
                if h.validate().is_ok() {
                    self.effects.push(Effect::History { request: h.request, parts: h.parts });
                }
            }
            _ => {}
        }
    }
}

/// The largest history part's plaintext clients make: small, for steady
/// progress.
pub const HISTORY_PART: usize = 8 * 1024 * 1024;

/// History part plaintexts (§5.5) holding `entries` in order, each at most
/// `max` bytes (and below a blob's limit); files in `uploaded` are pointed
/// at `origin`, the sender's relay they were uploaded to again. Fails on an
/// entry too large for a part, or too many parts for one `history` event.
pub fn pack_history(mut entries: Vec<HistoryEntry>, uploaded: &std::collections::HashSet<Id>, origin: &str, max: usize) -> Result<Vec<Vec<u8>>> {
    for e in entries.iter_mut() {
        if let Some(f) = e.body.file.as_mut().filter(|f| uploaded.contains(&f.id)) {
            f.url = origin.to_string();
        }
    }
    let max = max.min(qxp_protocol::blob::MAX_PLAINTEXT) - 16;
    let mut parts = vec![];
    let mut part: Vec<HistoryEntry> = vec![];
    let mut size = 0;
    for e in entries {
        let n = qxp_protocol::cbor::to_vec(&e).len();
        if n > max {
            return Err(ActionError::Invalid("message too large for a history part"));
        }
        if !part.is_empty() && size + n > max {
            parts.push(qxp_protocol::cbor::to_vec(&HistoryFile { messages: std::mem::take(&mut part) }));
            size = 0;
        }
        size += n;
        part.push(e);
    }
    if !part.is_empty() {
        parts.push(qxp_protocol::cbor::to_vec(&HistoryFile { messages: part }));
    }
    if parts.len() > bounds::HISTORY_PARTS {
        return Err(ActionError::Invalid("too many messages for one history"));
    }
    Ok(parts)
}

/// At most `max` bytes, cut at a character boundary.
fn truncate(s: &str, max: usize) -> String {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The packer makes exactly the part in the vectors (§8 `history`).
    #[test]
    fn packs_the_vector_part() {
        let vectors = include_str!("../../../test-vectors.json");
        let at = vectors.find("\"part_plaintext\": \"").expect("in the vectors") + "\"part_plaintext\": \"".len();
        let hex = &vectors[at..at + vectors[at..].find('"').unwrap()];
        let plain: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let entries = HistoryFile::decode(&plain).unwrap().messages;
        assert_eq!(pack_history(entries.clone(), &Default::default(), "https://relay.example", HISTORY_PART).unwrap(), vec![plain]);
        // A small part size splits them, one entry per part.
        let one = qxp_protocol::cbor::to_vec(&entries[0]).len();
        assert_eq!(pack_history(entries, &Default::default(), "https://relay.example", one + 16).unwrap().len(), 2);
    }
}
