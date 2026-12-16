//! Line editing for the message box and inputs: cursor in chars.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub(super) fn byte_at(s: &str, chars: usize) -> usize {
    s.char_indices().nth(chars).map_or(s.len(), |(i, _)| i)
}

pub(super) fn insert(text: &mut String, cursor: &mut usize, s: &str) {
    text.insert_str(byte_at(text, *cursor), s);
    *cursor += s.chars().count();
}

/// Line editing keys; true if the text changed.
pub fn edit_line(text: &mut String, cursor: &mut usize, k: KeyEvent) -> bool {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let n = text.chars().count();
    *cursor = (*cursor).min(n);
    match k.code {
        KeyCode::Char('a') if ctrl => *cursor = 0,
        KeyCode::Char('u') if ctrl => {
            text.replace_range(..byte_at(text, *cursor), "");
            *cursor = 0;
            return true;
        }
        KeyCode::Char('w') if ctrl => {
            let chars: Vec<char> = text.chars().collect();
            let mut i = *cursor;
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            while i > 0 && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
            text.replace_range(byte_at(text, i)..byte_at(text, *cursor), "");
            *cursor = i;
            return true;
        }
        KeyCode::Char(c) if !ctrl => {
            insert(text, cursor, &c.to_string());
            return true;
        }
        KeyCode::Backspace if *cursor > 0 => {
            *cursor -= 1;
            text.replace_range(byte_at(text, *cursor)..byte_at(text, *cursor + 1), "");
            return true;
        }
        KeyCode::Delete if *cursor < n => {
            text.replace_range(byte_at(text, *cursor)..byte_at(text, *cursor + 1), "");
            return true;
        }
        KeyCode::Left => *cursor = cursor.saturating_sub(1),
        KeyCode::Right => *cursor = (*cursor + 1).min(n),
        KeyCode::Home => *cursor = 0,
        KeyCode::End => *cursor = n,
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn line_editing() {
        let (mut t, mut c) = (String::new(), 0);
        for ch in "héllo wörld".chars() {
            edit_line(&mut t, &mut c, key(KeyCode::Char(ch)));
        }
        edit_line(&mut t, &mut c, key(KeyCode::Left));
        edit_line(&mut t, &mut c, key(KeyCode::Backspace));
        assert_eq!((t.as_str(), c), ("héllo wörd", 9));
        edit_line(&mut t, &mut c, KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!((t.as_str(), c), ("héllo d", 6));
        edit_line(&mut t, &mut c, KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!((t.as_str(), c), ("d", 0));
    }
}
