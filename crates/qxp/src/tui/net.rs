//! Network work off the UI thread. The UI thread owns the core and the
//! database; threads here only do HTTP and hand the outcome back as a
//! `Done`, which the run loop applies with `App::step`.
//!
//! Invariants: each queued request is in flight at most once (`inflight`);
//! one mailbox read at a time (`polling`); after a failure the next try of
//! the same request, or the next read, waits `RETRY`.

use qxp_cli::{Http, LONG_POLL_SECS, Res, err};
use qxp_client_core::Core;
use qxp_client_core::net::{HttpRequest, Outcome};
use qxp_client_core::state::Id;
use qxp_protocol::types::{FileRef, HistoryEntry, HistoryFile, HistoryPart, TextBody};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

const RETRY: Duration = Duration::from_secs(5);

// Few live at a time; a history is the big one.
#[allow(clippy::large_enum_variant)]
pub enum Done {
    /// A queued request's outcome.
    Response(u64, Outcome),
    /// A mailbox read's outcome, from the relay at the origin.
    Read(String, Outcome),
    /// A file is on the relay: the message naming it can go.
    Uploaded(qxp_client_core::state::Id, Res<TextBody>),
    /// A received file was saved; open it if asked.
    Saved(Res<PathBuf>, bool),
    /// History parts were fetched and opened (§5.5).
    History(Res<Vec<HistoryEntry>>),
    /// A picture was fetched and decoded, or could not be.
    Picture(FileRef, Option<image::DynamicImage>),
    /// Sending history (§5.5): the files now on this profile's relay.
    HistoryFiles(Id, HashSet<Id>),
    /// Sending history: the parts are uploaded.
    HistoryParts(Id, Res<Vec<HistoryPart>>),
    /// The speech to text server's models.
    Models(Res<Vec<String>>),
    /// A voice message's transcript, by its file's blob ID.
    Transcript(Id, Res<String>),
    /// A backup is written: where, files in it, files no relay had.
    Backup(Res<(PathBuf, usize, usize)>),
    /// A backup's files are on this profile's relay again: how many.
    Restored(Res<(usize, usize)>),
}

pub struct Net {
    pub http: Http,
    tx: Sender<Done>,
    inflight: HashSet<u64>,
    failed: HashSet<u64>,
    polling: bool,
    /// The last read failed: the relay seems unreachable.
    pub offline: bool,
}

impl Net {
    pub fn new(tx: Sender<Done>) -> Self {
        Net { http: Http::new(), tx, inflight: HashSet::new(), failed: HashSet::new(), polling: false, offline: false }
    }

    /// Sends each lane's head that is not in flight yet.
    pub fn pump(&mut self, core: &Core) {
        for (id, req) in core.pending() {
            if !self.inflight.insert(id) {
                continue;
            }
            let delay = self.failed.contains(&id);
            let (http, tx) = (self.http.clone(), self.tx.clone());
            thread::spawn(move || {
                if delay {
                    thread::sleep(RETRY);
                }
                let _ = tx.send(Done::Response(id, http.send(&req)));
            });
        }
    }

    pub fn responded(&mut self, id: u64, out: &Outcome) {
        self.inflight.remove(&id);
        if matches!(out, Outcome::Retry) {
            self.failed.insert(id);
        } else {
            self.failed.remove(&id);
        }
    }

