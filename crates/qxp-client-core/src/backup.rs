//! Backups: every message and file on a device, encrypted with a passphrase
//! (ARCHITECTURE.md, "Clients"). Not part of the protocol.
//!
//! Version 2 is a binary stream, not a tar. All integers are big-endian.
//!
//! The 64-byte clear header is:
//!
//! ```text
//! 0..8    "qxpback\0"
//! 8..12   format version (2)
//! 12..16  Argon2id memory, KiB (16384)
//! 16..20  Argon2id passes (3)
//! 20      Argon2id lanes (1)
//! 21      Argon2 version (19, meaning 1.3)
//! 22      log2(record plaintext bound) (16, meaning 64 KiB)
//! 23      zero
//! 24..40  random salt
//! 40..52  random base nonce
//! 52..64  zero
//! ```
//!
//! Argon2id derives a 32-byte key from the UTF-8 passphrase and salt. Each
//! following record is a u32 plaintext length, then that many plaintext bytes
//! encrypted with ChaCha20-Poly1305 and its 16-byte tag. The clear header is
//! the AEAD associated data. The nonce is the base nonce with its last eight
//! bytes replaced by the record index, starting at zero. A record's plaintext
//! is one kind byte and its body:
//!
//! ```text
//! 1, u16 name length, UTF-8 name, u64 entry size  -- start an entry
//! 2, bytes                                       -- continue its data
//! 3                                               -- authenticated end
//! ```
//!
//! Data records carry at most 65535 bytes; other records fit the 64 KiB bound.
//! An entry's data records must exactly fill its announced size. The first
//! entry is `messages.json`; later entries are files named by `file_path`.
//! Empty entries have no data records. The end record must be the last bytes
//! in the file. Names and contents are secret. Restoring merges messages like
//! history from another device (§5.5). Version 1's plaintext tars are refused.
//! `Writer` and `Reader` stream records, so a large backup need not be in memory.

use crate::views::HistoryView;
use crate::{ActionError, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use qxp_protocol::b64;
use qxp_protocol::blob::{self, BlobId};
use qxp_protocol::types::HistoryEntry;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};

/// The current encrypted backup format.
pub const VERSION: u32 = 2;
/// Largest record plaintext. File data records hold one byte less for their kind.
pub const CHUNK: usize = 64 * 1024;
/// Largest plaintext passed to one `data` call for a single output record.
pub const DATA_CHUNK: usize = CHUNK - 1;
/// Size of the clear header preceding the encrypted records.
pub const HEADER_SIZE: usize = 64;
/// Authentication tag added to every encrypted record.
pub const TAG_SIZE: usize = 16;
/// The decrypted entry naming the messages document.
pub const MESSAGES: &str = "messages.json";
/// The decrypted prefix of a file entry, before its original name.
pub const FILES: &str = "files/";

const MAGIC: &[u8; 8] = b"qxpback\0";
const HEADER: usize = HEADER_SIZE;
const TAG: usize = TAG_SIZE;
const SALT: usize = 16;
const NONCE: usize = 12;
const MEM_KIB: u32 = 16 * 1024;
const PASSES: u32 = 3;
const BAD: &str = "not an encrypted qxp backup or wrong passphrase";

fn invalid() -> ActionError {
    ActionError::Invalid(BAD)
}

fn read_err(e: std::io::Error) -> ActionError {
    if e.kind() == std::io::ErrorKind::UnexpectedEof { invalid() } else { ActionError::Io(e.to_string()) }
}

fn write_err(e: std::io::Error) -> ActionError {
    ActionError::Io(e.to_string())
}

fn derive(passphrase: &str, salt: &[u8; SALT]) -> Result<[u8; 32]> {
    if passphrase.is_empty() {
        return Err(ActionError::Invalid("a backup passphrase is required"));
    }
    let params = Params::new(MEM_KIB, PASSES, 1, Some(32)).map_err(|_| invalid())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    argon.hash_password_into(passphrase.as_bytes(), salt, &mut key).map_err(|_| invalid())?;
    Ok(key)
}

fn nonce(base: &[u8; NONCE], index: u64) -> [u8; NONCE] {
    let mut nonce = *base;
    nonce[4..].copy_from_slice(&index.to_be_bytes());
    nonce
}

