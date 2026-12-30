//! qxp CBOR objects, by section: §0.1 (CBOR, field order), §2–§2.5 (mailbox,
//! packets, blobs), §3.1–§3.2, §3.4 (invitations, contacts, requests),
//! §5.1–§5.5 (events, groups, history), §6 (push). Field order in every
//! struct is deterministic key order (§0.1): shorter keys first, then
//! bytewise. Do not reorder fields.

use crate::blob::BlobId;
use crate::bounds;
use crate::cbor::{self, Value};
use crate::keys::{ProfileKey, validate_profile_key};
use crate::origin::is_valid_origin;
use crate::relay::{Capability, MailboxId};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

type B32 = [u8; 32];

/// Reads a `null` as absent (§0.1) for an optional field with a default.
fn or_default<'de, D: serde::Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> std::result::Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// A group's picture (§5.3). A `null` is absent (§0.1), and so are the
/// inline bytes saves before group pictures were blobs held: they name no
/// blob to fetch.
fn group_avatar<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<GroupAvatar>, D::Error> {
    struct Avatar;
    impl<'de> serde::de::Visitor<'de> for Avatar {
        type Value = Option<GroupAvatar>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a group picture, its old inline bytes, or null")
        }
        fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D: serde::Deserializer<'de>>(self, d: D) -> std::result::Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }
        fn visit_bytes<E: serde::de::Error>(self, _: &[u8]) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_byte_buf<E: serde::de::Error>(self, _: Vec<u8>) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> std::result::Result<Self::Value, A::Error> {
            GroupAvatar::deserialize(serde::de::value::MapAccessDeserializer::new(map)).map(Some)
        }
    }
    d.deserialize_option(Avatar)
}

fn check_text(s: &Option<String>, max: usize, bound: &'static str) -> Result<()> {
    match s {
        Some(s) if s.len() > max => Err(Error::TooLarge(bound)),
        _ => Ok(()),
    }
}

/// A file name cut to the `name` bound (§0.2) on a character boundary,
/// keeping a short extension.
pub fn fit_file_name(name: &str) -> String {
    let max = bounds::FILE_NAME;
    if name.len() <= max {
        return name.to_string();
    }
    let dot = name.rfind('.');
    let ext = match dot {
        Some(i) if i > 0 && name.len() - i <= 16 => &name[i..],
        _ => "",
    };
    let stem = &name[..name.len() - ext.len()];
    let mut out: Vec<char> = stem.chars().collect();
    while !out.is_empty() && format!("{}…{ext}", out.iter().collect::<String>()).len() > max {
        out.pop();
    }
    format!("{}…{ext}", out.iter().collect::<String>())
}

/// Whether the first bytes say JPEG or WebP (§3.2).
fn is_picture(b: &[u8]) -> bool {
    b.starts_with(&[0xff, 0xd8, 0xff]) || (b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP")
}

/// JPEG or WebP, at most `bounds::THUMB` bytes (§0.2, §5.4).
pub fn check_thumb(a: &Option<Vec<u8>>) -> Result<()> {
    match a {
        None => Ok(()),
        Some(b) if b.len() > bounds::THUMB => Err(Error::TooLarge("thumb")),
        Some(b) if is_picture(b) => Ok(()),
        Some(_) => Err(Error::Invalid("thumb is not JPEG or WebP")),
    }
}

/// JPEG or WebP, at most `bounds::AVATAR` bytes (§0.2, §3.2).
pub fn check_avatar(a: &Option<Vec<u8>>) -> Result<()> {
    match a {
        None => Ok(()),
        Some(b) if b.len() > bounds::AVATAR => Err(Error::TooLarge("avatar")),
        Some(b) if is_picture(b) => Ok(()),
        Some(_) => Err(Error::Invalid("avatar is not JPEG or WebP")),
    }
}

fn both_or_neither<A, B>(a: &Option<A>, b: &Option<B>) -> Result<()> {
    if a.is_some() != b.is_some() {
        return Err(Error::Invalid("relay and send_token must be both present or both absent"));
    }
    Ok(())
}

fn check_dest(d: &Option<Destination>) -> Result<()> {
    d.as_ref().map_or(Ok(()), Destination::validate)
}

/// Relay destination (§2.1).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub v: u64,
    pub url: String,
    #[serde(with = "serde_bytes")]
    pub mailbox_id: MailboxId,
}

