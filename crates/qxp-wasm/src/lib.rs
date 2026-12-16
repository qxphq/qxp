//! WASM bindings for the web client: `qxp-client-core` behind a narrow API.
//!
//! IDs, keys, invitations, and records cross the boundary as unpadded
//! base64url strings; views and effects as JSON strings. Time and randomness
//! come from the JS environment (`Date.now`, `crypto.getRandomValues`). The
//! adapter stores `save()` and the effects from `take_effects()` in one
//! transaction after every call that changes state.
//!
//! Exceptions, each for size: the saved state, response and read bodies,
//! blobs and avatars cross as raw bytes (`Uint8Array`); request IDs and file
//! sizes as `f64`, JS's number.
//!
//! JSON field names stay `snake_case` on both sides. The views have JSDoc
//! twins that `tsc` cannot check against them, as JSON arrives untyped:
//! `StateView` and its parts in `web/src/engine.js` (`State`, `Peer`,
//! `Group`, `ContactRequest`), `FileView` and the other body views in
//! `web/src/store.js` (`FileRef`, `Gif`, `Card`). Change both sides together.

use qxp_client_core::net::{HttpRequest, Op, Outcome};
use qxp_client_core::state::Id;
use qxp_client_core::{ChangeKind, Core, Effect, Env, GroupChange};
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::{ProfileKey, parse_recovery_phrase};
use qxp_protocol::relay::RelayCredentials;
use qxp_protocol::types::{Contact, Destination, FileRef, Gif, GroupStatus, HistoryEntry, HistoryFile, HistoryPart, HistoryReaction, Location, TextBody};
use qxp_protocol::{b64, blob};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

fn random() -> [u8; 32] {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("crypto.getRandomValues");
    b
}

fn err(e: impl std::fmt::Debug) -> JsError {
    JsError::new(&format!("{e:?}"))
}

fn decode(s: &str) -> Result<Vec<u8>, JsError> {
    b64::decode(s).ok_or_else(|| JsError::new("not base64url"))
}

fn decode32(s: &str) -> Result<[u8; 32], JsError> {
    b64::decode32(s).ok_or_else(|| JsError::new("not a base64url 32-byte value"))
}

fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("views encode")
}

#[derive(Serialize)]
struct Request<'a> {
    id: u64,
    method: &'a str,
    url: &'a str,
    authorization: &'a str,
    /// base64url, absent for requests without a body.
    body: Option<String>,
}

impl<'a> Request<'a> {
    fn new(id: u64, r: &'a HttpRequest) -> Self {
        Request { id, method: r.method, url: &r.url, authorization: &r.authorization, body: r.body.as_deref().map(b64::encode) }
    }
}