fn crypt(key: &[u8; 32], nonce: &[u8; NONCE], header: &[u8; HEADER], data: &[u8], decrypt: bool) -> Result<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let payload = Payload { msg: data, aad: header };
    if decrypt {
        cipher.decrypt(Nonce::from_slice(nonce), payload).map_err(|_| invalid())
    } else {
        cipher.encrypt(Nonce::from_slice(nonce), payload).map_err(|_| invalid())
    }
}

fn make_header(salt: &[u8; SALT], base: &[u8; NONCE]) -> [u8; HEADER] {
    let mut out = [0u8; HEADER];
    out[..8].copy_from_slice(MAGIC);
    out[8..12].copy_from_slice(&VERSION.to_be_bytes());
    out[12..16].copy_from_slice(&MEM_KIB.to_be_bytes());
    out[16..20].copy_from_slice(&PASSES.to_be_bytes());
    out[20] = 1; // One Argon2id lane: browser WASM has no threads.
    out[21] = 19; // Argon2 version 1.3.
    out[22] = CHUNK.ilog2() as u8;
    out[24..40].copy_from_slice(salt);
    out[40..52].copy_from_slice(base);
    out
}

fn parse_header(bytes: &[u8], passphrase: &str) -> Result<([u8; HEADER], [u8; NONCE], [u8; 32])> {
    let header: &[u8; HEADER] = bytes.try_into().map_err(|_| invalid())?;
    if &header[..8] != MAGIC
        || u32::from_be_bytes(header[8..12].try_into().expect("4")) != VERSION
        || u32::from_be_bytes(header[12..16].try_into().expect("4")) != MEM_KIB
        || u32::from_be_bytes(header[16..20].try_into().expect("4")) != PASSES
        || header[20] != 1
        || header[21] != 19
        || header[22] != CHUNK.ilog2() as u8
        || header[23] != 0
        || header[52..].iter().any(|&b| b != 0)
    {
        return Err(invalid());
    }
    let salt: &[u8; SALT] = header[24..40].try_into().expect("16");
    let base: &[u8; NONCE] = header[40..52].try_into().expect("12");
    Ok((*header, *base, derive(passphrase, salt)?))
}

/// One decrypted record.
#[derive(Debug, PartialEq, Eq)]
pub enum Record {
    /// A named entry and its plaintext size; data records follow.
    Entry { name: String, size: u64 },
    /// The next bytes of the current entry.
    Data(Vec<u8>),
    /// Authenticated end of the backup; no records may follow.
    End,
}

/// Encodes records and checks their order. Random salt and nonce come from the
/// client, keeping this crate independent of native and browser randomness.
pub struct Encoder {
    key: [u8; 32],
    base: [u8; NONCE],
    header: [u8; HEADER],
    index: u64,
    remaining: Option<u64>,
    ended: bool,
}

impl Encoder {
    /// Returns the encoder and the header to write before its records.
    pub fn new(passphrase: &str, salt: &[u8; SALT], base: &[u8; NONCE]) -> Result<(Self, [u8; HEADER])> {
        let header = make_header(salt, base);
        let key = derive(passphrase, salt)?;
        Ok((Self { key, base: *base, header, index: 0, remaining: None, ended: false }, header))
    }

    fn record(&mut self, plain: &[u8]) -> Result<Vec<u8>> {
        if self.ended || plain.is_empty() || plain.len() > CHUNK {
            return Err(invalid());
        }
        let sealed = crypt(&self.key, &nonce(&self.base, self.index), &self.header, plain, false)?;
        let mut out = Vec::with_capacity(4 + sealed.len());
        out.extend_from_slice(&(plain.len() as u32).to_be_bytes());
        out.extend_from_slice(&sealed);
        self.index += 1;
        Ok(out)
    }

    /// Starts an entry. Its data follows through `data`.
    pub fn entry(&mut self, name: &str, size: u64) -> Result<Vec<u8>> {
        if self.remaining.is_some() || name.is_empty() || name.len() > u16::MAX as usize || name.len() + 11 > CHUNK {
            return Err(invalid());
        }
        let mut plain = Vec::with_capacity(name.len() + 11);
        plain.push(1);
        plain.extend_from_slice(&(name.len() as u16).to_be_bytes());
        plain.extend_from_slice(name.as_bytes());
        plain.extend_from_slice(&size.to_be_bytes());
        let out = self.record(&plain)?;
        self.remaining = (size != 0).then_some(size);
        Ok(out)
    }

