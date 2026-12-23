//! All rendering: frame layout (sidebar, right pane, bottom lines), the
//! sidebar, the list pages, and the bottom lines; the chat and popups live
//! in submodules. Look and feel: no frames
//! around panes, one blank column of padding on each side, a title row
//! (accent when focused) and a blank row on top, dim rules; rounded frames
//! only around popups. Cyan accent, green headers, blue keys, hints in the
//! bottom lines.

mod chat;
mod popups;
mod theme;

use super::pages::{self, Entry};
use super::{App, Focus, SideRow, View, keys};
use crate::store::Kind;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
#[cfg(test)]
pub const ACCENT_BG: ratatui::style::Color = theme::ACCENT;
use theme::*;

/// The sidebar's width, with one blank column on each side.
const SIDE_WIDTH: u16 = 20;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.hits = Default::default();
    // A blank line above the bottom lines.
    let mut status = status_lines(app, area.width as usize);
    status.insert(0, Line::raw(""));
    let [body, bottom] = Layout::vertical([Constraint::Min(3), Constraint::Length(status.len() as u16)]).areas(area);
    if app.p.is_none() {
        draw_page(f, app, body);
    } else if area.width < 84 {
        // Narrow: no sidebar; Tab/Shift+Tab switch items.
        draw_right(f, app, body);
    } else {
        let [l, sep, r] = Layout::horizontal([Constraint::Length(SIDE_WIDTH), Constraint::Length(1), Constraint::Min(30)]).areas(body);
        draw_side(f, app, l);
        rule(f, sep);
        draw_right(f, app, r);
    }
    f.render_widget(Paragraph::new(status), bottom);
    super::mouse::paint_selection(f.buffer_mut(), app);
    if app.popup.is_some() {
        popups::draw_popup(f, app, area);
    }
}

fn draw_right(f: &mut Frame, app: &mut App, area: Rect) {
    match app.view {
        View::Chat(_) => chat::draw_chat(f, app, area),
        _ => draw_page(f, app, area),
    }
}

/// The sidebar: People, Settings, then each chat, pinned first, with
/// unread counts.
fn draw_side(f: &mut Frame, app: &mut App, area: Rect) {
    let ic = icons(app);
    let mut title = vec![Span::styled("qxp", header())];
    if app.net.offline {
        title.push(Span::styled(format!("  {}offline", prefix(ic.offline)), red()));
    }
    let content = pane(f, area, Line::from(title));
    app.hits.side = content;
    let w = content.width as usize;
    let h = content.height as usize;
    app.side_off = follow(app.side_off, app.side_sel, h);
    let s = app.p().core.state();
    let (requests, invites) = (s.requests.len(), s.groups.values().filter(|g| g.status == qxp_protocol::types::GroupStatus::Pending).count());
    let asks = s.history_requests.len();
    let lines: Vec<Line> = app
        .side
        .iter()
        .enumerate()
        .skip(app.side_off)
        .take(h)
        .map(|(i, row)| {
            let sel = i == app.side_sel;
            let line = match *row {
                SideRow::Blank => Line::raw(""),
                SideRow::Header(t) => Line::styled(t, header()),
                SideRow::Note(t) => Line::styled(t, dim()),
                SideRow::People => count_line(format!("{}People", prefix(ic.people)), requests + invites, w, false),
                SideRow::Settings => count_line(format!("{}Settings", prefix(ic.settings)), asks, w, false),
                SideRow::Chat(id) => {
                    let Some(c) = app.chat_by_id(&id) else { return Line::raw("") };
                    let icon = match c.kind {
                        Kind::Direct(_) => ic.person,
                        Kind::Group(_) => ic.group,
                    };
                    let mut name = format!("{}{}", prefix(icon), qxp_cli::escape(&c.name));
                    if c.pinned {
                        name = format!("{} {name}", ic.pinned);
                    }
                    let mut line = count_line(name, c.unread, w, c.muted);
                    if c.inactive {
                        line = line.patch_style(dim());
                    }
                    if c.muted && c.unread == 0 {
                        line.spans.pop();
                        line.spans.push(Span::styled(ic.muted, dim()));
                    }
                    line
                }
            };
            highlight(line, w, sel, true)
        })
        .collect();
    f.render_widget(Paragraph::new(lines), content);
}

