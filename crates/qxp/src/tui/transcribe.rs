//! Voice messages to text through the user's server (`crate::stt`), as the
//! web client does: by themselves, queued, one at a time, kept on this
//! device.

use super::App;
use crate::store;
use qxp_protocol::types::FileRef;

/// A voice message or other recording, which can be transcribed.
pub fn is_audio(f: &qxp_protocol::types::FileRef) -> bool {
    f.voice || f.r#type.starts_with("audio/")
}

impl App {
    /// Transcribes a voice message when a server is set up (Settings), as
    /// the web client does: queued, one at a time, kept on this device. A
    /// failed one waits for `t`.
    pub fn want_transcript(&mut self, file: &FileRef) {
        let set_up = match self.stt() {
            Ok(s) => s.is_some(),
            Err(e) => return self.error(e),
        };
        if !is_audio(file) || self.transcribing.contains(&file.id) || self.stt_failed.contains_key(&file.id) || !set_up {
            return;
        }
        let Some(p) = self.p.as_ref() else { return };
        match store::transcript(p, &file.id) {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(e) => return self.error(e),
        }
        self.transcribing.insert(file.id);
        self.stt_queue.push_back(file.clone());
        self.next_transcript();
    }

    /// The server changed: failures may not repeat, and the open chat's voice
    /// messages are tried.
    pub fn stt_changed(&mut self) {
        self.stt_failed.clear();
        self.load_chat();
    }

    /// Starts the next queued transcription if none runs.
    pub(super) fn next_transcript(&mut self) {
        if self.stt_busy {
            return;
        }
        let Some(server) = (match self.stt() {
            Ok(s) => s,
            Err(e) => return self.error(e),
        }) else {
            self.stt_queue.clear();
            self.transcribing.clear();
            return;
        };
        if let Some(file) = self.stt_queue.pop_front() {
            self.stt_busy = true;
            self.net.transcribe(server, file);
        }
    }
}
