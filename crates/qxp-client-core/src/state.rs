//! Durable client state. The adapter stores `Core::save()` after every call,
//! in the same transaction as the effects it persists.
//!
//! Every device's saved state is this format: a field added later needs
//! `#[serde(default)]` so older saves still load; renaming or removing one
//! breaks them.

use crate::net::Request;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::{Destination, GroupState, GroupStatus, PeerHello, PeerInvite, ProfileUpdate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Id = [u8; 32];

/// The user's own profile data (§3.2), synced between the profile's devices.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct SelfProfile {
    pub name: Option<String>,
    pub bio: Option<String>,
    /// JPEG or WebP, at most 49152 bytes (§0.2, §3.2).
    #[serde(default, with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    /// When the user last changed name, bio, avatar, or relay.
    pub updated_at: u64,
    /// A recovered device that has not learned the profile's own data yet
    /// (§1.2): its snapshots would clear what peers store.
    #[serde(default)]
    pub profile_unknown: bool,
    /// The clients' settings for the user's own devices: a CBOR map with
    /// text keys (§5.2). Not sent to peers.
    #[serde(default, with = "serde_bytes")]
    pub settings: Option<Vec<u8>>,
    /// `updated_at` of `settings`, for device sync (§5.2).
    #[serde(default)]
    pub settings_at: u64,
    /// Monotone counter for relay moves: a stale device cannot downgrade a
    /// peer's destination, and a move is learned even after newer edits.
    #[serde(default)]
    pub relay_epoch: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RelayState {
    /// This profile's relay origin (not a peer's `Destination`).
    pub origin: String,
    /// Highest log position processed (§2.3).
    pub cursor: u64,
    /// Set once the mailbox exists (provisioned here, or recovered).
    pub ready: bool,
    /// The relay's `max_ttl` (§2.1), once it answered; 0: unknown.
    #[serde(default)]
    pub max_ttl: u64,
    /// The relay's `max_blob` (§2.1), once it answered; 0: unknown.
    #[serde(default)]
    pub max_blob: u64,
}

/// Peer record (§3).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Peer {
    /// The peer's mailbox (a `Destination`), once the handshake gave it.
    pub relay: Option<Destination>,
    /// The token the peer issued to us.
    pub send_token: Option<[u8; 32]>,
    /// The peer's name, as their profile-update said.
    pub name: Option<String>,
    /// The peer's bio.
    pub bio: Option<String>,
    /// JPEG or WebP, at most 49152 bytes (§0.2, §3.2).
    #[serde(default, with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    /// `created_at` of the profile data held (§3): newer replaces it.
    pub updated_at: u64,
    /// Blocked by the user: nothing is sent, and theirs is not shown.
    pub blocked: bool,
    /// When blocking last changed, for device sync (§5.2).
    pub blocked_at: u64,
    /// Removed by the user (§5.2): hidden, and treated as no peer.
    #[serde(default)]
    pub removed: bool,
    #[serde(default)]
    pub removed_at: u64,
    /// Its mailbox was deleted for inactivity (§2.5): nothing reaches it.
    #[serde(default)]
    pub gone: bool,
    #[serde(default)]
    pub gone_at: u64,
    /// Relay-move epoch of `relay`/`send_token` (§3.3).
    #[serde(default)]
    pub relay_epoch: u64,
}

impl Peer {
    /// Neither blocked nor removed.
    pub fn is_active(&self) -> bool {
        !self.blocked && !self.removed
    }

    /// Takes a peer's relay, token, and move epoch (§3.1, §3.3). A higher
    /// epoch always wins; within one epoch, newer profile data wins.
    pub(crate) fn apply_destination(&mut self, at: u64, relay: Destination, send_token: [u8; 32], relay_epoch: u64) {
        if relay_epoch > self.relay_epoch || (relay_epoch == self.relay_epoch && at >= self.updated_at) {
            (self.relay, self.send_token, self.relay_epoch) = (Some(relay), Some(send_token), relay_epoch);
        }
    }

    /// Whether a handshake dated `at` adds a removed peer again (§5.2).
    pub(crate) fn readds(&self, at: u64) -> bool {
        !self.blocked && self.removed_at <= at && (self.removed || self.removed_at < at)
    }

    /// Takes signed profile data dated `at` (§3.1, §3.2) unless it holds
    /// newer. Heard from after its mailbox went, it lives on elsewhere (§5.2).
    pub(crate) fn apply_profile(&mut self, at: u64, up: ProfileUpdate) {
        if self.gone && at > self.gone_at {
            (self.gone, self.gone_at) = (false, at);
        }
        if let (Some(relay), Some(token)) = (up.relay.clone(), up.send_token) {
            self.apply_destination(at, relay, token, up.relay_epoch);
        }
        if at >= self.updated_at {
            (self.name, self.bio, self.avatar, self.updated_at) = (up.name, up.bio, up.avatar, at);
        }
    }
}

