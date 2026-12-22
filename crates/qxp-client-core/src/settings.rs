//! Settings qxp's clients share across the user's devices (§5.2 `settings`,
//! which the protocol does not read): the format of each key, written once
//! here for every client (ARCHITECTURE.md, "Shared settings").
//!
//! Per-chat lists (`pinned`, `muted`, `archived`) are text: tokens
//! separated by spaces, each a conversation ID in base64url, optionally
//! followed by `:` and a value. `muted` reads the value as the end of the
//! mute in Unix milliseconds; none means for good. `colors` has the same
//! shape, its value an accent name: the user's own bubble there. `presence` is `off`
//! when the user does not share when they are online.

use crate::state::Id;
use crate::{Core, Env, Result};
use qxp_protocol::b64;
use qxp_protocol::cbor::Value;

pub const PINNED: &str = "pinned";
pub const MUTED: &str = "muted";
pub const ARCHIVED: &str = "archived";
pub const PRESENCE: &str = "presence";
/// Per-chat bubble colors: conversation ID to an accent name (ARCHITECTURE.md).
pub const COLORS: &str = "colors";

/// A per-chat list's tokens, in order: conversation ID text and value text
/// (empty if none). IDs are kept as text, so tokens this client cannot
/// read survive a change.
pub fn parse_list(text: &str) -> Vec<(String, String)> {
    text.split(' ')
        .filter(|t| !t.is_empty())
        .map(|t| {
            let mut parts = t.split(':');
            (parts.next().unwrap_or_default().to_string(), parts.next().unwrap_or_default().to_string())
        })
        .collect()
}

/// Whether a value is in force at `now`: none, or a time still to come.
pub fn in_force(value: &str, now: u64) -> bool {
    value.is_empty() || value.parse::<u64>().is_ok_and(|until| until > now)
}

/// Whether conversation `id` (base64url) is listed in `text` and in force.
pub fn is_listed(text: &str, id: &str, now: u64) -> bool {
    parse_list(text).iter().any(|(k, v)| k == id && in_force(v, now))
}

/// The list with `id` listed with `value` (empty: none), or unlisted
/// (None); entries no longer in force are dropped. None if empty.
pub fn set_listed(text: &str, id: &str, value: Option<&str>, now: u64) -> Option<String> {
    let mut items: Vec<(String, String)> = parse_list(text).into_iter().filter(|(k, _)| k != id).collect();
    if let Some(v) = value {
        items.push((id.to_string(), v.to_string()));
    }
    let tokens: Vec<String> = items.into_iter().filter(|(_, v)| in_force(v, now)).map(|(k, v)| if v.is_empty() { k } else { format!("{k}:{v}") }).collect();
    (!tokens.is_empty()).then(|| tokens.join(" "))
}

/// The value `id` is listed with in a per-chat list whose values are data
/// rather than times (`colors`), or none if unlisted.
pub fn value_of(text: &str, id: &str) -> Option<String> {
    parse_list(text).into_iter().find_map(|(k, v)| (k == id).then_some(v))
}

/// The list with `id` listed with `value` (empty: none), or unlisted
/// (None); other entries stay as they are. None if empty.
pub fn set_value_of(text: &str, id: &str, value: Option<&str>) -> Option<String> {
    let mut items: Vec<(String, String)> = parse_list(text).into_iter().filter(|(k, _)| k != id).collect();
    if let Some(v) = value {
        items.push((id.to_string(), v.to_string()));
    }
    let tokens: Vec<String> = items.into_iter().map(|(k, v)| if v.is_empty() { k } else { format!("{k}:{v}") }).collect();
    (!tokens.is_empty()).then(|| tokens.join(" "))
}

impl Core {
    /// A text setting; none if absent or not text.
    pub fn text_setting(&self, key: &str) -> Option<String> {
        self.settings().into_iter().find_map(|(k, v)| match (k, v) {
            (Value::Text(k), Value::Text(v)) if k == key => Some(v),
            _ => None,
        })
    }

    /// Whether a conversation is in a per-chat list now.
    pub fn chat_listed(&self, key: &str, conversation: &Id, now: u64) -> bool {
        is_listed(&self.text_setting(key).unwrap_or_default(), &b64::encode(conversation), now)
    }

    /// Lists a conversation in a per-chat list with `value` (empty: none),
    /// or unlists it (None), and tells the other devices (§5.2).
    pub fn set_chat_listed(&mut self, env: &mut Env, key: &str, conversation: &Id, value: Option<&str>) -> Result<()> {
        let text = self.text_setting(key).unwrap_or_default();
        let new = set_listed(&text, &b64::encode(conversation), value, env.now);
        self.set_setting(env, key, new.map(Value::Text))
    }

    /// Whether the user shares when they are online (§5.4).
    pub fn shares_presence(&self) -> bool {
        self.text_setting(PRESENCE).as_deref() != Some("off")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        let t = "AAA BBB:2000 CCC:500 DDD:x";
        assert_eq!(parse_list(t)[1], ("BBB".into(), "2000".into()));
        assert!(is_listed(t, "AAA", 1000));
        assert!(is_listed(t, "BBB", 1000));
        assert!(!is_listed(t, "BBB", 2000), "a mute ends at its time");
        assert!(!is_listed(t, "CCC", 1000));
        assert!(!is_listed(t, "DDD", 1000), "an unreadable time is not in force");
        assert!(!is_listed(t, "EEE", 1000));
    }

    #[test]
    fn values_are_data() {
        let t = "AAA:mint BBB:blue";
        assert_eq!(value_of(t, "AAA").as_deref(), Some("mint"));
        assert_eq!(value_of(t, "BBB").as_deref(), Some("blue"));
        assert_eq!(value_of(t, "CCC"), None);
        assert_eq!(set_value_of(t, "AAA", Some("red")).as_deref(), Some("BBB:blue AAA:red"));
        assert_eq!(set_value_of(t, "AAA", None).as_deref(), Some("BBB:blue"));
        assert_eq!(set_value_of("", "AAA", Some("mint")).as_deref(), Some("AAA:mint"));
        assert_eq!(set_value_of("AAA:mint", "AAA", None), None);
        // Unlike `muted`, a value is never dropped for not being a time.
        assert_eq!(set_value_of("AAA:x", "BBB", Some("mint")).as_deref(), Some("AAA:x BBB:mint"));
    }

    #[test]
    fn changes_keep_order_and_drop_what_ended() {
        let t = "AAA BBB:2000 CCC:500";
        assert_eq!(set_listed(t, "EEE", Some(""), 1000).as_deref(), Some("AAA BBB:2000 EEE"));
        assert_eq!(set_listed(t, "AAA", Some("3000"), 1000).as_deref(), Some("BBB:2000 AAA:3000"));
        assert_eq!(set_listed(t, "BBB", None, 1000).as_deref(), Some("AAA"));
        assert_eq!(set_listed("AAA", "AAA", None, 1000), None);
        assert_eq!(set_listed("", "AAA", Some(""), 1000).as_deref(), Some("AAA"));
    }
}
