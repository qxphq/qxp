//! Relay origin validation (§2.1). Exact spelling only; no normalization.

use crate::bounds;

pub fn is_valid_origin(s: &str) -> bool {
    if s.len() > bounds::ORIGIN {
        return false;
    }
    let Some(rest) = s.strip_prefix("https://") else { return false };
    let (host, port) = match rest.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    host.len() <= 253 && host.split('.').all(valid_label) && port.is_none_or(valid_port)
}

fn valid_label(l: &str) -> bool {
    let b = l.as_bytes();
    (1..=63).contains(&b.len())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && b[0] != b'-'
        && b[b.len() - 1] != b'-'
}

fn valid_port(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 5
        && p.bytes().all(|c| c.is_ascii_digit())
        && !p.starts_with('0')
        && p.parse::<u32>().is_ok_and(|n| n <= 65535 && n != 443)
}
