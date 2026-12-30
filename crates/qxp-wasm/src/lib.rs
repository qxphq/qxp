//! WASM bindings for the web client: `qxp-client-core` behind a narrow API.
//!
//! IDs, keys, invitations, and records cross the boundary as unpadded
//! base64url strings; views and effects as JSON strings. Time and randomness
//! come from the JS environment (`Date.now`, `crypto.getRandomValues`). The
//! adapter stores `save()` and the effects from `take_effects()` in one
//! transaction after every call that changes state.
//!
//! Exceptions, each for size: the saved state and its seal, response and
//! read bodies, blobs, avatars, history parts, backup records and push keys
//! cross as raw bytes (`Uint8Array`); request IDs and file sizes as `f64`;
//! large integers (`set_expiry`'s durations) as BigInt; small counts and
//! statuses as numbers; coordinates as `f64`. The saved state's local format
//! and its ChaCha20Poly1305 dependency live here.
//!
//! JSON field names stay `snake_case` on both sides. The views have JSDoc
//! twins that `tsc` cannot check against them, as JSON arrives untyped:
//! `StateView` and its parts in `web/src/engine.js` (`State`, `Peer`,
//! `Group`, `ContactRequest`); the body views in `web/src/store.js`:
//! `HistoryView` is a stored `Message`, `FileView` a `FileRef`, `GifView` a
//! `Gif`, and `ContactView` a `Card` (note `qxp_protocol::types::FileRef`
//! and the JS `FileRef` are different types that share a name);
//! `EngineEvent` and `Change` in `engine.js`, `GroupChange` in `store.js`,
//! `Preview` in `web/sw.js`; other exports are called from `model.js`,
//! `store.js`, `main.js`, `blob-worker.js` and `sw.js`. Change both sides
//! together.

use qxp_client_core::net::{HttpRequest, Outcome};
use qxp_client_core::state::Id;
use qxp_client_core::views::{AvatarView, ContactView, FileView, GifView, HistoryView, LocationView, contact};
use qxp_client_core::{ChangeKind, Core, Effect, Env, GroupChange};
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::{ProfileKey, parse_recovery_phrase};
use qxp_protocol::types::{Gif, GroupStatus, HistoryFile, HistoryPart, InviteResponse, Location, ProvisioningRecord, TextBody};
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

/// A relay body as one short line for a notice.
fn short_body(body: &[u8]) -> String {
    String::from_utf8_lossy(body).trim().chars().take(200).collect()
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
        Request { id, method: r.method, url: &r.url, authorization: r.authorization.as_deref().unwrap_or(""), body: r.body.as_deref().map(b64::encode) }
    }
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
    ReadFailed {
        status: u16,
        body: String,
    },
    RequestFailed {
        url: String,
        status: u16,
        /// The relay's answer body, if any (usually empty, §2).
        body: String,
        /// What the refused request belonged to: `mailbox`, `invitation`,
        /// `contact_request`, `group`, or `peer`.
        kind: &'static str,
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
    /// The largest blob it accepts, in ciphertext bytes (§2.1); 0 until it
    /// answered.
    max_blob: u64,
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
    /// Whether a direct event can be sent now (§5.1).
    can_send: bool,
    /// Whether this profile may list them in a group state (§5.3).
    can_add: bool,
    /// Where the peer receives: relay origin and mailbox ID (base64url).
    relay: Option<String>,
    mailbox: Option<String>,
}

#[derive(Serialize)]
struct GroupView {
    /// The group's derived conversation's ID (not the state's random `group_id`).
    id: String,
    name: Option<String>,
    owner: String,
    members: Vec<String>,
    /// Its picture's blob descriptor (§5.3).
    avatar: Option<AvatarView>,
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
        let seed: [u8; 16] = random()[..16].try_into().expect("16 bytes");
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

