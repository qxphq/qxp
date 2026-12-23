//! Profile seed, keys, and validation (§0.3, §1.1).

use crate::{Error, Result, hkdf32};
use curve25519_dalek::edwards::{CompressedEdwardsY, EdwardsPoint};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha512};

pub type ProfileSeed = [u8; 16];
pub type ProfileKey = [u8; 32];

/// All keys of one profile. Every device of the profile holds the same.
#[derive(Clone)]
pub struct ProfileKeys {
    pub seed: ProfileSeed,
    pub sign_seed: [u8; 32],
    pub profile_key: ProfileKey,
    /// X25519 private key, clamped.
    pub decrypt_key: [u8; 32],
    /// X25519 public key.
    pub encrypt_key: [u8; 32],
}

impl ProfileKeys {
    pub fn from_seed(seed: ProfileSeed) -> Self {
        let sign_seed = hkdf32(b"", &seed, b"qxp-profile-sign-v0");
        let profile_key = SigningKey::from_bytes(&sign_seed).verifying_key().to_bytes();
        let mut decrypt_key = [0u8; 32];
        decrypt_key.copy_from_slice(&Sha512::digest(sign_seed)[..32]);
        decrypt_key[0] &= 248;
        decrypt_key[31] &= 127;
        decrypt_key[31] |= 64;
        let encrypt_key = encrypt_key(&profile_key).expect("a generated key is valid");
        ProfileKeys { seed, sign_seed, profile_key, decrypt_key, encrypt_key }
    }

    /// Ed25519 signature (RFC 8032, deterministic).
    pub fn sign(&self, msg: &[u8]) -> [u8; 64] {
        SigningKey::from_bytes(&self.sign_seed).sign(msg).to_bytes()
    }

    /// The 12-word BIP-39 English recovery phrase for the seed.
    pub fn recovery_phrase(&self) -> String {
        bip39::Mnemonic::from_entropy(&self.seed).expect("16 bytes is valid entropy").to_string()
    }
}

/// Parses a 12-word recovery phrase back to the seed. English BIP-39 words in
/// any case, separated by any whitespace, are accepted.
pub fn parse_recovery_phrase(phrase: &str) -> Result<ProfileSeed> {
    let normalized = phrase.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ");
    let m = bip39::Mnemonic::parse_in_normalized(bip39::Language::English, &normalized).map_err(|_| Error::Invalid("recovery phrase"))?;
    let (bytes, len) = m.to_entropy_array();
    bytes[..len].try_into().map_err(|_| Error::Invalid("recovery phrase length"))
}

/// §0.3: canonical encoding of a point of prime order `L`.
pub fn validate_profile_key(key: &ProfileKey) -> Result<EdwardsPoint> {
    let p = CompressedEdwardsY(*key).decompress().ok_or(Error::InvalidKey)?;
    // decompress() accepts y >= p and a set sign bit with x = 0; re-encoding
    // differs for those.
    if p.compress().0 != *key || p.is_small_order() || !p.is_torsion_free() {
        return Err(Error::InvalidKey);
    }
    Ok(p)
}

/// X25519 public key of a profile key (§1.1).
pub fn encrypt_key(key: &ProfileKey) -> Result<[u8; 32]> {
    Ok(validate_profile_key(key)?.to_montgomery().to_bytes())
}

/// Strict Ed25519 verification (§0.3).
pub fn verify(key: &ProfileKey, msg: &[u8], sig: &[u8; 64]) -> Result<()> {
    validate_profile_key(key)?;
    let vk = VerifyingKey::from_bytes(key).map_err(|_| Error::InvalidKey)?;
    vk.verify_strict(msg, &ed25519_dalek::Signature::from_bytes(sig)).map_err(|_| Error::BadSignature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_round_trip() {
        let k = ProfileKeys::from_seed([9; 16]);
        let phrase = k.recovery_phrase();
        assert_eq!(phrase.split(' ').count(), 12);
        assert_eq!(parse_recovery_phrase(&phrase).unwrap(), [9; 16]);
        let messy = format!("  {}  ", phrase.to_uppercase().replace(' ', "   "));
        assert_eq!(parse_recovery_phrase(&messy).unwrap(), [9; 16], "case and spaces");
        assert!(parse_recovery_phrase("abandon abandon").is_err());
        // 24 words (256-bit entropy) is not a qxp phrase.
        let long = bip39::Mnemonic::from_entropy(&[1; 32]).unwrap().to_string();
        assert!(parse_recovery_phrase(&long).is_err());
    }
}
