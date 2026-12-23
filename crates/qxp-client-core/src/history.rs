//! Message history (§5.5): the requests waiting for the user, the parts an
//! adapter packs and unpacks, and the merge rule. The adapter uploads,
//! fetches, and re-uploads the files; `sync.rs` owns the §5.2 records.

use crate::state::{HistoryAsk, Id};
use crate::{ActionError, Core, Effect, Env, Result};
use qxp_protocol::bounds;
use qxp_protocol::event::{Event, kind};
use qxp_protocol::types::{DAY_MS, HistoryAnswer, HistoryBody, HistoryEntry, HistoryFile, HistoryPart, HistoryRequest};

const DAY: u64 = DAY_MS;
/// A history request waits this long for the user (§5.5).
pub(crate) const REQUEST_LIFE: u64 = 7 * DAY;

impl Core {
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
pub(crate) fn truncate(s: &str, max: usize) -> String {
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