impl Destination {
    pub fn validate(&self) -> Result<()> {
        if self.v != 0 {
            return Err(Error::Invalid("v"));
        }
        if !is_valid_origin(&self.url) {
            return Err(Error::InvalidOrigin);
        }
        Ok(())
    }
}

/// Out-of-band provisioning record (§2.1).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ProvisioningRecord {
    pub v: u64,
    pub r#type: String,
    pub origin: String,
    #[serde(with = "serde_bytes")]
    pub invite_cap: Capability,
}

impl ProvisioningRecord {
    pub const TYPE: &str = "relay-provisioning";

    pub fn new(origin: String, invite_cap: Capability) -> Self {
        ProvisioningRecord { v: 0, r#type: Self::TYPE.into(), origin, invite_cap }
    }

    pub fn decode(b: &[u8]) -> Result<Self> {
        let r: Self = cbor::from_slice(b, bounds::OBJECT)?;
        if r.v != 0 || r.r#type != Self::TYPE {
            return Err(Error::Invalid("not a relay-provisioning record"));
        }
        if !is_valid_origin(&r.origin) {
            return Err(Error::InvalidOrigin);
        }
        Ok(r)
    }
}

// --- relay request and response bodies (§2) ---------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CreateMailbox {
    #[serde(with = "serde_bytes")]
    pub mailbox_id: MailboxId,
    #[serde(with = "serde_bytes")]
    pub owner_cap_hash: B32,
}

/// A relay's limits, as its creation answer carries them (§2.1).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_ttl: u64,
    /// The largest blob's ciphertext the relay accepts (§2.4). Absent from a
    /// relay that predates it: the blob bound (§0.2).
    #[serde(default = "max_blob_default")]
    pub max_blob: u64,
    pub max_packet: u64,
}

fn max_blob_default() -> u64 {
    bounds::BLOB as u64
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreateMailboxResponse {
    pub limits: Limits,
}

/// Body of a member's invite registration (§2.1).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InviteBody {
    #[serde(with = "serde_bytes")]
    pub invite_cap_hash: B32,
}

/// `POST /v0/invites` (§2.1): the invite a relay that hands out invites
/// without a capability answers with.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InviteResponse {
    #[serde(with = "serde_bytes")]
    pub invite_cap: Capability,
}

/// Body of register and revoke requests (§2.2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SendTokenBody {
    #[serde(with = "serde_bytes")]
    pub send_token: Capability,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SubmitPacket {
    pub ttl: u64,
    /// The packet is not worth a push (§6).
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    #[serde(with = "serde_bytes")]
    pub packet: Vec<u8>,
}

/// `POST .../requests` (§3.4): a contact request.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SubmitRequest {
    #[serde(with = "serde_bytes")]
    pub packet: Vec<u8>,
}

/// `POST .../requests/release` (§3.4).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleaseRequest {
    pub position: u64,
}

/// A day in milliseconds; inactivity periods are whole days (§2.5).
pub const DAY_MS: u64 = 86_400_000;
/// How long a relay keeps a contact request (§3.4).
pub const REQUEST_TTL: u64 = 7 * DAY_MS;
/// A mailbox unused this long is deleted, unless its owner chose another
/// period between `INACTIVE_MIN` and `INACTIVE_MAX` (§2.5).
pub const INACTIVE_DEFAULT: u64 = 180 * DAY_MS;
pub const INACTIVE_MIN: u64 = 30 * DAY_MS;
pub const INACTIVE_MAX: u64 = 365 * DAY_MS;

/// `PUT .../expiry` (§2.5): how long the mailbox may go unused.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ExpiryRequest {
    pub inactive_after: u64,
}

/// `GET .../expiry` (§2.5): the period, and when the owner was last active.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ExpiryResponse {
    pub active_at: u64,
    pub inactive_after: u64,
}

/// `PUT .../push` (§6): registers a device for pushes, or with neither
/// `token` nor `provider`, removes it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PushRegistration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(with = "serde_bytes")]
    pub device_id: B32,
}

