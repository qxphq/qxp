//! Desktop notifications: queued while events
//! are applied, then sent together, grouped past `GROUP_NOTES`.

use super::{App, View};
use crate::store;
use qxp_client_core::state::Id;
use qxp_protocol::keys::ProfileKey;
use std::io::Write;

/// More notifications than this at once are sent as one.
pub(super) const GROUP_NOTES: usize = 5;

/// The notifications' icon, from the freedesktop icon names.
pub(super) const NOTE_ICON: &str = "mail-message-new";

/// Notifications to send: as they are, or more than `GROUP_NOTES` as one
/// that counts them and shows the first three.
pub(super) fn group_notes(notes: Vec<(String, String)>) -> Vec<(String, String)> {
    if notes.len() <= GROUP_NOTES {
        return notes;
    }
    let mut body: Vec<String> = notes.iter().take(3).map(|(t, b)| format!("{t}: {b}")).collect();
    body.push("…".into());
    vec![(format!("{} new messages", notes.len()), body.join("\n"))]
}

impl App {
    pub(super) fn notify_message(&mut self, conv: &Id, sender: &ProfileKey, text: &str) {
        let Some(chat) = self.chat_by_id(conv) else { return };
        if chat.muted || (self.focused && self.view == View::Chat(*conv)) {
            return;
        }
        let title = match chat.kind {
            store::Kind::Group(_) => format!("{} · {}", qxp_cli::escape(&self.p().peer_name(sender)), qxp_cli::escape(&chat.name)),
            store::Kind::Direct(_) => qxp_cli::escape(&chat.name),
        };
        self.notify(&title, text);
    }

    /// Queues a notification; `flush_notes` sends what came in together.
    pub(super) fn notify(&mut self, title: &str, body: &str) {
        self.notes.push((title.to_string(), body.to_string()));
    }

    /// Sends the queued notifications: each one, or
    /// past `GROUP_NOTES` (catching up after a while away) one that counts
    /// them and shows the first few. A bell marks the window (tmux too),
    /// even without notifications.
    pub(super) fn flush_notes(&mut self) {
        let notes = std::mem::take(&mut self.notes);
        if notes.is_empty() {
            return;
        }
        print!("\x07");
        let _ = std::io::stdout().flush();
        match self.notifies() {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => return self.error(e),
        }
        let notes = group_notes(notes);
        // D-Bus round trips stay off the UI thread.
        std::thread::spawn(move || {
            for (title, body) in notes {
                let _ = notify_rust::Notification::new().appname("qxp").icon(NOTE_ICON).summary(&title).body(&body).show();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_notifications_at_once_are_one() {
        let notes = |n: usize| (0..n).map(|i| ("Alice".to_string(), format!("m{i}"))).collect::<Vec<_>>();
        assert_eq!(group_notes(notes(5)), notes(5));
        assert_eq!(group_notes(notes(7)), vec![("7 new messages".to_string(), "Alice: m0\nAlice: m1\nAlice: m2\n…".to_string())]);
    }
}
