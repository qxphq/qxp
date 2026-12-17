//! Look: the 16 ANSI colours (no RGB, so the TUI follows the terminal
//! theme), text styles, icon sets and layout helpers shared by all panes
//! and popups.
//!
//! Invariants: only ANSI colours; every `NERD` icon has a `PLAIN`
//! counterpart (may be empty).

use crate::config::IconSet;
use crate::tui::App;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

pub const ACCENT: Color = Color::Cyan;
pub const HEADER: Color = Color::Green;
pub const UNREAD: Color = Color::Yellow;
pub const KEY: Color = Color::Blue;

/// Names in group chats, by sender: the ANSI colours that read on both
/// light and dark themes.
pub const SENDERS: &[Color] = &[Color::Magenta, Color::Yellow, Color::Blue, Color::Green, Color::Red, Color::Cyan];

pub struct Icons {
    pub people: &'static str,
    pub settings: &'static str,
    pub person: &'static str,
    pub group: &'static str,
    pub pinned: &'static str,
    pub muted: &'static str,
    pub file: &'static str,
    pub contact: &'static str,
    pub place: &'static str,
    pub reply: &'static str,
    pub forward: &'static str,
    pub sent: &'static str,
    pub delivered: &'static str,
    pub read: &'static str,
    pub sync: &'static str,
    pub offline: &'static str,
}

pub const NERD: Icons = Icons {
    people: "\u{f0c0}",
    settings: "\u{f013}",
    person: "\u{f007}",
    group: "\u{f0c0}",
    pinned: "\u{f08d}",
    muted: "\u{f1f6}",
    file: "\u{f0c6}",
    contact: "\u{f2bb}",
    place: "\u{f041}",
    reply: "\u{f112}",
    forward: "\u{f064}",
    sent: "\u{f017}",
    delivered: "\u{f00c}",
    read: "\u{f560}",
    sync: "\u{f021}",
    offline: "\u{f127}",
};

pub const PLAIN: Icons = Icons {
    people: "",
    settings: "",
    person: "",
    group: "",
    pinned: "^",
    muted: "~",
    file: "+",
    contact: "@",
    place: "#",
    reply: "↪",
    forward: "→",
    sent: "·",
    delivered: "✓",
    read: "✓✓",
    sync: "↻",
    offline: "!",
};

pub fn icons(app: &App) -> &'static Icons {
    match app.cfg.icons {
        IconSet::Nerd => &NERD,
        IconSet::Plain => &PLAIN,
    }
}

/// `icon` followed by a space, or nothing when the icon set has none.
pub fn prefix(icon: &str) -> String {
    if icon.is_empty() { String::new() } else { format!("{icon} ") }
}

pub fn dim() -> Style {
    Style::default().fg(Color::DarkGray)
}

pub fn accent() -> Style {
    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
}

/// Focused selection: accent background, dark text.
pub fn selected() -> Style {
    Style::default().bg(ACCENT).fg(Color::Black).add_modifier(Modifier::BOLD)
}

pub fn header() -> Style {
    Style::default().fg(HEADER).add_modifier(Modifier::BOLD)
}

pub fn key_style() -> Style {
    Style::default().fg(KEY).add_modifier(Modifier::BOLD)
}

pub fn red() -> Style {
    Style::default().fg(Color::Red)
}

pub fn width(s: &str) -> usize {
    Span::raw(s).width()
}

/// Cut `s` to `w` columns with an ellipsis, or pad it to exactly `w`.
pub fn fit(s: &str, w: usize) -> String {
    if width(s) <= w {
        return format!("{s}{}", " ".repeat(w - width(s)));
    }
    let mut out = String::new();
    for c in s.chars() {
        if width(&out) + width(&c.to_string()) + 1 > w {
            break;
        }
        out.push(c);
    }
    let pad = w.saturating_sub(width(&out) + 1);
    format!("{out}…{}", " ".repeat(pad))
}

/// Cut `s` to `w` columns with an ellipsis; never pads.
pub fn cut(s: &str, w: usize) -> String {
    fit(s, w).trim_end().to_string()
}

/// Word wrap to `w` columns; long words are cut. Keeps empty lines.
pub fn wrap(text: &str, w: usize) -> Vec<String> {
    let w = w.max(4);
    let mut out = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let sep = usize::from(!line.is_empty());
            if width(&line) + sep + width(word) <= w {
                if sep == 1 {
                    line.push(' ');
                }
                line.push_str(word);
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                if width(&line) + width(&c.to_string()) > w {
                    out.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
        }
        out.push(line);
    }
    out
}

/// A pane title: accent when the pane has the focus.
pub fn title_style(focused: bool) -> Style {
    if focused { accent() } else { header() }
}

/// A pane: no frame, one blank column on each side, `title` on the first
/// row and a blank row below it. Returns the content area.
pub fn pane(f: &mut Frame, area: Rect, title: Line<'static>) -> Rect {
    let area = Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), area.height);
    let [t, _, content] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(area);
    f.render_widget(Paragraph::new(title), t);
    content
}

/// A dim vertical rule between two panes.
pub fn rule(f: &mut Frame, area: Rect) {
    f.render_widget(Block::default().borders(Borders::LEFT).border_style(dim()), area);
}

/// Background of the selected row in a pane without the focus.
pub const SELECTED_IDLE: Color = Color::Indexed(238);

/// The selected row: an accent bar in the focused pane, a gray one in the
/// other, so it stays clear which row is open.
pub fn highlight(line: Line<'static>, w: usize, sel: bool, focused: bool) -> Line<'static> {
    if !sel {
        return line;
    }
    let mut line = line;
    let pad = w.saturating_sub(line.width());
    line.spans.push(Span::raw(" ".repeat(pad)));
    let spans = line
        .spans
        .into_iter()
        .map(|s| {
            let st = if focused { s.style.fg(Color::Black).bg(ACCENT) } else { s.style.bg(SELECTED_IDLE) };
            s.style(st)
        })
        .collect::<Vec<_>>();
    let line = Line::from(spans);
    if focused { line.style(selected()) } else { line }
}

/// Scroll offset that keeps `sel` visible in `h` rows.
pub fn follow(off: usize, sel: usize, h: usize) -> usize {
    if h == 0 {
        0
    } else if sel < off {
        sel
    } else if sel >= off + h {
        sel + 1 - h
    } else {
        off
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_words_and_cuts_long_ones() {
        assert_eq!(wrap("hello big world", 9), vec!["hello big", "world"]);
        assert_eq!(wrap("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb", 9), vec!["a", "", "b"]);
    }

    #[test]
    fn fits() {
        assert_eq!(fit("abc", 5), "abc  ");
        assert_eq!(fit("abcdef", 4), "abc…");
    }
}
