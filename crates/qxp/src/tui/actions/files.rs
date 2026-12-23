//! Files: sending, saving, backups (`qxp_client_core::backup`), and path entry.

use super::message::text_body;
use super::{input_path, selected};
use crate::config::expand;
use crate::store::{self};
use crate::tui::{App, View};
use qxp_cli::{Res, err, now_ms};
use qxp_protocol::b64;
use qxp_protocol::types::TextBody;

/// Backs up every message, and every file a relay still has, to the
/// download folder (qxp_client_core::backup); files are fetched first,
/// as this device keeps none.
pub(super) fn backup(app: &mut App) -> Res<()> {
    let (entries, dropped) = store::history_entries(app.p(), 0)?;
    let files = files_of(&entries);
    let chats = app.chats.iter().map(|c| qxp_client_core::backup::ChatTitle { id: b64::encode(&c.id), title: c.name.clone() }).collect();
    let n = entries.len();
    let doc = qxp_client_core::backup::messages_json(entries, chats, now_ms());
    std::fs::create_dir_all(&app.cfg.download_dir).map_err(err)?;
    let dest = app.cfg.download_dir.join(format!("qxp-backup-{}.tar", chrono::Local::now().format("%Y-%m-%d")));
    app.jobs += 1;
    app.net.backup(dest, doc, files.clone());
    let skipped = if dropped > 0 { format!(" ({dropped} skipped)") } else { String::new() };
    app.info(format!("Backing up {n} messages{skipped} and fetching {} files…", files.len()));
    Ok(())
}

/// The files the messages name, each once. Deleted messages name none
/// (`store::history_entries`).
pub(super) fn files_of(entries: &[qxp_protocol::types::HistoryEntry]) -> Vec<qxp_protocol::types::FileRef> {
    let mut seen = std::collections::HashSet::new();
    entries.iter().filter_map(|e| e.body.file.clone()).filter(|f| seen.insert(f.id)).collect()
}

/// Restores a backup from any qxp app: merges its messages like history
/// (§5.5), then puts its files on this profile's relay, pointing the
/// messages there, as this device keeps no files.
pub(super) fn restore_backup(app: &mut App, path: std::path::PathBuf) -> Res<()> {
    use qxp_client_core::backup::{self, TarItem};
    use std::io::{Read, Seek, SeekFrom};
    let mut tar = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (mut doc, mut files) = (None, std::collections::HashMap::new());
    let mut at = 0u64;
    loop {
        let mut head = [0u8; 512];
        if let Err(e) = tar.read_exact(&mut head) {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                return Err("This is not a qxp backup.".into());
            }
            return Err(err(e));
        }
        let TarItem::Entry { name, size, file } = backup::tar_read(&head).map_err(|_| "This is not a qxp backup.")? else { break };
        if file && name == backup::MESSAGES {
            let mut text = String::new();
            (&mut tar).take(size).read_to_string(&mut text).map_err(|_| "This is not a qxp backup.")?;
            doc = Some(text);
        } else if let Some(id) = backup::file_id(&name).filter(|_| file) {
            files.insert(id, (at + 512, size));
        }
        at += 512 + size + backup::tar_padding(size) as u64;
        tar.seek(SeekFrom::Start(at)).map_err(err)?;
    }
    let mut entries = backup::read_messages(&doc.ok_or("This is not a qxp backup.")?).map_err(|_| "This is not a qxp backup.")?;
    for e in &entries {
        e.validate().map_err(|_| "This is not a qxp backup.")?;
    }
    let p = app.p_mut();
    let origin = p.core.state().relay.as_ref().ok_or("no relay")?.origin.clone();
    let mut jobs = vec![];
    for e in entries.iter_mut() {
        let Some(f) = e.body.file.as_mut() else { continue };
        let Some(&(offset, size)) = files.get(&f.id).filter(|(_, size)| *size == f.size) else { continue };
        if size > qxp_protocol::blob::MAX_PLAINTEXT as u64 {
            return Err("This is not a qxp backup.".into());
        }
        if !jobs.iter().any(|(x, _, _): &(qxp_protocol::types::FileRef, u64, _)| x.id == f.id) {
            let (_, req) = p.core.blob_upload(&f.id).map_err(err)?;
            jobs.push((f.clone(), offset, req));
        }
        f.url = origin.clone();
    }
    let n = store::merge_history(p, entries)?;
    app.refresh();
    if !jobs.is_empty() {
        app.jobs += 1;
        app.net.restore_files(path, jobs);
    }
    app.info(format!("{n} messages restored"));
    Ok(())
}

