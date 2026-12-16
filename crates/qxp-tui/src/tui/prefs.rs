//! This device's settings (Settings, stored in `prefs`; the config file
//! gives the defaults), and deleting messages past what it keeps.

use super::App;
use crate::store;
use qxp_cli::{Res, now_ms};
use std::time::{Duration, Instant};

/// How often old messages are deleted, past what this device keeps.
pub(super) const CLEANUP_EVERY: Duration = Duration::from_secs(3600);

/// This device's settings (`store::pref`).
pub const PREF_RECEIPTS: &str = "receipts";

pub const PREF_NOTIFY: &str = "notify";

pub const PREF_KEEP: &str = "keep";

pub const PREF_STT_URL: &str = "stt-url";

pub const PREF_STT_KEY: &str = "stt-key";

pub const PREF_STT_MODEL: &str = "stt-model";

impl App {
    /// A setting of this device: its own (Settings), else none.
    pub fn pref(&self, key: &str) -> Option<String> {
        self.p.as_ref().and_then(|p| store::pref(p, key))
    }

    /// Sends read receipts and typing (Settings, else the config file).
    pub fn receipts(&self) -> bool {
        self.pref(PREF_RECEIPTS).map_or(self.cfg.receipts, |v| v == "on")
    }

    /// Notifies of new messages (Settings, else the config file).
    pub fn notifies(&self) -> bool {
        self.pref(PREF_NOTIFY).map_or(self.cfg.notify, |v| v == "on")
    }

    /// How long this device keeps messages, in ms; 0 for good.
    pub fn keep_ms(&self) -> u64 {
        self.pref(PREF_KEEP).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    /// The speech to text server (address, key, model), if set up.
    pub fn stt(&self) -> Option<crate::stt::Server> {
        let url = self.pref(PREF_STT_URL)?;
        let model = self.pref(PREF_STT_MODEL)?;
        Some(crate::stt::Server { url, key: self.pref(PREF_STT_KEY).unwrap_or_default(), model })
    }

    /// Deletes messages older than this device keeps them.
    pub fn cleanup(&mut self) -> Res<()> {
        self.cleaned = Instant::now();
        let keep = self.keep_ms();
        let Some(p) = self.p.as_mut() else { return Ok(()) };
        if keep > 0 && store::delete_older(p, now_ms().saturating_sub(keep))? > 0 {
            self.refresh();
            if self.chat.is_some() {
                self.chat = None;
                self.load_chat();
            }
        }
        Ok(())
    }
}