/// `GET /v0/push-key` (§6): the relay's VAPID public key, an uncompressed
/// P-256 point.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PushKey {
    #[serde(with = "serde_bytes")]
    pub key: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubmitResponse {
    pub position: u64,
    pub expires_at: u64,
    pub accepted_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReadItem {
    #[serde(with = "serde_bytes")]
    pub packet: Vec<u8>,
    /// A contact request (§3.4).
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "std::ops::Not::not")]
    pub request: bool,
    pub position: u64,
    pub expires_at: u64,
    pub accepted_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReadResponse {
    pub last: u64,
    pub items: Vec<ReadItem>,
}

impl ReadResponse {
    /// §0.2: at most 256 items.
    pub fn validate(&self) -> Result<()> {
        if self.items.len() > bounds::READ_ITEMS {
            return Err(Error::TooLarge("read items"));
        }
        Ok(())
    }
}

/// The empty map `{}`, a success body or request body with no fields.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Empty {}

// --- peer trust (§3) ---------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PeerInvite {
    pub v: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub r#type: String,
    pub relay: Destination,
    #[serde(with = "serde_bytes")]
    pub secret: Capability,
    #[serde(with = "serde_bytes")]
    pub profile: ProfileKey,
    #[serde(with = "serde_bytes")]
    pub send_token: Capability,
}

impl PeerInvite {
    pub const TYPE: &str = "peer-invite";

    pub fn validate(&self) -> Result<()> {
        if self.v != 0 || self.r#type != Self::TYPE {
            return Err(Error::Invalid("not a peer-invite"));
        }
        validate_profile_key(&self.profile)?;
        self.relay.validate()?;
        check_text(&self.name, bounds::NAME, "name")?;
        check_text(&self.bio, bounds::BIO, "bio")
    }

    pub fn decode(b: &[u8]) -> Result<Self> {
        let r: Self = cbor::from_slice(b, bounds::OBJECT)?;
        r.validate()?;
        Ok(r)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PeerHello {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub relay: Destination,
    /// A small square picture, JPEG or WebP (§3.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    /// The invitation's secret; absent in a contact request (§3.4).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub secret: Option<Capability>,
    #[serde(with = "serde_bytes")]
    pub send_token: Capability,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
}

impl PeerHello {
    pub fn validate(&self) -> Result<()> {
        self.relay.validate()?;
        check_text(&self.name, bounds::NAME, "name")?;
        check_text(&self.bio, bounds::BIO, "bio")?;
        check_avatar(&self.avatar)
    }

    /// §3.1: the secret matches the invitation, compared in constant time.
    pub fn matches(&self, invite: &PeerInvite) -> bool {
        self.secret.as_ref().is_some_and(|s| crate::ct_eq(s, &invite.secret))
    }
}

/// The inviter's current profile data, a full snapshot as in a
/// profile-update (§3.1, §3.2). Signed, unlike the invitation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PeerAccept {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub relay: Destination,
    /// A small square picture, JPEG or WebP (§3.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    #[serde(with = "serde_bytes")]
    pub send_token: Capability,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
}

impl PeerAccept {
    pub fn validate(&self) -> Result<()> {
        self.relay.validate()?;
        check_text(&self.name, bounds::NAME, "name")?;
        check_text(&self.bio, bounds::BIO, "bio")?;
        check_avatar(&self.avatar)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Destination>,
    /// A small square picture, JPEG or WebP (§3.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub send_token: Option<Capability>,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
}

impl ProfileUpdate {
    pub fn validate(&self) -> Result<()> {
        both_or_neither(&self.relay, &self.send_token)?;
        check_dest(&self.relay)?;
        check_text(&self.name, bounds::NAME, "name")?;
        check_text(&self.bio, bounds::BIO, "bio")?;
        check_avatar(&self.avatar)
    }
}

// --- groups (§5.3) -----------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Member {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Destination>,
    #[serde(with = "serde_bytes")]
    pub profile: ProfileKey,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub send_token: Option<Capability>,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
}

/// A group's picture (§5.3): a sealed blob holding a JPEG or WebP image of
/// at most `bounds::AVATAR` plaintext bytes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GroupAvatar {
    #[serde(with = "serde_bytes")]
    pub id: B32,
    #[serde(with = "serde_bytes")]
    pub key: B32,
    /// The relay origin holding the blob.
    pub url: String,
    /// Plaintext bytes.
    pub size: u64,
}

