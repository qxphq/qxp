//! Pictures in chats: fetched and decoded off the UI thread, kept in memory
//! only (never decrypted to disk), drawn with the terminal's graphics
//! protocol (kitty, sixel, iTerm2) or half blocks, as `../taggr-tui` does.
//!
//! Invariants: no terminal query (a terminal that does not answer would
//! swallow the first key); the protocol comes from `picture_protocol`, or
//! from the terminal the environment names, when it is not supported; half
//! blocks inside tmux. Pictures are decoded off the UI thread with size
//! limits; the cache keeps the newest `KEEP`, and a picture evicted is
//! fetched again when seen again.

use crate::config::Config;
use image::DynamicImage;
use qxp_client_core::state::Id;
use qxp_protocol::types::FileRef;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use std::collections::{HashMap, HashSet, VecDeque};

/// Pictures are never taller than this many rows, nor wider than `MAX_COLS`.
pub const MAX_ROWS: u16 = 16;
pub const MAX_COLS: u16 = 48;
/// Larger files are not fetched on their own; `o` opens them.
const MAX_FETCH: u64 = 20 * 1024 * 1024;
/// Decoded pictures kept; past it the oldest go, and are fetched again
/// when seen again.
const KEEP: usize = 100;

pub struct Images {
    picker: Option<Picker>,
    protos: HashMap<Id, StatefulProtocol>,
    /// `protos`' keys, oldest first.
    order: VecDeque<Id>,
    dims: HashMap<Id, (u32, u32)>,
    pending: HashSet<Id>,
    failed: HashSet<Id>,
    /// Wanted by the last frame, not yet requested.
    pub queue: Vec<FileRef>,
}

/// Whether a file is shown as a picture: an image, or anything with a thumbnail.
/// The full-file size bound applies only when the full file would be fetched.
pub fn is_picture(f: &FileRef) -> bool {
    !f.voice && (f.thumb.is_some() || (f.size <= MAX_FETCH && f.r#type.starts_with("image/") && !f.r#type.contains("heic") && !f.r#type.contains("heif")))
}

/// Decodes a picture with small resource limits: documents from peers are not
/// trusted to be small.
pub(super) fn decode_picture(bytes: &[u8]) -> Option<DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(64 << 20);
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.limits(limits);
    reader.decode().ok()
}

impl Images {
    pub fn new(cfg: &Config) -> Images {
        let picker = cfg.pictures.then(|| {
            let font = ratatui::crossterm::terminal::window_size()
                .ok()
                .filter(|w| w.width > 0 && w.columns > 0 && w.height > 0 && w.rows > 0)
                .map(|w| ratatui_image::FontSize { width: w.width / w.columns, height: w.height / w.rows })
                .unwrap_or(ratatui_image::FontSize { width: 8, height: 16 });
            #[allow(deprecated)] // the replacement is the stdin query avoided above
            let mut p = Picker::from_fontsize(font);
            p.set_protocol_type(match cfg.picture_protocol.as_str() {
                "kitty" => ProtocolType::Kitty,
                "sixel" => ProtocolType::Sixel,
                "iterm2" => ProtocolType::Iterm2,
                "halfblocks" => ProtocolType::Halfblocks,
                _ => guess_protocol(),
            });
            p
        });
        Images { picker, protos: HashMap::new(), order: VecDeque::new(), dims: HashMap::new(), pending: HashSet::new(), failed: HashSet::new(), queue: vec![] }
    }

    pub fn enabled(&self) -> bool {
        self.picker.is_some()
    }

    /// Columns and rows the picture takes in `cols` columns at most (not
    /// upscaled); the file's own size until the picture is here.
    pub fn size(&self, f: &FileRef, cols: u16) -> (u16, u16) {
        let Some(p) = &self.picker else { return (0, 0) };
        if self.failed.contains(&f.id) {
            return (0, 0);
        }
        let Some((w, h)) = self.dims.get(&f.id).copied().or(f.width.zip(f.height).map(|(w, h)| (w as u32, h as u32))) else {
            return (cols.min(MAX_COLS), 6);
        };
        let fs = p.font_size();
        let (fw, fh) = (fs.width.max(1) as f32, fs.height.max(1) as f32);
        let px_w = (cols.min(MAX_COLS) as f32 * fw).min(w as f32);
        let mut px_h = h as f32 * px_w / w.max(1) as f32;
        let mut px_w = px_w;
        if px_h / fh > MAX_ROWS as f32 {
            px_w *= MAX_ROWS as f32 * fh / px_h;
            px_h = MAX_ROWS as f32 * fh;
        }
        (((px_w / fw).ceil() as u16).max(1), ((px_h / fh).ceil() as u16).clamp(1, MAX_ROWS))
    }

    /// The picture, asking for it if it is not here yet.
    pub fn get(&mut self, f: &FileRef) -> Option<&mut StatefulProtocol> {
        if self.picker.is_some() && !self.protos.contains_key(&f.id) && !self.pending.contains(&f.id) && !self.failed.contains(&f.id) {
            self.pending.insert(f.id);
            self.queue.push(f.clone());
        }
        self.protos.get_mut(&f.id)
    }

    pub fn insert(&mut self, f: &FileRef, img: Option<DynamicImage>) {
        self.pending.remove(&f.id);
        match (img, &self.picker) {
            (Some(img), Some(p)) => {
                self.dims.insert(f.id, (img.width(), img.height()));
                self.protos.insert(f.id, p.new_resize_protocol(img));
                self.order.push_back(f.id);
            }
            _ => {
                self.failed.insert(f.id);
            }
        }
        while self.order.len() > KEEP {
            let old = self.order.pop_front().expect("over KEEP");
            self.protos.remove(&old);
        }
    }
}

/// The graphics protocol the terminal most likely speaks, from its
/// environment. Inside tmux only half blocks are safe without passthrough.
fn guess_protocol() -> ProtocolType {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if !var("TMUX").is_empty() {
        return ProtocolType::Halfblocks;
    }
    let term = var("TERM");
    let prog = var("TERM_PROGRAM");
    if !var("KITTY_WINDOW_ID").is_empty() || term.contains("kitty") || prog == "ghostty" || term.contains("ghostty") {
        ProtocolType::Kitty
    } else if prog == "iTerm.app" || prog == "WezTerm" || !var("WEZTERM_EXECUTABLE").is_empty() {
        ProtocolType::Iterm2
    } else if term.contains("foot") || term.contains("mlterm") || term.contains("contour") {
        ProtocolType::Sixel
    } else {
        ProtocolType::Halfblocks
    }
}