/// An invitation this profile made (§3.1), by its secret.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    pub invite: PeerInvite,
    /// A hello used it: an invitation is a one-time secret (§3.1).
    pub consumed: bool,
    /// The initiator that consumed the invitation, once a device knows it
    /// (§5.2); stays after the token is revoked.
    pub consumed_by: Option<ProfileKey>,
    /// Its token was revoked (§3.1). Local: a device that learns the
    /// initiator from sync revokes it once, too.
    #[serde(default)]
    pub revoked: bool,
}

/// A contact request waiting for the user's answer (§3.4). Never synced.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PendingRequest {
    pub hello: PeerHello,
    /// The hello's `created_at` (§0.4 capped).
    pub at: u64,
    /// When this device saw the request. Its life on the relay runs from
    /// there (§2.3), not from the sender's clock.
    #[serde(default)]
    pub received_at: u64,
    /// Where the request is held, to release it (§3.4).
    pub mailbox: Destination,
    /// Its position in that inbox, to release it (§3.4).
    pub position: u64,
}

/// A group this profile knows about, by conversation ID (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// The owner's signed group-state event, as received.
    pub signed: Vec<u8>,
    /// The latest accepted state: members, name, picture, owner.
    pub state: GroupState,
    /// `created_at` of that event (§0.4 capped).
    pub created_at: u64,
    /// This profile's standing: invited, joined or left.
    pub status: GroupStatus,
    /// When `status` last changed, for device sync (§5.2).
    pub status_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct State {
    /// The profile seed (§1.1): every key derives from it.
    pub seed: [u8; 16],
    /// The user's own profile data.
    pub me: SelfProfile,
    /// This profile's relay (origin, cursor, ready flag); none before setup.
    pub relay: Option<RelayState>,
    /// Contacts, by profile key.
    pub peers: BTreeMap<ProfileKey, Peer>,
    /// Invitations this profile made, by secret.
    pub invites: BTreeMap<Id, Invite>,
    /// Groups, by conversation ID.
    pub groups: BTreeMap<Id, Group>,
    /// `(sender, message_id)` of processed events, with when they were seen.
    pub seen: BTreeMap<(ProfileKey, Id), u64>,
    /// Send `device-sync-request` once the mailbox has been read up to date.
    pub needs_sync_request: bool,
    /// Reset the mailbox cursor after this read, to re-read after a restore
    /// got its contacts and groups (§1.2).
    #[serde(default)]
    pub reread: bool,
    /// Requests not yet answered, in lanes (net.rs).
    pub outbox: Vec<Request>,
    /// The next request's ID.
    pub next_request: u64,
    /// The mailbox's inactivity period and last activity, as the relay last
    /// said (§2.5).
    #[serde(default)]
    pub expiry: Option<qxp_protocol::types::ExpiryResponse>,
    /// This profile's mailbox was deleted for inactivity (§2.5).
    #[serde(default)]
    pub mailbox_gone: bool,
    /// Contact requests waiting for the user, by sender (§3.4).
    #[serde(default)]
    pub requests: BTreeMap<ProfileKey, PendingRequest>,
    /// When this device last read its mailbox, to the hour; 0 if never.
    #[serde(default)]
    pub read_at: u64,
    /// `max_ttl` from the new mailbox's creation answer during a relay move,
    /// applied once the switch completes (§2.1).
    #[serde(default)]
    pub pending_relay_max_ttl: u64,
    /// `max_blob` from the same answer, applied with it (§2.1).
    #[serde(default)]
    pub pending_relay_max_blob: u64,
    /// This device's ID in device records (§5.2), once `start_device` ran.
    #[serde(default)]
    pub device: Option<Id>,
    /// The profile's devices, this one included, by ID (§5.2).
    #[serde(default)]
    pub devices: BTreeMap<Id, DeviceInfo>,
    /// History requests to this device waiting for the user, by the
    /// request's `message_id` (§5.5). Never synced.
    #[serde(default)]
    pub history_requests: BTreeMap<Id, HistoryAsk>,
    /// Owner: `group-join` bodies by group and member, applied once the
    /// mailbox is read up to date, so a device behind never republishes an
    /// old state (§5.3). Never synced.
    #[serde(default)]
    pub joins: BTreeMap<Id, BTreeMap<ProfileKey, qxp_protocol::types::GroupJoin>>,
}

/// One of the profile's devices (§5.2).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: Option<String>,
    pub removed: bool,
    /// When it last ran.
    pub seen_at: u64,
    /// When the user last changed `name` or `removed`.
    pub updated_at: u64,
}

/// A `history-request` to this device (§5.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryAsk {
    /// The asking device.
    pub from: Id,
    /// The oldest `created_at` wanted.
    pub since: u64,
    /// When it arrived (§0.4 capped).
    pub at: u64,
    /// The user said yes; the history is not sent yet.
    pub accepted: bool,
}