impl GroupAvatar {
    pub fn validate(&self) -> Result<()> {
        if !is_valid_origin(&self.url) {
            return Err(Error::Invalid("avatar url is not a valid origin"));
        }
        if self.size == 0 || self.size > bounds::AVATAR as u64 {
            return Err(Error::TooLarge("avatar"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GroupState {
    pub v: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(with = "serde_bytes")]
    pub owner: ProfileKey,
    /// The group's picture, set by the owner: a blob like a file's (§2.4).
    #[serde(default, deserialize_with = "group_avatar", skip_serializing_if = "Option::is_none")]
    pub avatar: Option<GroupAvatar>,
    pub members: Vec<Member>,
    #[serde(with = "serde_bytes")]
    pub group_id: B32,
}

impl GroupState {
    /// Shape rules of §5.3 that need no client state: members unique and
    /// sorted, owner included, keys valid, relay/token pairs.
    pub fn validate(&self) -> Result<()> {
        if self.v != 0 {
            return Err(Error::Invalid("v"));
        }
        if self.members.len() > bounds::GROUP_MEMBERS {
            return Err(Error::TooLarge("group members"));
        }
        check_text(&self.name, bounds::NAME, "name")?;
        if let Some(a) = &self.avatar {
            a.validate()?;
        }
        if !self.members.windows(2).all(|w| w[0].profile < w[1].profile) {
            return Err(Error::Invalid("members not unique and sorted"));
        }
        if self.member(&self.owner).is_none() {
            return Err(Error::Invalid("owner not a member"));
        }
        for m in &self.members {
            validate_profile_key(&m.profile)?;
            both_or_neither(&m.relay, &m.send_token)?;
            check_dest(&m.relay)?;
        }
        Ok(())
    }

    pub fn member(&self, key: &ProfileKey) -> Option<&Member> {
        self.members.binary_search_by(|m| m.profile.cmp(key)).ok().map(|i| &self.members[i])
    }
}

/// `group-join` body; both absent means leave (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupJoin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Destination>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub send_token: Option<Capability>,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
}

impl GroupJoin {
    pub fn validate(&self) -> Result<()> {
        both_or_neither(&self.relay, &self.send_token)?;
        check_dest(&self.relay)
    }

    pub fn is_leave(&self) -> bool {
        self.relay.is_none()
    }
}

// --- text (§5.4) -------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TextBody {
    /// A GIPHY animation; `text` is then its caption (§5.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    /// An attached blob; `text` is then its caption (§2.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileRef>,
    pub text: String,
    /// A contact card; `text` is then its caption (§5.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<Contact>,
    /// A place on Earth; `text` is then its caption (§5.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub reply_to: Option<B32>,
    /// Passed on from another chat; absent means false (§5.4).
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_false")]
    pub forwarded: bool,
}

/// §5.4: a profile shared so that the recipients can send it a contact
/// request (§3.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub relay: Destination,
    #[serde(with = "serde_bytes")]
    pub profile: ProfileKey,
}

impl Contact {
    pub fn validate(&self) -> Result<()> {
        validate_profile_key(&self.profile)?;
        self.relay.validate()?;
        check_text(&self.name, bounds::NAME, "name")
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// §5.4: a GIPHY animation by its ID, and its size in pixels as hints.
/// The receiver builds the address from the ID (`Gif::url`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Gif {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
}

impl Gif {
    /// 1 to 64 characters from `A`–`Z`, `a`–`z`, and `0`–`9`.
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty() || self.id.len() > 64 || !self.id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(Error::Invalid("gif"));
        }
        Ok(())
    }

    /// Where to fetch it: an MP4 200 pixels high (§5.4).
    pub fn url(&self) -> String {
        format!("https://media.giphy.com/media/{}/200.mp4", self.id)
    }
}

/// §5.4: latitude plus 90 and longitude plus 180, in millionths of a
/// degree (CBOR here has no negative numbers, §0.1), and how far off it may
/// be, in meters.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub lat: u64,
    pub lon: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<u64>,
}