    /// Starts a long-polled read unless one is running or there is no mailbox.
    pub fn poll(&mut self, core: &Core) {
        if self.polling {
            return;
        }
        let (Some(req), Some(relay)) = (core.read_request(LONG_POLL_SECS, None), core.state().relay.as_ref()) else { return };
        let origin = relay.origin.clone();
        self.polling = true;
        let delay = self.offline;
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            if delay {
                thread::sleep(RETRY);
            }
            let _ = tx.send(Done::Read(origin, http.send(&req)));
        });
    }

    pub fn read_done(&mut self, out: &Outcome) {
        self.polling = false;
        self.offline = matches!(out, Outcome::Retry);
    }

    /// Uploads a sealed file; `body` names it once it is there.
    pub fn upload(&self, conv: qxp_client_core::state::Id, req: HttpRequest, sealed: Vec<u8>, body: TextBody) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let res = http.put_blob(&req, &sealed).map(|_| body);
            let _ = tx.send(Done::Uploaded(conv, res));
        });
    }

    /// Fetches a received file into `dest`.
    pub fn save(&self, file: FileRef, dest: PathBuf, open: bool) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let res = http.download(&file).and_then(|data| {
                if let Some(dir) = dest.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                std::fs::write(&dest, data).map_err(|e| e.to_string())?;
                Ok(dest)
            });
            let _ = tx.send(Done::Saved(res, open));
        });
    }

    /// Fetches and decodes a picture.
    pub fn picture(&self, file: FileRef) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            // An image that cannot be fetched or decoded falls back to its
            // thumb, as anything else with one is shown from its thumb.
            let img = if file.r#type.starts_with("image/") { http.download(&file).ok().and_then(|b| crate::tui::images::decode_picture(&b)) } else { None }
                .or_else(|| file.thumb.as_deref().and_then(crate::tui::images::decode_picture));
            let _ = tx.send(Done::Picture(file, img));
        });
    }

    /// Fetches and opens history parts (§5.5).
    pub fn history(&self, parts: Vec<HistoryPart>) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let mut out = vec![];
            for p in parts {
                let file = FileRef {
                    id: p.id,
                    key: p.key,
                    url: p.url,
                    name: None,
                    size: p.size,
                    r#type: "application/octet-stream".into(),
                    thumb: None,
                    voice: false,
                    width: None,
                    height: None,
                    duration: None,
                };
                match http.download(&file).and_then(|b| HistoryFile::decode(&b).map_err(|_| "the history is damaged".to_string())) {
                    Ok(f) => out.extend(f.messages),
                    Err(e) => {
                        let _ = tx.send(Done::History(Err(e)));
                        return;
                    }
                }
            }
            let _ = tx.send(Done::History(Ok(out)));
        });
    }

    /// Sending history: fetches each file from where it is and uploads it
    /// again to this profile's relay with the same key, so the same blob ID
    /// (§2.4) and the message's file stay valid. A file that cannot be
    /// fetched is skipped.
    pub fn history_files(&self, request: Id, files: Vec<(FileRef, HttpRequest)>) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let mut ok = HashSet::new();
            for (f, req) in files {
                let sealed = http.download(&f).and_then(|data| qxp_protocol::blob::seal(&data, &f.key).map_err(|_| "too large".to_string()));
                if let Ok((id, ct)) = sealed
                    && id == f.id
                    && http.put_blob(&req, &ct).is_ok()
                {
                    ok.insert(f.id);
                }
            }
            let _ = tx.send(Done::HistoryFiles(request, ok));
        });
    }

    /// Sending history: uploads the sealed parts.
    pub fn history_parts(&self, request: Id, parts: Vec<(HistoryPart, HttpRequest, Vec<u8>)>) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let mut out = vec![];
            for (part, req, ct) in parts {
                if let Err(e) = http.put_blob(&req, &ct) {
                    let _ = tx.send(Done::HistoryParts(request, Err(e)));
                    return;
                }
                out.push(part);
            }
            let _ = tx.send(Done::HistoryParts(request, Ok(out)));
        });
    }

    pub fn models(&self, url: String, key: String) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Done::Models(crate::stt::models(&url, &key)));
        });
    }

    /// Fetches a voice message and has it transcribed.
    pub fn transcribe(&self, server: crate::stt::Server, file: FileRef) {
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let text = http.download(&file).and_then(|audio| crate::stt::transcribe(&server, &audio, &file.r#type));
            let _ = tx.send(Done::Transcript(file.id, text));
        });
    }

    /// Writes an encrypted backup (qxp_client_core::backup) to `dest`: `doc`,
    /// then each file a relay still has. One downloaded file is in memory at
    /// a time, and its bytes go straight into the encrypted stream.
    pub fn backup(&self, dest: PathBuf, doc: String, files: Vec<FileRef>, passphrase: String, salt: [u8; 16], nonce: [u8; 12]) {
        use qxp_client_core::backup;
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let run = || -> Res<(PathBuf, usize, usize)> {
                let part = dest.with_extension("qxp-backup.part");
                let file = std::fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
                let mut out = backup::Writer::new(std::io::BufWriter::new(file), &passphrase, &salt, &nonce).map_err(err)?;
                out.entry_data(backup::MESSAGES, doc.as_bytes()).map_err(err)?;
                let (mut ok, mut missing) = (0, 0);
                for f in files {
                    match http.download(&f) {
                        Ok(data) => {
                            out.entry_data(&backup::file_path(&f.id, f.name.as_deref()), &data).map_err(err)?;
                            ok += 1;
                        }
                        Err(_) => missing += 1,
                    }
                }
                out.finish().map_err(err)?;
                out.into_inner().into_inner().map_err(err)?.sync_all().map_err(err)?;
                std::fs::rename(&part, &dest).map_err(err)?;
                Ok((dest, ok, missing))
            };
            let _ = tx.send(Done::Backup(run()));
        });
    }

    /// Restoring an authenticated backup: decrypts each requested file in a
    /// second pass and puts it on this profile's relay. One file is in memory
    /// at a time; the first pass already rejected damage and wrong passphrases.
    pub fn restore_files(&self, path: PathBuf, passphrase: String, files: Vec<(FileRef, HttpRequest)>) {
        use qxp_client_core::backup::{self, Reader};
        use std::io::Read;
        let (http, tx) = (self.http.clone(), self.tx.clone());
        thread::spawn(move || {
            let n = files.len();
            let mut ok = 0;
            let run = || -> Res<()> {
                let input = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let mut reader = Reader::new(input, &passphrase).map_err(err)?;
                let mut jobs = files;
                while let Some(mut entry) = reader.entry().map_err(err)? {
                    let id = backup::file_id(&entry.name);
                    if let Some(at) = jobs.iter().position(|(f, _)| Some(f.id) == id) {
                        let (f, req) = jobs.remove(at);
                        if f.size > qxp_protocol::blob::MAX_PLAINTEXT as u64 {
                            return Err("the backup file is too large".into());
                        }
                        let mut data = Vec::with_capacity(f.size as usize);
                        entry.take(f.size + 1).read_to_end(&mut data).map_err(err)?;
                        if data.len() as u64 != f.size {
                            return Err("the backup file has the wrong size".into());
                        }
                        let (sealed_id, ct) = qxp_protocol::blob::seal(&data, &f.key).map_err(err)?;
                        if sealed_id != f.id {
                            return Err("the backup file does not match its blob ID".into());
                        }
                        if http.put_blob(&req, &ct).is_ok() {
                            ok += 1;
                        }
                    } else {
                        std::io::copy(&mut entry, &mut std::io::sink()).map_err(err)?;
                    }
                }
                if !jobs.is_empty() {
                    return Err("the backup file is missing".into());
                }
                Ok(())
            };
            let res = run().map(|()| (ok, n));
            let _ = tx.send(Done::Restored(res));
        });
    }
}
