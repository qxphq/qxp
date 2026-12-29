//! Pure qxp v0 protocol primitives (`SPEC.md` §0.1–§0.2 bounds; §0.1 KDF and
//! `ct_eq` §3.1). No I/O, no randomness source: callers pass random bytes in.

pub mod b64;

/// The protocol version: the number in SPEC.md's title and in every relay
/// path (`/v0/...`). Bumped only with a breaking change to the wire.
pub const VERSION: u32 = 0;
pub mod blob;
pub mod cbor;
pub mod event;
pub mod keys;
pub mod origin;
pub mod packet;
pub mod relay;
pub mod types;

use std::fmt;

/// §0.1–§0.2 bounds, each with the § that owns it.
pub mod bounds {
    /// §4.
    pub const PACKET: usize = 66_560;
    /// §2.3, §3.4.
    pub const SUBMIT_BODY: usize = 67_584;
    /// §2.3.
    pub const READ_BODY: usize = 1_048_576;
    /// §0.2.
    pub const OBJECT: usize = 65_536;
    /// §5.4.
    pub const TEXT: usize = 8_192;
    /// §5.4.
    pub const EMOJI: usize = 64;
    /// §3.2.
    pub const NAME: usize = 256;
    /// §3.2.
    pub const BIO: usize = 256;
    /// §5.2.
    pub const SETTINGS: usize = 4096;
    /// §3.2.
    pub const AVATAR: usize = 49_152;
    /// §5.4.
    pub const THUMB: usize = 16_384;
    /// §5.4.
    pub const FILE_TYPE: usize = 256;
    /// §5.4.
    pub const FILE_NAME: usize = 256;
    /// §2.4.
    pub const BLOB: usize = 67_108_864;
    /// §5.3.
    pub const GROUP_MEMBERS: usize = 128;
    /// §2.3.
    pub const READ_ITEMS: usize = 256;
    /// §5.2.
    pub const SYNC_RECORDS: usize = 256;
    /// §5.5.
    pub const HISTORY_PARTS: usize = 256;
    /// Contact requests a request inbox holds at once (§3.4).
    pub const REQUESTS: usize = 7;
    /// §0.1: nesting depth of a CBOR value.
    pub const DEPTH: usize = 16;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Input exceeds a §0.2 bound, named as in `bounds` ("bio", "file name").
    TooLarge(&'static str),
    /// Not decodable CBOR, wrong shape, or trailing bytes.
    Decode(String),
    /// A map repeats a key (§0.1).
    DuplicateKey(&'static str),
    /// A field violates a rule (`v`, `type`, both-or-neither, ordering, ...).
    Invalid(&'static str),
    /// Not a valid profile key (§0.3).
    InvalidKey,
    /// Ed25519 verification failed.
    BadSignature,
    /// HPKE or blob seal or open failed.
    Crypto,
    /// Not a valid relay origin (§2.1).
    InvalidOrigin,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLarge(b) => write!(f, "input exceeds bound: {b}"),
            Error::Decode(e) => write!(f, "decode: {e}"),
            Error::DuplicateKey(k) => write!(f, "duplicate key: {k}"),
            Error::Invalid(e) => write!(f, "invalid: {e}"),
            Error::InvalidKey => f.write_str("invalid profile key"),
            Error::BadSignature => f.write_str("bad signature"),
            Error::Crypto => f.write_str("encryption failure"),
            Error::InvalidOrigin => f.write_str("invalid relay origin"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Constant-time equality for secrets (§3.1).
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    std::hint::black_box(d) == 0
}

pub(crate) fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

/// `HKDF-SHA256(salt, ikm, info, 32)` (§0.1).
pub(crate) fn hkdf32(salt: &[u8], ikm: &[u8], info: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(salt), ikm).expand(info, &mut out).expect("32 bytes is a valid HKDF-SHA256 length");
    out
}
