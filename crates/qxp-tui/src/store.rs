//! What the TUI reads and writes beyond the shared adapter (`qxp_cli::App`):
//! the chat list, a chat's messages, what is read, and history to and from
//! another device (§5.5). Formats shared with other clients are the core's
//! (`qxp_client_core::settings`, `pack_history`).
//!
//! Invariants: a message counts as unread while it is from someone else,
//! not deleted, and not `reported`; reading it here or on another device of
//! the profile (an own read receipt) sets `reported`.

use qxp_cli::rusqlite::params;
use qxp_cli::{App, Res, Row, err, now_ms};
use qxp_client_core::settings;
use qxp_client_core::state::Id;
use qxp_protocol::cbor;
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::{GroupStatus, HistoryEntry, HistoryReaction};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Direct(ProfileKey),
    Group(GroupStatus),
}

#[derive(Clone, Debug)]
pub struct Chat {
    pub id: Id,
    pub kind: Kind,
    pub name: String,
    pub last: Option<Row>,
    pub unread: usize,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    /// Blocked contact, a contact whose handshake is not done, or a left group.
    pub inactive: bool,
}

/// Every chat: contacts not removed and groups, pinned first, then by
/// latest activity, then by name.
pub fn chats(app: &App) -> Res<Vec<Chat>> {
    let me = app.core.profile_key();
    let s = app.core.state();
    let now = now_ms();
    let listed = |key, id: &Id| app.core.chat_listed(key, id, now);
    let mut out = vec![];
    let mut add = |id: Id, kind: Kind, name: String, inactive: bool| -> Res<()> {
        out.push(Chat {
            last: app.rows("WHERE conversation = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1", [&id[..]])?.pop(),
            unread: unread(app, &id)?,
            pinned: listed(settings::PINNED, &id),
            muted: listed(settings::MUTED, &id),
            archived: listed(settings::ARCHIVED, &id),
            id,
            kind,
            name,
            inactive,
        });
        Ok(())
    };
    for (k, p) in s.peers.iter().filter(|(_, p)| !p.removed) {
        add(dm_conversation_id(&me, k), Kind::Direct(*k), app.peer_name(k), p.blocked || p.send_token.is_none())?;
    }
    for (id, g) in &s.groups {
        let name = g.state.name.clone().unwrap_or_else(|| "Group".into());
        add(*id, Kind::Group(g.status), name, g.status == GroupStatus::Left)?;
    }
    out.sort_by(|a, b| {
        let at = |c: &Chat| c.last.as_ref().map_or(0, |r| r.created_at);
        b.pinned.cmp(&a.pinned).then(at(b).cmp(&at(a))).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

pub fn unread(app: &App, conv: &Id) -> Res<usize> {
    let me = app.core.profile_key();
    app.db
        .query_row("SELECT count(*) FROM messages WHERE conversation = ?1 AND sender != ?2 AND reported = 0 AND deleted = 0", params![conv, me], |r| {
            r.get::<_, i64>(0)
        })
        .map(|n| n as usize)
        .map_err(err)
}

/// The last `limit` messages of a conversation, oldest first.
pub fn chat_rows(app: &App, conv: &Id, limit: usize) -> Res<Vec<Row>> {
    let mut rows = app.rows("WHERE conversation = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2", params![conv, limit as i64])?;
    rows.reverse();
    Ok(rows)
}

/// Marks a conversation read up to `at` (an own read receipt from another
/// device, §5.4).
pub fn read_up_to(app: &App, conv: &Id, at: u64) -> Res<()> {
    app.db.execute("UPDATE messages SET reported = 1 WHERE conversation = ?1 AND created_at <= ?2", params![conv, at as i64]).map_err(err)?;
    Ok(())
}

// --- history (§5.5) -----------------------------------------------------------

/// Stores history from another device: messages not held yet, as read,
/// with their reactions. Returns how many were new.
pub fn merge_history(app: &mut App, entries: Vec<HistoryEntry>) -> Res<usize> {
    let tx = app.db.transaction().map_err(err)?;
    let mut added = 0;
    for e in entries {
        let text = if e.deleted { String::new() } else { e.body.text.clone() };
        added += tx
            .execute(
                "INSERT OR IGNORE INTO messages (sender, message_id, conversation, created_at, text, reply_to, file, body, edited_at, deleted, reported)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1)",
                params![
                    e.sender,
                    e.message_id,
                    e.conversation_id,
                    e.created_at as i64,
                    text,
                    e.body.reply_to.map(|r| r.to_vec()),
                    e.body.file.as_ref().map(cbor::to_vec),
                    cbor::to_vec(&e.body),
                    e.edited_at.map(|t| t as i64),
                    e.deleted
                ],
            )
            .map_err(err)?;
        for r in &e.reactions {
            tx.execute(
                "INSERT INTO reactions VALUES (?1, ?2, ?3, ?4) ON CONFLICT (message_id, sender) DO UPDATE SET emoji = excluded.emoji, created_at = excluded.created_at WHERE excluded.created_at > reactions.created_at",
                params![e.message_id, r.profile, r.emoji, r.at as i64],
            )
            .map_err(err)?;
        }
    }
    tx.commit().map_err(err)?;
    Ok(added)
}

/// Every stored message from `since` on, oldest first, as history entries.
pub fn history_entries(app: &App, since: u64) -> Res<Vec<HistoryEntry>> {
    let rows = app.rows("WHERE created_at >= ?1 ORDER BY created_at, rowid", [since as i64])?;
    let mut out = vec![];
    for r in rows {
        let edited_at: Option<i64> = app
            .db
            .query_row("SELECT edited_at FROM messages WHERE sender = ?1 AND message_id = ?2", params![r.sender, r.message_id], |x| x.get(0))
            .map_err(err)?;
        let mut stmt = app.db.prepare("SELECT emoji, sender, created_at FROM reactions WHERE message_id = ?1 AND emoji != ''").map_err(err)?;
        let reactions = stmt
            .query_map([&r.message_id[..]], |x| Ok((x.get::<_, String>(0)?, x.get::<_, Vec<u8>>(1)?, x.get::<_, i64>(2)?)))
            .map_err(err)?
            .filter_map(|x| x.ok().and_then(|(emoji, k, at)| Some(HistoryReaction { at: at as u64, emoji, profile: k.try_into().ok()? })))
            .collect();
        let mut body = r.body;
        if r.deleted {
            body = qxp_protocol::types::TextBody {
                text: String::new(),
                file: None,
                reply_to: body.reply_to,
                forwarded: false,
                location: None,
                gif: None,
                contact: None,
            };
        }
        let e = HistoryEntry {
            body,
            sender: r.sender,
            deleted: r.deleted,
            edited_at: edited_at.map(|t| t as u64),
            reactions,
            created_at: r.created_at,
            message_id: r.message_id,
            received_at: r.created_at,
            conversation_id: r.conversation,
        };
        // One that no longer passes the checks (an old row) is left out.
        if e.validate().is_ok() {
            out.push(e);
        }
    }
    Ok(out)
}
