//! The mouse: a click selects a sidebar item or a row
//! (on the selected page row, it chooses it on release), the wheel moves
//! the selection (over the sidebar, the item), and a drag inside a pane
//! selects text, which release copies (OSC 52). Popups other than the help
//! need the keyboard.
//!
//! Invariants: `draw` records where each pane's rows are (`Hits`) every
//! frame, and `paint_selection` reads the selected text from what was drawn.

use super::{App, Focus, Popup, View, actions, keys};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;

/// Where the panes' rows were drawn.
#[derive(Default)]
pub struct Hits {
    pub side: Rect,
    pub chat: Rect,
    /// The message (index into `ChatView::rows`) of each line of `chat`.
    pub chat_rows: Vec<Option<usize>>,
    pub compose: Rect,
    pub page: Rect,
    /// The selectable index of each line of `page`.
    pub page_rows: Vec<Option<usize>>,
}

pub struct Selection {
    pub area: Rect,
    pub from: Position,
    pub to: Position,
    pub dragged: bool,
    /// The press was on the selected row: open it on release unless dragged.
    pub reopen: bool,
}

pub fn on_mouse(app: &mut App, m: MouseEvent) {
    let at = Position::new(m.column, m.row);
    if app.popup.is_some() {
        if matches!(app.popup, Some(Popup::Help(_))) && matches!(m.kind, MouseEventKind::Down(_)) {
            app.popup = None;
        }
        return;
    }
    let h = &app.hits;
    let (in_side, in_chat, in_page, in_compose) = (h.side.contains(at), h.chat.contains(at), h.page.contains(at), h.compose.contains(at));
    match m.kind {
        MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
            app.selection = None;
            let key = KeyEvent::new(if m.kind == MouseEventKind::ScrollDown { KeyCode::Char('j') } else { KeyCode::Char('k') }, KeyModifiers::NONE);
            if in_side {
                return app.switch_item(m.kind == MouseEventKind::ScrollDown);
            } else if in_chat || in_page {
                app.focus = Focus::Main;
            } else {
                return;
            }
            keys::on_key(app, key);
        }
        MouseEventKind::Down(MouseButton::Left) => {
            app.selection = None;
            let row = |r: Rect| (at.y - r.y) as usize;
            if in_side {
                let i = app.side_off + row(app.hits.side);
                if app.side.get(i).is_some_and(|r| r.selectable()) {
                    app.side_sel = i;
                    app.open_selected();
                    app.focus = Focus::Main;
                    keys::to_compose(app);
                    start(app, app.hits.side, at, false);
                }
            } else if in_chat {
                app.focus = Focus::Main;
                let idx = app.hits.chat_rows.get(row(app.hits.chat)).copied().flatten();
                let mut reopen = false;
                if let (Some(i), Some(c)) = (idx, app.chat.as_mut()) {
                    reopen = c.sel == Some(i);
                    c.sel = Some(i);
                }
                start(app, app.hits.chat, at, reopen);
            } else if in_page {
                app.focus = Focus::Main;
                let mut reopen = false;
                if let Some(i) = app.hits.page_rows.get(row(app.hits.page)).copied().flatten() {
                    reopen = app.page_sel == i;
                    app.page_sel = i;
                }
                start(app, app.hits.page, at, reopen);
            } else if in_compose && matches!(app.view, View::Chat(_)) {
                app.focus = Focus::Compose;
            }
            app.mark_read();
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some(s) = &mut app.selection {
                let a = s.area;
                s.to = Position::new(m.column.clamp(a.left(), a.right() - 1), m.row.clamp(a.top(), a.bottom() - 1));
                s.dragged |= s.to != s.from;
            }
        }
        MouseEventKind::Up(MouseButton::Left) => match app.selection.take() {
            Some(s) if s.dragged => {
                // Stays highlighted until the next key, click or scroll.
                app.selection = Some(s);
                if !app.selected_text.is_empty() {
                    super::text::copy(&app.selected_text);
                    app.info("Copied".into());
                }
            }
            Some(s) if s.reopen => {
                let res = match app.focus {
                    Focus::Main if matches!(app.view, View::Chat(_)) => Ok(()),
                    Focus::Main => actions::rows::page_enter(app),
                    Focus::Compose => Ok(()),
                };
                if let Err(e) = res {
                    app.error(e);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn start(app: &mut App, area: Rect, at: Position, reopen: bool) {
    app.selection = Some(Selection { area, from: at, to: at, dragged: false, reopen });
}

/// Highlights the dragged selection and keeps its text in
/// `App::selected_text`: the cells from `from` to `to` in reading order,
/// inside the pane, without trailing blanks.
pub fn paint_selection(buf: &mut Buffer, app: &mut App) {
    let Some(s) = app.selection.as_ref().filter(|s| s.dragged) else { return };
    let (a, b) = if (s.from.y, s.from.x) <= (s.to.y, s.to.x) { (s.from, s.to) } else { (s.to, s.from) };
    let mut text = String::new();
    let mut prev_msg: Option<usize> = None;
    let mut prev_w = 0;
    for y in a.y..=b.y {
        let x0 = if y == a.y { a.x } else { s.area.x };
        let x1 = if y == b.y { b.x } else { s.area.right() - 1 };
        let mut row = String::new();
        for x in x0..=x1 {
            if !buf.area.contains(Position::new(x, y)) {
                break;
            }
            let cell = &mut buf[(x, y)];
            row.push_str(cell.symbol());
            cell.modifier.insert(Modifier::REVERSED);
        }
        let msg =
            app.hits.chat.contains(Position::new(s.area.x, y)).then(|| app.hits.chat_rows.get((y - app.hits.chat.y) as usize).copied().flatten()).flatten();
        if y > a.y {
            if msg.is_some() && msg == prev_msg {
                // A row filled to the pane's edge was cut inside a word (a
                // URL, a long token): no space belongs there. A shorter row
                // broke at a space.
                if prev_w < s.area.width as usize {
                    text.push(' ');
                }
            } else {
                text.push('\n');
            }
        }
        let row = row.trim_end();
        prev_w = ratatui::text::Span::raw(row).width();
        prev_msg = msg;
        text.push_str(row);
    }
    app.selected_text = text;
}
