//! The tabs and the open chat: rebuilding them from storage (`refresh`),
//! switching tabs, loading a chat's messages, and marking them read.

use super::transcribe::is_audio;
use super::{App, ChatView, Focus, Tab, View};
use crate::store;
use qxp_cli::Row;
use qxp_client_core::state::Id;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::FileRef;
use std::collections::HashMap;

/// Messages loaded when a chat opens, and added per "load more".
pub(super) const PAGE: usize = 300;

impl App {
    /// Rebuilds the chat list, the tabs, and the open chat from storage.
    pub fn refresh(&mut self) {
        let Some(p) = self.p.as_ref() else { return };
        let open = self.tabs.get(self.tab).copied();
        match store::chats(p) {
            Ok(c) => self.chats = c,
            Err(e) => return self.error(e),
        }
        let chat_tabs = |archived: bool| self.chats.iter().filter(move |c| c.archived == archived).map(|c| Tab::Chat(c.id));
        let mut tabs: Vec<Tab> = [Tab::People, Tab::Settings].into_iter().chain(chat_tabs(false)).collect();
        let archived: Vec<Tab> = chat_tabs(true).collect();
        self.archived_from = (self.show_archived && !archived.is_empty()).then_some(tabs.len());
        if self.archived_from.is_some() {
            tabs.extend(archived);
        }
        self.tabs = tabs;
        // The same tab stays open when chats move; if it went (archived,
        // removed), the one at its place.
        match open.and_then(|t| self.tabs.iter().position(|x| *x == t)) {
            Some(i) => self.tab = i,
            None => {
                self.tab = self.tab.min(self.tabs.len() - 1);
                self.open_tab();
            }
        }
        self.load_chat();
        self.mark_read();
    }

    /// Reloads the open chat's messages, keeping the selection.
    pub fn load_chat(&mut self) {
        let View::Chat(id) = self.view else {
            self.chat = None;
            return;
        };
        let p = self.p();
        let keep = self.chat.as_ref().filter(|c| c.id == id);
        let limit = keep.map_or(PAGE, |c| c.limit);
        let sel_id = keep.and_then(|c| c.sel.and_then(|i| c.rows.get(i)).map(|r| r.message_id));
        let top = keep.map_or(usize::MAX, |c| c.top);
        let rows = match store::chat_rows(p, &id, limit + 1) {
            Ok(r) => r,
            Err(e) => return self.error(e),
        };
        let more = rows.len() > limit;
        let rows: Vec<Row> = rows.into_iter().skip(usize::from(more)).collect();
        let reactions = rows.iter().filter_map(|r| p.reactions(&r.message_id).ok().filter(|v| !v.is_empty()).map(|v| (r.message_id, v))).collect();
        let sel = sel_id.and_then(|m| rows.iter().position(|r| r.message_id == m));
        let audio: Vec<FileRef> = rows.iter().filter(|r| !r.deleted).filter_map(|r| r.body.file.clone()).filter(is_audio).collect();
        self.chat = Some(ChatView { id, rows, reactions, sel, limit, more, top });
        for f in audio {
            self.want_transcript(&f);
        }
    }

    /// Marks the open chat read when it is on screen, and tells the senders.
    pub fn mark_read(&mut self) {
        let Some(c) = self.chat.as_ref() else { return };
        if !self.focused {
            return;
        }
        let me = self.me();
        let new: Vec<&Row> = c.rows.iter().filter(|r| !r.reported && r.sender != me).collect();
        if new.is_empty() {
            return;
        }
        let mut latest: HashMap<ProfileKey, (u64, Id)> = HashMap::new();
        for r in &new {
            let e = latest.entry(r.sender).or_insert((r.created_at, r.message_id));
            if r.created_at >= e.0 {
                *e = (r.created_at, r.message_id);
            }
        }
        let conv = c.id;
        if let Err(e) = self.p().mark_reported(&new) {
            return self.error(e);
        }
        for r in self.chat.as_mut().expect("open").rows.iter_mut() {
            r.reported = true;
        }
        let read = self.receipts();
        for (author, (_, target)) in latest {
            let _ = self.step(|c, env| c.receipt(env, conv, author, target, read));
        }
        self.refresh_counts();
    }

    /// Updates the unread counts only.
    pub(super) fn refresh_counts(&mut self) {
        let Some(p) = self.p.as_ref() else { return };
        for c in self.chats.iter_mut() {
            c.unread = store::unread(p, &c.id).unwrap_or(c.unread);
        }
    }

    /// Opens the next tab (`forward`) or the one before; Compose stays in
    /// the composer of a chat, else the page has the keys.
    pub fn switch_tab(&mut self, forward: bool) {
        let Some(i) = (if forward { self.tab.checked_add(1) } else { self.tab.checked_sub(1) }).filter(|i| *i < self.tabs.len()) else { return };
        self.tab = i;
        self.open_tab();
        if !matches!(self.view, View::Chat(_)) {
            self.focus = Focus::Main;
        }
        self.mark_read();
    }

    /// Shows the open tab.
    pub fn open_tab(&mut self) {
        let view = match self.tabs[self.tab] {
            Tab::People => View::People,
            Tab::Settings => View::Settings,
            Tab::Chat(id) => View::Chat(id),
        };
        if view != self.view {
            self.view = view;
            self.page_sel = 0;
            self.page_off = 0;
            self.chat = None;
            self.load_chat();
            self.mark_read();
        }
    }
}