    /// Adds file or document bytes, splitting them at record boundaries.
    pub fn data(&mut self, mut data: &[u8]) -> Result<Vec<u8>> {
        let Some(remaining) = self.remaining else {
            return if data.is_empty() { Ok(vec![]) } else { Err(invalid()) };
        };
        if data.len() as u64 > remaining {
            return Err(invalid());
        }
        let amount = data.len() as u64;
        let mut out = vec![];
        while !data.is_empty() {
            let n = data.len().min(DATA_CHUNK);
            let mut plain = Vec::with_capacity(n + 1);
            plain.push(2);
            plain.extend_from_slice(&data[..n]);
            out.extend_from_slice(&self.record(&plain)?);
            data = &data[n..];
        }
        self.remaining = (amount != remaining).then_some(remaining - amount);
        Ok(out)
    }

    /// Writes the authenticated end record.
    pub fn finish(&mut self) -> Result<Vec<u8>> {
        if self.remaining.is_some() {
            return Err(invalid());
        }
        let out = self.record(&[3])?;
        self.ended = true;
        Ok(out)
    }
}

/// Decodes records, authenticating every one and checking their order.
pub struct Decoder {
    key: [u8; 32],
    base: [u8; NONCE],
    header: [u8; HEADER],
    index: u64,
    remaining: Option<u64>,
    ended: bool,
}

impl Decoder {
    pub fn new(header: &[u8], passphrase: &str) -> Result<Self> {
        let (header, base, key) = parse_header(header, passphrase)?;
        Ok(Self { key, base, header, index: 0, remaining: None, ended: false })
    }

    /// Decodes one complete encoded record: its u32 length, then ciphertext.
    pub fn decode(&mut self, record: &[u8]) -> Result<Record> {
        if self.ended || record.len() < 4 + TAG + 1 {
            return Err(invalid());
        }
        let n = u32::from_be_bytes(record[..4].try_into().expect("4")) as usize;
        if n == 0 || n > CHUNK || record.len() != 4 + n + TAG {
            return Err(invalid());
        }
        let plain = crypt(&self.key, &nonce(&self.base, self.index), &self.header, &record[4..], true)?;
        self.index += 1;
        match plain[0] {
            1 => {
                if self.remaining.is_some() || plain.len() < 11 {
                    return Err(invalid());
                }
                let n = u16::from_be_bytes(plain[1..3].try_into().expect("2")) as usize;
                if n == 0 || plain.len() != n + 11 {
                    return Err(invalid());
                }
                let name = String::from_utf8(plain[3..3 + n].to_vec()).map_err(|_| invalid())?;
                let size = u64::from_be_bytes(plain[3 + n..].try_into().expect("8"));
                self.remaining = (size != 0).then_some(size);
                Ok(Record::Entry { name, size })
            }
            2 => {
                let Some(remaining) = self.remaining else { return Err(invalid()) };
                let n = plain.len() - 1;
                if n == 0 || n as u64 > remaining {
                    return Err(invalid());
                }
                self.remaining = (n as u64 != remaining).then_some(remaining - n as u64);
                Ok(Record::Data(plain[1..].to_vec()))
            }
            3 => {
                if plain.len() != 1 || self.remaining.is_some() {
                    return Err(invalid());
                }
                self.ended = true;
                Ok(Record::End)
            }
            _ => Err(invalid()),
        }
    }
}

/// The role one entry plays in a restore.
#[derive(Debug, PartialEq, Eq)]
pub enum EntryRole {
    Messages,
    File(BlobId),
}

/// Shared restore policy: the first entry is `messages.json`, every later
/// entry is a unique file named by a live message, with its announced size.
#[derive(Default)]
pub struct Index {
    first: bool,
    messages: bool,
    files: HashMap<BlobId, u64>,
    seen: HashSet<BlobId>,
}

impl Index {
    pub fn new() -> Self {
        Self { first: true, ..Self::default() }
    }

    /// Registers the file refs from the checked messages document.
    pub fn messages(&mut self, entries: &[HistoryEntry]) -> Result<()> {
        if self.messages {
            return Err(invalid());
        }
        self.messages = true;
        for e in entries {
            if e.deleted {
                continue;
            }
            if let Some(f) = &e.body.file {
                self.files.insert(f.id, f.size);
            }
        }
        Ok(())
    }

