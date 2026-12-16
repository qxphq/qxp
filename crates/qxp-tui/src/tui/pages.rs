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
}

pub enum Entry {
    Header(String),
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
            out.push(item(r.hello.name.clone().unwrap_or_else(|| "Someone".into()), qxp_cli::short(k), "Enter: answer", Target::Request(*k)));
        }
    }
    let pending: Vec<_> = s.groups.iter().filter(|(_, g)| g.status == GroupStatus::Pending).collect();
    if !pending.is_empty() {
        out.push(Entry::Blank);
        out.push(Entry::Header("Group invitations".into()));
        for (id, g) in pending {
            let from = p.peer_name(&g.state.owner);
            out.push(item(g.state.name.clone().unwrap_or_else(|| "Group".into()), format!("from {from}"), "Enter: answer", Target::GroupInvite(*id)));
        }
    }
    out.push(Entry::Blank);
    out.push(Entry::Header("Contacts".into()));
    let mut peers: Vec<_> = s.peers.iter().filter(|(_, p)| !p.removed).collect();
    peers.sort_by_key(|(k, _)| p.peer_name(k).to_lowercase());
    if peers.is_empty() {
        out.push(Entry::Header(String::new()));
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
        let note = match (note, super::last_seen(app.seen.get(k))) {
            ("", seen) => seen,
            (n, _) => n.to_string(),
        };
        out.push(item(p.peer_name(k), qxp_cli::short(k), note, Target::Contact(*k)));
    }
    out
}

fn settings(app: &App) -> Vec<Entry> {
    let p = app.p();
    let s = p.core.state();
    let none = || "-".to_string();
    let mut out = vec![
        Entry::Header("Profile".into()),
        item("Name", s.me.name.clone().unwrap_or_else(none), "", Target::Name),
        item("Bio", s.me.bio.clone().map(|b| b.replace('\n', " ")).unwrap_or_else(none), "", Target::Bio),
        item("Profile key", qxp_protocol::b64::encode(&p.core.profile_key()), "Enter: copy", Target::Key),
        Entry::Blank,
        Entry::Header("Account".into()),
        item("Relay", s.relay.as_ref().map_or_else(none, |r| r.origin.clone()), "Enter: move to another relay", Target::Relay),
        item("Share when I'm online", if app.shares_presence() { "on" } else { "off" }, "all devices", Target::Presence),
        item("Recovery phrase", "", "Enter: show", Target::Phrase),
    ];
    if s.mailbox_gone {
        out.push(Entry::Header("The relay deleted this mailbox for inactivity".into()));
    }
    out.push(Entry::Blank);
    out.push(Entry::Header("Devices".into()));
    for (id, d) in s.devices.iter().filter(|(_, d)| !d.removed) {
        let this = s.device == Some(*id);
        let name = d.name.clone().unwrap_or_else(|| "Unnamed device".into());
        let note = if this {
            "this device".into()
        } else if d.seen_at > 0 {
            format!("seen {}", super::when(d.seen_at))
        } else {
            String::new()
        };
        out.push(item(name, "", note, Target::Device(*id)));
    }
    if !s.history_requests.is_empty() {
        out.push(Entry::Blank);
        out.push(Entry::Header("Requests for this device's messages".into()));
        for (id, a) in &s.history_requests {
            let from = s.devices.get(&a.from).and_then(|d| d.name.clone()).unwrap_or_else(|| "A device".into());
            out.push(item(
                from,
                if a.since == 0 { "all messages".into() } else { format!("since {}", super::when(a.since)) },
                "Enter: answer",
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