impl Location {
    /// A place from degrees, rounded to millionths; south of -90 or west
    /// of -180 becomes the limit, past +90 or +180 fails `validate`.
    pub fn from_degrees(lat: f64, lon: f64, accuracy: Option<u64>) -> Self {
        let micro = |deg: f64, off: f64| ((deg + off) * 1e6).round().max(0.0) as u64;
        Location { lat: micro(lat, 90.0), lon: micro(lon, 180.0), accuracy }
    }

    /// Latitude and longitude in degrees.
    pub fn degrees(&self) -> (f64, f64) {
        (self.lat as f64 / 1e6 - 90.0, self.lon as f64 / 1e6 - 180.0)
    }
}

impl TextBody {
    pub fn validate(&self) -> Result<()> {
        if self.text.len() > bounds::TEXT {
            return Err(Error::TooLarge("text"));
        }
        if let Some(l) = &self.location
            && (self.file.is_some() || l.lat > 180_000_000 || l.lon > 360_000_000 || l.accuracy.is_some_and(|a| a > 20_000_000))
        {
            return Err(Error::Invalid("location"));
        }
        if let Some(g) = &self.gif {
            if self.file.is_some() || self.location.is_some() {
                return Err(Error::Invalid("gif"));
            }
            g.validate()?;
        }
        if let Some(c) = &self.contact {
            if self.file.is_some() || self.location.is_some() || self.gif.is_some() {
                return Err(Error::Invalid("contact"));
            }
            c.validate()?;
        }
        self.file.as_ref().map_or(Ok(()), FileRef::validate)
    }
}

/// A `text` body's `file`: where a blob is, its key, and how to show it
/// (§2.4, §5.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    /// The blob's ID (§2.4).
    #[serde(with = "serde_bytes")]
    pub id: BlobId,
    #[serde(with = "serde_bytes")]
    pub key: B32,
    /// The relay origin holding the blob.
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Plaintext bytes.
    pub size: u64,
    /// Media type, such as `image/jpeg`. Not trusted (§7).
    pub r#type: String,
    /// A small JPEG or WebP preview.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub thumb: Option<Vec<u8>>,
    /// A recorded voice message.
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "std::ops::Not::not")]
    pub voice: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
    /// Milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
}

impl FileRef {
    pub fn validate(&self) -> Result<()> {
        if !is_valid_origin(&self.url) {
            return Err(Error::InvalidOrigin);
        }
        if self.size > crate::blob::MAX_PLAINTEXT as u64 {
            return Err(Error::TooLarge("blob"));
        }
        if self.r#type.len() > bounds::FILE_TYPE {
            return Err(Error::TooLarge("file type"));
        }
        check_text(&self.name, bounds::FILE_NAME, "file name")?;
        check_thumb(&self.thumb)
    }
}

/// `PUT .../blobs/{blob_id}` response (§2.4).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobResponse {
    pub expires_at: u64,
}

// --- reaction, edit, delete (§5.4) ----------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReactionBody {
    /// Empty: removes the sender's reaction.
    pub emoji: String,
    #[serde(with = "serde_bytes")]
    pub message: B32,
}