    pub fn entry(&mut self, name: &str, size: u64) -> Result<EntryRole> {
        if self.first {
            self.first = false;
            if name != MESSAGES {
                return Err(invalid());
            }
            return Ok(EntryRole::Messages);
        }
        if name == MESSAGES {
            return Err(invalid());
        }
        let id = file_id(name).ok_or_else(invalid)?;
        if !self.messages || self.files.get(&id) != Some(&size) || !self.seen.insert(id) {
            return Err(invalid());
        }
        Ok(EntryRole::File(id))
    }

    pub fn seen(&self, id: &BlobId) -> bool {
        self.seen.contains(id)
    }
}

/// Checks that `plaintext` is exactly the file named by `id` and `key` (§2.4).
pub fn check_file(id: &BlobId, key: &[u8; 32], plaintext: &[u8]) -> Result<()> {
    let (actual, _) = blob::seal(plaintext, key).map_err(|_| invalid())?;
    if actual != *id {
        return Err(invalid());
    }
    Ok(())
}

/// Incremental encrypted backup parser for adapters that read byte chunks
/// rather than a blocking `Read` (the web client). It owns the framing and
/// record decoding, so clients see only parsed records.
pub struct StreamReader {
    passphrase: Option<String>,
    decoder: Option<Decoder>,
    header: Vec<u8>,
    buffer: Vec<u8>,
    queue: VecDeque<Record>,
    ended: bool,
}

impl StreamReader {
    pub fn new(passphrase: &str) -> Self {
        Self { passphrase: Some(passphrase.into()), decoder: None, header: vec![], buffer: vec![], queue: VecDeque::new(), ended: false }
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Result<()> {
        if self.ended {
            return if chunk.is_empty() { Ok(()) } else { Err(invalid()) };
        }
        self.buffer.extend_from_slice(chunk);
        if self.decoder.is_none() {
            if self.buffer.len() < HEADER {
                return Ok(());
            }
            self.header.extend(self.buffer.drain(..HEADER));
            let passphrase = self.passphrase.take().ok_or_else(invalid)?;
            self.decoder = Some(Decoder::new(&self.header, &passphrase)?);
        }
        loop {
            if self.buffer.len() < 4 {
                return Ok(());
            }
            let n = u32::from_be_bytes(self.buffer[..4].try_into().expect("4")) as usize;
            if n == 0 || n > CHUNK {
                return Err(invalid());
            }
            let total = 4 + n + TAG;
            if self.buffer.len() < total {
                return Ok(());
            }
            let record: Vec<u8> = self.buffer.drain(..total).collect();
            let out = self.decoder.as_mut().ok_or_else(invalid)?.decode(&record)?;
            let end = out == Record::End;
            self.queue.push_back(out);
            if end {
                if !self.buffer.is_empty() {
                    return Err(invalid());
                }
                self.ended = true;
                return Ok(());
            }
        }
    }

    /// Confirms the stream reached its authenticated end, with no bytes left.
    pub fn finish(&mut self) -> Result<()> {
        if self.ended && self.buffer.is_empty() { Ok(()) } else { Err(invalid()) }
    }

    pub fn take(&mut self) -> Option<Record> {
        self.queue.pop_front()
    }
}

/// Writes an encrypted backup incrementally.
pub struct Writer<W: Write> {
    out: W,
    encoder: Encoder,
}

impl<W: Write> Writer<W> {
    pub fn new(mut out: W, passphrase: &str, salt: &[u8; SALT], nonce: &[u8; NONCE]) -> Result<Self> {
        let (encoder, header) = Encoder::new(passphrase, salt, nonce)?;
        out.write_all(&header).map_err(write_err)?;
        Ok(Self { out, encoder })
    }

    /// Starts an entry; call `data` until its announced size is written.
    pub fn entry(&mut self, name: &str, size: u64) -> Result<()> {
        let record = self.encoder.entry(name, size)?;
        self.out.write_all(&record).map_err(write_err)
    }

    /// Convenience for a complete in-memory entry.
    pub fn entry_data(&mut self, name: &str, data: &[u8]) -> Result<()> {
        self.entry(name, data.len() as u64)?;
        self.data(data)
    }

    pub fn data(&mut self, data: &[u8]) -> Result<()> {
        let record = self.encoder.data(data)?;
        self.out.write_all(&record).map_err(write_err)
    }

