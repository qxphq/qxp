//! Backups: every message and file on a device, as a plain tar any client
//! restores (ARCHITECTURE.md, "Clients"). Not part of the protocol.
//!
//! The tar (POSIX ustar) holds `messages.json` (`Doc`), then each file's
//! plaintext at `file_path`. Readable by anyone who has it: not encrypted.
//! Restoring merges the messages like history from another device (§5.5).
//! A client writes it entry by entry (`tar_header`, the data, `tar_padding`
//! zeros, then `TAR_END`) and reads it header by header (`tar_read`), so a
//! large backup need not be in memory.

use crate::views::HistoryView;
use crate::{ActionError, Result};
use qxp_protocol::b64;
use qxp_protocol::blob::BlobId;
use qxp_protocol::types::HistoryEntry;
use serde::{Deserialize, Serialize};

/// The version in `messages.json`.
pub const VERSION: u32 = 1;
/// A tar ends with two empty blocks.
pub const TAR_END: [u8; 1024] = [0; 1024];
/// The name of the messages document in the tar.
pub const MESSAGES: &str = "messages.json";

/// A chat's title when the backup was made, for reading it by hand.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChatTitle {
    pub id: String,
    pub title: String,
}

/// `messages.json`.
#[derive(Serialize, Deserialize)]
struct Doc {
    qxp_backup: u32,
    exported_at: u64,
    #[serde(default)]
    chats: Vec<ChatTitle>,
    messages: Vec<HistoryView>,
}

/// `messages.json` for `entries`, oldest first.
pub fn messages_json(entries: Vec<HistoryEntry>, chats: Vec<ChatTitle>, exported_at: u64) -> String {
    let doc = Doc { qxp_backup: VERSION, exported_at, chats, messages: entries.into_iter().map(HistoryView::from_entry).collect() };
    serde_json::to_string_pretty(&doc).expect("encodes")
}

/// The messages of a backup's `messages.json`, each checked as a history
/// entry (§5.5); fails if it is not a qxp backup or one is not valid.
pub fn read_messages(json: &str) -> Result<Vec<HistoryEntry>> {
    let doc: Doc = serde_json::from_str(json).map_err(|_| ActionError::Invalid("not a qxp backup"))?;
    if doc.qxp_backup != VERSION {
        return Err(ActionError::Invalid("not a qxp backup"));
    }
    doc.messages.into_iter().map(HistoryView::into_entry).collect()
}

/// Where a file goes in the tar: its blob ID, then the end of its name.
pub fn file_path(id: &BlobId, name: Option<&str>) -> String {
    // Each run of other characters becomes one `_`.
    let (mut safe, mut run) = (String::new(), false);
    for c in name.unwrap_or_default().chars() {
        let ok = c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if ok {
            safe.push(c);
        } else if !run {
            safe.push('_');
        }
        run = !ok;
    }
    let tail = &safe[safe.len().saturating_sub(50)..];
    format!("files/{}-{tail}", b64::encode(id))
}

/// The blob ID of a file in the tar, from its path.
pub fn file_id(path: &str) -> Option<BlobId> {
    b64::decode32(path.strip_prefix("files/")?.get(..43)?)
}

/// A file's 512-byte header; `name` is ASCII, at most 100 bytes.
pub fn tar_header(name: &str, size: u64, mtime_secs: u64) -> [u8; 512] {
    let mut h = [0u8; 512];
    let mut put = |at: usize, text: &str| h[at..at + text.len()].copy_from_slice(text.as_bytes());
    put(0, &name[..name.len().min(100)]);
    put(100, "0000644");
    put(108, "0000000");
    put(116, "0000000");
    put(124, &format!("{size:011o}"));
    put(136, &format!("{mtime_secs:011o}"));
    put(148, "        ");
    put(156, "0");
    put(257, "ustar");
    put(263, "00");
    // Six octal digits, a NUL, and the space left from summing.
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    h[148..154].copy_from_slice(format!("{sum:06o}").as_bytes());
    h[154] = 0;
    h
}

/// Zeros after a file's data, to a whole block.
pub fn tar_padding(size: u64) -> usize {
    ((512 - size % 512) % 512) as usize
}

/// What a tar header says.
#[derive(Debug, PartialEq, Eq)]
pub enum TarItem {
    /// The end: an empty block.
    End,
    /// An entry of `size` bytes, `file` if a regular file; its data follows
    /// the header, then `tar_padding(size)` zeros.
    Entry { name: String, size: u64, file: bool },
}

/// Reads a 512-byte header; fails if it is not valid.
pub fn tar_read(h: &[u8]) -> Result<TarItem> {
    let bad = ActionError::Invalid("not a qxp backup");
    if h.len() != 512 {
        return Err(bad);
    }
    if h.iter().all(|&b| b == 0) {
        return Ok(TarItem::End);
    }
    let text = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|&x| x == 0).unwrap_or(b.len())]).into_owned();
    let octal = |b: &[u8]| u64::from_str_radix(text(b).trim(), 8).ok();
    let sum: u64 = h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { 32 } else { b as u64 }).sum();
    let size = octal(&h[124..136]).unwrap_or(0);
    if octal(&h[148..156]) != Some(sum) {
        return Err(bad);
    }
    let prefix = text(&h[345..500]);
    let name = if prefix.is_empty() { text(&h[..100]) } else { format!("{prefix}/{}", text(&h[..100])) };
    Ok(TarItem::Entry { name, size, file: matches!(h[156], b'0' | 0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tar_headers_round_trip() {
        let h = tar_header("files/x-a.txt", 1234, 1_700_000_000);
        assert_eq!(tar_read(&h).unwrap(), TarItem::Entry { name: "files/x-a.txt".into(), size: 1234, file: true });
        assert_eq!(tar_read(&[0; 512]).unwrap(), TarItem::End);
        let mut bad = h;
        bad[0] ^= 1;
        assert!(tar_read(&bad).is_err());
        assert_eq!(tar_padding(1234), 302);
        assert_eq!(tar_padding(1024), 0);
    }

    /// The header the web client made before this module, byte for byte.
    #[test]
    fn tar_header_is_the_web_clients() {
        let web = "6d657373616765732e6a736f6e00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000030303030363434003030303030303000303030303030300030303030303030303031320030303030303030303030310030313034343100203000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000757374617200303000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
        let hex: String = tar_header("messages.json", 10, 1).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, web);
    }

    #[test]
    fn file_paths() {
        let id = [7; 32];
        // As `'a_ b~~c (1).jpg'.replace(/[^A-Za-z0-9._-]+/g, '_')` in JS.
        let p = file_path(&id, Some("a_ b~~c (1).jpg"));
        assert_eq!(p, format!("files/{}-a__b_c_1_.jpg", b64::encode(&id)));
        assert_eq!(file_id(&p), Some(id));
        assert!(file_path(&id, Some(&"a".repeat(80))).ends_with(&format!("-{}", "a".repeat(50))));
        assert_eq!(file_id("messages.json"), None);
    }

    #[test]
    fn rejects_what_is_not_a_backup() {
        assert!(read_messages("{}").is_err());
        assert!(read_messages(r#"{"qxp_backup":2,"exported_at":0,"messages":[]}"#).is_err());
        assert_eq!(read_messages(r#"{"qxp_backup":1,"exported_at":0,"messages":[]}"#).unwrap(), vec![]);
    }
}
