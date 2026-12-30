//! Files: sending, saving, backups (`qxp_client_core::backup`), and path entry.

use super::message::text_body;
use super::{input_path, input_secret, selected};
use crate::config::expand;
use crate::store::{self};
use crate::tui::{App, View};
use qxp_cli::{Res, err, now_ms};
use qxp_protocol::b64;
use qxp_protocol::types::TextBody;

/// Backs up every message, and every file a relay still has, encrypted with
/// a passphrase, to the download folder (qxp_client_core::backup); files are
/// fetched first, as this device keeps none.
pub(super) fn backup(app: &mut App) -> Res<()> {
    input_secret(app, "Back up", "a nonempty passphrase; you need it to restore", move |app, passphrase| {
        if passphrase.is_empty() {
            return Err("A backup passphrase is required.".into());
        }
        input_secret(app, "Confirm passphrase", "the same passphrase again", move |app, confirmation| {
            if confirmation != passphrase {
                return Err("The passphrases do not match.".into());
            }
            start_backup(app, passphrase)
        });
        Ok(())
    });
    Ok(())
}

fn start_backup(app: &mut App, passphrase: String) -> Res<()> {
    let (entries, dropped) = store::history_entries(app.p(), 0)?;
    let files = files_of(&entries);
    let chats = app.chats.iter().map(|c| qxp_client_core::backup::ChatTitle { id: b64::encode(&c.id), title: c.name.clone() }).collect();
    let n = entries.len();
    let doc = qxp_client_core::backup::messages_json(entries, chats, now_ms());
    let mut random = [0u8; 28];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").map_err(err)?, &mut random).map_err(err)?;
    let salt: [u8; 16] = random[..16].try_into().expect("16");
    let nonce: [u8; 12] = random[16..].try_into().expect("12");
    std::fs::create_dir_all(&app.cfg.download_dir).map_err(err)?;
    let dest = app.cfg.download_dir.join(format!("qxp-backup-{}.qxp-backup", chrono::Local::now().format("%Y-%m-%d")));
    app.jobs += 1;
    app.net.backup(dest, doc, files.clone(), passphrase, salt, nonce);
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

/// Asks for an encrypted backup's path, then its passphrase.
pub(super) fn ask_restore(app: &mut App) {
    input_path(app, "Restore a backup", "the .qxp-backup file", move |app, path| {
        input_secret(app, "Backup passphrase", "the passphrase chosen when it was made", move |app, passphrase| restore_backup(app, path, passphrase));
        Ok(())
    });
}

/// Restores a backup from any qxp app: authenticates the whole encrypted
/// stream before merging its messages like history (§5.5), then puts its
/// files on this profile's relay, pointing the messages there, as this
/// device keeps no files. Plaintext tars and wrong passphrases are refused.
pub(super) fn restore_backup(app: &mut App, path: std::path::PathBuf, passphrase: String) -> Res<()> {
    use qxp_client_core::backup::{self, Index, Reader};
    use std::io::Read;
    let invalid = || "This is not an encrypted qxp backup, or the passphrase is wrong.".to_string();
    let input = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = Reader::new(input, &passphrase).map_err(|_| invalid())?;
    let (mut entries, mut files) = (Vec::new(), std::collections::HashMap::new());
    let mut index = Index::new();
    let mut got_messages = false;
    while let Some(mut entry) = reader.entry().map_err(|_| invalid())? {
        let role = index.entry(&entry.name, entry.size).map_err(|_| invalid())?;
        match role {
            backup::EntryRole::Messages => {
                if got_messages {
                    return Err(invalid());
                }
                let mut text = String::new();
                entry.read_to_string(&mut text).map_err(|_| invalid())?;
                entries = backup::read_messages(&text).map_err(|_| invalid())?;
                for e in &entries {
                    e.validate().map_err(|_| invalid())?;
                }
                index.messages(&entries).map_err(|_| invalid())?;
                got_messages = true;
            }
            backup::EntryRole::File(id) => {
                let key = entries
                    .iter()
                    .find_map(|e| (!e.deleted).then_some(e.body.file.as_ref()).flatten().filter(|f| f.id == id))
                    .map(|f| f.key)
                    .ok_or_else(invalid)?;
                let mut data = Vec::new();
                entry.read_to_end(&mut data).map_err(|_| invalid())?;
                backup::check_file(&id, &key, &data).map_err(|_| invalid())?;
                files.insert(id, entry.size);
            }
        }
    }
    if !got_messages {
        return Err(invalid());
    }
    let p = app.p_mut();
    let origin = p.core.state().relay.as_ref().ok_or("no relay")?.origin.clone();
    // A file too large for this relay stays pointed at the relay it came
    // from; uploading it would be refused (413) and its url would name a
    // blob this relay does not hold (§2.1, §2.4).
    let max_blob = p.core.max_blob();
    let mut jobs = vec![];
    for e in entries.iter_mut() {
        let Some(f) = e.body.file.as_mut() else { continue };
        let Some(size) = files.get(&f.id) else { continue };
        if *size != f.size {
            return Err(invalid());
        }
        if f.size.saturating_add(16) > max_blob {
            continue;
        }
        if !jobs.iter().any(|(x, _): &(qxp_protocol::types::FileRef, _)| x.id == f.id) {
            let (_, req) = p.core.blob_upload(&f.id).map_err(err)?;
            jobs.push((f.clone(), req));
        }
        f.url = origin.clone();
    }
    if jobs.is_empty() {
        let n = store::merge_history(p, entries)?;
        app.refresh();
        app.info(format!("{n} messages restored"));
    } else {
        app.pending_restore = Some(entries);
        app.jobs += 1;
        app.net.restore_files(path, passphrase, jobs);
        app.info("Restoring files…".into());
    }
    Ok(())
}

pub fn save_file(app: &mut App, open: bool) -> Res<()> {
    let Some(m) = selected(app) else { return Ok(()) };
    let Some(file) = m.body.file.clone() else { return Err("That message has no file.".into()) };
    let name =
        file.name.clone().map(|n| n.replace('/', "_")).filter(|n| !n.starts_with('.')).unwrap_or_else(|| format!("qxp-{}", qxp_cli::short(&m.message_id)));
    let dest = qxp_cli::free_path(&app.cfg.download_dir, &name);
    app.jobs += 1;
    app.net.save(file, dest, open);
    Ok(())
}

/// Sends a file from disk to the open chat, with the composer's text as its caption.
pub fn attach(app: &mut App) {
    let View::Chat(conv) = app.view else { return };
    if let Some(why) = super::inactive_reason(app, &conv) {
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
        assert_eq!(qxp_cli::free_path(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "").unwrap();
        assert_eq!(qxp_cli::free_path(&dir, "a.txt"), dir.join("a (1).txt"));
        std::fs::write(dir.join("b"), "").unwrap();
        assert_eq!(qxp_cli::free_path(&dir, "b"), dir.join("b (1)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
