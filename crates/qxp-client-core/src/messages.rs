//! A stored message and the two rules that update one: a reaction, edit or
//! delete from an event (§5.4), and another device's history (§5.5). Clients
//! keep their own storage; `apply_change` and `apply_history` are the one
//! copy of the rule (web/src/model.js, the CLI's `persist` and the TUI's
//! `merge_history` call it or its exports).

use crate::{Change, ChangeKind};
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::{HistoryEntry, TextBody};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Id = [u8; 32];

/// A stored message as the clients keep it (§4, §5.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct StoredMessage {
    pub conversation: Id,
    pub sender: ProfileKey,
    pub message_id: Id,
    pub created_at: u64,
    pub text: TextBody,
    #[serde(default)]
    pub edited_at: Option<u64>,
    #[serde(default)]
    pub deleted: bool,
    /// The latest reaction per profile; an empty emoji is a removed one.
    #[serde(default)]
    pub reactions: BTreeMap<ProfileKey, Reaction>,
}

/// One profile's latest reaction to a message.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub emoji: String,
    pub at: u64,
}

/// The body a deleted message keeps: no file, place, GIF or contact, and no
/// text; the reply link stays.
fn deleted_body(t: &TextBody) -> TextBody {
    TextBody { text: String::new(), file: None, forwarded: t.forwarded, reply_to: t.reply_to, location: None, gif: None, contact: None }
}

impl StoredMessage {
    /// A message first seen in another device's history (§5.5).
    pub fn from_entry(e: &HistoryEntry) -> Self {
        let text = if e.deleted { deleted_body(&e.body) } else { e.body.clone() };
        let reactions = e.reactions.iter().map(|r| (r.profile, Reaction { emoji: r.emoji.clone(), at: r.at })).collect();
        StoredMessage {
            conversation: e.conversation_id,
            sender: e.sender,
            message_id: e.message_id,
            created_at: e.created_at,
            text,
            edited_at: e.edited_at,
            deleted: e.deleted,
            reactions,
        }
    }
}

/// Applies a reaction, edit, or delete (§5.4) to its target message. Returns
/// false when it is ignored: another conversation or message; a reaction or
/// edit on a deleted message; an edit or delete not by its sender; or one
/// older than the latest of its kind.
pub fn apply_change(m: &mut StoredMessage, c: &Change) -> bool {
    if c.conversation != m.conversation || c.target != m.message_id {
        return false;
    }
    match &c.kind {
        ChangeKind::React(emoji) => {
            if m.deleted || m.reactions.get(&c.sender).is_some_and(|r| r.at > c.created_at) {
                return false;
            }
            m.reactions.insert(c.sender, Reaction { emoji: emoji.clone(), at: c.created_at });
            true
        }
        ChangeKind::Edit(text) => {
            if m.deleted || c.sender != m.sender || m.edited_at.is_some_and(|at| at > c.created_at) {
                return false;
            }
            m.text.text = text.clone();
            m.edited_at = Some(c.created_at);
            true
        }
        ChangeKind::Delete => {
            if m.deleted || c.sender != m.sender {
                return false;
            }
            m.text = deleted_body(&m.text);
            m.deleted = true;
            m.reactions.clear();
            true
        }
    }
}

/// Merges another device's history entry (§5.5) into a stored message: a
/// delete wins, else a newer edit, and newer reactions per profile. Returns
/// whether anything changed.
pub fn apply_history(m: &mut StoredMessage, e: &HistoryEntry) -> bool {
    if e.conversation_id != m.conversation || e.sender != m.sender || e.message_id != m.message_id || m.deleted {
        return false;
    }
    if e.deleted {
        m.text = deleted_body(&m.text);
        m.deleted = true;
        m.reactions.clear();
        return true;
    }
    let mut changed = false;
    if e.edited_at.is_some_and(|at| m.edited_at.is_none_or(|cur| at > cur)) {
        m.text = e.body.clone();
        m.edited_at = e.edited_at;
        changed = true;
    }
    for r in &e.reactions {
        if m.reactions.get(&r.profile).is_none_or(|cur| r.at > cur.at) {
            m.reactions.insert(r.profile, Reaction { emoji: r.emoji.clone(), at: r.at });
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use qxp_protocol::types::HistoryReaction;

    fn body(text: &str) -> TextBody {
        TextBody { text: text.into(), file: None, reply_to: None, forwarded: false, location: None, gif: None, contact: None }
    }

    fn stored() -> StoredMessage {
        StoredMessage {
            conversation: [1; 32],
            sender: [2; 32],
            message_id: [3; 32],
            created_at: 10,
            text: body("hi"),
            edited_at: None,
            deleted: false,
            reactions: BTreeMap::new(),
        }
    }

    fn change(kind: ChangeKind, sender: u8, at: u64) -> Change {
        Change { conversation: [1; 32], sender: [sender; 32], target: [3; 32], created_at: at, kind }
    }

    #[test]
    fn a_change_updates_its_target() {
        let mut m = stored();
        assert!(apply_change(&mut m, &change(ChangeKind::Edit("new".into()), 2, 20)));
        assert_eq!((m.text.text.as_str(), m.edited_at), ("new", Some(20)));
        // An older edit is ignored; another sender's too.
        assert!(!apply_change(&mut m, &change(ChangeKind::Edit("older".into()), 2, 15)));
        assert!(!apply_change(&mut m, &change(ChangeKind::Edit("theirs".into()), 4, 30)));
        assert!(apply_change(&mut m, &change(ChangeKind::React("👍".into()), 4, 40)));
        assert_eq!(m.reactions[&[4; 32]].emoji, "👍");
        // A delete drops the text and the reactions, and ends changes.
        assert!(apply_change(&mut m, &change(ChangeKind::Delete, 2, 50)));
        assert!(m.deleted && m.text.text.is_empty() && m.reactions.is_empty());
        assert!(!apply_change(&mut m, &change(ChangeKind::React("👎".into()), 4, 60)));
    }

    #[test]
    fn history_takes_the_newer_edit_and_delete() {
        let mut m = stored();
        let entry = |text: &str, edited_at: Option<u64>, deleted: bool| HistoryEntry {
            body: body(text),
            sender: [2; 32],
            deleted,
            edited_at,
            reactions: vec![HistoryReaction { at: 30, emoji: "👍".into(), profile: [5; 32] }],
            created_at: 10,
            message_id: [3; 32],
            received_at: 99,
            conversation_id: [1; 32],
        };
        assert!(apply_history(&mut m, &entry("newer", Some(20), false)));
        assert_eq!((m.text.text.as_str(), m.edited_at), ("newer", Some(20)));
        assert!(!apply_history(&mut m, &entry("older", Some(15), false)));
        assert!(apply_history(&mut m, &entry("gone", None, true)));
        assert!(m.deleted && m.text.text.is_empty());
        // A stored deleted message takes nothing more.
        assert!(!apply_history(&mut m, &entry("again", Some(90), false)));
    }
}
