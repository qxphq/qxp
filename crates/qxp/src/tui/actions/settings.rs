//! Settings that need more than a toggle: the model, keeping, the photo.

use super::{act, confirm, menu};
use crate::store::{self};
use crate::tui::App;
use qxp_cli::{Res, err, now_ms};

/// The model list came: choose one, the likely speech to text one first.
pub fn pick_model(app: &mut App, ids: Vec<String>) {
    if ids.is_empty() {
        return app.error("The server lists no models.".into());
    }
    let mut ids = ids;
    if let Some(i) = ids.iter().position(|id| ["whisper", "stt", "transcri", "speech"].iter().any(|w| id.to_lowercase().contains(w))) {
        let guess = ids.remove(i);
        ids.insert(0, guess);
    }
    let items = ids
        .into_iter()
        .map(|id| {
            let label = id.clone();
            (
                label,
                act(move |app| {
                    store::set_pref(app.p(), crate::tui::prefs::PREF_STT_MODEL, Some(&id))?;
                    app.stt_changed();
                    Ok(())
                }),
            )
        })
        .collect();
    menu(app, "Speech to text model", items);
}

/// Keeps messages on this device for `ms` (0: for good), asking first if
/// that deletes some now.
pub(super) fn set_keep(app: &mut App, ms: u64) -> Res<()> {
    let n = if ms > 0 { store::count_older(app.p(), now_ms().saturating_sub(ms))? } else { 0 };
    let apply = move |app: &mut App| {
        store::set_pref(app.p(), crate::tui::prefs::PREF_KEEP, Some(&ms.to_string()))?;
        app.cleanup()
    };
    if n == 0 {
        return apply(app);
    }
    confirm(app, &format!("Delete {n} messages older than that on this device now? Export or back up first to keep a copy."), apply);
    Ok(())
}

/// A profile photo from a picture file: a square, at most 512 pixels, as a
/// JPEG small enough for the protocol (§0.2), as the web client makes it.
pub(super) fn avatar_from(path: &std::path::Path) -> Res<Vec<u8>> {
    let img = image::ImageReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(err)?
        .decode()
        .map_err(|_| "That is not a picture qxp can read.")?;
    let side = img.width().min(img.height());
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let small = square.resize_exact(side.min(512), side.min(512), image::imageops::FilterType::Lanczos3).to_rgb8();
    for (quality, scale) in [(85, 512), (60, 512), (40, 512), (40, 256)] {
        let pic =
            if scale < 512 { image::imageops::resize(&small, scale.min(side), scale.min(side), image::imageops::FilterType::Lanczos3) } else { small.clone() };
        let mut out = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&pic).map_err(err)?;
        if out.len() <= qxp_protocol::bounds::AVATAR {
            return Ok(out);
        }
    }
    Err("That picture could not be made small enough.".into())
}
