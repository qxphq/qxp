//! Online status and typing (§5.4): sending ours, showing contacts'.

use super::App;
use super::text::when;
use qxp_cli::{Res, err};
use qxp_client_core::state::Id;
use std::time::{Duration, Instant};

/// How long "typing" shows after the last typing event (§5.4).
pub(super) const TYPING: Duration = Duration::from_secs(6);

/// How often this device tells others it is typing.
pub(super) const TYPING_EVERY: Duration = Duration::from_secs(4);

/// Online while used this recently (§5.4).
pub(super) const ACTIVE: Duration = Duration::from_secs(60);

/// How often an online heartbeat goes (§5.4).
pub(super) const HEARTBEAT: Duration = Duration::from_secs(30);

/// A contact's heartbeat says online this long (§5.4).
pub(super) const ONLINE_FOR: u64 = 60_000;

/// A contact's presence (§5.4): online while their newest heartbeat is
/// under a minute old, else when last seen.
pub fn last_seen(seen: Option<&(bool, u64)>) -> String {
    match seen {
        Some((true, at)) if qxp_cli::now_ms().saturating_sub(*at) < ONLINE_FOR => "online".into(),
        Some((_, at)) => format!("last seen {}", when(*at)),
        None => String::new(),
    }
}

impl App {
    /// Online status (§5.4), as the web client's for a visible tab: online
    /// while the terminal has the focus and the user used it within
    /// `ACTIVE`, with a heartbeat every `HEARTBEAT`; offline when that ends.
    pub(super) fn presence(&mut self) -> Res<()> {
        let here = self.focused && self.active.elapsed() < ACTIVE && self.shares_presence();
        match (here, self.online) {
            (true, Some(at)) if at.elapsed() < HEARTBEAT => {}
            (true, _) => {
                self.online = Some(Instant::now());
                self.step(|c, env| c.presence(env, true))?.map_err(err)?;
            }
            (false, Some(_)) => {
                self.online = None;
                self.step(|c, env| c.presence(env, false))?.map_err(err)?;
            }
            (false, None) => {}
        }
        Ok(())
    }

    pub fn shares_presence(&self) -> bool {
        self.p.as_ref().is_some_and(|p| p.core.state().relay.as_ref().is_some_and(|r| r.ready) && p.core.shares_presence())
    }

    /// Tells the chat's others this device is typing, at most every few seconds.
    pub fn typing(&mut self, conv: Id) {
        let receipts = match self.receipts() {
            Ok(v) => v,
            Err(e) => return self.error(e),
        };
        if !receipts || self.typing_sent.is_some_and(|(c, at)| c == conv && at.elapsed() < TYPING_EVERY) {
            return;
        }
        self.typing_sent = Some((conv, Instant::now()));
        let _ = self.step(|c, env| c.typing(env, conv));
    }

    /// The chat's typing line (§5.4), for under its last message, worded
    /// as the web client's typing bubble; none when nobody is typing.
    pub(super) fn typing_line(&self, conv: Id, group: bool) -> Option<String> {
        let p = self.p();
        let mut names: Vec<String> =
            self.typing.iter().filter(|((c, _), at)| *c == conv && at.elapsed() < TYPING).map(|((_, k), _)| qxp_cli::escape(&p.peer_name(k))).collect();
        names.sort();
        Some(match names.len() {
            0 => return None,
            _ if !group => "typing…".into(),
            1 => format!("{} is typing…", names[0]),
            2 => format!("{} and {} are typing…", names[0], names[1]),
            _ => "Several people are typing…".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_is_online_while_their_heartbeat_is_fresh() {
        let now = qxp_cli::now_ms();
        assert_eq!(last_seen(Some(&(true, now - 10_000))), "online");
        assert!(last_seen(Some(&(true, now - 61_000))).starts_with("last seen "), "a heartbeat a minute old has ended");
        assert!(last_seen(Some(&(false, now))).starts_with("last seen "));
    }
}