/// A sidebar row: `name`, then a count on the right if any.
fn count_line(name: String, count: usize, w: usize, muted: bool) -> Line<'static> {
    let n = if count > 0 { count.to_string() } else { String::new() };
    let name = fit(&name, w.saturating_sub(width(&n) + 1));
    let style = if muted { dim() } else { Style::default().fg(UNREAD).add_modifier(Modifier::BOLD) };
    let name_style = if count > 0 && !muted { Style::default().add_modifier(Modifier::BOLD) } else { Style::default() };
    Line::from(vec![Span::styled(name, name_style), Span::raw(" "), Span::styled(n, style)])
}

/// Setup, People, or Settings: rows of label, value, and note.
fn draw_page(f: &mut Frame, app: &mut App, area: Rect) {
    let focused = app.focus == Focus::Main;
    let title = match app.view {
        View::Setup => "Setup",
        View::People => "People",
        _ => "Settings",
    };
    let content = pane(f, area, Line::styled(title, title_style(focused)));
    let entries = pages::entries(app);
    let selectable = pages::selectable(&entries);
    app.page_sel = app.page_sel.min(selectable.len().saturating_sub(1));
    let w = content.width as usize;
    let lw = entries.iter().filter_map(|e| if let Entry::Item { label, .. } = e { Some(width(label)) } else { None }).max().unwrap_or(0).min(w / 3).max(12);
    let mut lines = vec![];
    let mut rows = vec![];
    let mut sel_line = 0;
    for (i, e) in entries.iter().enumerate() {
        let row = selectable.iter().position(|&s| s == i);
        rows.push(row);
        let line = match e {
            Entry::Note(t) => Line::styled(*t, dim()),
            Entry::Header(t) => Line::styled(t.clone(), header()),
            Entry::Blank => Line::raw(""),
            Entry::Item { label, value, note, .. } => {
                let sel = row == Some(app.page_sel);
                if sel {
                    sel_line = lines.len();
                }
                let mut spans = vec![Span::raw(fit(label, lw)), Span::raw("  ")];
                let room = w.saturating_sub(lw + 2);
                let value = if width(value) > room { fit(value, room) } else { value.clone() };
                spans.push(Span::styled(value.clone(), Style::default().fg(ACCENT)));
                if !note.is_empty() && width(&value) + 2 + width(note) <= room {
                    spans.push(Span::styled(format!("{}{note}", if value.is_empty() { "" } else { "  " }), dim()));
                }
                highlight(Line::from(spans), w, sel, focused)
            }
        };
        lines.push(line);
    }
    let h = content.height as usize;
    app.page_off = follow(app.page_off, sel_line, h);
    app.hits.page = content;
    app.hits.page_rows = rows.into_iter().skip(app.page_off).take(h).collect();
    f.render_widget(Paragraph::new(lines).scroll((app.page_off as u16, 0)), content);
}

/// Bottom lines, first that applies: the status message, running jobs,
/// or the keys for what is selected, wrapped onto two lines if they need them.
fn status_lines(app: &App, w: usize) -> Vec<Line<'static>> {
    match &app.status {
        Some((m, true, _)) => return vec![Line::styled(format!(" {m}"), red())],
        Some((m, false, _)) => return vec![Line::styled(format!(" {m}"), Style::default().fg(ratatui::style::Color::Magenta))],
        None if app.jobs > 0 => return vec![Line::styled(format!(" {}working…", prefix(icons(app).sync)), accent())],
        None => {}
    }
    let mut lines = vec![Line::raw(" ")];
    let mut used = 1;
    for (k, d) in keys::help::hints(app) {
        let n = width(k) + width(d) + 3;
        if used + n > w && used > 1 {
            if lines.len() == 2 {
                break;
            }
            lines.push(Line::raw(" "));
            used = 1;
        }
        let line = lines.last_mut().expect("one");
        line.spans.push(Span::styled(k, key_style()));
        line.spans.push(Span::styled(format!(" {d}  "), dim()));
        used += n;
    }
    lines
}
