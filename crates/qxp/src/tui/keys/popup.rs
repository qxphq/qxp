//! Keys in a popup: help, input, confirm, menu, people picker, text to read.

use super::line::edit_line;
use crate::tui::actions::{self};
use crate::tui::{App, Popup};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

pub(super) fn on_popup(app: &mut App, k: KeyEvent) {
    let Some(popup) = app.popup.take() else { return };
    let res = match popup {
        Popup::Help(scroll) => {
            app.popup = match k.code {
                KeyCode::Char('j') | KeyCode::Down => Some(Popup::Help(scroll + 1)),
                KeyCode::Char('k') | KeyCode::Up => Some(Popup::Help(scroll.saturating_sub(1))),
                _ => None,
            };
            Ok(())
        }
        Popup::Info { title, text, copy } => {
            match (k.code, copy) {
                (KeyCode::Char('y'), Some(c)) => {
                    crate::tui::text::copy(&c);
                    app.info("Copied".into());
                }
                (KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q'), _) => {}
                (_, copy) => app.popup = Some(Popup::Info { title, text, copy }),
            }
            Ok(())
        }
        Popup::Confirm(text, then) => match k.code {
            KeyCode::Char('y') | KeyCode::Enter => then(app),
            KeyCode::Char('n') | KeyCode::Char('q') | KeyCode::Esc => Ok(()),
            _ => {
                app.popup = Some(Popup::Confirm(text, then));
                Ok(())
            }
        },
        Popup::Menu(mut m) => {
            let digit = match k.code {
                KeyCode::Char(c) => c.to_digit(10).map(|d| d as usize).filter(|d| (1..=m.items.len()).contains(d)),
                _ => None,
            };
            match k.code {
                _ if let Some(d) = digit => {
                    let (_, act) = m.items.swap_remove(d - 1);
                    act(app)
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    m.sel = (m.sel + 1).min(m.items.len().saturating_sub(1));
                    app.popup = Some(Popup::Menu(m));
                    Ok(())
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    m.sel = m.sel.saturating_sub(1);
                    app.popup = Some(Popup::Menu(m));
                    Ok(())
                }
                KeyCode::Enter | KeyCode::Char('l') if !m.items.is_empty() => {
                    let (_, act) = m.items.swap_remove(m.sel);
                    act(app)
                }
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('h') => Ok(()),
                _ => {
                    app.popup = Some(Popup::Menu(m));
                    Ok(())
                }
            }
        }
        Popup::Pick(mut p) => match k.code {
            KeyCode::Char('j') | KeyCode::Down => {
                p.sel = (p.sel + 1).min(p.items.len().saturating_sub(1));
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
            KeyCode::Char('k') | KeyCode::Up => {
                p.sel = p.sel.saturating_sub(1);
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
            KeyCode::Char(' ') if p.multi => {
                if let Some(it) = p.items.get_mut(p.sel) {
                    it.2 = !it.2;
                }
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
            KeyCode::Enter => {
                let chosen: Vec<_> =
                    if p.multi { p.items.iter().filter(|i| i.2).map(|i| i.0).collect() } else { p.items.get(p.sel).map(|i| i.0).into_iter().collect() };
                (p.then)(app, chosen)
            }
            KeyCode::Esc | KeyCode::Char('q') => Ok(()),
            _ => {
                app.popup = Some(Popup::Pick(p));
                Ok(())
            }
        },
        Popup::Input(mut i) => match k.code {
            KeyCode::Enter => (i.then)(app, i.text),
            KeyCode::Esc => match i.cancel {
                Some(cancel) => cancel(app),
                None => Ok(()),
            },
            KeyCode::Tab if i.path => {
                i.text = actions::files::complete_path(&i.text);
                i.cursor = i.text.chars().count();
                app.popup = Some(Popup::Input(i));
                Ok(())
            }
            _ => {
                edit_line(&mut i.text, &mut i.cursor, k);
                app.popup = Some(Popup::Input(i));
                Ok(())
            }
        },
    };
    if let Err(e) = res {
        app.error(e);
    }
}
