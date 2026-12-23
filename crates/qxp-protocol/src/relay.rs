//! Relay credentials, send tokens, and capability hashes (§2.1, §2.2).

use crate::keys::{ProfileKey, ProfileSeed};
use crate::{Error, Result, cbor, hkdf32, origin, sha256};

pub type Capability = [u8; 32];
pub type MailboxId = [u8; 32];

/// `cap_hash = SHA-256("qxp-relay-cap-v0" || capability)`.
pub fn cap_hash(cap: &Capability) -> [u8; 32] {
    sha256(&[b"qxp-relay-cap-v0", cap])
}

/// The `invite_cap` an invitation carries: whoever holds the invitation
/// can create one mailbox on the inviter's relay (§2.1, §3.1).
pub fn invitation_invite_cap(secret: &[u8; 32]) -> Capability {
    hkdf32(b"", secret, b"qxp-relay-invite-v0")
}

/// A profile's credentials at one relay origin.
#[derive(Clone)]
pub struct RelayCredentials {
    pub origin: String,
    pub relay_root: [u8; 32],
    pub mailbox_id: MailboxId,
    pub owner_cap: Capability,
}

impl RelayCredentials {
    /// Derives the §2.1 credentials for `origin` (validated here;
    /// `InvalidOrigin` if not): `relay_root`, `mailbox_id`, `owner_cap`. The
    /// seed is the profile seed from `ProfileKeys`.
    pub fn derive(seed: &ProfileSeed, origin: &str) -> Result<Self> {
        if !origin::is_valid_origin(origin) {
            return Err(Error::InvalidOrigin);
        }
        let salt = sha256(&[b"qxp-relay-origin-v0", origin.as_bytes()]);
        let relay_root = hkdf32(&salt, seed, b"qxp-relay-root-v0");
        Ok(RelayCredentials {
            origin: origin.to_owned(),
            mailbox_id: sha256(&[b"qxp-relay-mailbox-v0", &relay_root]),
            owner_cap: hkdf32(b"", &relay_root, b"qxp-relay-owner-v0"),
            relay_root,
        })
    }

    pub fn peer_token(&self, peer: &ProfileKey) -> Capability {
        let info = cbor::to_vec(&("qxp-peer-token-v0", serde_bytes::Bytes::new(peer)));
        hkdf32(b"", &self.relay_root, &info)
    }

    pub fn group_token(&self, group_id: &[u8; 32]) -> Capability {
        let info = cbor::to_vec(&("qxp-group-token-v0", serde_bytes::Bytes::new(group_id)));
        hkdf32(b"", &self.relay_root, &info)
    }

    pub fn self_token(&self) -> Capability {
        hkdf32(b"", &self.relay_root, b"qxp-self-token-v0")
    }

    pub fn destination(&self) -> crate::types::Destination {
        crate::types::Destination { v: 0, url: self.origin.clone(), mailbox_id: self.mailbox_id }
    }
}
