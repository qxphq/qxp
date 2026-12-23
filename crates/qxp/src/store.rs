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
        let body = cbor::to_vec(&e.body);
        let file = e.body.file.as_ref().map(cbor::to_vec);
        added += tx
            .execute(
                "INSERT OR IGNORE INTO messages (sender, message_id, conversation, created_at, text, reply_to, file, body, edited_at, deleted, reported, received_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11)",
                params![
                    e.sender,
                    e.message_id,
                    e.conversation_id,
                    e.created_at as i64,
                    text,
                    e.body.reply_to.map(|r| r.to_vec()),
                    file,
                    body,
                    e.edited_at.map(|t| t as i64),
                    e.deleted,
                    e.received_at as i64
                ],
            )
            .map_err(err)?;
        // §5.5: a newer edit or a delete replaces the stored copy.
        let at = e.edited_at.map(|t| t as i64);
        tx.execute(
            "UPDATE messages SET
               deleted = CASE WHEN ?1 THEN 1 ELSE deleted END,
               text = CASE WHEN ?1 THEN '' WHEN ?2 IS NOT NULL AND (edited_at IS NULL OR edited_at < ?2) THEN ?3 ELSE text END,
               edited_at = CASE WHEN ?2 IS NOT NULL AND (edited_at IS NULL OR edited_at < ?2) THEN ?2 ELSE edited_at END,
               body = CASE WHEN ?1 OR (?2 IS NOT NULL AND (edited_at IS NULL OR edited_at < ?2)) THEN ?4 ELSE body END,
               file = CASE WHEN ?1 THEN NULL WHEN ?2 IS NOT NULL AND (edited_at IS NULL OR edited_at < ?2) THEN ?5 ELSE file END
             WHERE message_id = ?6 AND sender = ?7",
            params![e.deleted, at, text, body, file, e.message_id, e.sender],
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
pub fn history_entries(app: &App, since: u64) -> Res<(Vec<HistoryEntry>, usize)> {
    let rows = app.rows("WHERE created_at >= ?1 ORDER BY created_at, rowid", [since as i64])?;
    let (mut out, mut dropped) = (vec![], 0usize);
    for r in rows {
        let (edited_at, received_at): (Option<i64>, i64) = app
            .db
            .query_row("SELECT edited_at, received_at FROM messages WHERE sender = ?1 AND message_id = ?2", params![r.sender, r.message_id], |x| {
                Ok((x.get(0)?, x.get(1)?))
            })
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
            received_at: if received_at > 0 { received_at as u64 } else { r.created_at },
            conversation_id: r.conversation,
        };
        // One that no longer passes the checks (an old row) is left out.
        if e.validate().is_ok() {
            out.push(e);
        } else {
            dropped += 1;
        }
    }
    Ok((out, dropped))
}

// --- this device's own settings and keeps -------------------------------------

/// Tables only the TUI uses: its settings (`prefs`, which override the
/// config file), and transcripts of voice messages made here.
pub fn init(app: &App) -> Res<()> {
    app.db
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS prefs (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS transcripts (file BLOB PRIMARY KEY, text TEXT NOT NULL);",
        )
        .map_err(err)
}

pub fn pref(app: &App, key: &str) -> Option<String> {
    app.db.query_row("SELECT value FROM prefs WHERE key = ?1", [key], |r| r.get(0)).ok()
}

/// Sets a setting of this device; none removes it.
pub fn set_pref(app: &App, key: &str, value: Option<&str>) -> Res<()> {
    match value {
        Some(v) => app.db.execute("INSERT OR REPLACE INTO prefs VALUES (?1, ?2)", [key, v]),
        None => app.db.execute("DELETE FROM prefs WHERE key = ?1", [key]),
    }
    .map_err(err)?;
    Ok(())
}

pub fn transcript(app: &App, file: &Id) -> Option<String> {
    app.db.query_row("SELECT text FROM transcripts WHERE file = ?1", [&file[..]], |r| r.get(0)).ok()
}

pub fn set_transcript(app: &App, file: &Id, text: &str) -> Res<()> {
    app.db.execute("INSERT OR REPLACE INTO transcripts VALUES (?1, ?2)", params![&file[..], text]).map_err(err)?;
    Ok(())
}

/// Saves contacts' presence so "last seen" survives a restart.
pub fn save_seen(app: &App, seen: &std::collections::HashMap<ProfileKey, (bool, u64)>) -> Res<()> {
    let v: Vec<(String, bool, u64)> = seen.iter().map(|(k, (on, at))| (qxp_protocol::b64::encode(k), *on, *at)).collect();
    set_pref(app, "seen", Some(&serde_json::to_string(&v).map_err(err)?))
}

pub fn load_seen(app: &App) -> std::collections::HashMap<ProfileKey, (bool, u64)> {
    let Some(text) = pref(app, "seen") else { return Default::default() };
    let Ok(v) = serde_json::from_str::<Vec<(String, bool, u64)>>(&text) else { return Default::default() };
    v.into_iter().filter_map(|(k, on, at)| Some((qxp_protocol::b64::decode32(&k)?.try_into().ok()?, (on, at)))).collect()
}

pub fn delete_transcript(app: &App, file: &Id) -> Res<()> {
    app.db.execute("DELETE FROM transcripts WHERE file = ?1", [&file[..]]).map_err(err)?;
    Ok(())
}

/// How many messages reached this profile before `before` (Unix ms).
pub fn count_older(app: &App, before: u64) -> Res<usize> {
    app.db.query_row("SELECT count(*) FROM messages WHERE received_at < ?1", [before as i64], |r| r.get::<_, i64>(0)).map(|n| n as usize).map_err(err)
}

/// Deletes messages that reached this profile before `before`, on this
/// device only, with their reactions and transcripts.
pub fn delete_older(app: &mut App, before: u64) -> Res<usize> {
    let files: Vec<Id> = app.rows("WHERE received_at < ?1", [before as i64])?.into_iter().filter_map(|r| r.body.file.map(|f| f.id)).collect();
    let tx = app.db.transaction().map_err(err)?;
    let n = tx.execute("DELETE FROM messages WHERE received_at < ?1", [before as i64]).map_err(err)?;
    if n > 0 {
        tx.execute("DELETE FROM reactions WHERE message_id NOT IN (SELECT message_id FROM messages)", []).map_err(err)?;
    }
    for f in files {
        tx.execute("DELETE FROM transcripts WHERE file = ?1", [&f[..]]).map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(n)
}

/// Every chat's messages as plain text, for reading or keeping.
pub fn export_text(app: &App, chats: &[Chat]) -> Res<String> {
    let me = app.core.profile_key();
    let mut out = String::new();
    for c in chats {
        let rows = app.rows("WHERE conversation = ?1 ORDER BY created_at, rowid", [&c.id[..]])?;
        if rows.is_empty() {
            continue;
        }
        out.push_str(&format!("# {}\n\n", c.name));
        for r in rows {
            let at = chrono::DateTime::from_timestamp_millis(r.created_at as i64)
                .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            let who = if r.sender == me { "You".into() } else { app.peer_name(&r.sender) };
            let mut text = if r.deleted { "(deleted)".to_string() } else { r.body.text.replace('\n', "\n    ") };
            if let Some(f) = r.body.file.as_ref().filter(|_| !r.deleted) {
                text = format!("[file: {}] {text}", f.name.as_deref().unwrap_or(&f.r#type));
            }
            if r.edited && !r.deleted {
                text.push_str(" (edited)");
            }
            out.push_str(&format!("{at}  {who}: {}\n", text.trim_end()));
        }
        out.push('\n');
    }
    Ok(out)
}