pub fn save_file(app: &mut App, open: bool) -> Res<()> {
    let Some(m) = selected(app) else { return Ok(()) };
    let Some(file) = m.body.file.clone() else { return Err("That message has no file.".into()) };
    let name =
        file.name.clone().map(|n| n.replace('/', "_")).filter(|n| !n.starts_with('.')).unwrap_or_else(|| format!("qxp-{}", qxp_cli::short(&m.message_id)));
    let dest = free_path(&app.cfg.download_dir, &name);
    app.jobs += 1;
    app.net.save(file, dest, open);
    Ok(())
}

/// `dir/name`, or `dir/stem (n).ext` if that exists: a sender's file
/// name never replaces one of the user's files.
pub(super) fn free_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let (stem, ext) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    std::iter::once(dir.join(name)).chain((1..).map(|n| dir.join(format!("{stem} ({n}){ext}")))).find(|p| !p.exists()).expect("a free name")
}

/// Sends a file from disk to the open chat, with the composer's text as its caption.
pub fn attach(app: &mut App) {
    let View::Chat(conv) = app.view else { return };
    if let Some(c) = app.chat_by_id(&conv).filter(|c| c.inactive) {
        let why = if matches!(&c.kind, crate::store::Kind::Group(_)) { "You left this group." } else { "You cannot message this contact." };
        return app.error(why.into());
    }
    input_path(app, "Send a file", "its path", move |app, path| {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let mut sealed = app.p_mut().seal(&data, qxp_cli::guess_type(&path.to_string_lossy()).into(), name, false)?;
        // A picture's size lets other clients lay it out before it loads.
        if sealed.file.r#type.starts_with("image/")
            && let Ok((w, h)) =
                image::ImageReader::new(std::io::Cursor::new(&data)).with_guessed_format().map_err(err).and_then(|r| r.into_dimensions().map_err(err))
        {
            (sealed.file.width, sealed.file.height) = (Some(w as u64), Some(h as u64));
        }
        let d = app.drafts.remove(&conv).unwrap_or_default();
        let body = TextBody { file: Some(sealed.file), ..text_body(d.text.trim().to_string(), d.reply) };
        app.jobs += 1;
        app.net.upload(conv, sealed.req, sealed.sealed, body);
        app.info("Uploading…".into());
        Ok(())
    });
}

/// Completes a path in the file prompt: the longest common start of the matches.
pub fn complete_path(text: &str) -> String {
    let (dir, prefix) = match text.rfind('/') {
        Some(i) => (&text[..=i], &text[i + 1..]),
        None => ("", text),
    };
    let Ok(read) = std::fs::read_dir(if dir.is_empty() { std::path::PathBuf::from(".") } else { expand(dir) }) else { return text.into() };
    let names: Vec<String> = read
        .filter_map(|e| {
            let e = e.ok()?;
            let mut n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with(prefix) || (n.starts_with('.') && !prefix.starts_with('.')) {
                return None;
            }
            if e.file_type().ok()?.is_dir() {
                n.push('/');
            }
            Some(n)
        })
        .collect();
    let Some(first) = names.first() else { return text.into() };
    let mut common = first.clone();
    for n in &names[1..] {
        while !n.starts_with(&common) {
            common.pop();
        }
    }
    format!("{dir}{common}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn saved_files_never_replace_others() {
        let dir = std::env::temp_dir().join(format!("qxp-tui-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::free_path(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "").unwrap();
        assert_eq!(super::free_path(&dir, "a.txt"), dir.join("a (1).txt"));
        std::fs::write(dir.join("b"), "").unwrap();
        assert_eq!(super::free_path(&dir, "b"), dir.join("b (1)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
