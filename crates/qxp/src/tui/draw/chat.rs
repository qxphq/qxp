//! The open chat: the contact's state in the title, the messages
//! (bottom-anchored, with day dividers, senders, replies, files, reactions,
//! receipts and who is typing below them), and the composer.

use super::theme::*;
use crate::store::Kind;
use crate::tui::presence::last_seen;
use crate::tui::{App, Focus};
use chrono::{Local, TimeZone};
use qxp_cli::Row;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::GroupStatus;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// A new sender line after this long without messages.
const GAP: u64 = 5 * 60_000;
/// The composer grows up to this many lines.
const COMPOSER_MAX: usize = 6;

fn local(ms: u64) -> chrono::DateTime<Local> {
    Local.timestamp_millis_opt(ms as i64).single().unwrap_or_default()
}

fn sender_color(k: &ProfileKey) -> Style {
    Style::default().fg(SENDERS[k[0] as usize % SENDERS.len()]).add_modifier(Modifier::BOLD)
}

pub(super) fn draw_chat(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(c) = app.chat.as_ref() else { return };
    let id = c.id;
    let Some(chat) = app.chat_by_id(&id).cloned() else { return };
    let ic = icons(app);
    // A read error is not drawn: zero receipts, no toast per frame.
    let receipts = Receipts::of(app, &chat.kind, &id).unwrap_or(Receipts { delivered: 0, read: 0 });
    let p = app.p();
    let me = app.me();
    let focused = app.focus == Focus::Main;

    let mut title = vec![Span::styled(qxp_cli::escape(&chat.name), title_style(focused || app.focus == Focus::Compose))];
    let sub = subtitle(app, &chat);
    if !sub.is_empty() {
        title.push(Span::styled(format!("  {sub}"), dim()));
    }
    let content = pane(f, area, Line::from(title));
    let (msgs_area, comp_area) = draw_composer(f, app, &chat, content);
    let w = content.width as usize;

    // The messages.
    let c = app.chat.as_ref().expect("open");
    let mut lines: Vec<(Line<'static>, Option<usize>)> = vec![];
    let mw = w.saturating_sub(2);
    if c.more {
        lines.push((Line::styled("  ↑ older messages: k at the top, or g", dim()), None));
    }
    if c.rows.is_empty() {
        lines.push((Line::styled("  No messages yet.", dim()), None));
    }
    let mut prev: Option<&Row> = None;
    // The last message (not a notice) drawn: whether a sender's name and time
    // are shown compares against it.
    let mut last_msg: Option<&Row> = None;
    // Pictures: their first line, message, file, columns and rows.
    let mut pics: Vec<(usize, usize, qxp_protocol::types::FileRef, u16, u16)> = vec![];
    for (i, r) in c.rows.iter().enumerate() {
        let day = local(r.created_at).date_naive();
        if prev.is_none_or(|p| local(p.created_at).date_naive() != day) {
            let label = local(r.created_at).format(" %a %e %b %Y ").to_string();
            let side = w.saturating_sub(width(&label)) / 2;
            lines.push((Line::raw(""), None));
            lines.push((Line::styled(format!("{}{label}{}", "─".repeat(side), "─".repeat(side)), dim()), None));
        }
        // A group notice is a dim line of its own (§5.3), not a sender's turn.
        if let Some(changes) = &r.notice {
            for l in p.notice_lines(&r.sender, changes) {
                for piece in wrap(&format!("  {}", qxp_cli::escape(&l)), mw) {
                    lines.push((Line::styled(piece, dim().add_modifier(Modifier::ITALIC)), None));
                }
            }
            prev = Some(r);
            continue;
        }
        let new_head =
            last_msg.is_none_or(|p| p.sender != r.sender || r.created_at.saturating_sub(p.created_at) > GAP || local(p.created_at).date_naive() != day);
        if new_head {
            lines.push((Line::raw(""), None));
            let name = if r.sender == me { "You".to_string() } else { qxp_cli::escape(&p.peer_name(&r.sender)) };
            let style = if r.sender == me {
                accent()
            } else if matches!(chat.kind, Kind::Group(_)) {
                sender_color(&r.sender)
            } else {
                header()
            };
            lines.push((Line::from(Span::styled(name, style)), Some(i)));
        }
        let b = &r.body;
        let mut body: Vec<Line<'static>> = vec![];
        if let Some(rid) = b.reply_to {
            let quoted = c.rows.iter().find(|x| x.message_id == rid);
            let q = quoted.map_or("earlier message".to_string(), |x| {
                format!("{}: {}", if x.sender == me { "You".into() } else { qxp_cli::escape(&p.peer_name(&x.sender)) }, crate::tui::text::summary(&x.body))
            });
            body.push(Line::styled(cut(&format!("{} {q}", ic.reply), mw), dim()));
        }
        if b.forwarded {
            body.push(Line::styled(format!("{} Forwarded", ic.forward), dim().add_modifier(Modifier::ITALIC)));
        }
        if r.deleted {
            body.push(Line::styled("Message deleted", dim().add_modifier(Modifier::ITALIC)));
        } else {
            if let Some(file) = b.file.as_ref().filter(|f| app.images.enabled() && crate::tui::images::is_picture(f)) {
                let (cols, rows) = app.images.size(file, mw as u16);
                if rows > 0 {
                    pics.push((body.len(), i, file.clone(), cols, rows));
                    body.push(Line::styled("picture…", dim()));
                    body.extend((1..rows).map(|_| Line::raw("")));
                }
            }
            if let Some(file) = &b.file {
                let kind = if file.voice { "Voice message".to_string() } else { qxp_cli::escape(file.name.as_deref().unwrap_or("File")) };
                body.push(Line::styled(
                    cut(&format!("{} {kind} · {} · {}", ic.file, qxp_cli::escape(&file.r#type), qxp_cli::size(file.size)), mw),
                    Style::default().fg(KEY),
                ));
                if crate::tui::transcribe::is_audio(file) {
                    // Display only: a failed read draws as no transcript.
                    if let Some(t) = crate::store::transcript(p, &file.id).ok().flatten() {
                        let t = if t.is_empty() { "(No speech)".to_string() } else { qxp_cli::escape(&t) };
                        body.extend(wrap(&t, mw).into_iter().map(|l| Line::styled(l, dim().add_modifier(Modifier::ITALIC))));
                    } else if app.transcribing.contains(&file.id) {
                        body.push(Line::styled("transcribing…", dim()));
                    } else if let Some(e) = app.stt_failed.get(&file.id) {
                        body.push(Line::styled(cut(&format!("transcription failed: {} · t retries", qxp_cli::escape(e)), mw), red()));
                    }
                }
            }
            if let Some(card) = &b.contact {
                body.push(Line::styled(
                    format!("{} Contact: {}", ic.contact, qxp_cli::escape(card.name.as_deref().unwrap_or("Someone"))),
                    Style::default().fg(KEY),
                ));
            }
            if let Some(l) = &b.location {
                let (lat, lon) = l.degrees();
                body.push(Line::styled(format!("{} Location {lat:.5}, {lon:.5}", ic.place), Style::default().fg(KEY)));
            }
            if b.gif.is_some() {
                body.push(Line::styled("GIF", Style::default().fg(KEY)));
            }
            if !b.text.is_empty() {
                body.extend(wrap(&qxp_cli::escape(&b.text), mw).into_iter().map(Line::raw));
            }
            if body.is_empty() {
                body.push(Line::raw(""));
            }
        }
        // Edited and receipts after the last line, when they fit.
        let mut tail = vec![];
        if r.edited && !r.deleted {
            tail.push(Span::styled(" (edited)", dim()));
        }
        tail.push(Span::styled(format!(" {}", local(r.created_at).format("%H:%M")), dim()));
        if r.sender == me && !r.deleted {
            let mark = receipts.mark(r.created_at, ic);
            tail.push(Span::styled(format!(" {}", mark.0), mark.1));
        }
        // A picture's blank lines are drawn over, so a tail cannot sit there.
        let covered = pics.iter().any(|p| p.1 == i && body.len() <= p.0 + p.4 as usize);
        let tail_w: usize = tail.iter().map(|s| s.width()).sum();
        let last = body.last_mut().expect("a line");
        if !covered && last.width() + tail_w <= mw {
            last.spans.extend(tail);
        } else {
            body.push(Line::from(tail));
        }
        if let Some(rs) = c.reactions.get(&r.message_id) {
            let mut counts: Vec<(String, usize, bool)> = vec![];
            for (e, k) in rs {
                match counts.iter_mut().find(|(x, _, _)| x == e) {
                    Some(c) => {
                        c.1 += 1;
                        c.2 |= *k == me;
                    }
                    None => counts.push((e.clone(), 1, *k == me)),
                }
            }
            let spans: Vec<Span> = counts
                .into_iter()
                .flat_map(|(e, n, mine)| {
                    let st = if mine { Style::default().fg(ACCENT) } else { Style::default() };
                    let mut spans = vec![Span::styled(qxp_cli::escape(&e), st)];
                    if n > 1 {
                        spans.push(Span::styled(format!(" {n}"), if mine { st } else { dim() }));
                    }
                    spans.push(Span::raw("  "));
                    spans
                })
                .collect();
            body.push(Line::from(spans));
        }
        for p in pics.iter_mut().filter(|p| p.1 == i) {
            p.0 += lines.len();
        }
        for mut l in body {
            l.spans.insert(0, Span::raw("  "));
            lines.push((l, Some(i)));
        }
        prev = Some(r);
        last_msg = Some(r);
    }

    // The typing line sits below the last message, where the next one goes.
    if let Some(label) = app.typing_line(id, matches!(chat.kind, Kind::Group(_))) {
        lines.push((Line::raw(""), None));
        lines.push((Line::from(vec![Span::raw("  "), Span::styled(cut(&label, mw), dim())]), None));
    }

    // Scroll: the newest at the bottom, or keep the selection in view.
    let h = msgs_area.height as usize;
    let total = lines.len();
    let c = app.chat.as_mut().expect("open");
    let top = match c.sel {
        None => total.saturating_sub(h),
        Some(s) => {
            let a = lines.iter().position(|(_, r)| *r == Some(s)).unwrap_or(0);
            let b = lines.iter().rposition(|(_, r)| *r == Some(s)).unwrap_or(a) + 1;
            let mut top = c.top.min(total.saturating_sub(h));
            if a < top || b - a > h {
                top = a;
            } else if b > top + h {
                top = b - h;
            }
            top
        }
    };
    c.top = top;
    let sel = c.sel;
    let visible: Vec<_> = lines.into_iter().skip(top).take(h).collect();
    let rows: Vec<Option<usize>> = visible.iter().map(|(_, r)| *r).collect();
    let out: Vec<Line> = visible
        .into_iter()
        .map(|(l, r)| {
            let is_sel = sel.is_some() && r == sel;
            if is_sel && !focused {
                let mut l = l;
                if let Some(first) = l.spans.first_mut() {
                    *first = Span::styled("▌ ", accent());
                }
                l
            } else {
                highlight(l, w, is_sel, focused)
            }
        })
        .collect();
    // Few messages sit at the bottom, above the composer.
    let pad = h.saturating_sub(out.len()) as u16;
    let area = Rect::new(msgs_area.x, msgs_area.y + pad, msgs_area.width, msgs_area.height - pad);
    f.render_widget(Paragraph::new(out), area);
    // Pictures fully in view are drawn over their blank lines.
    for (line, _, file, cols, rows) in pics {
        if line < top || line + rows as usize > top + area.height as usize {
            continue;
        }
        let y = area.y + (line - top) as u16;
        let r = Rect::new(area.x + 2, y, cols.min(area.width.saturating_sub(2)), rows);
        if let Some(proto) = app.images.get(&file) {
            f.render_stateful_widget(ratatui_image::StatefulImage::default(), r, proto);
        }
    }
    app.hits.chat = area;
    app.hits.chat_rows = rows;
    app.hits.compose = comp_area;
}

/// Under the chat's name: the contact's state or presence, or the group's
/// members.
fn subtitle(app: &App, chat: &crate::store::Chat) -> String {
    let p = app.p();
    let id = chat.id;
    match &chat.kind {
        Kind::Direct(k) => {
            let peer = p.core.state().peers.get(k);
            match peer {
                Some(x) if x.blocked => "blocked".into(),
                Some(x) if x.gone => "deleted account".into(),
                Some(x) if x.send_token.is_none() => "waiting for them to accept".into(),
                _ if app.shares_presence() => last_seen(app.seen.get(k)),
                _ => String::new(),
            }
        }
        Kind::Group(GroupStatus::Pending) => "invited: J to join, X to decline".into(),
        Kind::Group(GroupStatus::Left) => "you left".into(),
        Kind::Group(_) => {
            let g = &p.core.state().groups[&id];
            format!("{} members", g.state.members.len())
        }
    }
}

/// The message box at the bottom of `content`, with the reply or edit it
/// holds; none in a chat that takes no messages. Returns the messages'
/// area and the box's.
fn draw_composer(f: &mut Frame, app: &App, chat: &crate::store::Chat, content: Rect) -> (Rect, Rect) {
    let (id, ic, p, me) = (chat.id, icons(app), app.p(), app.me());
    let c = app.chat.as_ref().expect("open");
    let draft = app.drafts.get(&id).cloned().unwrap_or_default();
    let w = content.width as usize;
    let mut banner = None;
    if let Some(target) = draft.edit.or(draft.reply) {
        let who = c.rows.iter().find(|r| r.message_id == target);
        let what = who.map(|r| crate::tui::text::summary(&r.body)).unwrap_or_else(|| "earlier message".into());
        let label = if draft.edit.is_some() {
            "Editing".to_string()
        } else {
            format!(
                "{} Replying to {}",
                ic.reply,
                who.map_or("?".into(), |r| if r.sender == me { "yourself".into() } else { qxp_cli::escape(&p.peer_name(&r.sender)) })
            )
        };
        banner = Some(Line::from(vec![Span::styled(format!("{label}: "), accent()), Span::styled(cut(&what, w.saturating_sub(width(&label) + 2)), dim())]));
    }
    let composing = app.focus == Focus::Compose;
    let text_w = w.saturating_sub(2).max(4);
    let (input_lines, cursor) = layout_input(&draft.text, draft.cursor, text_w);
    let shown = input_lines.len().clamp(1, COMPOSER_MAX);
    let comp_h = 1 + shown + usize::from(banner.is_some());
    let can_write = !chat.inactive && !matches!(chat.kind, Kind::Group(GroupStatus::Pending));
    let comp_h = if can_write { comp_h } else { 0 };
    let [msgs_area, comp_area] = Layout::vertical([Constraint::Min(1), Constraint::Length(comp_h as u16)]).areas(content);
    if can_write {
        let first = cursor.0.saturating_sub(shown - 1).min(input_lines.len().saturating_sub(shown));
        let mut lines = vec![Line::styled("─".repeat(w), dim())];
        lines.extend(banner);
        let prompt = Style::default().fg(if composing { ACCENT } else { ratatui::style::Color::DarkGray });
        if draft.text.is_empty() && !composing {
            lines.push(Line::from(vec![Span::styled("› ", prompt), Span::styled("i to write", dim())]));
        } else {
            for (i, l) in input_lines.iter().enumerate().skip(first).take(shown) {
                lines.push(Line::from(vec![Span::styled(if i == first { "› " } else { "  " }, prompt), Span::raw(l.clone())]));
            }
        }
        let top = comp_area.y + comp_area.height - shown as u16;
        f.render_widget(Paragraph::new(lines), comp_area);
        if composing && app.popup.is_none() {
            f.set_cursor_position(Position::new(comp_area.x + 2 + cursor.1 as u16, top + (cursor.0 - first) as u16));
        }
    }

    (msgs_area, comp_area)
}

/// Splits the draft into display lines and finds the cursor's line and column.
fn layout_input(text: &str, cursor: usize, w: usize) -> (Vec<String>, (usize, usize)) {
    let mut lines = vec![String::new()];
    let mut pos = (0, 0);
    for (i, ch) in text.chars().enumerate() {
        if i == cursor {
            pos = (lines.len() - 1, width(lines.last().expect("a line")));
        }
        if ch == '\n' {
            lines.push(String::new());
            continue;
        }
        let cur = lines.last_mut().expect("a line");
        if width(cur) + width(&ch.to_string()) > w {
            lines.push(String::new());
        }
        lines.last_mut().expect("a line").push(ch);
    }
    if cursor >= text.chars().count() {
        let last = lines.last().expect("a line");
        pos = if width(last) >= w { (lines.len(), 0) } else { (lines.len() - 1, width(last)) };
        if pos.0 == lines.len() {
            lines.push(String::new());
        }
    }
    (lines, pos)
}

/// How far the others' receipts reach in a chat (§5.4).
struct Receipts {
    delivered: u64,
    read: u64,
}

impl Receipts {
    /// For a group, how far the furthest member got.
    fn of(app: &App, kind: &Kind, conv: &qxp_client_core::state::Id) -> qxp_cli::Res<Receipts> {
        let p = app.p();
        let others: Vec<ProfileKey> = match kind {
            Kind::Direct(k) => vec![*k],
            Kind::Group(_) => {
                p.core.state().groups.get(conv).map(|g| g.state.members.iter().map(|m| m.profile).filter(|k| *k != app.me()).collect()).unwrap_or_default()
            }
        };
        let at = |read| -> qxp_cli::Res<u64> {
            let mut max = 0;
            for k in &others {
                max = max.max(p.receipt_at(conv, k, read)?);
            }
            Ok(max)
        };
        let read = at(true)?;
        Ok(Receipts { delivered: at(false)?.max(read), read })
    }

    fn mark(&self, created_at: u64, ic: &Icons) -> (&'static str, Style) {
        if self.read >= created_at {
            (ic.read, Style::default().fg(ACCENT))
        } else if self.delivered >= created_at {
            (ic.delivered, dim())
        } else {
            (ic.sent, dim())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::layout_input;

    #[test]
    fn input_cursor() {
        assert_eq!(layout_input("", 0, 10), (vec![String::new()], (0, 0)));
        assert_eq!(layout_input("ab\ncd", 4, 10).1, (1, 1));
        let (lines, pos) = layout_input("abcdef", 6, 3);
        assert_eq!(lines, vec!["abc", "def", ""]);
        assert_eq!(pos, (2, 0));
    }
}
