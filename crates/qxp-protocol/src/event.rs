//! Events, signing, verification, and conversation IDs (§4, §5).

use crate::cbor::{self, Value};
use crate::keys::{self, ProfileKey, ProfileKeys};
use crate::{Error, Result, bounds, sha256};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Event kinds (§5.4).
pub mod kind {
    pub const TEXT: &str = "text";
    pub const REACTION: &str = "reaction";
    pub const EDIT: &str = "edit";
    pub const DELETE: &str = "delete";
    pub const RECEIPT: &str = "receipt";
    pub const PROFILE_UPDATE: &str = "profile-update";
    pub const PEER_HELLO: &str = "peer-hello";
    pub const PEER_ACCEPT: &str = "peer-accept";
    pub const GROUP_STATE: &str = "group-state";
    pub const GROUP_JOIN: &str = "group-join";
    pub const DEVICE_SYNC: &str = "device-sync";
    pub const DEVICE_SYNC_REQUEST: &str = "device-sync-request";
    pub const HISTORY_REQUEST: &str = "history-request";
    pub const HISTORY_ANSWER: &str = "history-answer";
    pub const HISTORY: &str = "history";
    pub const TYPING: &str = "typing";
    pub const PRESENCE: &str = "presence";
}

/// Field order is the encoding (§0.1): shorter keys first, then bytewise. Do
/// not reorder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Event {
    pub body: Value,
    pub kind: String,
    #[serde(with = "serde_bytes")]
    pub sender: ProfileKey,
    pub created_at: u64,
    #[serde(with = "serde_bytes")]
    pub message_id: [u8; 32],
    #[serde(with = "serde_bytes")]
    pub conversation_id: [u8; 32],
}

impl Event {
    pub fn new<B: Serialize>(sender: ProfileKey, conversation_id: [u8; 32], message_id: [u8; 32], created_at: u64, kind: &str, body: &B) -> Self {
        Event { body: cbor::to_value(body), kind: kind.into(), sender, created_at, message_id, conversation_id }
    }

    pub fn body_as<T: DeserializeOwned>(&self) -> Result<T> {
        cbor::from_value(&self.body)
    }
}

/// Field order is the encoding (§0.1): shorter keys first, then bytewise. Do
/// not reorder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedEvent {
    pub v: u64,
    #[serde(with = "serde_bytes")]
    pub event: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub signature: [u8; 64],
}

/// `["qxp-event-v0", event_bytes]`, the bytes that are signed.
pub fn signature_transcript(event_bytes: &[u8]) -> Vec<u8> {
    cbor::to_vec(&("qxp-event-v0", serde_bytes::Bytes::new(event_bytes)))
}

/// Encodes and signs `event`, returning the encoded signed event.
pub fn sign(keys: &ProfileKeys, event: &Event) -> Result<Vec<u8>> {
    if event.sender != keys.profile_key {
        return Err(Error::Invalid("sender is not the signing profile"));
    }
    let event_bytes = cbor::to_vec(event);
    let signature = keys.sign(&signature_transcript(&event_bytes));
    let out = cbor::to_vec(&SignedEvent { v: 0, event: event_bytes, signature });
    if out.len() > bounds::OBJECT {
        return Err(Error::TooLarge("object"));
    }
    Ok(out)
}

/// A signed event whose signature checked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Verified {
    pub event: Event,
    /// The signed event exactly as received.
    pub signed: Vec<u8>,
}

/// §4 step 2: size, decode, sender key, signature over `event` as received.
pub fn verify(signed: &[u8]) -> Result<Verified> {
    let se: SignedEvent = cbor::from_slice(signed, bounds::OBJECT)?;
    if se.v != 0 {
        return Err(Error::Invalid("v"));
    }
    let event: Event = cbor::from_slice(&se.event, bounds::OBJECT)?;
    keys::verify(&event.sender, &signature_transcript(&se.event), &se.signature)?;
    Ok(Verified { event, signed: signed.to_vec() })
}

/// §5.1.
pub fn dm_conversation_id(a: &ProfileKey, b: &ProfileKey) -> [u8; 32] {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    sha256(&[b"qxp-dm-v0", lo, hi])
}

/// §5.3: never equal to a direct or self conversation ID.
pub fn group_conversation_id(group_id: &[u8; 32]) -> [u8; 32] {
    sha256(&[b"qxp-group-v0", group_id])
}

/// §5.2.
pub fn self_conversation_id(key: &ProfileKey) -> [u8; 32] {
    sha256(&[b"qxp-self-v0", key])
}
