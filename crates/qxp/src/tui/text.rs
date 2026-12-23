//! Text helpers: a message in one line, times, and the clipboard.

use std::io::Write;

/// A message in one line, for lists and notifications.
pub fn summary(b: &qxp_protocol::types::TextBody) -> String {
    let text = qxp_cli::escape(&b.text.replace('\n', " "));
    if b.location.is_some() {
        return format!("Location {text}").trim_end().into();
    }
    if b.gif.is_some() {
        return format!("GIF {text}").trim_end().into();
    }
    if let Some(c) = &b.contact {
        return format!("Contact: {}", qxp_cli::escape(c.name.as_deref().unwrap_or("Someone")));
    }
    match &b.file {
        Some(f) if f.voice => "Voice message".into(),
        Some(f) if text.is_empty() => format!("File: {}", qxp_cli::escape(f.name.as_deref().unwrap_or(&f.r#type))),
        Some(_) => format!("File: {text}"),
        None => text,
    }
}

/// Copies text to the clipboard through the terminal (OSC 52).
/// Needs only std: the standard base64 table, padded.
pub fn copy(s: &str) {
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", osc52_base64(s.as_bytes()));
    let _ = out.flush();
}

pub(super) fn osc52_base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A time as the chat list shows it: the time today, else the date.
pub fn when(ms: u64) -> String {
    use chrono::{Local, TimeZone};
    let Some(t) = Local.timestamp_millis_opt(ms as i64).single() else { return String::new() };
    let now = Local::now();
    if t.date_naive() == now.date_naive() {
        t.format("%H:%M").to_string()
    } else if now.signed_duration_since(t).num_days() < 6 {
        t.format("%a").to_string()
    } else {
        t.format("%d.%m.%y").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads() {
        assert_eq!(osc52_base64(b"a"), "YQ==");
        assert_eq!(osc52_base64(b"ab"), "YWI=");
        assert_eq!(osc52_base64(b"abc"), "YWJj");
    }
}
