//! Messages as JSON, the form qxp's clients share outside the protocol:
//! the web client's views (through `qxp-wasm`) and backups (`backup`). IDs,
//! keys, and bytes are base64url. The JS side is these types by JSDoc in
//! `web/src/store.js`: `HistoryView` ↔ `Message`, `FileView` ↔ `FileRef`,
//! `GifView` ↔ `Gif`, `ContactView` ↔ `Card`; `qxp_protocol::types::FileRef`
//! and `lib.rs`'s `Message` are different types with the same names. Change
//! both sides together.

use crate::{ActionError, Result};
use qxp_protocol::b64;
use qxp_protocol::types::{Contact, Destination, FileRef, Gif, GroupAvatar, HistoryEntry, HistoryReaction, Location, TextBody};
use serde::{Deserialize, Serialize};

fn decode(s: &str) -> Result<Vec<u8>> {
    b64::decode(s).ok_or(ActionError::Invalid("not base64url"))
}

fn decode32(s: &str) -> Result<[u8; 32]> {
    b64::decode32(s).ok_or(ActionError::Invalid("not a base64url 32-byte value"))
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A text body's `file` (§2.4, §5.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileView {
    /// The relay origin holding the blob.
    pub url: String,
    pub id: String,
    pub key: String,
    pub size: u64,
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
    #[serde(default)]
    pub voice: bool,
    /// JPEG or WebP preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
}

impl From<FileRef> for FileView {
    fn from(f: FileRef) -> Self {
        FileView {
            url: f.url,
            id: b64::encode(&f.id),
            key: b64::encode(&f.key),
            size: f.size,
            r#type: f.r#type,
            name: f.name,
            width: f.width,
            height: f.height,
            duration: f.duration,
            voice: f.voice,
            thumb: f.thumb.as_deref().map(b64::encode),
        }
    }
}

/// A group's picture (§5.3), as JSON for the clients.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AvatarView {
    pub url: String,
    pub id: String,
    pub key: String,
    pub size: u64,
}

impl From<GroupAvatar> for AvatarView {
    fn from(a: GroupAvatar) -> Self {
        AvatarView { url: a.url, id: b64::encode(&a.id), key: b64::encode(&a.key), size: a.size }
    }
}

impl AvatarView {
    pub fn into_ref(self) -> Result<GroupAvatar> {
        Ok(GroupAvatar { id: decode32(&self.id)?, key: decode32(&self.key)?, url: self.url, size: self.size })
    }
}

impl FileView {
    pub fn into_ref(self) -> Result<FileRef> {
        Ok(FileRef {
            id: decode32(&self.id)?,
            key: decode32(&self.key)?,
            url: self.url,
            name: self.name,
            size: self.size,
            r#type: self.r#type,
            thumb: self.thumb.as_deref().map(decode).transpose()?,
            voice: self.voice,
            width: self.width,
            height: self.height,
            duration: self.duration,
        })
    }
}

/// A place in degrees (§5.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LocationView {
    pub lat: f64,
    pub lon: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuracy: Option<u64>,
}

impl From<Location> for LocationView {
    fn from(l: Location) -> Self {
        let (lat, lon) = l.degrees();
        LocationView { lat, lon, accuracy: l.accuracy }
    }
}

/// A GIPHY animation, with the address to fetch it from (§5.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GifView {
    pub id: String,
    /// Built from `id`; ignored when read.
    #[serde(default)]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u64>,
}

impl From<Gif> for GifView {
    fn from(g: Gif) -> Self {
        GifView { url: g.url(), id: g.id, width: g.width, height: g.height }
    }
}

/// A contact card (§5.4): the profile and where it receives.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ContactView {
    pub profile: String,
    pub origin: String,
    pub mailbox: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl From<Contact> for ContactView {
    fn from(c: Contact) -> Self {
        ContactView { profile: b64::encode(&c.profile), origin: c.relay.url, mailbox: b64::encode(&c.relay.mailbox_id), name: c.name }
    }
}

/// A contact card from its parts.
pub fn contact(profile: &str, origin: String, mailbox: &str, name: Option<String>) -> Result<Contact> {
    Ok(Contact { profile: decode32(profile)?, relay: Destination { v: 0, url: origin, mailbox_id: decode32(mailbox)? }, name })
}

/// A stored message, as history (§5.5) and backups carry it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryView {
    pub conversation: String,
    pub sender: String,
    pub message_id: String,
    pub created_at: u64,
    pub received_at: u64,
    pub text: String,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub forwarded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<LocationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<GifView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<u64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
    /// Per profile; an empty emoji is a removed reaction.
    #[serde(default)]
    pub reactions: std::collections::BTreeMap<String, ReactionView>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ReactionView {
    pub emoji: String,
    pub at: u64,
}

impl HistoryView {
    /// The entry, checked (§5.5).
    pub fn into_entry(self) -> Result<HistoryEntry> {
        let body = if self.deleted {
            TextBody { file: None, text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact: None }
        } else {
            TextBody {
                file: self.file.map(FileView::into_ref).transpose()?,
                text: self.text,
                reply_to: self.reply_to.as_deref().map(decode32).transpose()?,
                forwarded: self.forwarded,
                location: self.location.map(|l| Location::from_degrees(l.lat, l.lon, l.accuracy)),
                gif: self.gif.map(|g| Gif { id: g.id, width: g.width, height: g.height }),
                contact: self.contact.map(|c| contact(&c.profile, c.origin, &c.mailbox, c.name)).transpose()?,
            }
        };
        let mut reactions = vec![];
        if !self.deleted {
            for (k, r) in self.reactions {
                if !r.emoji.is_empty() {
                    reactions.push(HistoryReaction { at: r.at, emoji: r.emoji, profile: decode32(&k)? });
                }
            }
        }
        let entry = HistoryEntry {
            body,
            sender: decode32(&self.sender)?,
            deleted: self.deleted,
            edited_at: self.edited_at.filter(|_| !self.deleted),
            reactions,
            created_at: self.created_at,
            message_id: decode32(&self.message_id)?,
            received_at: self.received_at,
            conversation_id: decode32(&self.conversation)?,
        };
        entry.validate()?;
        Ok(entry)
    }

    pub fn from_entry(e: HistoryEntry) -> Self {
        let b = e.body;
        HistoryView {
            conversation: b64::encode(&e.conversation_id),
            sender: b64::encode(&e.sender),
            message_id: b64::encode(&e.message_id),
            created_at: e.created_at,
            received_at: e.received_at,
            text: b.text,
            reply_to: b.reply_to.map(|r| b64::encode(&r)),
            forwarded: b.forwarded,
            file: b.file.map(FileView::from),
            location: b.location.map(LocationView::from),
            gif: b.gif.map(GifView::from),
            contact: b.contact.map(ContactView::from),
            edited_at: e.edited_at,
            deleted: e.deleted,
            reactions: e.reactions.into_iter().map(|r| (b64::encode(&r.profile), ReactionView { emoji: r.emoji, at: r.at })).collect(),
        }
    }
}
