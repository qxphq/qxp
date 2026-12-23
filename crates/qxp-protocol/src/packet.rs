//! Delivery packets: HPKE base mode, X25519/HKDF-SHA256/ChaCha20Poly1305 (§4).

use crate::keys::{self, ProfileKey, ProfileKeys};
use crate::{Error, Result, bounds, cbor};
use hpke::{Deserializable, OpModeR, OpModeS, Serializable, aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256};
use serde::{Deserialize, Serialize};

type Kem = X25519HkdfSha256;

/// Field order is the encoding (§0.1): shorter keys first, then bytewise. Do
/// not reorder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub v: u64,
    #[serde(with = "serde_bytes")]
    pub enc: [u8; 32],
    #[serde(with = "serde_bytes")]
    pub sealed: Vec<u8>,
}

/// HPKE info `["qxp-packet-v0", recipient_profile_key]`.
pub fn info(recipient: &ProfileKey) -> Vec<u8> {
    cbor::to_vec(&("qxp-packet-v0", serde_bytes::Bytes::new(recipient)))
}

/// Seals a signed event to `recipient`. `ikm_e` is 32 fresh random bytes,
/// the HPKE ephemeral key input (RFC 9180 DeriveKeyPair).
pub fn seal(signed_event: &[u8], recipient: &ProfileKey, ikm_e: [u8; 32]) -> Result<Vec<u8>> {
    if signed_event.len() > bounds::OBJECT {
        return Err(Error::TooLarge("object"));
    }
    let pk = <Kem as hpke::Kem>::PublicKey::from_bytes(&keys::encrypt_key(recipient)?).map_err(|_| Error::Crypto)?;
    let (enc, sealed) =
        hpke::single_shot_seal::<ChaCha20Poly1305, HkdfSha256, Kem, _>(&OpModeS::Base, &pk, &info(recipient), signed_event, b"", &mut OneShot(Some(ikm_e)))
            .map_err(|_| Error::Crypto)?;
    let enc = enc.to_bytes().into();
    Ok(cbor::to_vec(&Packet { v: 0, enc, sealed }))
}

/// Opens a packet addressed to `keys` (§4 step 1); returns the signed event.
pub fn open(packet: &[u8], keys: &ProfileKeys) -> Result<Vec<u8>> {
    open_with_info(packet, &keys.decrypt_key, &info(&keys.profile_key))
}

/// Opens with an explicit HPKE info; `open` is the normal entry point.
pub fn open_with_info(packet: &[u8], decrypt_key: &[u8; 32], info: &[u8]) -> Result<Vec<u8>> {
    let p: Packet = cbor::from_slice(packet, bounds::PACKET)?;
    if p.v != 0 {
        return Err(Error::Invalid("v"));
    }
    let sk = <Kem as hpke::Kem>::PrivateKey::from_bytes(decrypt_key).map_err(|_| Error::Invalid("decrypt key"))?;
    let enc = <Kem as hpke::Kem>::EncappedKey::from_bytes(&p.enc).map_err(|_| Error::Invalid("enc"))?;
    hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, Kem>(&OpModeR::Base, &sk, &enc, info, &p.sealed, b"").map_err(|_| Error::Crypto)
}

/// Hands hpke the caller's 32 random bytes as its only draw.
struct OneShot(Option<[u8; 32]>);

impl rand_core::RngCore for OneShot {
    fn next_u32(&mut self) -> u32 {
        unreachable!("hpke draws exactly one 32-byte key input")
    }
    fn next_u64(&mut self) -> u64 {
        unreachable!("hpke draws exactly one 32-byte key input")
    }
    fn fill_bytes(&mut self, dst: &mut [u8]) {
        let ikm = self.0.take().expect("hpke draws exactly one 32-byte key input");
        dst.copy_from_slice(&ikm);
    }
}

impl rand_core::CryptoRng for OneShot {}
