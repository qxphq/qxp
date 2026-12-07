//! Blobs: encrypted files stored at the sender's relay (§2.4).

use crate::{Error, Result, bounds, sha256};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

pub type BlobId = [u8; 32];

/// The AEAD tag appended to every ciphertext.
pub const TAG: usize = 16;
/// The largest plaintext whose ciphertext fits the blob bound (§0.2).
pub const MAX_PLAINTEXT: usize = bounds::BLOB - TAG;

const AAD: &[u8] = b"qxp-blob-v0";

/// `blob_id = SHA-256("qxp-blob-id-v0" || ciphertext)`.
pub fn blob_id(ciphertext: &[u8]) -> BlobId {
    sha256(&[b"qxp-blob-id-v0", ciphertext])
}

/// Encrypts a file with `key`, 32 fresh random bytes never used again.
/// Returns the blob's ID and ciphertext.
pub fn seal(plaintext: &[u8], key: &[u8; 32]) -> Result<(BlobId, Vec<u8>)> {
    if plaintext.len() > MAX_PLAINTEXT {
        return Err(Error::TooLarge);
    }
    let ct = ChaCha20Poly1305::new(Key::from_slice(key))
        .encrypt(Nonce::from_slice(&[0; 12]), Payload { msg: plaintext, aad: AAD })
        .map_err(|_| Error::Crypto)?;
    Ok((blob_id(&ct), ct))
}

/// Decrypts a fetched blob of a file with `size` plaintext bytes.
pub fn open(ciphertext: &[u8], key: &[u8; 32], size: u64) -> Result<Vec<u8>> {
    if ciphertext.len() > bounds::BLOB {
        return Err(Error::TooLarge);
    }
    if ciphertext.len() as u64 != size.saturating_add(TAG as u64) {
        return Err(Error::Invalid("blob length does not match size"));
    }
    ChaCha20Poly1305::new(Key::from_slice(key))
        .decrypt(Nonce::from_slice(&[0; 12]), Payload { msg: ciphertext, aad: AAD })
        .map_err(|_| Error::Crypto)
}