/// A text body's `file` (§2.4, §5.4), with bytes as base64url. Mirrored by
/// `FileRef` in `web/src/store.js`.
#[derive(Serialize, Deserialize)]
struct FileView {
    /// The relay origin holding the blob.
    url: String,
    id: String,
    key: String,
    size: u64,
    r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration: Option<u64>,
    #[serde(default)]
    voice: bool,
    /// JPEG or WebP preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thumb: Option<String>,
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

impl FileView {
    fn into_ref(self) -> Result<FileRef, JsError> {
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

/// A place in degrees, as the UI shows it (§5.4).
#[derive(Serialize, Deserialize)]
struct LocationView {
    lat: f64,
    lon: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accuracy: Option<u64>,
}

impl From<Location> for LocationView {
    fn from(l: Location) -> Self {
        let (lat, lon) = l.degrees();
        LocationView { lat, lon, accuracy: l.accuracy }
    }
}

/// A GIPHY animation, with the address to fetch it from (§5.4).
#[derive(Serialize, Deserialize)]
struct GifView {
    id: String,
    /// Built from `id`; ignored when read.
    #[serde(default)]
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<u64>,
}

impl From<Gif> for GifView {
    fn from(g: Gif) -> Self {
        GifView { url: g.url(), id: g.id, width: g.width, height: g.height }
    }
}

/// A contact card (§5.4): the profile and where it receives.
#[derive(Serialize, Deserialize)]
struct ContactView {
    profile: String,
    origin: String,
    mailbox: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl From<Contact> for ContactView {
    fn from(c: Contact) -> Self {
        ContactView { profile: b64::encode(&c.profile), origin: c.relay.url, mailbox: b64::encode(&c.relay.mailbox_id), name: c.name }
    }
}

fn contact(profile: &str, origin: String, mailbox: &str, name: Option<String>) -> Result<Contact, JsError> {
    Ok(Contact { profile: decode32(profile)?, relay: Destination { v: 0, url: origin, mailbox_id: decode32(mailbox)? }, name })
}

#[allow(clippy::large_enum_variant)]
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum EffectView {
    Message {
        conversation: String,
        sender: String,
        message_id: String,
        created_at: u64,
        text: String,
        reply_to: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        file: Option<FileView>,
        /// Passed on from another chat (§5.4).
        forwarded: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        location: Option<LocationView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        gif: Option<GifView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        contact: Option<ContactView>,
    },
    /// A change to `sender`'s message `target` (edit, delete) or to anyone's
    /// (reaction); the latest `created_at` per sender wins.
    Reaction {
        conversation: String,
        sender: String,
        target: String,
        created_at: u64,
        /// Empty: removed.
        emoji: String,
    },
    Edit {
        conversation: String,
        sender: String,
        target: String,
        created_at: u64,
        text: String,
    },
    Delete {
        conversation: String,
        sender: String,
        target: String,
        created_at: u64,
    },
    /// `sender` has the author's messages up to `target`, and has read them
    /// when `read`; from self, this profile read them on another device.
    Receipt {
        conversation: String,
        sender: String,
        target: String,
        read: bool,
        /// When it was delivered or read (the receipt's `created_at`).
        created_at: u64,
    },
    InviteReady {
        invite: String,
    },
    GroupInvite {
        group: String,
    },
    RequestFailed {
        url: String,
        status: u16,
        /// A contact request (§3.4); 409 means the inbox is full.
        contact_request: bool,
    },
    /// `sender` asks to become a contact (§3.4); see `requests` in the state.
    ContactRequest {
        sender: String,
    },
    /// `sender` is typing in `conversation` now (§5.4).
    Typing {
        conversation: String,
        sender: String,
    },
    /// Contact `sender` came to the foreground (`online`) or left it, `at`.
    Presence {
        sender: String,
        online: bool,
        at: u64,
    },
    /// Contact `sender` sent some other event `at` (§5.4).
    Seen {
        sender: String,
        at: u64,
    },
    /// The owner changed a group (§5.3): a line in its chat.
    GroupNotice {
        conversation: String,
        sender: String,
        message_id: String,
        created_at: u64,
        changes: Vec<GroupChangeView>,
    },
    /// Another device asks this one for its history (§5.5).
    HistoryRequest {
        request: String,
    },
    /// A device answered history request `request` (§5.5).
    HistoryAnswer {
        request: String,
        accepted: bool,
        bytes: u64,
        files: u64,
    },
    /// A device sent its history for `request` (§5.5).
    History {
        request: String,
        parts: Vec<PartView>,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum GroupChangeView {
    Name { name: Option<String> },
    Avatar { set: bool },
    Added { profile: String },
    Joined { profile: String },
    Gone { profile: String },
}

impl From<GroupChange> for GroupChangeView {
    fn from(c: GroupChange) -> Self {
        match c {
            GroupChange::Name(name) => Self::Name { name },
            GroupChange::Avatar(set) => Self::Avatar { set },
            GroupChange::Added(k) => Self::Added { profile: b64::encode(&k) },
            GroupChange::Joined(k) => Self::Joined { profile: b64::encode(&k) },
            GroupChange::Gone(k) => Self::Gone { profile: b64::encode(&k) },
        }
    }
}

/// Mirrored by `State` in `web/src/engine.js`.
#[derive(Serialize)]
struct StateView {
    profile: String,
    name: Option<String>,
    bio: Option<String>,
    /// JPEG or WebP bytes (base64url).
    avatar: Option<String>,
    /// The text settings of the user's own devices (§5.2); others are kept
    /// but not shown.
    settings: std::collections::BTreeMap<String, String>,
    relay: Option<RelayView>,
    peers: Vec<PeerView>,
    groups: Vec<GroupView>,
    /// Contact requests waiting for an answer (§3.4).
    requests: Vec<RequestView>,
    queued: usize,
    /// This device's ID in `devices`, once started.
    device: Option<String>,
    /// The profile's devices (§5.2), this one included.
    devices: Vec<DeviceView>,
    /// History requests to this device waiting for the user (§5.5).
    history_requests: Vec<HistoryAskView>,
}

#[derive(Serialize)]
struct DeviceView {
    id: String,
    name: Option<String>,
    removed: bool,
    /// When it last ran; 0 if not known yet.
    seen_at: u64,
}

#[derive(Serialize)]
struct HistoryAskView {
    /// The request's message ID.
    id: String,
    /// The asking device.
    from: String,
    since: u64,
    at: u64,
    accepted: bool,
}

/// A history part (§5.5): a blob holding messages.
#[derive(Serialize, Deserialize)]
struct PartView {
    id: String,
    key: String,
    url: String,
    size: u64,
}

/// A stored message as the web client holds it (`Message` in
/// web/src/store.js), for history parts (§5.5). Other fields are ignored.
#[derive(Serialize, Deserialize)]
struct HistoryView {
    conversation: String,
    sender: String,
    message_id: String,
    created_at: u64,
    received_at: u64,
    text: String,
    #[serde(default)]
    reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    forwarded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<FileView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    location: Option<LocationView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gif: Option<GifView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    contact: Option<ContactView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edited_at: Option<u64>,
    #[serde(default, skip_serializing_if = "is_false")]
    deleted: bool,
    /// Per profile; an empty emoji is a removed reaction.
    #[serde(default)]
    reactions: std::collections::BTreeMap<String, ReactionView>,
}

#[derive(Serialize, Deserialize)]
struct ReactionView {
    emoji: String,
    at: u64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl HistoryView {
    fn into_entry(self) -> Result<HistoryEntry, JsError> {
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
        entry.validate().map_err(err)?;
        Ok(entry)
    }

    fn from_entry(e: HistoryEntry) -> Self {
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

#[derive(Serialize)]
struct RequestView {
    profile: String,
    /// The direct conversation's ID.
    conversation: String,
    name: Option<String>,
    bio: Option<String>,
    avatar: Option<String>,
    at: u64,
}

#[derive(Serialize)]
struct RelayView {
    origin: String,
    /// This profile's mailbox ID there (base64url).
    mailbox: String,
    ready: bool,
    /// Deleted for inactivity (§2.5): the profile can no longer be reached.
    gone: bool,
    /// Milliseconds the mailbox may go unused, and when it was last used,
    /// as the relay last said (§2.5); absent until asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    inactive_after: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_at: Option<u64>,
}

#[derive(Serialize)]
struct PeerView {
    profile: String,
    /// The direct conversation's ID.
    conversation: String,
    name: Option<String>,
    bio: Option<String>,
    /// JPEG or WebP bytes (base64url).
    avatar: Option<String>,
    blocked: bool,
    /// Removed by the user (§5.2): show nowhere.
    removed: bool,
    /// Its mailbox was deleted for inactivity (§2.5): a deleted account.
    gone: bool,
    /// The handshake has not finished; messages cannot be sent yet.
    pending: bool,
    /// Where the peer receives: relay origin and mailbox ID (base64url).
    relay: Option<String>,
    mailbox: Option<String>,
}

#[derive(Serialize)]
struct GroupView {
    id: String,
    name: Option<String>,
    owner: String,
    members: Vec<String>,
    /// Its picture, base64url (§5.3).
    avatar: Option<String>,
    /// `pending`, `joined`, or `left`.
    status: GroupStatus,
    /// Its current state lists this profile, so it may join.
    listed: bool,
}

#[wasm_bindgen]
pub struct Client {
    core: Core,
}

#[wasm_bindgen]
impl Client {
    /// A new profile with a fresh seed.
    pub fn create() -> Client {
        let mut seed = [0u8; 16];
        seed.copy_from_slice(&random()[..16]);
        Client { core: Core::create(seed) }
    }

    /// Restores a profile on a new device (§1.2).
    pub fn recover(phrase: &str, origin: &str) -> Result<Client, JsError> {
        let seed = parse_recovery_phrase(phrase.trim()).map_err(err)?;
        Ok(Client { core: Core::recover(seed, origin).map_err(err)? })
    }

    pub fn load(state: &[u8]) -> Result<Client, JsError> {
        Ok(Client { core: Core::load(state).map_err(err)? })
    }

    pub fn save(&self) -> Vec<u8> {
        self.core.save()
    }

    pub fn recovery_phrase(&self) -> String {
        self.core.recovery_phrase()
    }

    /// The current state as JSON (`StateView`).
    pub fn state(&self) -> String {
        let s = self.core.state();
        let me = self.core.profile_key();
        let key = |k: &ProfileKey| b64::encode(k);
        json(&StateView {
            profile: key(&me),
            name: s.me.name.clone(),
            bio: s.me.bio.clone(),
            avatar: s.me.avatar.as_ref().map(|a| b64::encode(a)),
            settings: self.core.settings().into_iter().filter_map(|(k, v)| Some((k.into_text().ok()?, v.into_text().ok()?))).collect(),
            relay: s.relay.as_ref().map(|r| RelayView {
                origin: r.origin.clone(),
                mailbox: key(&RelayCredentials::derive(&s.seed, &r.origin).expect("stored origins are valid").mailbox_id),
                ready: r.ready,
                gone: s.mailbox_gone,
                inactive_after: s.expiry.as_ref().map(|e| e.inactive_after),
                active_at: s.expiry.as_ref().map(|e| e.active_at),
            }),
            peers: s
                .peers
                .iter()
                .map(|(k, p)| PeerView {
                    profile: key(k),
                    conversation: key(&dm_conversation_id(&me, k)),
                    name: p.name.clone(),
                    bio: p.bio.clone(),
                    avatar: p.avatar.as_ref().map(|a| b64::encode(a)),
                    blocked: p.blocked,
                    removed: p.removed,
                    gone: p.gone,
                    pending: p.send_token.is_none(),
                    relay: p.relay.as_ref().map(|d| d.url.clone()),
                    mailbox: p.relay.as_ref().map(|d| key(&d.mailbox_id)),
                })
                .collect(),
            groups: s
                .groups
                .iter()
                .map(|(id, g)| GroupView {
                    id: key(id),
                    name: g.state.name.clone(),
                    owner: key(&g.state.owner),
                    members: g.state.members.iter().map(|m| key(&m.profile)).collect(),
                    avatar: g.state.avatar.as_ref().map(|a| b64::encode(a)),
                    status: g.status,
                    listed: g.state.member(&me).is_some(),
                })
                .collect(),
            requests: s
                .requests
                .iter()
                .map(|(k, r)| RequestView {
                    profile: key(k),
                    conversation: key(&dm_conversation_id(&me, k)),
                    name: r.hello.name.clone(),
                    bio: r.hello.bio.clone(),
                    avatar: r.hello.avatar.as_ref().map(|a| b64::encode(a)),
                    at: r.at,
                })
                .collect(),
            queued: s.outbox.len(),
            device: s.device.as_ref().map(key),
            devices: s.devices.iter().map(|(id, d)| DeviceView { id: key(id), name: d.name.clone(), removed: d.removed, seen_at: d.seen_at }).collect(),
            history_requests: s
                .history_requests
                .iter()
                .map(|(id, a)| HistoryAskView { id: key(id), from: key(&a.from), since: a.since, at: a.at, accepted: a.accepted })
                .collect(),
        })
    }

    /// Effects since the last call, as a JSON array (`EffectView`).
    pub fn take_effects(&mut self) -> String {
        let views: Vec<EffectView> = self
            .core
            .take_effects()
            .into_iter()
            .map(|e| match e {
                Effect::Message(m) => EffectView::Message {
                    conversation: b64::encode(&m.conversation),
                    sender: b64::encode(&m.sender),
                    message_id: b64::encode(&m.message_id),
                    created_at: m.created_at,
                    text: m.text.text,
                    reply_to: m.text.reply_to.map(|r| b64::encode(&r)),
                    file: m.text.file.map(FileView::from),
                    forwarded: m.text.forwarded,
                    location: m.text.location.map(LocationView::from),
                    gif: m.text.gif.map(GifView::from),
                    contact: m.text.contact.map(ContactView::from),
                },
                Effect::Change(c) => {
                    let (conversation, sender, target, created_at) =
                        (b64::encode(&c.conversation), b64::encode(&c.sender), b64::encode(&c.target), c.created_at);
                    match c.kind {
                        ChangeKind::React(emoji) => EffectView::Reaction { conversation, sender, target, created_at, emoji },
                        ChangeKind::Edit(text) => EffectView::Edit { conversation, sender, target, created_at, text },
                        ChangeKind::Delete => EffectView::Delete { conversation, sender, target, created_at },
                    }
                }
                Effect::Receipt(r) => EffectView::Receipt {
                    conversation: b64::encode(&r.conversation),
                    sender: b64::encode(&r.sender),
                    target: b64::encode(&r.target),
                    read: r.read,
                    created_at: r.created_at,
                },
                Effect::InviteReady(inv) => EffectView::InviteReady { invite: b64::encode(&inv) },
                Effect::GroupInvite(g) => EffectView::GroupInvite { group: b64::encode(&g) },
                Effect::RequestFailed { request, status } => {
                    EffectView::RequestFailed { contact_request: matches!(request.op, Op::SubmitRequest { .. }), url: request.dest.url, status }
                }
                Effect::ContactRequest(k) => EffectView::ContactRequest { sender: b64::encode(&k) },
                Effect::Presence { sender, online, at } => EffectView::Presence { sender: b64::encode(&sender), online, at },
                Effect::Seen { sender, at } => EffectView::Seen { sender: b64::encode(&sender), at },
                Effect::GroupNotice { conversation, sender, message_id, created_at, changes } => EffectView::GroupNotice {
                    conversation: b64::encode(&conversation),
                    sender: b64::encode(&sender),
                    message_id: b64::encode(&message_id),
                    created_at,
                    changes: changes.into_iter().map(GroupChangeView::from).collect(),
                },
                Effect::Typing { conversation, sender } => EffectView::Typing { conversation: b64::encode(&conversation), sender: b64::encode(&sender) },
                Effect::HistoryRequest { request } => EffectView::HistoryRequest { request: b64::encode(&request) },
                Effect::HistoryAnswer { request, accepted, bytes, files } => {
                    EffectView::HistoryAnswer { request: b64::encode(&request), accepted, bytes, files }
                }
                Effect::History { request, parts } => EffectView::History {
                    request: b64::encode(&request),
                    parts: parts.into_iter().map(|p| PartView { id: b64::encode(&p.id), key: b64::encode(&p.key), url: p.url, size: p.size }).collect(),
                },
            })
            .collect();
        json(&views)
    }

    fn run<T>(&mut self, f: impl FnOnce(&mut Core, &mut Env) -> T) -> T {
        let mut rng = random;
        let mut env = Env { now: js_sys::Date::now() as u64, random: &mut rng };
        f(&mut self.core, &mut env)
    }

    // --- network -------------------------------------------------------------

    /// The requests to send now, as a JSON array; send them in parallel.
    pub fn pending(&self) -> String {
        let reqs = self.core.pending();
        json(&reqs.iter().map(|(id, r)| Request::new(*id, r)).collect::<Vec<_>>())
    }

    /// The result of a `pending()` request. `status` 0 means a network error.
    pub fn on_response(&mut self, id: f64, status: u16, body: &[u8]) {
        let out = outcome(status, body);
        self.run(|c, env| c.on_response(env, id as u64, out));
    }

    /// The mailbox read as JSON (with `id` 0), or `undefined` before the
    /// mailbox exists. `origin` must be passed back to `on_read`.
    /// `device_id`: this device's push ID (base64url) while the user is
    /// there, so no device of this profile is pushed meanwhile (§6).
    pub fn read_request(&self, wait_seconds: u32, device_id: Option<String>) -> Option<String> {
        let device = device_id.and_then(|d| decode32(&d).ok());
        let r = self.core.read_request(wait_seconds as u64, device.as_ref())?;
        Some(json(&Request::new(0, &r)))
    }

    /// A mailbox read for `peek`, as JSON like `read_request`: no waiting,
    /// and not counted as this device reading.
    pub fn peek_request(&self) -> Option<String> {
        let r = self.core.peek_request()?;
        Some(json(&Request::new(0, &r)))
    }

    /// New texts in a `peek_request` response, for notifications, as JSON
    /// `[{ position, conversation, sender, from, group, text, file?, location?, gif?, request? }]`;
    /// `request` marks a contact request (§3.4);
    /// `position` orders them in the mailbox; `group` is absent
    /// for a direct message and `""` for an unnamed group. Changes nothing.
    pub fn peek(&self, body: &[u8]) -> String {
        #[derive(Serialize)]
        struct View {
            position: u64,
            conversation: String,
            sender: String,
            from: Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            group: Option<String>,
            text: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            file: Option<FileView>,
            #[serde(skip_serializing_if = "Option::is_none")]
            location: Option<LocationView>,
            #[serde(skip_serializing_if = "Option::is_none")]
            gif: Option<GifView>,
            #[serde(skip_serializing_if = "std::ops::Not::not")]
            request: bool,
        }
        let views: Vec<View> = self
            .core
            .peek(body)
            .into_iter()
            .map(|p| View {
                position: p.position,
                conversation: b64::encode(&p.conversation),
                sender: b64::encode(&p.sender),
                from: p.from,
                group: p.group.map(Option::unwrap_or_default),
                text: p.text,
                file: p.file.map(FileView::from),
                location: p.location.map(LocationView::from),
                gif: p.gif.map(GifView::from),
                request: p.request,
            })
            .collect();
        json(&views)
    }

    /// The relay origin `read_request` goes to.
    pub fn origin(&self) -> Option<String> {
        self.core.state().relay.as_ref().map(|r| r.origin.clone())
    }

    pub fn on_read(&mut self, origin: &str, status: u16, body: &[u8]) {
        let out = outcome(status, body);
        self.run(|c, env| c.on_read(env, origin, out));
    }

    // --- actions -------------------------------------------------------------

    /// Takes a provisioning record or an invitation. For an invitation,
    /// returns the inviter's key: accept it once the relay is ready. Moves
    /// the relay if one is already set.
    pub fn provision(&mut self, record: &str) -> Result<Option<String>, JsError> {
        let rec = decode(record)?;
        self.run(|c, env| c.provision(env, &rec)).map(|k| k.map(|k| b64::encode(&k))).map_err(err)
    }

    /// Sets name, bio, and avatar (JPEG or WebP, at most 16 KiB); absent
    /// ones are cleared.
    pub fn set_profile(&mut self, name: Option<String>, bio: Option<String>, avatar: Option<Vec<u8>>) -> Result<(), JsError> {
        self.run(|c, env| c.set_profile(env, name, bio, avatar)).map_err(err)
    }

    /// Sets a text setting for the user's own devices, or removes it with
    /// `null` (§5.2).
    pub fn set_setting(&mut self, key: &str, value: Option<String>) -> Result<(), JsError> {
        let v = value.map(qxp_protocol::cbor::Value::Text);
        self.run(|c, env| c.set_setting(env, key, v)).map_err(err)
    }

    /// The invitation arrives as an `invite_ready` effect once registered.
    pub fn create_invite(&mut self) -> Result<(), JsError> {
        self.run(|c, env| c.create_invite(env)).map(|_| ()).map_err(err)
    }

    /// Returns the inviter's profile key.
    pub fn accept_invite(&mut self, invite: &str) -> Result<String, JsError> {
        let inv = decode(invite)?;
        self.run(|c, env| c.accept_invite(env, &inv)).map(|k| b64::encode(&k)).map_err(err)
    }

    /// Asks the relay for the mailbox's inactivity period (§2.5).
    pub fn fetch_expiry(&mut self) -> Result<(), JsError> {
        self.run(|c, _| c.fetch_expiry()).map_err(err)
    }

    /// Sets, in milliseconds, how long the mailbox may go unused (§2.5).
    pub fn set_expiry(&mut self, inactive_after: u64) -> Result<(), JsError> {
        self.run(|c, _| c.set_expiry(inactive_after)).map_err(err)
    }

    /// Gives this device its ID once, and `name` if it has none (§5.2).
    pub fn start_device(&mut self, name: &str) {
        self.run(|c, env| c.start_device(env, name));
    }

    pub fn rename_device(&mut self, id: &str, name: &str) -> Result<(), JsError> {
        let id = decode32(id)?;
        self.run(|c, env| c.rename_device(env, &id, name)).map_err(err)
    }

    /// Removes a lost device from the list (§5.2).
    pub fn remove_device(&mut self, id: &str) -> Result<(), JsError> {
        let id = decode32(id)?;
        self.run(|c, env| c.remove_device(env, &id)).map_err(err)
    }

    /// Asks device `to` for its messages from `since` on (§5.5). Returns
    /// the request's ID.
    pub fn request_history(&mut self, to: &str, since: f64) -> Result<String, JsError> {
        let to = decode32(to)?;
        self.run(|c, env| c.request_history(env, &to, since as u64)).map(|id| b64::encode(&id)).map_err(err)
    }

    /// The user's answer to a history request to this device (§5.5).
    pub fn answer_history(&mut self, request: &str, accepted: bool, bytes: f64, files: f64) -> Result<(), JsError> {
        let request = decode32(request)?;
        self.run(|c, env| c.answer_history(env, &request, accepted, bytes as u64, files as u64)).map_err(err)
    }

    /// Sends the uploaded history parts (JSON array of `PartView`).
    pub fn send_history(&mut self, request: &str, parts: &str) -> Result<(), JsError> {
        let request = decode32(request)?;
        let views: Vec<PartView> = serde_json::from_str(parts).map_err(err)?;
        let parts = views
            .into_iter()
            .map(|p| Ok(HistoryPart { id: decode32(&p.id)?, key: decode32(&p.key)?, url: p.url, size: p.size }))
            .collect::<Result<Vec<_>, JsError>>()?;
        self.run(|c, env| c.send_history(env, &request, parts)).map_err(err)
    }

    /// Removes a peer on all of this profile's devices (§5.2).
    pub fn remove_peer(&mut self, peer: &str) -> Result<(), JsError> {
        let k = decode32(peer)?;
        self.run(|c, env| c.remove_peer(env, &k)).map_err(err)
    }

    pub fn set_blocked(&mut self, peer: &str, blocked: bool) -> Result<(), JsError> {
        let k = decode32(peer)?;
        self.run(|c, env| c.set_blocked(env, &k, blocked)).map_err(err)
    }

    /// Sends text to a direct conversation or a joined group. Returns the
    /// message ID; the message itself arrives as a `message` effect.
    pub fn send_text(&mut self, conversation: &str, text: String, reply_to: Option<String>, forwarded: bool) -> Result<String, JsError> {
        let conv: Id = decode32(conversation)?;
        let reply_to = reply_to.as_deref().map(decode32).transpose()?;
        self.run(|c, env| c.send_text(env, conv, TextBody { file: None, text, reply_to, forwarded, location: None, gif: None, contact: None }))
            .map(|id| b64::encode(&id))
            .map_err(err)
    }

    /// The upload of a sealed blob (`seal_blob`) to this profile's relay, as
    /// JSON `{ method, url, authorization, origin }`. Send the ciphertext as
    /// the body, as `application/octet-stream`; name `origin` as the file's
    /// `url` (§2.4).
    pub fn blob_upload(&self, id: &str) -> Result<String, JsError> {
        #[derive(Serialize)]
        struct Upload<'a> {
            method: &'a str,
            url: &'a str,
            authorization: &'a str,
            origin: &'a str,
        }
        let (origin, r) = self.core.blob_upload(&decode32(id)?).map_err(err)?;
        Ok(json(&Upload { method: r.method, url: &r.url, authorization: &r.authorization, origin: &origin }))
    }

    /// Sends an uploaded file, `file` as JSON like a message effect's
    /// `file`, with `text` as its caption. Returns the message ID.
    pub fn send_file(&mut self, conversation: &str, text: String, reply_to: Option<String>, file: &str, forwarded: bool) -> Result<String, JsError> {
        let conv: Id = decode32(conversation)?;
        let reply_to = reply_to.as_deref().map(decode32).transpose()?;
        let file: FileView = serde_json::from_str(file).map_err(err)?;
        let body = TextBody { file: Some(file.into_ref()?), text, reply_to, forwarded, location: None, gif: None, contact: None };
        self.run(|c, env| c.send_text(env, conv, body)).map(|id| b64::encode(&id)).map_err(err)
    }

    /// Tells every contact this device came to the foreground or left it.
    pub fn presence(&mut self, online: bool) -> Result<(), JsError> {
        self.run(|c, env| c.presence(env, online)).map_err(err)
    }

    /// Tells the conversation's other members this profile is typing.
    pub fn typing(&mut self, conversation: &str) -> Result<(), JsError> {
        let conv: Id = decode32(conversation)?;
        self.run(|c, env| c.typing(env, conv)).map_err(err)
    }

    /// Sends a place, `lat` and `lon` in degrees and `accuracy` in meters,
    /// with `text` as its caption (§5.4). Returns the message ID.
    #[allow(clippy::too_many_arguments)]
    pub fn send_location(
        &mut self,
        conversation: &str,
        text: String,
        reply_to: Option<String>,
        lat: f64,
        lon: f64,
        accuracy: Option<u32>,
        forwarded: bool,
    ) -> Result<String, JsError> {
        let conv: Id = decode32(conversation)?;
        let reply_to = reply_to.as_deref().map(decode32).transpose()?;
        let location = Location::from_degrees(lat, lon, accuracy.map(u64::from));
        let body = TextBody { file: None, text, reply_to, forwarded, location: Some(location), gif: None, contact: None };
        self.run(|c, env| c.send_text(env, conv, body)).map(|id| b64::encode(&id)).map_err(err)
    }

    /// Sends a GIPHY animation by its ID, `width` and `height` in pixels
    /// as hints, with `text` as its caption (§5.4). Returns the message ID.
    #[allow(clippy::too_many_arguments)]
    pub fn send_gif(
        &mut self,
        conversation: &str,
        text: String,
        reply_to: Option<String>,
        id: String,
        width: Option<u32>,
        height: Option<u32>,
        forwarded: bool,
    ) -> Result<String, JsError> {
        let conv: Id = decode32(conversation)?;
        let reply_to = reply_to.as_deref().map(decode32).transpose()?;
        let gif = Gif { id, width: width.map(u64::from), height: height.map(u64::from) };
        let body = TextBody { file: None, text, reply_to, forwarded, location: None, gif: Some(gif), contact: None };
        self.run(|c, env| c.send_text(env, conv, body)).map(|id| b64::encode(&id)).map_err(err)
    }

    /// Sends a contact card (§5.4) of `profile`, which receives at `origin`
    /// and `mailbox`, with `text` as its caption.
    #[allow(clippy::too_many_arguments)]
    pub fn send_contact(
        &mut self,
        conversation: &str,
        profile: &str,
        origin: String,
        mailbox: &str,
        name: Option<String>,
        text: String,
        reply_to: Option<String>,
        forwarded: bool,
    ) -> Result<String, JsError> {
        let conv: Id = decode32(conversation)?;
        let reply_to = reply_to.as_deref().map(decode32).transpose()?;
        let contact = Some(contact(profile, origin, mailbox, name)?);
        let body = TextBody { file: None, text, reply_to, forwarded, location: None, gif: None, contact };
        self.run(|c, env| c.send_text(env, conv, body)).map(|id| b64::encode(&id)).map_err(err)
    }

    /// Sends a contact request (§3.4) to the profile on a contact card;
    /// returns its key.
    pub fn send_request(&mut self, profile: &str, origin: String, mailbox: &str, name: Option<String>) -> Result<String, JsError> {
        let c = contact(profile, origin, mailbox, name)?;
        self.run(|core, env| core.send_request(env, &c)).map(|k| b64::encode(&k)).map_err(err)
    }

    /// Sends a contact request (§3.4) to a fellow member of a group.
    pub fn request_member(&mut self, profile: &str) -> Result<(), JsError> {
        let k = decode32(profile)?;
        self.run(|core, env| {
            let card = core.member_card(&k)?;
            core.send_request(env, &card).map(|_| ())
        })
        .map_err(err)
    }

    /// Accepts or declines a waiting contact request (§3.4).
    pub fn answer_request(&mut self, profile: &str, accept: bool) -> Result<(), JsError> {
        let k = decode32(profile)?;
        self.run(|c, env| if accept { c.accept_request(env, &k) } else { c.decline_request(&k) }).map_err(err)
    }

    /// Reacts to a message; an empty `emoji` removes the reaction.
    pub fn react(&mut self, conversation: &str, target: &str, emoji: String) -> Result<(), JsError> {
        let (conv, target): (Id, Id) = (decode32(conversation)?, decode32(target)?);
        self.run(|c, env| c.react(env, conv, target, emoji)).map_err(err)
    }

    /// Tells `author` this profile has their messages up to `target`, and
    /// has read them when `read`.
    pub fn receipt(&mut self, conversation: &str, author: &str, target: &str, read: bool) -> Result<(), JsError> {
        let (conv, author, target): (Id, ProfileKey, Id) = (decode32(conversation)?, decode32(author)?, decode32(target)?);
        self.run(|c, env| c.receipt(env, conv, author, target, read)).map_err(err)
    }

    /// Registers this device for pushes at `endpoint` (a Web Push
    /// subscription's), or with none, stops them. `device_id`: base64url of
    /// 32 random bytes, kept per device.
    pub fn set_push(&mut self, device_id: &str, endpoint: Option<String>) -> Result<(), JsError> {
        let id = decode32(device_id)?;
        self.core.set_push(id, endpoint).map_err(err)
    }

    /// Replaces the text of one of this profile's messages.
    pub fn edit(&mut self, conversation: &str, target: &str, text: String) -> Result<(), JsError> {
        let (conv, target): (Id, Id) = (decode32(conversation)?, decode32(target)?);
        self.run(|c, env| c.edit(env, conv, target, text)).map_err(err)
    }

    /// Deletes one of this profile's messages for everyone.
    pub fn delete(&mut self, conversation: &str, target: &str) -> Result<(), JsError> {
        let (conv, target): (Id, Id) = (decode32(conversation)?, decode32(target)?);
        self.run(|c, env| c.delete(env, conv, target)).map_err(err)
    }

    pub fn create_group(&mut self, name: Option<String>, members: Vec<String>) -> Result<String, JsError> {
        let keys = members.iter().map(|m| decode32(m)).collect::<Result<Vec<_>, _>>()?;
        self.run(|c, env| c.create_group(env, name, &keys)).map(|g| b64::encode(&g)).map_err(err)
    }

    pub fn set_group_members(&mut self, group: &str, members: Vec<String>) -> Result<(), JsError> {
        let gid = decode32(group)?;
        let keys = members.iter().map(|m| decode32(m)).collect::<Result<Vec<_>, _>>()?;
        self.run(|c, env| c.set_group_members(env, &gid, &keys)).map_err(err)
    }

    /// Owner: sets or removes the group's picture (§5.3).
    pub fn set_group_avatar(&mut self, group: &str, avatar: Option<Vec<u8>>) -> Result<(), JsError> {
        let gid = decode32(group)?;
        self.run(|c, env| c.set_group_avatar(env, &gid, avatar)).map_err(err)
    }

    pub fn join_group(&mut self, group: &str) -> Result<(), JsError> {
        let gid = decode32(group)?;
        self.run(|c, env| c.join_group(env, &gid)).map_err(err)
    }

    pub fn leave_group(&mut self, group: &str) -> Result<(), JsError> {
        let gid = decode32(group)?;
        self.run(|c, env| c.leave_group(env, &gid)).map_err(err)
    }
}

fn outcome(status: u16, body: &[u8]) -> Outcome {
    if status == 0 { Outcome::Retry } else { Outcome::from_status(status, body.to_vec()) }
}

/// The relay's VAPID key from a `GET /v0/push-key` response (§6), as
/// base64url for `PushManager.subscribe`.
#[wasm_bindgen]
pub fn push_key(body: &[u8]) -> Result<String, JsError> {
    let k: qxp_protocol::types::PushKey = qxp_protocol::cbor::from_slice(body, 1024).map_err(err)?;
    Ok(b64::encode(&k.key))
}

/// A file sealed for upload (§2.4).
#[wasm_bindgen]
pub struct SealedBlob {
    id: String,
    key: String,
    ciphertext: Vec<u8>,
}

#[wasm_bindgen]
impl SealedBlob {
    /// `blob_id`, base64url.
    #[wasm_bindgen(getter)]
    pub fn id(&self) -> String {
        self.id.clone()
    }

    /// `blob_key`, base64url.
    #[wasm_bindgen(getter)]
    pub fn key(&self) -> String {
        self.key.clone()
    }

    /// Moves the ciphertext out; a second call returns nothing.
    pub fn take_ciphertext(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.ciphertext)
    }
}

/// Encrypts a file under a new random key, or under its own `key` again
/// (base64url) to upload it again (§2.4).
#[wasm_bindgen]
pub fn seal_blob(plaintext: &[u8], key: Option<String>) -> Result<SealedBlob, JsError> {
    let key = key.as_deref().map(decode32).transpose()?.unwrap_or_else(random);
    let (id, ciphertext) = blob::seal(plaintext, &key).map_err(err)?;
    Ok(SealedBlob { id: b64::encode(&id), key: b64::encode(&key), ciphertext })
}

/// Decrypts a fetched blob of a file with `size` bytes (§2.4); fails if it
/// was altered or is not that file's.
#[wasm_bindgen]
pub fn open_blob(ciphertext: &[u8], key: &str, size: f64) -> Result<Vec<u8>, JsError> {
    blob::open(ciphertext, &decode32(key)?, size as u64).map_err(err)
}

/// History part plaintexts (§5.5) for stored messages (a JSON array of
/// `HistoryView`), each at most `max` bytes. Fails on an invalid message.
#[wasm_bindgen]
pub fn history_pack(messages: &str, max: usize) -> Result<js_sys::Array, JsError> {
    let views: Vec<HistoryView> = serde_json::from_str(messages).map_err(err)?;
    let entries = views.into_iter().map(HistoryView::into_entry).collect::<Result<Vec<_>, _>>()?;
    let out = js_sys::Array::new();
    for part in qxp_client_core::pack_history(entries, max).map_err(err)? {
        out.push(&js_sys::Uint8Array::from(&part[..]));
    }
    Ok(out)
}

/// Whether conversation `id` is in a per-chat setting's list `text` and in
/// force at `now` (qxp_client_core::settings).
#[wasm_bindgen]
pub fn chat_listed(text: &str, id: &str, now: f64) -> bool {
    qxp_client_core::settings::is_listed(text, id, now as u64)
}

/// The per-chat list `text` with `id` listed with `value` ('' for none), or
/// unlisted (undefined); undefined if it is then empty.
#[wasm_bindgen]
pub fn chat_list_set(text: &str, id: &str, value: Option<String>, now: f64) -> Option<String> {
    qxp_client_core::settings::set_listed(text, id, value.as_deref(), now as u64)
}

/// The messages in a history part's plaintext (§5.5), as a JSON array of
/// `HistoryView`; fails if it is not valid.
#[wasm_bindgen]
pub fn history_unpack(plaintext: &[u8]) -> Result<String, JsError> {
    let f = HistoryFile::decode(plaintext).map_err(err)?;
    Ok(json(&f.messages.into_iter().map(HistoryView::from_entry).collect::<Vec<_>>()))
}

/// Encrypts the saved core state under `key`, the desktop app's key from
/// the system keyring: a random 12-byte nonce, then the ciphertext. Local
/// only; nothing sent uses it.
#[wasm_bindgen]
pub fn seal_state(key: &[u8], state: &[u8]) -> Result<Vec<u8>, JsError> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    let key: [u8; 32] = key.try_into().map_err(|_| JsError::new("not a 32-byte key"))?;
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).expect("crypto.getRandomValues");
    let ct = chacha20poly1305::ChaCha20Poly1305::new(&key.into()).encrypt(&nonce.into(), Payload { msg: state, aad: STATE_AAD }).map_err(err)?;
    Ok([&nonce[..], &ct].concat())
}

/// Decrypts what `seal_state` made; fails under another key or if altered.
#[wasm_bindgen]
pub fn open_state(key: &[u8], sealed: &[u8]) -> Result<Vec<u8>, JsError> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    let key: [u8; 32] = key.try_into().map_err(|_| JsError::new("not a 32-byte key"))?;
    let (nonce, ct) = sealed.split_at_checked(12).ok_or_else(|| JsError::new("sealed state too short"))?;
    let nonce: [u8; 12] = nonce.try_into().expect("12 bytes");
    chacha20poly1305::ChaCha20Poly1305::new(&key.into())
        .decrypt(&nonce.into(), Payload { msg: ct, aad: STATE_AAD })
        .map_err(|_| JsError::new("the saved state does not open with this key"))
}

/// Binds a sealed state to its use.
const STATE_AAD: &[u8] = b"qxp saved state v1";

/// Where to fetch a file's blob: `{url}/v0/blobs/{id}`, no capability.
#[wasm_bindgen]
pub fn blob_url(origin: &str, id: &str) -> String {
    format!("{origin}/v0/blobs/{id}")
}

/// Where to fetch a GIPHY animation by its ID (§5.4); an error for an ID
/// a text body would not accept.
#[wasm_bindgen]
pub fn gif_url(id: String) -> Result<String, JsError> {
    let g = Gif { id, width: None, height: None };
    g.validate().map_err(err)?;
    Ok(g.url())
}

/// The bounds (§0.2) the app checks before calling the core, as JSON:
/// `text`, `avatar`, `thumb`, and `file` (a blob's plaintext), in bytes.
#[wasm_bindgen]
pub fn bounds() -> String {
    use qxp_protocol::bounds as b;
    format!(r#"{{"text":{},"avatar":{},"thumb":{},"file":{},"file_name":{}}}"#, b::TEXT, b::AVATAR, b::THUMB, blob::MAX_PLAINTEXT, b::FILE_NAME)
}

/// Decodes unpadded base64url.
#[wasm_bindgen]
pub fn b64_decode(s: &str) -> Result<Vec<u8>, JsError> {
    decode(s)
}

/// Encodes as unpadded base64url.
#[wasm_bindgen]
pub fn b64_encode(bytes: &[u8]) -> String {
    b64::encode(bytes)
}

/// Whether a request that ended with `status` (0: no answer) stays queued
/// to be sent again later (§2), so the adapter waits before retrying.
#[wasm_bindgen]
pub fn retryable(status: u16) -> bool {
    outcome(status, &[]) == Outcome::Retry
}