    pub fn finish(&mut self) -> Result<()> {
        let record = self.encoder.finish()?;
        self.out.write_all(&record).map_err(write_err)
    }

    pub fn into_inner(self) -> W {
        self.out
    }
}

/// Reads and authenticates an encrypted backup incrementally.
pub struct Reader<R: Read> {
    input: R,
    decoder: Decoder,
    ended: bool,
}

impl<R: Read> Reader<R> {
    /// The next entry, with its data exposed as a stream. The entry must be
    /// drained before asking for another one; this keeps memory bounded.
    pub fn entry(&mut self) -> Result<Option<Entry<'_, R>>> {
        match self.take()? {
            Record::Entry { name, size } => Ok(Some(Entry { reader: self, name, size, remaining: size, data: std::io::Cursor::new(vec![]) })),
            Record::End => Ok(None),
            Record::Data(_) => Err(invalid()),
        }
    }

    pub fn new(mut input: R, passphrase: &str) -> Result<Self> {
        let mut header = [0u8; HEADER];
        input.read_exact(&mut header).map_err(read_err)?;
        let decoder = Decoder::new(&header, passphrase)?;
        Ok(Self { input, decoder, ended: false })
    }

    /// The next record. After `End`, the underlying file must also be at EOF.
    pub fn take(&mut self) -> Result<Record> {
        if self.ended {
            return Ok(Record::End);
        }
        let mut length = [0u8; 4];
        self.input.read_exact(&mut length).map_err(read_err)?;
        let n = u32::from_be_bytes(length) as usize;
        if n == 0 || n > CHUNK {
            return Err(invalid());
        }
        let mut record = Vec::with_capacity(4 + n + TAG);
        record.extend_from_slice(&length);
        record.resize(4 + n + TAG, 0);
        self.input.read_exact(&mut record[4..]).map_err(read_err)?;
        let out = self.decoder.decode(&record)?;
        if out == Record::End {
            let mut trailing = [0u8; 1];
            if self.input.read(&mut trailing).map_err(read_err)? != 0 {
                return Err(invalid());
            }
            self.ended = true;
        }
        Ok(out)
    }
}

/// One decrypted entry. Reading to EOF authenticates all of its data records.
pub struct Entry<'a, R: Read> {
    reader: &'a mut Reader<R>,
    /// The decrypted entry name.
    pub name: String,
    /// The announced plaintext size.
    pub size: u64,
    remaining: u64,
    data: std::io::Cursor<Vec<u8>>,
}

impl<R: Read> Entry<'_, R> {
    fn fill(&mut self) -> Result<bool> {
        if self.remaining == 0 {
            return Ok(false);
        }
        match self.reader.take()? {
            Record::Data(data) => {
                self.remaining -= data.len() as u64;
                self.data = std::io::Cursor::new(data);
                Ok(true)
            }
            _ => Err(invalid()),
        }
    }
}

impl<R: Read> Read for Entry<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let n = self.data.read(out)?;
            if n != 0 || out.is_empty() {
                return Ok(n);
            }
            match self.fill() {
                Ok(true) => {}
                Ok(false) => return Ok(0),
                Err(e) => return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())),
            }
        }
    }
}

/// Where a file goes in a decrypted backup: its blob ID, then the end of its name.
pub fn file_path(id: &BlobId, name: Option<&str>) -> String {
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
    format!("{FILES}{}-{tail}", b64::encode(id))
}

/// The blob ID of a file in a decrypted backup, from its entry name.
pub fn file_id(path: &str) -> Option<BlobId> {
    b64::decode32(path.strip_prefix(FILES)?.get(..43)?)
}

/// A chat's title when the backup was made, for reading it after decryption.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChatTitle {
    pub id: String,
    pub title: String,
}

/// The decrypted `messages.json` document.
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

