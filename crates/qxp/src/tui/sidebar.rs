//! The sidebar and the open chat: rebuilding them from storage (`refresh`),
//! switching items, loading a chat's messages, and marking them read.

use super::transcribe::is_audio;
use super::{App, ChatView, Focus, SideRow, View};
use crate::store;
use qxp_cli::Row;
use qxp_client_core::state::Id;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::FileRef;
use std::collections::HashMap;

/// Messages loaded when a chat opens, and added per "load more".
pub(super) const PAGE: usize = 300;

impl App {
    /// Rebuilds the chat list, the sidebar, and the open chat from storage.
    pub fn refresh(&mut self) {
        let Some(p) = self.p.as_ref() else { return };
        let open = self.side.get(self.side_sel).copied();
        match store::chats(p) {
            Ok(c) => self.chats = c,
            Err(e) => return self.error(e),
        }
        let mut side = vec![SideRow::People, SideRow::Settings, SideRow::Blank, SideRow::Header("Chats")];
        side.extend(self.chats.iter().filter(|c| !c.archived).map(|c| SideRow::Chat(c.id)));
        if self.chats.iter().all(|c| c.archived) {
            side.push(SideRow::Note("None yet."));
        }
        let archived: Vec<SideRow> = self.chats.iter().filter(|c| c.archived).map(|c| SideRow::Chat(c.id)).collect();
        if self.show_archived && !archived.is_empty() {
            side.push(SideRow::Blank);
            side.push(SideRow::Header("Archived"));
            side.extend(archived);
        }
        self.side = side;
        // The same item stays selected when chats move; if it went
        // (archived, removed), the one before it.
        match open.and_then(|r| self.side.iter().position(|x| *x == r)) {
            Some(i) => self.side_sel = i,
            None => {
                self.side_sel = self.side_sel.min(self.side.len() - 1);
                while self.side_sel > 0 && !self.side[self.side_sel].selectable() {
                    self.side_sel -= 1;
                }
                self.open_selected();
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
        let read = match self.receipts() {
            Ok(v) => v,
            Err(e) => return self.error(e),
        };
        for (author, (_, target)) in latest {
            let _ = self.step(|c, env| c.receipt(env, conv, author, target, read));
        }
        if let Err(e) = self.refresh_counts() {
            self.error(e);
        }
    }

    /// Updates the unread counts only.
    pub(super) fn refresh_counts(&mut self) -> qxp_cli::Res<()> {
        let Some(p) = self.p.as_ref() else { return Ok(()) };
        for c in self.chats.iter_mut() {
            c.unread = store::unread(p, &c.id)?;
        }
        Ok(())
    }

    /// Selects the next sidebar item (`forward`) or the one before, and
    /// opens it; Compose stays in the composer of a chat, else the page
    /// has the keys.
    pub fn switch_item(&mut self, forward: bool) {
        let n = self.side.len() as isize;
        let mut i = self.side_sel as isize;
        loop {
            i += if forward { 1 } else { -1 };
            if i < 0 || i >= n {
                return;
            }
            if self.side[i as usize].selectable() {
                break;
            }
        }
        self.side_sel = i as usize;
        self.open_selected();
        if !matches!(self.view, View::Chat(_)) {
            self.focus = Focus::Main;
        }
        self.mark_read();
    }

    /// Opens what the selected sidebar item stands for.
    pub fn open_selected(&mut self) {
        let view = match self.side.get(self.side_sel) {
            Some(SideRow::People) => View::People,
            Some(SideRow::Settings) => View::Settings,
            Some(SideRow::Chat(id)) => View::Chat(*id),
            _ => return,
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