impl ReactionBody {
    pub fn validate(&self) -> Result<()> {
        if self.emoji.len() > bounds::EMOJI {
            return Err(Error::TooLarge("emoji"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EditBody {
    pub text: String,
    #[serde(with = "serde_bytes")]
    pub message: B32,
}

impl EditBody {
    pub fn validate(&self) -> Result<()> {
        if self.text.len() > bounds::TEXT {
            return Err(Error::TooLarge("text"));
        }
        Ok(())
    }
}

/// §5.4: the sender has every message of the recipient up to `message`,
/// and has read them when `read`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReceiptBody {
    pub read: bool,
    #[serde(with = "serde_bytes")]
    pub message: B32,
}

/// §5.4: the sender is typing in the conversation; an empty map.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct TypingBody {}

/// §5.4: the sender came to the foreground (`online`) or left it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PresenceBody {
    pub online: bool,
}

/// How long a `presence` event lives on the relay, in milliseconds (§5.4):
/// an `online` heartbeat only while it counts, a leave long enough to say
/// when a contact was last seen.
pub const PRESENCE_ONLINE_TTL: u64 = 60_000;
pub const PRESENCE_TTL: u64 = 86_400_000;

/// How long a `typing` event lives on the relay, and how old one may be
/// when received, in milliseconds (§5.4).
pub const TYPING_TTL: u64 = 30_000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DeleteBody {
    #[serde(with = "serde_bytes")]
    pub message: B32,
}

// --- device sync (§5.2) ------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DeviceSync {
    pub records: Vec<Value>,
}

impl DeviceSync {
    pub fn new(records: &[SyncRecord]) -> Self {
        DeviceSync { records: records.iter().map(SyncRecord::to_value).collect() }
    }

    /// Records in order, skipping unknown types and malformed records (§5.2).
    pub fn records(&self) -> Result<Vec<SyncRecord>> {
        if self.records.len() > bounds::SYNC_RECORDS {
            return Err(Error::TooLarge("sync records"));
        }
        Ok(self.records.iter().filter_map(|v| SyncRecord::from_value(v)?.ok()).collect())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SelfRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Destination>,
    /// A small square picture, JPEG or WebP (§3.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    /// The clients' settings for the user's own devices, opaque here (§5.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub settings: Option<Vec<u8>>,
    pub updated_at: u64,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
    /// When the user last changed `settings`; 0 if never.
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub settings_at: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PeerRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Destination>,
    /// A small square picture, JPEG or WebP (§3.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub avatar: Option<Vec<u8>>,
    pub blocked: bool,
    #[serde(with = "serde_bytes")]
    pub profile: ProfileKey,
    /// Removed by the user (§5.2); absent means false.
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_false")]
    pub removed: bool,
    pub blocked_at: u64,
    /// When `removed` last changed; absent means 0.
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub removed_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub send_token: Option<B32>,
    pub updated_at: u64,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_zero")]
    pub relay_epoch: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InviteRecord {
    pub r#type: String,
    pub invite: PeerInvite,
    pub consumed: bool,
    /// The initiator that consumed the invitation, if known (§5.2).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "serde_bytes")]
    pub consumed_by: Option<B32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GroupStatus {
    Pending,
    Joined,
    Left,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GroupRecord {
    pub r#type: String,
    /// The owner's signed group-state event, as received.
    #[serde(with = "serde_bytes")]
    pub event: Vec<u8>,
    pub status: GroupStatus,
    pub status_at: u64,
}

/// One of the profile's devices (§5.2); optional.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DeviceRecord {
    #[serde(with = "serde_bytes")]
    pub id: B32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub r#type: String,
    /// Removed by the user; absent means false.
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_false")]
    pub removed: bool,
    /// When the device last ran; only moves forward. A client convention
    /// (CLIENT-CONVENTIONS.md); absent means 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub seen_at: u64,
    /// When the user last changed `name` or `removed`.
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncRecord {
    Profile(SelfRecord),
    Peer(PeerRecord),
    Invite(InviteRecord),
    Group(GroupRecord),
    Device(DeviceRecord),
}

impl SyncRecord {
    fn to_value(&self) -> Value {
        match self {
            SyncRecord::Profile(r) => cbor::to_value(r),
            SyncRecord::Peer(r) => cbor::to_value(r),
            SyncRecord::Invite(r) => cbor::to_value(r),
            SyncRecord::Group(r) => cbor::to_value(r),
            SyncRecord::Device(r) => cbor::to_value(r),
        }
    }

    fn from_value(v: &Value) -> Option<Result<SyncRecord>> {
        let Some(map) = v.as_map() else { return Some(Err(Error::Invalid("record is not a map"))) };
        let ty = map.iter().find(|(k, _)| k.as_text() == Some("type"))?.1.as_text()?;
        Some(match ty {
            "self" => cbor::from_value::<SelfRecord>(v).and_then(|r| {
                check_dest(&r.relay)?;
                check_text(&r.name, bounds::NAME, "name")?;
                check_text(&r.bio, bounds::BIO, "bio")?;
                if r.settings.as_ref().is_some_and(|s| s.len() > bounds::SETTINGS) {
                    return Err(Error::TooLarge("settings"));
                }
                check_avatar(&r.avatar)?;
                Ok(SyncRecord::Profile(r))
            }),
            "peer" => cbor::from_value::<PeerRecord>(v).and_then(|r| {
                validate_profile_key(&r.profile)?;
                check_dest(&r.relay)?;
                check_text(&r.name, bounds::NAME, "name")?;
                check_text(&r.bio, bounds::BIO, "bio")?;
                check_avatar(&r.avatar)?;
                Ok(SyncRecord::Peer(r))
            }),
            "invite" => cbor::from_value::<InviteRecord>(v).and_then(|r| {
                r.invite.validate()?;
                Ok(SyncRecord::Invite(r))
            }),
            "group" => cbor::from_value::<GroupRecord>(v).map(SyncRecord::Group),
            "device" => cbor::from_value::<DeviceRecord>(v).and_then(|r| {
                check_text(&r.name, bounds::NAME, "name")?;
                Ok(SyncRecord::Device(r))
            }),
            _ => return None,
        })
    }
}

impl SelfRecord {
    pub const TYPE: &str = "self";
}

impl PeerRecord {
    pub const TYPE: &str = "peer";
}

impl InviteRecord {
    pub const TYPE: &str = "invite";
}

impl GroupRecord {
    pub const TYPE: &str = "group";
}

impl DeviceRecord {
    pub const TYPE: &str = "device";
}

// --- message history (§5.5) --------------------------------------------------

/// `history-request`: device `from` asks device `to` for its messages from
/// `since` on.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryRequest {
    #[serde(with = "serde_bytes")]
    pub to: B32,
    #[serde(with = "serde_bytes")]
    pub from: B32,
    pub since: u64,
}

/// `history-answer`: the user's answer to `request`. `bytes` and `files` are
/// an optional client-convention progress hint (CLIENT-CONVENTIONS.md): absent
/// means 0, not known.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryAnswer {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub files: u64,
    #[serde(with = "serde_bytes")]
    pub request: B32,
    pub accepted: bool,
}

/// `history`: the uploaded parts answering `request`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryBody {
    pub parts: Vec<HistoryPart>,
    #[serde(with = "serde_bytes")]
    pub request: B32,
}

impl HistoryBody {
    pub fn validate(&self) -> Result<()> {
        if self.parts.len() > bounds::HISTORY_PARTS {
            return Err(Error::TooLarge("history parts"));
        }
        self.parts.iter().try_for_each(HistoryPart::validate)
    }
}

/// A blob (§2.4) holding a `HistoryFile`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryPart {
    /// The blob's ID (§5.5).
    #[serde(with = "serde_bytes")]
    pub id: BlobId,
    #[serde(with = "serde_bytes")]
    pub key: B32,
    pub url: String,
    pub size: u64,
}

impl HistoryPart {
    pub fn validate(&self) -> Result<()> {
        if !is_valid_origin(&self.url) {
            return Err(Error::InvalidOrigin);
        }
        if self.size > crate::blob::MAX_PLAINTEXT as u64 {
            return Err(Error::TooLarge("blob"));
        }
        Ok(())
    }
}

/// A history part's plaintext.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryFile {
    pub messages: Vec<HistoryEntry>,
}

impl HistoryFile {
    /// Decodes and checks a part's plaintext.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let f: HistoryFile = cbor::from_slice(bytes, crate::blob::MAX_PLAINTEXT)?;
        f.messages.iter().try_for_each(HistoryEntry::validate)?;
        Ok(f)
    }
}

/// One `text` message as a device holds it now (§5.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub body: TextBody,
    #[serde(with = "serde_bytes")]
    pub sender: ProfileKey,
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "is_false")]
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<HistoryReaction>,
    pub created_at: u64,
    #[serde(with = "serde_bytes")]
    pub message_id: B32,
    pub received_at: u64,
    #[serde(with = "serde_bytes")]
    pub conversation_id: B32,
}

impl HistoryEntry {
    pub fn validate(&self) -> Result<()> {
        validate_profile_key(&self.sender)?;
        self.body.validate()?;
        for r in &self.reactions {
            validate_profile_key(&r.profile)?;
            if r.emoji.is_empty() || r.emoji.len() > bounds::EMOJI {
                return Err(Error::Invalid("reaction emoji"));
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryReaction {
    pub at: u64,
    pub emoji: String,
    #[serde(with = "serde_bytes")]
    pub profile: ProfileKey,
}