    /// Whether this profile has no confirmed mailbox here (§1.2).
    pub fn unregistered(&self) -> bool {
        self.core.unregistered()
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
                mailbox: self.core.own_destination().map(|d| key(&d.mailbox_id)).unwrap_or_default(),
                ready: r.ready,
                gone: s.mailbox_gone,
                max_blob: r.max_blob,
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
                    can_send: self.core.can_send(k),
                    can_add: self.core.can_add(k),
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
                    avatar: g.state.avatar.clone().map(AvatarView::from),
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
                // Relay bodies reach the UI as a short line, not a page: the
                // core hands over the whole body, the wrapper trims it.
                Effect::ReadFailed { status, body } => EffectView::ReadFailed { status, body: short_body(&body) },
                Effect::RequestFailed { request, status, body, kind } => {
                    EffectView::RequestFailed { kind: kind.as_str(), url: request.dest.url, status, body: short_body(&body) }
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

    /// Moves this profile to another relay from a provisioning record or an
    /// invitation (§3.3). Fails if this device has no own profile data yet.
    pub fn move_relay(&mut self, record: &str) -> Result<Option<String>, JsError> {
        let rec = decode(record)?;
        self.run(|c, env| c.move_relay(env, &rec)).map(|k| k.map(|k| b64::encode(&k))).map_err(err)
    }

    /// Sets name, bio, and avatar (JPEG or WebP, at most 49152 bytes (§0.2)); absent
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
        Ok(json(&Upload { method: r.method, url: &r.url, authorization: r.authorization.as_deref().unwrap_or(""), origin: &origin }))
    }

    /// Sends an uploaded file, `file` as JSON like a message effect's
    /// `file`, with `text` as its caption. Returns the message ID.
    pub fn send_file(&mut self, conversation: &str, text: String, reply_to: Option<String>, file: &str, forwarded: bool) -> Result<String, JsError> {
        let conv: Id = decode32(conversation)?;
        let reply_to = reply_to.as_deref().map(decode32).transpose()?;
        let file: FileView = serde_json::from_str(file).map_err(err)?;
        let body = TextBody { file: Some(file.into_ref().map_err(err)?), text, reply_to, forwarded, location: None, gif: None, contact: None };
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
        let contact = Some(contact(profile, origin, mailbox, name).map_err(err)?);
        let body = TextBody { file: None, text, reply_to, forwarded, location: None, gif: None, contact };
        self.run(|c, env| c.send_text(env, conv, body)).map(|id| b64::encode(&id)).map_err(err)
    }

    /// Sends a contact request (§3.4) to the profile on a contact card;
    /// returns its key.
    pub fn send_request(&mut self, profile: &str, origin: String, mailbox: &str, name: Option<String>) -> Result<String, JsError> {
        let c = contact(profile, origin, mailbox, name).map_err(err)?;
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

    /// Owner: renames the group (§5.3); `name` absent clears the name.
    pub fn set_group_name(&mut self, group: &str, name: Option<String>) -> Result<(), JsError> {
        let gid = decode32(group)?;
        self.run(|c, env| c.set_group_name(env, &gid, name)).map_err(err)
    }

    /// Owner: sets or removes the group's picture (§5.3); `avatar` is JSON
    /// like the state's group `avatar` (the blob is already uploaded).
    pub fn set_group_avatar(&mut self, group: &str, avatar: Option<String>) -> Result<(), JsError> {
        let gid = decode32(group)?;
        let avatar = avatar.as_deref().map(|a| serde_json::from_str::<AvatarView>(a).map_err(err).and_then(|v| v.into_ref().map_err(err))).transpose()?;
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

/// The provisioning record for a relay's open invite: the body of a
/// `POST /v0/invites` answer (§2.1) and the relay's origin, as base64url for
/// the provision screen.
#[wasm_bindgen]
pub fn invite_record(body: &[u8], origin: &str) -> Result<String, JsError> {
    invite_record_of(body, origin).map_err(|e| JsError::new(&e))
}

/// `invite_record`'s work, without the wasm boundary.
fn invite_record_of(body: &[u8], origin: &str) -> Result<String, String> {
    let invite: InviteResponse = qxp_protocol::cbor::from_slice(body, 1024).map_err(|e| format!("{e:?}"))?;
    if !qxp_protocol::origin::is_valid_origin(origin) {
        return Err("the relay's address is not a valid origin".into());
    }
    Ok(b64::encode(&qxp_protocol::cbor::to_vec(&ProvisioningRecord::new(origin.to_owned(), invite.invite_cap))))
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

/// Checks that plaintext is exactly the file named by `id` and `key` (§2.4).
/// Used when restoring a backup before its bytes are kept locally.
#[wasm_bindgen]
pub fn check_backup_file(id: &str, key: &str, plaintext: &[u8]) -> Result<(), JsError> {
    qxp_client_core::backup::check_file(&decode32(id)?, &decode32(key)?, plaintext).map_err(err)
}

/// History part plaintexts (§5.5) for stored messages (a JSON array of
/// `HistoryView`), with the IDs of files uploaded again, this profile's relay
/// origin, and the largest part plaintext the relay accepts (§2.1). Fails on
/// an invalid message.
#[wasm_bindgen]
pub fn history_pack(messages: &str, uploaded: Vec<String>, origin: &str, max: u32) -> Result<js_sys::Array, JsError> {
    let views: Vec<HistoryView> = serde_json::from_str(messages).map_err(err)?;
    let entries = views.into_iter().map(HistoryView::into_entry).collect::<Result<Vec<_>, _>>().map_err(err)?;
    let uploaded: std::collections::HashSet<[u8; 32]> = uploaded.iter().map(|id| decode32(id)).collect::<Result<_, _>>()?;
    let out = js_sys::Array::new();
    let max = qxp_client_core::HISTORY_PART.min(max as usize);
    for part in qxp_client_core::pack_history(entries, &uploaded, origin, max).map_err(err)? {
        out.push(&js_sys::Uint8Array::from(&part[..]));
    }
    Ok(out)
}

/// The stored message's fields as JSON, for the web's `Message`.
fn stored_fields(m: &qxp_client_core::messages::StoredMessage) -> String {
    let mut out = serde_json::Map::new();
    out.insert("text".into(), m.text.text.clone().into());
    if let Some(r) = m.text.reply_to {
        out.insert("reply_to".into(), b64::encode(&r).into());
    }
    if m.text.forwarded {
        out.insert("forwarded".into(), true.into());
    }
    if let Some(f) = &m.text.file {
        out.insert("file".into(), serde_json::json!(FileView::from(f.clone())));
    }
    if let Some(l) = &m.text.location {
        out.insert("location".into(), serde_json::json!(LocationView::from(l.clone())));
    }
    if let Some(g) = &m.text.gif {
        out.insert("gif".into(), serde_json::json!(GifView::from(g.clone())));
    }
    if let Some(c) = &m.text.contact {
        out.insert("contact".into(), serde_json::json!(ContactView::from(c.clone())));
    }
    out.insert("edited_at".into(), m.edited_at.into());
    out.insert("deleted".into(), m.deleted.into());
    let reactions: serde_json::Map<String, serde_json::Value> =
        m.reactions.iter().map(|(k, r)| (b64::encode(k), serde_json::json!({ "emoji": r.emoji, "at": r.at }))).collect();
    out.insert("reactions".into(), reactions.into());
    serde_json::to_string(&out).expect("a JSON object serializes")
}

fn stored_from_view(v: &HistoryView) -> Result<qxp_client_core::messages::StoredMessage, JsError> {
    let entry = v.clone().into_entry().map_err(err)?;
    Ok(qxp_client_core::messages::StoredMessage::from_entry(&entry))
}

/// A reaction, edit, or delete (§5.4) applied to a stored message (JSON
/// like a `Message`). Returns the message's fields, or none when the
/// change does not apply.
#[wasm_bindgen]
pub fn message_change(message: &str, change: &str) -> Result<Option<String>, JsError> {
    #[derive(Deserialize)]
    struct C {
        kind: String,
        conversation: String,
        sender: String,
        target: String,
        created_at: u64,
        #[serde(default)]
        emoji: Option<String>,
        #[serde(default)]
        text: Option<String>,
    }
    let view: HistoryView = serde_json::from_str(message).map_err(err)?;
    let c: C = serde_json::from_str(change).map_err(err)?;
    let kind = match c.kind.as_str() {
        "reaction" => qxp_client_core::ChangeKind::React(c.emoji.ok_or_else(|| JsError::new("a reaction needs an emoji"))?),
        "edit" => qxp_client_core::ChangeKind::Edit(c.text.ok_or_else(|| JsError::new("an edit needs text"))?),
        "delete" => qxp_client_core::ChangeKind::Delete,
        _ => return Err(JsError::new("unknown change kind")),
    };
    let ch = qxp_client_core::Change {
        conversation: decode32(&c.conversation)?,
        sender: decode32(&c.sender)?,
        target: decode32(&c.target)?,
        created_at: c.created_at,
        kind,
    };
    let mut m = stored_from_view(&view)?;
    if !qxp_client_core::messages::apply_change(&mut m, &ch) {
        return Ok(None);
    }
    Ok(Some(stored_fields(&m)))
}

/// Another device's history entry (§5.5) merged into a stored message
/// (JSON like a `Message`). Returns the changed fields, or none.
#[wasm_bindgen]
pub fn message_history(message: &str, entry: &str) -> Result<Option<String>, JsError> {
    let view: HistoryView = serde_json::from_str(message).map_err(err)?;
    let e: HistoryView = serde_json::from_str(entry).map_err(err)?;
    let entry = e.into_entry().map_err(err)?;
    let mut m = stored_from_view(&view)?;
    if !qxp_client_core::messages::apply_history(&mut m, &entry) {
        return Ok(None);
    }
    Ok(Some(stored_fields(&m)))
}

/// A file name cut to the `name` bound (§0.2) on a character boundary,
/// keeping a short extension.
#[wasm_bindgen]
pub fn fit_file_name(name: &str) -> String {
    qxp_protocol::types::fit_file_name(name)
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

/// The value `id` is listed with in a per-chat list whose values are data
/// (qxp_client_core::settings), or undefined.
#[wasm_bindgen]
pub fn chat_value(text: &str, id: &str) -> Option<String> {
    qxp_client_core::settings::value_of(text, id)
}

/// The per-chat list `text` with `id` listed with `value`, or unlisted
/// (undefined); undefined if it is then empty.
#[wasm_bindgen]
pub fn chat_value_set(text: &str, id: &str, value: Option<String>) -> Option<String> {
    qxp_client_core::settings::set_value_of(text, id, value.as_deref())
}

/// A backup's `messages.json` (qxp_client_core::backup) for stored messages
/// (a JSON array of `HistoryView`) and chat titles (`[{ id, title }]`).
#[wasm_bindgen]
pub fn backup_json(messages: &str, chats: &str, exported_at: f64) -> Result<String, JsError> {
    let views: Vec<HistoryView> = serde_json::from_str(messages).map_err(err)?;
    let entries = views.into_iter().map(HistoryView::into_entry).collect::<Result<Vec<_>, _>>().map_err(err)?;
    let chats = serde_json::from_str(chats).map_err(err)?;
    Ok(qxp_client_core::backup::messages_json(entries, chats, exported_at as u64))
}

/// The messages of a backup's `messages.json`, checked, as a JSON array of
/// `HistoryView`; fails if it is not a qxp backup.
#[wasm_bindgen]
pub fn backup_read(json_text: &str) -> Result<String, JsError> {
    let entries = qxp_client_core::backup::read_messages(json_text).map_err(err)?;
    Ok(json(&entries.into_iter().map(HistoryView::from_entry).collect::<Vec<_>>()))
}

/// Where a file goes in a decrypted backup.
#[wasm_bindgen]
pub fn backup_file_path(id: &str, name: Option<String>) -> Result<String, JsError> {
    backup_file_path_plain(id, name.as_deref()).map_err(|e| JsError::new(&e))
}

/// `backup_file_path`, as plain Rust for the native tests.
fn backup_file_path_plain(id: &str, name: Option<&str>) -> Result<String, String> {
    let id = b64::decode32(id).ok_or_else(|| "not a base64url 32-byte value".to_string())?;
    Ok(qxp_client_core::backup::file_path(&id, name))
}

/// The blob ID (base64url) of a file in a decrypted backup, from its name.
#[wasm_bindgen]
pub fn backup_file_id(path: &str) -> Option<String> {
    qxp_client_core::backup::file_id(path).map(|id| b64::encode(&id))
}

/// The encrypted backup framing constants for the JS streaming adapter:
/// `{ header, tag, chunk, dataChunk }`, all byte counts.
#[wasm_bindgen]
pub fn backup_format() -> String {
    json(&serde_json::json!({
        "header": qxp_client_core::backup::HEADER_SIZE,
        "tag": qxp_client_core::backup::TAG_SIZE,
        "chunk": qxp_client_core::backup::CHUNK,
        "dataChunk": qxp_client_core::backup::DATA_CHUNK,
    }))
}

/// Shared restore entry policy for the web adapter: messages first, unique
/// files referenced by a live message, matching sizes.
#[wasm_bindgen]
pub struct BackupIndex {
    inner: qxp_client_core::backup::Index,
}

#[wasm_bindgen]
#[allow(clippy::new_without_default)]
impl BackupIndex {
    #[wasm_bindgen(constructor)]
    pub fn new() -> BackupIndex {
        BackupIndex { inner: qxp_client_core::backup::Index::new() }
    }

    /// Checks and registers the messages document; returns its messages JSON.
    pub fn messages(&mut self, json_text: &str) -> Result<String, JsError> {
        let entries = qxp_client_core::backup::read_messages(json_text).map_err(err)?;
        self.inner.messages(&entries).map_err(err)?;
        Ok(json(&entries.into_iter().map(HistoryView::from_entry).collect::<Vec<_>>()))
    }

    /// Registers the next entry: `"messages"` or its blob ID (base64url).
    pub fn entry(&mut self, name: &str, size: f64) -> Result<String, JsError> {
        if !size.is_finite() || size < 0.0 || size.fract() != 0.0 || size > 9_007_199_254_740_991.0 {
            return Err(JsError::new("invalid backup entry size"));
        }
        match self.inner.entry(name, size as u64).map_err(err)? {
            qxp_client_core::backup::EntryRole::Messages => Ok("messages".into()),
            qxp_client_core::backup::EntryRole::File(id) => Ok(b64::encode(&id)),
        }
    }

    pub fn seen(&self, id: &str) -> bool {
        decode32(id).is_ok_and(|id| self.inner.seen(&id))
    }
}

/// Incremental encrypted backup reader. Feed Blob chunks, then take parsed
/// records; `next()` is `undefined` until a record is ready, `null` at the
/// authenticated end, or an entry/data object.
#[wasm_bindgen]
pub struct BackupStream {
    inner: qxp_client_core::backup::StreamReader,
}

#[wasm_bindgen]
impl BackupStream {
    #[wasm_bindgen(constructor)]
    pub fn new(passphrase: &str) -> BackupStream {
        BackupStream { inner: qxp_client_core::backup::StreamReader::new(passphrase) }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Result<(), JsError> {
        self.inner.feed(bytes).map_err(err)
    }

    pub fn finish(&mut self) -> Result<(), JsError> {
        self.inner.finish().map_err(err)
    }

    pub fn take(&mut self) -> Result<JsValue, JsError> {
        use qxp_client_core::backup::Record;
        match self.inner.take() {
            None => Ok(JsValue::UNDEFINED),
            Some(Record::End) => Ok(JsValue::NULL),
            Some(Record::Entry { name, size }) => {
                if size > 9_007_199_254_740_991 {
                    return Err(JsError::new("backup entry is too large"));
                }
                js_sys::JSON::parse(&json(&serde_json::json!({ "name": name, "size": size }))).map_err(|e| JsError::new(&format!("{e:?}")))
            }
            Some(Record::Data(data)) => {
                let out = js_sys::Object::new();
                js_sys::Reflect::set(&out, &"data".into(), &js_sys::Uint8Array::from(&data[..])).map_err(|e| JsError::new(&format!("{e:?}")))?;
                Ok(out.into())
            }
        }
    }
}

/// An encrypted backup writer. Write `header`, then each record returned by
/// `entry`, `data`, and `finish`. Salt and nonce are fresh random bytes from
/// `crypto.getRandomValues`.
#[wasm_bindgen]
pub struct BackupEncoder {
    inner: qxp_client_core::backup::Encoder,
    header: Vec<u8>,
}

#[wasm_bindgen]
impl BackupEncoder {
    #[wasm_bindgen(constructor)]
    pub fn new(passphrase: &str, salt: &[u8], nonce: &[u8]) -> Result<BackupEncoder, JsError> {
        let salt: &[u8; 16] = salt.try_into().map_err(|_| JsError::new("a backup salt is 16 bytes"))?;
        let nonce: &[u8; 12] = nonce.try_into().map_err(|_| JsError::new("a backup nonce is 12 bytes"))?;
        let (inner, header) = qxp_client_core::backup::Encoder::new(passphrase, salt, nonce).map_err(err)?;
        Ok(Self { inner, header: header.to_vec() })
    }

    /// The 64-byte header to write first.
    #[wasm_bindgen(getter)]
    pub fn header(&self) -> Vec<u8> {
        self.header.clone()
    }

    /// Encodes an entry's name and plaintext size. Sizes are safe JS integers.
    pub fn entry(&mut self, name: &str, size: f64) -> Result<Vec<u8>, JsError> {
        if !size.is_finite() || size < 0.0 || size.fract() != 0.0 || size > 9_007_199_254_740_991.0 {
            return Err(JsError::new("invalid backup entry size"));
        }
        self.inner.entry(name, size as u64).map_err(err)
    }

    /// Encodes data bytes, splitting them into records as needed.
    pub fn data(&mut self, data: &[u8]) -> Result<Vec<u8>, JsError> {
        self.inner.data(data).map_err(err)
    }

    /// Encodes the authenticated end record.
    pub fn finish(&mut self) -> Result<Vec<u8>, JsError> {
        self.inner.finish().map_err(err)
    }
}

/// Starts decrypting a backup from its 64-byte header.
#[wasm_bindgen]
pub struct BackupDecoder {
    inner: qxp_client_core::backup::Decoder,
}

#[wasm_bindgen]
impl BackupDecoder {
    #[wasm_bindgen(constructor)]
    pub fn new(header: &[u8], passphrase: &str) -> Result<BackupDecoder, JsError> {
        Ok(Self { inner: qxp_client_core::backup::Decoder::new(header, passphrase).map_err(err)? })
    }

    /// Decodes one complete record. Returns `null` at the authenticated end,
    /// `{ name, size }` for an entry, or `{ data: Uint8Array }` for file data.
    pub fn decode(&mut self, record: &[u8]) -> Result<JsValue, JsError> {
        use qxp_client_core::backup::Record;
        let out = match self.inner.decode(record).map_err(err)? {
            Record::End => JsValue::NULL,
            Record::Entry { name, size } => {
                if size > 9_007_199_254_740_991 {
                    return Err(JsError::new("backup entry is too large"));
                }
                js_sys::JSON::parse(&json(&serde_json::json!({ "name": name, "size": size }))).map_err(|e| JsError::new(&format!("{e:?}")))?
            }
            Record::Data(data) => {
                let out = js_sys::Object::new();
                js_sys::Reflect::set(&out, &"data".into(), &js_sys::Uint8Array::from(&data[..])).map_err(|e| JsError::new(&format!("{e:?}")))?;
                out.into()
            }
        };
        Ok(out)
    }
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
    seal_state_plain(key, state).map_err(|e| JsError::new(&e))
}

/// Decrypts what `seal_state` made; fails under another key or if altered.
#[wasm_bindgen]
pub fn open_state(key: &[u8], sealed: &[u8]) -> Result<Vec<u8>, JsError> {
    open_state_plain(key, sealed).map_err(|e| JsError::new(&e))
}

/// `seal_state`, as plain Rust for the native tests.
fn seal_state_plain(key: &[u8], state: &[u8]) -> Result<Vec<u8>, String> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    let key: [u8; 32] = key.try_into().map_err(|_| "not a 32-byte key".to_string())?;
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).expect("crypto.getRandomValues");
    let ct =
        chacha20poly1305::ChaCha20Poly1305::new(&key.into()).encrypt(&nonce.into(), Payload { msg: state, aad: STATE_AAD }).map_err(|e| format!("{e:?}"))?;
    Ok([&nonce[..], &ct].concat())
}

/// `open_state`, as plain Rust for the native tests.
fn open_state_plain(key: &[u8], sealed: &[u8]) -> Result<Vec<u8>, String> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    let key: [u8; 32] = key.try_into().map_err(|_| "not a 32-byte key".to_string())?;
    let (nonce, ct) = sealed.split_at_checked(12).ok_or_else(|| "sealed state too short".to_string())?;
    let nonce: [u8; 12] = nonce.try_into().expect("12 bytes");
    chacha20poly1305::ChaCha20Poly1305::new(&key.into())
        .decrypt(&nonce.into(), Payload { msg: ct, aad: STATE_AAD })
        .map_err(|_| "the saved state does not open with this key".to_string())
}

/// Binds a sealed state to its use.
const STATE_AAD: &[u8] = b"qxp saved state v1";

/// Where to fetch a file's blob: `{url}/v0/blobs/{id}`, no capability.
#[wasm_bindgen]
pub fn blob_url(origin: &str, id: &str) -> Result<String, JsError> {
    let id = b64::decode32(id).ok_or_else(|| JsError::new("invalid id"))?;
    Ok(format!("{origin}/v0/blobs/{}", b64::encode(&id)))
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
/// `text`, `avatar`, `thumb`, `file` (a blob's plaintext), `read` (a
/// mailbox read's answer), in bytes.
#[wasm_bindgen]
pub fn bounds() -> String {
    use qxp_protocol::bounds as b;
    format!(
        r#"{{"text":{},"avatar":{},"thumb":{},"file":{},"read":{},"file_name":{},"group_members":{}}}"#,
        b::TEXT,
        b::AVATAR,
        b::THUMB,
        blob::MAX_PLAINTEXT,
        b::READ_BODY,
        b::FILE_NAME,
        b::GROUP_MEMBERS
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_round_trips_only_with_its_key() {
        let key = [7u8; 32];
        let state = b"the saved state";
        let sealed = seal_state_plain(&key, state).unwrap();
        assert_ne!(sealed.as_slice(), state);
        assert_eq!(open_state_plain(&key, &sealed).unwrap(), state);
        // Another key, one altered byte, a short buffer: none opens.
        assert!(open_state_plain(&[8u8; 32], &sealed).is_err());
        let mut bent = sealed.clone();
        bent[12] ^= 1;
        assert!(open_state_plain(&key, &bent).is_err());
        assert!(open_state_plain(&key, &sealed[..5]).is_err());
        assert!(seal_state_plain(&[7u8; 31], state).is_err());
    }

    #[test]
    fn backup_paths_round_trip() {
        let id = b64::encode(&[9u8; 32]);
        let path = backup_file_path_plain(&id, Some("photo.jpg")).unwrap();
        assert_eq!(backup_file_id(&path).as_deref(), Some(id.as_str()));
        assert_eq!(backup_file_id("messages.json"), None);
    }

    #[test]
    fn an_open_invite_becomes_a_provisioning_record() {
        let body = qxp_protocol::cbor::to_vec(&InviteResponse { invite_cap: [0x66; 32] });
        let record = invite_record_of(&body, "https://relay.example").unwrap();
        let rec = ProvisioningRecord::decode(&b64::decode(&record).unwrap()).unwrap();
        assert_eq!((rec.origin.as_str(), rec.invite_cap), ("https://relay.example", [0x66; 32]));
        // Only an https origin makes a usable record (SPEC.md §2.1).
        for bad in ["http://relay.example", "https://Relay.example", "https://relay.example/", ""] {
            assert!(invite_record_of(&body, bad).is_err(), "{bad:?}");
        }
        // Not an InviteResponse body: refused, not wrapped.
        assert!(invite_record_of(&[0xff], "https://relay.example").is_err());
    }

    #[test]
    fn retryable_matches_5xx_and_429() {
        for s in [429, 500, 503, 599] {
            assert!(retryable(s), "{s}");
        }
        for s in [200, 400, 404, 410] {
            assert!(!retryable(s), "{s}");
        }
    }
}
