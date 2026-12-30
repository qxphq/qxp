//! The rows of the pages that are lists of things: setup, People, and
//! Settings. Built from the core's state on every frame and key, so they
//! never go stale; `draw` shows them and `actions` acts on their targets.
//!
//! Invariant: only `Entry::Item` rows are selectable.

use super::{App, View};
use qxp_client_core::state::Id;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::GroupStatus;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Restore,
    Create,
    Invite,
    AcceptInvite,
    NewGroup,
    Request(ProfileKey),
    GroupInvite(Id),
    Contact(ProfileKey),
    Name,
    Bio,
    Key,
    Relay,
    Presence,
    Phrase,
    Device(Id),
    HistoryAsk(Id),
    Photo,
    Notify,
    Receipts,
    Keep,
    Export,
    Backup,
    RestoreBackup,
    SttUrl,
    SttKey,
    SttModel,
    Away,
}

pub enum Entry {
    Header(String),
    /// A dim line, such as "None yet."
    Note(&'static str),
    Blank,
    /// A selectable row: label, value, and a dim note after it.
    Item {
        label: String,
        value: String,
        note: String,
        target: Target,
    },
}

fn item(label: impl Into<String>, value: impl Into<String>, note: impl Into<String>, target: Target) -> Entry {
    Entry::Item { label: label.into(), value: value.into(), note: note.into(), target }
}

pub fn entries(app: &App) -> Vec<Entry> {
    match app.view {
        View::Setup => setup(),
        View::People => people(app),
        View::Settings => settings(app),
        View::Chat(_) => vec![],
    }
}

fn setup() -> Vec<Entry> {
    vec![
        Entry::Header("Welcome to qxp".into()),
        Entry::Blank,
        item("Restore", "", "with the recovery phrase of a profile you have", Target::Restore),
        item("New profile", "", "with an invitation or a provisioning record", Target::Create),
    ]
}

fn people(app: &App) -> Vec<Entry> {
    let p = app.p();
    let s = p.core.state();
    let mut out = vec![
        item("Invite someone", "", "an invitation to send to one person", Target::Invite),
        item("Add from invitation", "", "paste one you were sent", Target::AcceptInvite),
        item("New group", "", "", Target::NewGroup),
    ];
    if !s.requests.is_empty() {
        out.push(Entry::Blank);
        out.push(Entry::Header("Contact requests".into()));
        for (k, r) in &s.requests {
            out.push(item(qxp_cli::escape(r.hello.name.as_deref().unwrap_or("Someone")), qxp_cli::short(k), "asks to be a contact", Target::Request(*k)));
        }
    }
    let pending: Vec<_> = s.groups.iter().filter(|(_, g)| g.status == GroupStatus::Pending).collect();
    if !pending.is_empty() {
        out.push(Entry::Blank);
        out.push(Entry::Header("Group invitations".into()));
        for (id, g) in pending {
            let from = qxp_cli::escape(&p.peer_name(&g.state.owner));
            out.push(item(qxp_cli::escape(g.state.name.as_deref().unwrap_or("Group")), format!("from {from}"), "", Target::GroupInvite(*id)));
        }
    }
    out.push(Entry::Blank);
    out.push(Entry::Header("Contacts".into()));
    let mut peers: Vec<_> = s.peers.iter().filter(|(_, p)| !p.removed).collect();
    peers.sort_by_key(|(k, _)| p.peer_name(k).to_lowercase());
    if peers.is_empty() {
        out.push(Entry::Note("None yet."));
    }
    for (k, peer) in peers {
        let note = if peer.blocked {
            "blocked"
        } else if peer.gone {
            "deleted account"
        } else if peer.send_token.is_none() {
            "waiting for them to accept"
        } else {
            ""
        };
        let mut note = match (note, super::presence::last_seen(app.seen.get(k))) {
            ("", seen) => seen,
            (n, _) => n.to_string(),
        };
        if let Some(bio) = &peer.bio {
            note = [note, qxp_cli::escape(&bio.replace('\n', " "))].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        }
        out.push(item(qxp_cli::escape(&p.peer_name(k)), qxp_cli::short(k), note, Target::Contact(*k)));
    }
    out
}

/// How long this device keeps messages: label and ms (0 for good).
pub const KEEPS: &[(&str, u64)] = &[("Forever", 0), ("1 day", DAY), ("1 week", 7 * DAY), ("1 month", 30 * DAY), ("3 months", 90 * DAY)];
/// How long the relay waits before deleting an unused account (§2.5).
pub const AWAY: &[(&str, u64)] = &[("1 month", 30 * DAY), ("3 months", 90 * DAY), ("6 months", 180 * DAY), ("12 months", 365 * DAY)];
const DAY: u64 = 86_400_000;

fn label(list: &[(&'static str, u64)], ms: u64) -> String {
    list.iter().find(|(_, v)| *v == ms).map_or_else(|| format!("{} days", ms / DAY), |(l, _)| l.to_string())
}

fn settings(app: &App) -> Vec<Entry> {
    let p = app.p();
    let s = p.core.state();
    let none = || "-".to_string();
    let on = |b: bool| if b { "on" } else { "off" };
    // Display only: a failed read shows as unset or off; the action that
    // changes a setting reports the error.
    let pref = |key: &str| app.pref(key).ok().flatten();
    let stt_key = pref(super::prefs::PREF_STT_KEY).map(|k| "•".repeat(k.chars().count().min(12)));
    let mut out = vec![
        Entry::Header("Profile".into()),
        item("Name", s.me.name.as_deref().map(qxp_cli::escape).unwrap_or_else(none), "", Target::Name),
        item("Bio", s.me.bio.as_deref().map(|b| qxp_cli::escape(&b.replace('\n', " "))).unwrap_or_else(none), "", Target::Bio),
        item("Photo", if s.me.avatar.is_some() { "set" } else { "-" }, "a picture file; contacts see it", Target::Photo),
        item("Profile key", qxp_protocol::b64::encode(&p.core.profile_key()), "Enter: copy", Target::Key),
        Entry::Blank,
        Entry::Header("Notifications and privacy".into()),
        item("Notifications", on(app.notifies().unwrap_or_default()), "this device", Target::Notify),
        item("Receipts and typing", on(app.receipts().unwrap_or_default()), "this device: send read receipts and typing", Target::Receipts),
        item("Share when I'm online", on(app.shares_presence()), "all devices", Target::Presence),
        Entry::Blank,
        Entry::Header("Chats and storage".into()),
        item("Keep messages", label(KEEPS, app.keep_ms().unwrap_or_default()), "on this device", Target::Keep),
        item("Export all chats", "", "as text, to the download folder", Target::Export),
        item("Back up", "", "all messages and files, encrypted with a passphrase, to a .qxp-backup", Target::Backup),
        item("Restore a backup", "", "an encrypted .qxp-backup from any qxp app", Target::RestoreBackup),
        Entry::Blank,
        Entry::Header("Transcription".into()),
        item(
            "Server address",
            pref(super::prefs::PREF_STT_URL).unwrap_or_else(none),
            "OpenAI-compatible speech to text; voice messages go to it",
            Target::SttUrl,
        ),
        item("API key", stt_key.unwrap_or_else(none), "optional", Target::SttKey),
        item("Model", pref(super::prefs::PREF_STT_MODEL).unwrap_or_else(none), "Enter: load the server's models", Target::SttModel),
        Entry::Blank,
        Entry::Header("Account".into()),
        item("Relay", s.relay.as_ref().map_or_else(none, |r| r.origin.clone()), "Enter: move to another relay", Target::Relay),
        item(
            "Delete if away for",
            s.expiry.as_ref().map_or_else(|| "…".into(), |e| label(AWAY, e.inactive_after)),
            "the relay deletes the account after this long unused",
            Target::Away,
        ),
        item("Recovery phrase", "", "Enter: show", Target::Phrase),
    ];
    if s.mailbox_gone {
        out.push(Entry::Header("The relay deleted this mailbox for inactivity".into()));
    }
    out.push(Entry::Blank);
    out.push(Entry::Header("Devices".into()));
    for (id, d) in s.devices.iter().filter(|(_, d)| !d.removed) {
        let this = s.device == Some(*id);
        let name = qxp_cli::escape(d.name.as_deref().unwrap_or("Unnamed device"));
        let note = if this {
            "this device".into()
        } else if d.seen_at > 0 {
            format!("seen {}", super::text::when(d.seen_at))
        } else {
            String::new()
        };
        out.push(item(name, "", note, Target::Device(*id)));
    }
    if !s.history_requests.is_empty() {
        out.push(Entry::Blank);
        out.push(Entry::Header("Requests for this device's messages".into()));
        for (id, a) in &s.history_requests {
            let from = qxp_cli::escape(s.devices.get(&a.from).and_then(|d| d.name.as_deref()).unwrap_or("A device"));
            out.push(item(
                from,
                if a.since == 0 { "all messages".into() } else { format!("since {}", super::text::when(a.since)) },
                "",
                Target::HistoryAsk(*id),
            ));
        }
    }
    out
}

/// Indices of the selectable rows.
pub fn selectable(entries: &[Entry]) -> Vec<usize> {
    entries.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Item { .. })).map(|(i, _)| i).collect()
}

/// The selected row's target.
pub fn target(app: &App) -> Option<Target> {
    let entries = entries(app);
    let sel = selectable(&entries);
    let i = *sel.get(app.page_sel.min(sel.len().saturating_sub(1)))?;
    match &entries[i] {
        Entry::Item { target, .. } => Some(*target),
        _ => None,
    }
}
