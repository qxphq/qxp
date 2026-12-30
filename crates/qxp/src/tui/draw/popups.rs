//! Popups over the main screen: help, text input, confirm, menu, people
//! picker, and text to read.

use super::theme::*;
use crate::tui::{App, Popup, keys};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

fn popup_block(title: &str) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .padding(Padding::horizontal(1))
        .title(Line::styled(format!(" {title} "), accent()))
}

fn keys_line(keys: &[(&'static str, &'static str)]) -> Line<'static> {
    Line::from(keys.iter().flat_map(|(k, d)| [Span::styled(*k, key_style()), Span::styled(format!(" {d}    "), dim())]).collect::<Vec<_>>())
}

/// A list of rows with a selection, scrolled to keep it in view.
fn list(f: &mut Frame, area: Rect, title: &str, rows: Vec<Line<'static>>, sel: usize, footer: Line<'static>) {
    let h = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let w = rows.iter().map(|l| l.width() as u16).max().unwrap_or(0).max(width(title) as u16 + 4).max(footer.width() as u16) + 4;
    let r = centered(area, w.clamp(30, 80), h);
    f.render_widget(Clear, r);
    let block = popup_block(title);
    let inner = block.inner(r);
    f.render_widget(block, r);
    let rows_h = inner.height.saturating_sub(2) as usize;
    let off = follow(0, sel, rows_h);
    let iw = inner.width as usize;
    let mut lines: Vec<Line> = rows.into_iter().enumerate().skip(off).take(rows_h).map(|(i, l)| highlight(l, iw, i == sel, true)).collect();
    lines.push(Line::raw(""));
    lines.push(footer);
    f.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn draw_popup(f: &mut Frame, app: &mut App, area: Rect) {
    match &app.popup {
        Some(Popup::Help(scroll)) => draw_help(f, area, *scroll),
        Some(Popup::Input(i)) => {
            let w = 72u16.min(area.width.saturating_sub(2));
            let iw = w.saturating_sub(6) as usize;
            // Long text (an invitation) scrolls to keep the cursor in view.
            let before: String = i.text.chars().take(i.cursor).collect();
            let skip = width(&before).saturating_sub(iw.saturating_sub(1));
            let shown: String = {
                let mut out = String::new();
                let mut col = 0;
                for c in i.text.chars() {
                    let cw = width(&c.to_string());
                    if col >= skip && width(&out) + cw <= iw {
                        out.push(if i.secret { '•' } else { c });
                    }
                    col += cw;
                }
                out
            };
            let hint = wrap(&i.hint, iw);
            let r = centered(area, w, 4 + hint.len() as u16);
            f.render_widget(Clear, r);
            let mut lines = vec![Line::raw(format!("› {shown}")), Line::raw("")];
            lines.extend(hint.into_iter().map(|h| Line::styled(h, dim())));
            f.render_widget(Paragraph::new(lines).block(popup_block(&i.title)), r);
            let cx = r.x + 4 + (width(&before) - skip) as u16;
            f.set_cursor_position(Position::new(cx.min(r.x + r.width - 2), r.y + 1));
        }
        Some(Popup::Confirm(text, _)) => {
            let lines = wrap(text, 56);
            let r = centered(area, 62, 4 + lines.len() as u16);
            f.render_widget(Clear, r);
            let mut out: Vec<Line> = lines.into_iter().map(Line::raw).collect();
            out.push(Line::raw(""));
            out.push(keys_line(&[("y", "yes"), ("n", "no")]));
            f.render_widget(Paragraph::new(out).block(popup_block("Sure?")), r);
        }
        Some(Popup::Menu(m)) => {
            let rows = m.items.iter().enumerate().map(|(i, (label, _))| {
                let n = if i < 9 { format!("{} ", i + 1) } else { "  ".into() };
                Line::from(vec![Span::styled(n, key_style()), Span::raw(label.clone())])
            });
            list(f, area, &m.title, rows.collect(), m.sel, keys_line(&[("Enter", "choose"), ("Esc", "close")]));
        }
        Some(Popup::Pick(p)) => {
            let rows = p.items.iter().map(|(_, name, on)| {
                let mark = if !p.multi {
                    "  "
                } else if *on {
                    "● "
                } else {
                    "○ "
                };
                Line::from(vec![Span::styled(mark, accent()), Span::raw(name.clone())])
            });
            let footer = if p.multi {
                keys_line(&[("Space", "mark"), ("Enter", "done"), ("Esc", "cancel")])
            } else {
                keys_line(&[("Enter", "choose"), ("Esc", "cancel")])
            };
            list(f, area, &p.title, rows.collect(), p.sel, footer);
        }
        Some(Popup::Info { title, text, copy }) => {
            let w = 72u16.min(area.width.saturating_sub(2));
            let lines = wrap(text, w.saturating_sub(4) as usize);
            let r = centered(area, w, lines.len() as u16 + 4);
            f.render_widget(Clear, r);
            let mut out: Vec<Line> = lines.into_iter().map(|l| Line::styled(l, Style::default().add_modifier(Modifier::BOLD))).collect();
            out.push(Line::raw(""));
            out.push(keys_line(if copy.is_some() { &[("y", "copy"), ("Enter", "close")] } else { &[("Enter", "close")] }));
            f.render_widget(Paragraph::new(out).wrap(Wrap { trim: false }).block(popup_block(title)), r);
        }
        None => {}
    }
}

fn draw_help(f: &mut Frame, area: Rect, scroll: u16) {
    let r = centered(area, 64, keys::help::HELP.len() as u16 + 4);
    f.render_widget(Clear, r);
    let kw = keys::help::HELP.iter().map(|(k, _)| width(k)).max().unwrap_or(0);
    let lines: Vec<Line> = keys::help::HELP
        .iter()
        .map(|(k, d)| if k.is_empty() { Line::styled(*d, header()) } else { Line::from(vec![Span::styled(format!("{k:<kw$}  "), key_style()), Span::raw(*d)]) })
        .collect();
    let block = popup_block("Keys");
    let inner = block.inner(r);
    f.render_widget(block, r);
    let clipped = lines.len() > inner.height as usize;
    let footer_h = u16::from(clipped);
    let rows = inner.height.saturating_sub(footer_h) as usize;
    let max = (lines.len() as u16).saturating_sub(rows as u16);
    let body = Rect { height: inner.height.saturating_sub(footer_h), ..inner };
    f.render_widget(Paragraph::new(lines).scroll((scroll.min(max), 0)), body);
    if clipped {
        let f_area = Rect { y: inner.y + inner.height - 1, height: 1, ..inner };
        f.render_widget(Paragraph::new(keys_line(&[("j/k", "scroll"), ("Esc", "close")])), f_area);
    }
}
