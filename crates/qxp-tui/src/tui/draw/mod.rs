//! All rendering: frame layout (tab bar, the open tab, bottom lines), the
//! tabs, the list pages, and the bottom lines; the chat and popups live in
//! submodules. Look and feel: no frames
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

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.hits = Default::default();
    // A blank line above the bottom lines.
    let mut status = status_lines(app, area.width as usize);
    status.insert(0, Line::raw(""));
    let tabs = if app.p.is_some() { 2 } else { 0 };
    let [top, body, bottom] = Layout::vertical([Constraint::Length(tabs), Constraint::Min(3), Constraint::Length(status.len() as u16)]).areas(area);
    if app.p.is_none() {
        draw_page(f, app, body);
    } else {
        draw_tabs(f, app, top);
        draw_right(f, app, body);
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

/// The tab bar: People, Settings, then each chat, pinned first, with
/// unread counts; it scrolls sideways to keep the open tab in view. A dim
/// rule under it.
fn draw_tabs(f: &mut Frame, app: &mut App, area: Rect) {
    let ic = icons(app);
    let s = app.p().core.state();
    let (requests, invites) = (s.requests.len(), s.groups.values().filter(|g| g.status == qxp_protocol::types::GroupStatus::Pending).count());
    let asks = s.history_requests.len();
    // Each item: its spans, and its row in `side` if it is a tab.
    let items: Vec<(Vec<Span<'static>>, Option<usize>)> = app
        .side
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let sel = i == app.side_sel;
            let tab = |name: String, count: usize, dim_it: bool, muted: bool| {
                let mut style = if dim_it {
                    dim()
                } else if count > 0 && !muted {
                    Style::default().add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                if sel {
                    style = Style::default().fg(ratatui::style::Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD);
                }
                let mut spans = vec![Span::styled(format!(" {name}"), style)];
                if count > 0 {
                    let c = if sel {
                        style
                    } else if muted {
                        dim()
                    } else {
                        Style::default().fg(UNREAD).add_modifier(Modifier::BOLD)
                    };
                    spans.push(Span::styled(format!(" {count}"), c));
                }
                spans.push(Span::styled(" ", style));
                (spans, Some(i))
            };
            Some(match *row {
                SideRow::Blank => return None,
                SideRow::Header("Archived") => (vec![Span::styled(" │ archived:", dim())], None),
                SideRow::Header(_) => (vec![Span::styled(" │", dim())], None),
                SideRow::People => tab(format!("{}People", prefix(ic.people)), requests + invites, false, false),
                SideRow::Settings => tab(format!("{}Settings", prefix(ic.settings)), asks, false, false),
                SideRow::Chat(c) => {
                    let c = &app.chats[c];
                    let icon = match c.kind {
                        Kind::Direct(_) => ic.person,
                        Kind::Group(_) => ic.group,
                    };
                    let mut name = format!("{}{}", prefix(icon), cut(&c.name, 24));
                    if c.pinned {
                        name = format!("{} {name}", ic.pinned);
                    }
                    if c.muted && c.unread == 0 {
                        name = format!("{name} {}", ic.muted);
                    }
                    tab(name, c.unread, c.inactive, c.muted)
                }
            })
        })
        .collect();
    let w = |spans: &[Span]| spans.iter().map(|s| width(&s.content)).sum::<usize>();
    let avail = area.width.saturating_sub(4) as usize;
    let sel = items.iter().position(|(_, i)| *i == Some(app.side_sel)).unwrap_or(0);
    let mut off = app.side_off.min(sel);
    while off < sel && items[off..=sel].iter().map(|(sp, _)| w(sp)).sum::<usize>() > avail {
        off += 1;
    }
    app.side_off = off;
    let mut spans = vec![Span::styled(if off > 0 { "‹" } else { " " }, dim())];
    let mut x = area.x + 1;
    let mut used = 0;
    let mut more = false;
    for (sp, i) in &items[off..] {
        let n = w(sp);
        if used + n > avail {
            more = true;
            break;
        }
        if let Some(i) = i {
            app.hits.tabs.push((Rect::new(x, area.y, n as u16, 1), *i));
        }
        spans.extend(sp.iter().cloned());
        x += n as u16;
        used += n;
    }
    spans.push(Span::raw(" ".repeat(avail.saturating_sub(used) + 1)));
    spans.push(Span::styled(if more { "›" } else { " " }, dim()));
    if app.net.offline {
        spans.push(Span::styled(format!(" {}offline", prefix(ic.offline)), red()));
    }
    let [bar, line] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    f.render_widget(Paragraph::new(Line::from(spans)), bar);
    f.render_widget(Paragraph::new(Line::styled("─".repeat(area.width as usize), dim())), line);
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
    let n = pages::selectable(&entries).len();
    app.page_sel = app.page_sel.min(n.saturating_sub(1));
    let w = content.width as usize;
    let lw = entries.iter().filter_map(|e| if let Entry::Item { label, .. } = e { Some(width(label)) } else { None }).max().unwrap_or(0).min(w / 3).max(12);
    let mut lines = vec![];
    let mut rows = vec![];
    let mut sel_line = 0;
    for (i, e) in entries.iter().enumerate() {
        rows.push(pages::selectable(&entries).iter().position(|&s| s == i));
        let line = match e {
            Entry::Header(t) if t.is_empty() => Line::styled("None yet.", dim()),
            Entry::Header(t) => Line::styled(t.clone(), header()),
            Entry::Blank => Line::raw(""),
            Entry::Item { label, value, note, .. } => {
                let sel = keys::page_selected(app, &entries, i);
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
    for (k, d) in keys::hints(app) {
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