/// The messages of a decrypted backup document, each checked as a history
/// entry (§5.5); plaintext version 1 documents are refused.
pub fn read_messages(json: &str) -> Result<Vec<HistoryEntry>> {
    let doc: Doc = serde_json::from_str(json).map_err(|_| invalid())?;
    if doc.qxp_backup != VERSION {
        return Err(invalid());
    }
    doc.messages.into_iter().map(HistoryView::into_entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const PASS: &str = "correct horse battery staple";

    fn encrypted(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = Writer::new(vec![], PASS, &[1; SALT], &[2; NONCE]).unwrap();
        for (name, data) in entries {
            writer.entry_data(name, data).unwrap();
        }
        writer.finish().unwrap();
        writer.into_inner()
    }

    fn decrypted(bytes: &[u8], passphrase: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let mut reader = Reader::new(Cursor::new(bytes), passphrase)?;
        let mut entries: Vec<(String, Vec<u8>)> = vec![];
        loop {
            match reader.take()? {
                Record::Entry { name, size } => entries.push((name, Vec::with_capacity(size as usize))),
                Record::Data(data) => entries.last_mut().ok_or_else(invalid)?.1.extend_from_slice(&data),
                Record::End => return Ok(entries),
            }
        }
    }

    #[test]
    fn encrypted_backup_round_trips_across_chunks() {
        let file: Vec<u8> = (0..200_000).map(|n| (n % 251) as u8).collect();
        let bytes = encrypted(&[(MESSAGES, b"{\"qxp_backup\":2}"), ("files/secret-name.jpg", &file)]);
        assert!(bytes.starts_with(MAGIC));
        assert!(!bytes.windows(MESSAGES.len()).any(|w| w == MESSAGES.as_bytes()));
        assert!(!bytes.windows(12).any(|w| w == b"secret-name.j"));
        assert_eq!(decrypted(&bytes, PASS).unwrap(), vec![(MESSAGES.into(), b"{\"qxp_backup\":2}".to_vec()), ("files/secret-name.jpg".into(), file)]);
    }

    #[test]
    fn wrong_passphrase_damage_truncation_and_old_tars_fail() {
        let bytes = encrypted(&[(MESSAGES, b"secret")]);
        assert!(decrypted(&bytes, "wrong").is_err());
        assert!(decrypted(&bytes[..bytes.len() - 1], PASS).is_err());
        let mut bent = bytes.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert!(decrypted(&bent, PASS).is_err());
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decrypted(&trailing, PASS).is_err());
        assert!(Reader::new(Cursor::new(vec![0u8; 512]), PASS).is_err());
        assert!(Writer::new(vec![], "", &[1; SALT], &[2; NONCE]).is_err());
    }

    #[test]
    fn incomplete_entries_and_out_of_order_records_fail() {
        let (mut encoder, _) = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap();
        encoder.entry("files/a", 2).unwrap();
        assert!(encoder.finish().is_err());
        let (mut encoder, _) = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap();
        assert!(encoder.data(b"orphan").is_err());
    }

    #[test]
    fn file_paths() {
        let id = [7; 32];
        let p = file_path(&id, Some("a_ b~~c (1).jpg"));
        assert_eq!(p, format!("files/{}-a__b_c_1_.jpg", b64::encode(&id)));
        assert_eq!(file_id(&p), Some(id));
        assert!(file_path(&id, Some(&"a".repeat(80))).ends_with(&format!("-{}", "a".repeat(50))));
        assert_eq!(file_id(MESSAGES), None);
    }

    #[test]
    fn rejects_plaintext_backup_documents() {
        assert!(read_messages("{}").is_err());
        assert!(read_messages(r#"{"qxp_backup":1,"exported_at":0,"messages":[]}"#).is_err());
        assert!(read_messages(r#"{"qxp_backup":3,"exported_at":0,"messages":[]}"#).is_err());
        assert_eq!(read_messages(r#"{"qxp_backup":2,"exported_at":0,"messages":[]}"#).unwrap(), vec![]);
    }

    #[test]
    fn decoder_rejects_bad_record_order_and_shapes() {
        let (mut encoder, header) = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap();
        let data_before_entry = encoder.record(&[2, 7]).unwrap();
        assert!(Decoder::new(&header, PASS).unwrap().decode(&data_before_entry).is_err());
        let zero_data = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap().0.record(&[2]).unwrap();
        assert!(Decoder::new(&header, PASS).unwrap().decode(&zero_data).is_err());
        let (mut encoder, header) = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap();
        let entry = encoder.entry("files/a", 3).unwrap();
        let end = encoder.finish().is_err();
        assert!(end, "an incomplete entry cannot be ended");
        let mut decoder = Decoder::new(&header, PASS).unwrap();
        assert!(matches!(decoder.decode(&entry), Ok(Record::Entry { .. })));
        let (mut encoder, header2) = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap();
        let end = encoder.finish().unwrap();
        let mut decoder = Decoder::new(&header2, PASS).unwrap();
        assert_eq!(decoder.decode(&end).unwrap(), Record::End);
        let after = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap().0.record(&[3]).unwrap();
        assert!(decoder.decode(&after).is_err());
    }

    #[test]
    fn header_parameters_and_reserved_bytes_are_pinned() {
        let bytes = encrypted(&[(MESSAGES, b"x")]);
        for at in [0usize, 8, 12, 20, 21, 22, 23, 52, 63] {
            let mut bad = bytes.clone();
            bad[at] ^= 1;
            assert!(Reader::new(Cursor::new(bad), PASS).is_err(), "header byte {at}");
        }
        let mut bad = bytes.clone();
        bad[24] ^= 1;
        assert!(decrypted(&bad, PASS).is_err(), "salt change must fail authentication");
    }

    #[test]
    fn index_enforces_messages_first_unique_referenced_files_and_sizes() {
        let id = [3; 32];
        let key = [4; 32];
        let ref_ = qxp_protocol::types::FileRef {
            id,
            key,
            url: "https://relay.example".into(),
            name: None,
            size: 5,
            r#type: "text/plain".into(),
            thumb: None,
            voice: false,
            width: None,
            height: None,
            duration: None,
        };
        let entry = HistoryEntry {
            body: qxp_protocol::types::TextBody {
                file: Some(ref_),
                text: String::new(),
                reply_to: None,
                forwarded: false,
                location: None,
                gif: None,
                contact: None,
            },
            sender: [1; 32],
            deleted: false,
            edited_at: None,
            reactions: vec![],
            created_at: 1,
            message_id: [2; 32],
            received_at: 1,
            conversation_id: [5; 32],
        };
        let mut index = Index::new();
        assert!(index.entry("victim", 0).is_err(), "first entry must be messages");
        let mut index = Index::new();
        assert_eq!(index.entry(MESSAGES, 1).unwrap(), EntryRole::Messages);
        index.messages(std::slice::from_ref(&entry)).unwrap();
        let name = file_path(&id, None);
        assert_eq!(index.entry(&name, 5).unwrap(), EntryRole::File(id));
        assert!(index.entry(&name, 5).is_err(), "duplicate file entry");
        assert!(index.entry(&file_path(&[9; 32], None), 5).is_err(), "unreferenced file");
        assert!(index.entry(&file_path(&[9; 32], None), 6).is_err(), "unknown file");
        assert!(index.seen(&id));
        assert!(!index.seen(&[9; 32]));
    }

    #[test]
    fn file_validation_checks_the_blob_id() {
        let key = [5; 32];
        let (id, _) = blob::seal(b"hello", &key).unwrap();
        assert!(check_file(&id, &key, b"hello").is_ok());
        assert!(check_file(&id, &key, b"other").is_err());
    }

    #[test]
    fn io_failures_are_not_reported_as_wrong_passphrases() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "disk full"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let err = Writer::new(Full, PASS, &[1; SALT], &[2; NONCE]).err().unwrap();
        assert!(matches!(err, ActionError::Io(ref what) if what.contains("disk full")), "{err:?}");
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("permission denied"))
            }
        }
        let err = Reader::new(Broken, PASS).err().unwrap();
        assert!(matches!(err, ActionError::Io(ref what) if what.contains("permission denied")), "{err:?}");
    }

    #[test]
    fn golden_v2_bytes_are_pinned() {
        let (mut encoder, header) = Encoder::new(PASS, &[1; SALT], &[2; NONCE]).unwrap();
        let mut out = header.to_vec();
        out.extend(encoder.entry(MESSAGES, 2).unwrap());
        out.extend(encoder.data(b"{}").unwrap());
        out.extend(encoder.finish().unwrap());
        let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "7178706261636b00000000020000400000000003011310000101010101010101010101010101010102020202020202020202020200000000000000000000000000000018480c875cdfc2b251ad11f6292c539a6419ae73bb33d1dd32f4a723d383b47db394128edd0022963d00000003456bf27d3291bb59b93677c167a024edb3af2000000001e82a5e08de3b44c8033b8ecc681675f8b8"
        );
    }
}
