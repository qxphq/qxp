//! qxp client state machine (`ARCHITECTURE.md`). No I/O: the adapter passes
//! in time, randomness, and relay responses, sends the `HttpRequest`s the core
//! queues, and persists `save()` together with the drained effects, in one
//! transaction, after every call. If that save fails, the adapter drops this
//! `Core` and loads the last saved state: saving it later would skip the
//! effects that were lost (web/src/engine.js `#persist`).

pub mod backup;
mod history;
pub mod messages;
pub mod net;
mod recv;
pub mod settings;
pub mod state;
pub mod views;

pub use history::{HISTORY_PART, pack_history};

use net::{Followup, HttpRequest, Op, Outcome, Request};
use qxp_protocol::event::{self, Event, kind};
use qxp_protocol::keys::{ProfileKey, ProfileKeys};
use qxp_protocol::relay::{RelayCredentials, cap_hash, invitation_invite_cap};
use qxp_protocol::types::*;
use qxp_protocol::{bounds, cbor, packet};
use serde::{Deserialize, Serialize};
use state::*;

/// A read response, if it decodes and validates (§2.3).
fn read_response(body: &[u8]) -> Option<ReadResponse> {
    cbor::from_slice::<ReadResponse>(body, bounds::READ_BODY).ok().filter(|r| r.validate().is_ok())
}

/// Inputs every call needs.
pub struct Env<'a> {
    /// Unix milliseconds.
    pub now: u64,
    /// 32 fresh random bytes per call.
    pub random: &'a mut dyn FnMut() -> [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub conversation: Id,
    pub sender: ProfileKey,
    pub message_id: Id,
    pub created_at: u64,
    pub text: TextBody,
}

/// A reaction, edit, or delete of an earlier message (§5.4). The adapter
/// applies it to the stored message: an edit or delete only to `sender`'s
/// own message `target`, and the latest `created_at` per sender wins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub conversation: Id,
    pub sender: ProfileKey,
    pub target: Id,
    pub created_at: u64,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// Empty: the sender's reaction is removed.
    React(String),
    Edit(String),
    Delete,
}

/// A receipt (§5.4): `sender` has `author`'s messages in `conversation` up
/// to `target`, and has read them when `read`. From this profile's other
/// devices, it tells them what this profile has read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub conversation: Id,
    pub sender: ProfileKey,
    pub target: Id,
    pub read: bool,
    /// The receipt's own `created_at`: when it was delivered or read.
    pub created_at: u64,
}

/// What changed between two states of a group (§5.3). Each device works it
/// out for itself; nothing is sent. Stored in a notice row by the adapters
/// that keep notices (as CBOR, local format).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupChange {
    /// The new name, or none.
    Name(Option<String>),
    /// Whether the group has a picture now.
    Avatar(bool),
    Added(ProfileKey),
    /// A member's device accepted and sent its `group-join`.
    Joined(ProfileKey),
    /// Removed by the owner, or left: other members cannot tell which.
    Gone(ProfileKey),
}

/// A new text for a notification, found by `peek`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The packet's position in the mailbox: a later text has a higher one.
    pub position: u64,
    pub conversation: Id,
    pub sender: ProfileKey,
    /// The sender's name, if known.
    pub from: Option<String>,
    /// The group's name, for a group message.
    pub group: Option<Option<String>>,
    pub text: String,
    /// An attached file (§2.4).
    pub file: Option<FileRef>,
    /// A shared place (§5.4).
    pub location: Option<Location>,
    /// A GIPHY animation (§5.4).
    pub gif: Option<Gif>,
    /// A contact request (§3.4): `from` is the name they gave, `text` empty.
    pub request: bool,
}

/// What kind of request a refusal belongs to, for clients to report it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum RefusedKind {
    /// This profile's own mailbox or relay setup.
    #[default]
    Mailbox,
    /// A `peer-hello` sent with an invitation token (§3.1).
    Invitation,
    /// A contact request (§3.4).
    ContactRequest,
    /// Group content or a receipt to a group member (§5.3).
    Group,
    /// A direct event to a peer (§5.1).
    Peer,
}

impl RefusedKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RefusedKind::Mailbox => "mailbox",
            RefusedKind::Invitation => "invitation",
            RefusedKind::ContactRequest => "contact_request",
            RefusedKind::Group => "group",
            RefusedKind::Peer => "peer",
        }
    }
}

/// Things the adapter must persist or show.
// Few effects live at a time; a message with a file is the big one.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// A text message, received or sent, to store.
    Message(Message),
    /// A change to a stored message, received or sent.
    Change(Change),
    /// A receipt, received or sent; never worth a notification.
    Receipt(Receipt),
    /// The invitation (encoded `peer-invite`) is ready to show.
    InviteReady(Vec<u8>),
    /// The user is asked to join this group (§5.3).
    GroupInvite(Id),
    /// The user is asked to answer this profile's contact request (§3.4).
    ContactRequest(ProfileKey),
    /// A request the relay refused; it and its follow-ups were dropped.
    RequestFailed { request: Request, status: u16, body: Vec<u8>, kind: RefusedKind },
    /// A mailbox read the relay refused permanently (§2).
    ReadFailed { status: u16, body: Vec<u8> },
    /// `sender` is typing in `conversation` now (§5.4); never stored.
    Typing { conversation: Id, sender: ProfileKey },
    /// Peer `sender` came to the foreground (`online`) or left it, `at`
    /// (§5.4).
    Presence { sender: ProfileKey, online: bool, at: u64 },
    /// Contact `sender` sent some other event `at`, so was last seen no
    /// earlier (§5.4).
    Seen { sender: ProfileKey, at: u64 },
    /// A group's owner changed it with the state `message_id`, to store and
    /// show in its chat. Every device of a member makes the same one.
    GroupNotice { conversation: Id, sender: ProfileKey, message_id: Id, created_at: u64, changes: Vec<GroupChange> },
    /// Another device asks this one for its history (§5.5); see
    /// `history_requests` in the state.
    HistoryRequest { request: Id },
    /// A device answered history request `request` (§5.5).
    HistoryAnswer { request: Id, accepted: bool, bytes: u64, files: u64 },
    /// A device sent its history for `request` (§5.5).
    History { request: Id, parts: Vec<HistoryPart> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionError {
    NoRelay,
    AlreadyProvisioned,
    UnknownPeer,
    /// The peer has no relay or token yet, or is blocked.
    Unreachable,
    UnknownGroup,
    NotOwner,
    IsOwner,
    /// The group's current state does not list this profile.
    NotMember,
    /// This device does not know the profile's own profile data yet (§1.2).
    Unsynced,
    Invalid(&'static str),
    Protocol(qxp_protocol::Error),
}

impl From<qxp_protocol::Error> for ActionError {
    fn from(e: qxp_protocol::Error) -> Self {
        ActionError::Protocol(e)
    }
}

/// One plain clause per variant; the clients word their own remedies on top
/// (the web's `explain`, the CLI's `aerr`).
impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActionError::NoRelay => write!(f, "no relay"),
            ActionError::AlreadyProvisioned => write!(f, "already provisioned"),
            ActionError::UnknownPeer => write!(f, "unknown contact"),
            ActionError::Unreachable => write!(f, "the contact is unreachable"),
            ActionError::UnknownGroup => write!(f, "unknown group"),
            ActionError::NotOwner => write!(f, "only the group's owner can do that"),
            ActionError::IsOwner => write!(f, "the owner cannot leave the group"),
            ActionError::NotMember => write!(f, "not a member of that group"),
            ActionError::Unsynced => write!(f, "this device has no profile data yet"),
            ActionError::Invalid(what) => write!(f, "invalid: {what}"),
            ActionError::Protocol(e) => write!(f, "{e}"),
        }
    }
}

pub type Result<T> = std::result::Result<T, ActionError>;

/// One packet destination: recipient profile, mailbox, and token.
pub(crate) type Recipient = (ProfileKey, Destination, [u8; 32]);

/// Device-sync event bodies stay below this many bytes of records.
const SYNC_CHUNK: usize = 60_000;
/// Seen-event entries outlive `PACKET_TTL` by this much.
const SEEN_MARGIN: u64 = DAY_MS;

pub struct Core {
    keys: ProfileKeys,
    state: State,
    effects: Vec<Effect>,
}

impl Core {
    // --- lifecycle (§1) ------------------------------------------------------

    /// A new profile. The seed is 16 random bytes from the adapter.
    pub fn create(seed: [u8; 16]) -> Self {
        Core { keys: ProfileKeys::from_seed(seed), state: State { seed, ..State::default() }, effects: vec![] }
    }

    /// Restores a profile on a new device from its seed and relay origin (§1.2).
    /// The mailbox is not assumed to exist: the first successful request to
    /// it (the `Register` queued here) confirms it.
    pub fn recover(seed: [u8; 16], origin: &str) -> Result<Self> {
        let mut core = Core::create(seed);
        RelayCredentials::derive(&seed, origin)?;
        core.state.relay = Some(RelayState { origin: origin.into(), cursor: 0, ready: false, max_ttl: 0 });
        core.state.needs_sync_request = true;
        core.state.me.profile_unknown = true;
        let creds = core.creds()?;
        core.enqueue(Request::new(creds.destination(), Op::Register { token: creds.self_token() }));
        Ok(core)
    }

    pub fn load(bytes: &[u8]) -> Result<Self> {
        let mut state: State = ciborium::from_reader(bytes).map_err(|_| ActionError::Invalid("state"))?;
        // Groups from before derived conversation IDs (§5.3) no longer work.
        state.groups.retain(|conv, g| *conv == event::group_conversation_id(&g.state.group_id));
        Ok(Core { keys: ProfileKeys::from_seed(state.seed), state, effects: vec![] })
    }

    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::new();
        ciborium::into_writer(&self.state, &mut out).expect("state encodes");
        out
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn profile_key(&self) -> ProfileKey {
        self.keys.profile_key
    }

    pub fn recovery_phrase(&self) -> String {
        self.keys.recovery_phrase()
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    // --- network -------------------------------------------------------------

    /// The head request of each lane, ready to send.
    pub fn pending(&self) -> Vec<(u64, HttpRequest)> {
        let mut lanes = std::collections::BTreeSet::new();
        self.state.outbox.iter().filter(|r| lanes.insert((r.dest.url.clone(), r.dest.mailbox_id))).map(|r| (r.id, net::http(&self.state.seed, r))).collect()
    }

    pub fn on_response(&mut self, env: &mut Env, id: u64, outcome: Outcome) {
        let Some(i) = self.state.outbox.iter().position(|r| r.id == id) else { return };
        let body = match outcome {
            Outcome::Retry => return,
            Outcome::Rejected(status, body) => {
                let request = self.state.outbox.remove(i);
                let kind = request.kind;
                if status == 410 {
                    self.on_gone(env, &request.dest);
                }
                self.effects.push(Effect::RequestFailed { request, status, body, kind });
                return;
            }
            Outcome::Ok(body) => body,
        };
        let req = self.state.outbox.remove(i);
        if let Op::GetExpiry = req.op
            && let Ok(res) = cbor::from_slice(&body, bounds::OBJECT)
        {
            self.state.expiry = Some(res);
        }
        // A 2xx for this profile's own mailbox proves the mailbox exists
        // (§2.1: an unknown mailbox answers 401).
        if self.is_own_mailbox(&req.dest)
            && let Some(relay) = self.state.relay.as_mut().filter(|r| r.origin == req.dest.url)
        {
            relay.ready = true;
            // The creation answer carries the relay's limits (§2.1).
            if matches!(req.op, Op::CreateMailbox { .. })
                && let Ok(res) = cbor::from_slice::<CreateMailboxResponse>(&body, bounds::OBJECT)
            {
                relay.max_ttl = res.limits.max_ttl;
            }
        }
        for f in req.then {
            match f {
                Followup::Enqueue(reqs) => reqs.into_iter().for_each(|r| self.enqueue(r)),
                Followup::InviteReady(secret) => {
                    if let Some(inv) = self.state.invites.get(&secret) {
                        self.effects.push(Effect::InviteReady(cbor::to_vec(&inv.invite)));
                    }
                }
            }
        }
    }

    /// The long-poll read of the current mailbox, once it exists. `device`:
    /// this device's push ID while the user is there, so no device of this
    /// profile is pushed meanwhile (§6).
    pub fn read_request(&self, wait: u64, device: Option<&[u8; 32]>) -> Option<HttpRequest> {
        let relay = self.state.relay.as_ref().filter(|r| r.ready)?;
        Some(net::read(&self.state.seed, &self.creds().ok()?.destination(), relay.cursor, wait, device))
    }

    /// A read of the current mailbox for `peek`: it does not wait, and does
    /// not name the device, so it does not count as the device reading.
    pub fn peek_request(&self) -> Option<HttpRequest> {
        let relay = self.state.relay.as_ref().filter(|r| r.ready)?;
        Some(net::read(&self.state.seed, &self.creds().ok()?.destination(), relay.cursor, 0, None))
    }

    /// The new texts in a `peek_request` response, from contacts and members
    /// of joined groups, newest last, without changing any state: for a
    /// notification while the app is closed. The app reads them as usual
    /// when it next runs. Leaves out texts this profile has read on another
    /// device since (§5.4).
    pub fn peek(&self, body: &[u8]) -> Vec<Preview> {
        let Some(resp) = read_response(body) else { return vec![] };
        let cursor = self.state.relay.as_ref().map_or(0, |r| r.cursor);
        let me = self.me();
        // Each preview with its text's message ID and `created_at`.
        let mut out: Vec<(Preview, Id, u64)> = vec![];
        // The messages this profile read up to on another device.
        let mut read: Vec<Id> = vec![];
        for item in resp.items.iter().filter(|i| i.position > cursor) {
            let Ok(signed) = packet::open(&item.packet, &self.keys) else { continue };
            let Ok(v) = event::verify(&signed) else { continue };
            let ev = v.event;
            if item.request {
                out.extend(self.peek_request_item(item.position, ev).map(|p| (p, [0; 32], 0)));
                continue;
            }
            if ev.kind == kind::RECEIPT && ev.sender == me {
                read.extend(ev.body_as::<ReceiptBody>().ok().filter(|b| b.read).map(|b| b.message));
                continue;
            }
            if ev.kind != kind::TEXT || ev.sender == me || self.state.seen.contains_key(&(ev.sender, ev.message_id)) {
                continue;
            }
            let Ok(text) = ev.body_as::<TextBody>() else { continue };
            if text.validate().is_err() {
                continue;
            }
            let group = match self.state.groups.get(&ev.conversation_id) {
                Some(g) if g.status == GroupStatus::Joined && g.state.member(&ev.sender).is_some() => Some(g.state.name.clone()),
                Some(_) => continue,
                None if ev.conversation_id == event::dm_conversation_id(&me, &ev.sender) && self.state.peers.get(&ev.sender).is_some_and(Peer::is_active) => {
                    None
                }
                None => continue,
            };
            let from = self.state.peers.get(&ev.sender).and_then(|p| p.name.clone());
            let preview = Preview {
                position: item.position,
                conversation: ev.conversation_id,
                sender: ev.sender,
                from,
                group,
                text: text.text,
                file: text.file,
                location: text.location,
                gif: text.gif,
                request: false,
            };
            out.push((preview, ev.message_id, ev.created_at));
        }
        // A read receipt covers its author's texts in the conversation up to
        // the named one (§5.4).
        let covered: Vec<(Id, ProfileKey, u64)> =
            out.iter().filter(|(p, id, _)| !p.request && read.contains(id)).map(|(p, _, at)| (p.conversation, p.sender, *at)).collect();
        out.retain(|(p, _, at)| p.request || !covered.iter().any(|(c, s, upto)| *c == p.conversation && *s == p.sender && at <= upto));
        out.into_iter().map(|(p, _, _)| p).collect()
    }

    /// A contact request the user will be asked about (`on_request`): not
    /// from a blocked sender or a contact, which are answered without asking.
    fn peek_request_item(&self, position: u64, ev: Event) -> Option<Preview> {
        let me = self.me();
        if ev.kind != kind::PEER_HELLO || ev.sender == me || ev.conversation_id != event::dm_conversation_id(&me, &ev.sender) {
            return None;
        }
        let hello = ev.body_as::<PeerHello>().ok().filter(|h| h.secret.is_none() && h.validate().is_ok())?;
        if self.state.peers.get(&ev.sender).is_some_and(|p| p.blocked || !p.removed) || self.state.seen.contains_key(&(ev.sender, ev.message_id)) {
            return None;
        }
        Some(Preview {
            position,
            conversation: ev.conversation_id,
            sender: ev.sender,
            from: hello.name,
            group: None,
            text: String::new(),
            file: None,
            location: None,
            gif: None,
            request: true,
        })
    }

    /// The response to `read_request`. `origin` names the relay it went to,
    /// so a response that crosses a relay switch is ignored.
    pub fn on_read(&mut self, env: &mut Env, origin: &str, outcome: Outcome) {
        if let (Outcome::Rejected(410, _), Ok(c)) = (&outcome, self.creds()) {
            self.on_gone(env, &c.destination());
        }
        let body = match outcome {
            Outcome::Ok(body) => body,
            Outcome::Rejected(status, body) => {
                if self.state.relay.as_ref().is_some_and(|r| r.origin == origin) && status != 408 && status != 429 && status < 500 {
                    self.effects.push(Effect::ReadFailed { status, body });
                }
                return;
            }
            Outcome::Retry => return,
        };
        if self.state.relay.as_ref().is_none_or(|r| r.origin != origin) {
            return;
        }
        let Some(resp) = read_response(&body) else { return };
        // Offline longer than packets live: the other devices fill the gap (§7).
        let since = env.now.saturating_sub(self.state.read_at);
        let max_ttl = self.state.relay.as_ref().map_or(0, |r| r.max_ttl);
        let ttl = if max_ttl == 0 { net::PACKET_TTL } else { net::PACKET_TTL.min(max_ttl) };
        if self.state.read_at != 0 && since > ttl {
            self.state.needs_sync_request = true;
        }
        // Hourly is close enough, and an idle read changes no state.
        if since > 3_600_000 {
            self.state.read_at = env.now;
        }
        let cursor = self.state.relay.as_ref().map_or(0, |r| r.cursor);
        if resp.last < cursor {
            // The relay lost part of its log (§2.3); repeats are ignored.
            self.set_cursor(origin, 0);
            return;
        }
        for item in resp.items.iter().filter(|i| i.position > cursor) {
            self.receive(env, &item.packet, item.request.then_some(item.position));
            // A packet may have switched the relay.
            self.set_cursor(origin, item.position);
        }
        self.prune_seen(env.now);
        self.prune_requests(env.now);
        self.touch_device(env);
        if self.state.reread {
            self.state.reread = false;
            self.set_cursor(origin, 0);
        }
        // Answered on another device, became a peer another way, or blocked:
        // let the waiting request go. An active peer not yet established is
        // answered here, as on arrival (§3.4).
        let peers = &self.state.peers;
        let mut release = vec![];
        let mut answer = vec![];
        self.state.requests.retain(|k, req| {
            let Some(p) = peers.get(k) else { return true };
            if p.blocked || p.is_active() {
                release.push((req.mailbox.clone(), req.position));
                if p.is_active() && p.send_token.is_none() {
                    answer.push((*k, req.hello.clone(), req.at));
                }
                false
            } else {
                true
            }
        });
        for (mailbox, position) in release {
            self.enqueue(Request::new(mailbox, Op::ReleaseRequest { position }));
        }
        for (k, hello, at) in answer {
            self.answer_hello(env, &k, hello, at, true);
        }
        // Read up to date: this read had the newest packet, or nothing
        // (expired packets leave gaps below `last`).
        let cursor = self.state.relay.as_ref().map_or(0, |r| r.cursor);
        if (resp.items.is_empty() || cursor >= resp.last) && !self.state.joins.is_empty() {
            self.apply_joins(env);
        }
        if resp.items.is_empty() && self.state.needs_sync_request {
            self.state.needs_sync_request = false;
            if let Ok(reqs) = self.self_event(env, kind::DEVICE_SYNC_REQUEST, &Empty {}) {
                reqs.into_iter().for_each(|r| self.enqueue(r));
            }
        }
    }

    /// A relay said a mailbox was deleted for inactivity (§2.5): this
    /// profile's own, or a peer's. Not synced: each device learns it from
    /// its own 410 (§5.2).
    fn on_gone(&mut self, env: &mut Env, dest: &Destination) {
        if self.creds().is_ok_and(|c| c.destination() == *dest) {
            self.state.mailbox_gone = true;
            return;
        }
        let gone: Vec<ProfileKey> = self.state.peers.iter().filter(|(_, p)| !p.gone && p.relay.as_ref() == Some(dest)).map(|(k, _)| *k).collect();
        for k in gone {
            let p = self.state.peers.get_mut(&k).expect("listed");
            p.gone = true;
            p.gone_at = env.now;
        }
    }

    /// Asks the relay for the mailbox's inactivity period (§2.5); the answer
    /// lands in `State::expiry`.
    pub fn fetch_expiry(&mut self) -> Result<()> {
        let dest = self.ready_creds()?.destination();
        self.enqueue(Request::new(dest, Op::GetExpiry));
        Ok(())
    }

    /// Sets how long the mailbox may go unused before the relay deletes it
    /// (§2.5), then asks again.
    pub fn set_expiry(&mut self, inactive_after: u64) -> Result<()> {
        if !(INACTIVE_MIN..=INACTIVE_MAX).contains(&inactive_after) {
            return Err(ActionError::Invalid("inactivity period"));
        }
        let dest = self.ready_creds()?.destination();
        self.enqueue(Request::new(dest.clone(), Op::SetExpiry { inactive_after }));
        self.enqueue(Request::new(dest, Op::GetExpiry));
        Ok(())
    }

    fn set_cursor(&mut self, origin: &str, cursor: u64) {
        if let Some(r) = self.state.relay.as_mut().filter(|r| r.origin == origin) {
            r.cursor = cursor;
        }
    }

    /// A waiting request older than the relay's request life is gone from
    /// the relay too (§3.4).
    fn prune_requests(&mut self, now: u64) {
        let cutoff = now.saturating_sub(REQUEST_TTL);
        self.state.requests.retain(|_, req| req.at >= cutoff);
    }

    /// Our senders keep packets `PACKET_TTL` (§2.3), so older repeats
    /// cannot arrive.
    fn prune_seen(&mut self, now: u64) {
        let cutoff = now.saturating_sub(net::PACKET_TTL + SEEN_MARGIN);
        self.state.seen.retain(|_, at| *at >= cutoff);
    }

    // --- helpers -------------------------------------------------------------

    fn enqueue(&mut self, mut req: Request) {
        self.state.next_request += 1;
        req.id = self.state.next_request;
        self.state.outbox.push(req);
    }

    fn creds(&self) -> Result<RelayCredentials> {
        let relay = self.state.relay.as_ref().ok_or(ActionError::NoRelay)?;
        Ok(RelayCredentials::derive(&self.state.seed, &relay.origin)?)
    }

    fn ready_creds(&self) -> Result<RelayCredentials> {
        match &self.state.relay {
            Some(r) if r.ready => self.creds(),
            _ => Err(ActionError::NoRelay),
        }
    }

    /// Whether `dest` is this profile's own mailbox at its current relay.
    pub fn is_own_mailbox(&self, dest: &Destination) -> bool {
        self.own_destination().is_some_and(|d| d == *dest)
    }

    /// This profile's mailbox at its current relay, if a relay is set.
    pub fn own_destination(&self) -> Option<Destination> {
        self.creds().ok().map(|c| c.destination())
    }

    fn me(&self) -> ProfileKey {
        self.keys.profile_key
    }

    /// Whether this device knows the profile's own profile data (§1.2): a
    /// recovered device learns it from another device's `self` record or
    /// from its user. Without it, snapshots would clear what peers store.
    pub(crate) fn knows_profile(&self) -> bool {
        !self.state.me.profile_unknown
    }

    fn self_recipient(&self) -> Result<Recipient> {
        let c = self.creds()?;
        Ok((self.me(), c.destination(), c.self_token()))
    }

    /// A peer we may send to: known, not blocked, with relay and token.
    /// Whether a direct event could be sent to `peer` now: a peer with a
    /// relay and a send token, not gone (§5.1).
    pub fn can_send(&self, peer: &ProfileKey) -> bool {
        self.peer_recipient(peer).is_some()
    }

    /// Whether `peer` may be listed in a group state: a peer, not removed
    /// (§5.3).
    pub fn can_add(&self, peer: &ProfileKey) -> bool {
        self.state.peers.get(peer).is_some_and(|p| !p.removed)
    }

    /// Whether this profile has no confirmed mailbox and nothing in flight
    /// to confirm one (§1.2).
    pub fn unregistered(&self) -> bool {
        match &self.state.relay {
            None => true,
            Some(r) => !r.ready && !self.state.outbox.iter().any(|q| self.is_own_mailbox(&q.dest)),
        }
    }

    fn peer_recipient(&self, key: &ProfileKey) -> Option<Recipient> {
        let p = self.state.peers.get(key).filter(|p| p.is_active() && !p.gone)?;
        Some((*key, p.relay.clone()?, p.send_token?))
    }

    /// A group member to send a group-state to: blocked or removed peers
    /// stay members (§5.2, §5.3), but a gone one is sent nothing.
    fn member_recipient(&self, key: &ProfileKey) -> Option<Recipient> {
        let p = self.state.peers.get(key).filter(|p| !p.gone)?;
        Some((*key, p.relay.clone()?, p.send_token?))
    }

    /// Signs a new event; it counts as seen so its self-copy is skipped.
    fn sign(&mut self, env: &mut Env, conv: Id, kind: &str, body: &impl Serialize) -> Result<(Event, Vec<u8>)> {
        let ev = Event::new(self.me(), conv, (env.random)(), env.now, kind, body);
        let signed = event::sign(&self.keys, &ev)?;
        self.state.seen.insert((ev.sender, ev.message_id), env.now);
        Ok((ev, signed))
    }

    /// Only `text` to others is worth a push (§6).
    fn submits(&self, env: &mut Env, signed: &[u8], kind: &str, to: &[Recipient]) -> Result<Vec<Request>> {
        to.iter()
            .map(|(key, dest, token)| {
                let packet = packet::seal(signed, key, (env.random)())?;
                let quiet = kind != kind::TEXT || *key == self.me();
                Ok(Request::new(dest.clone(), Op::Submit { token: *token, packet, quiet, ttl: None }))
            })
            .collect()
    }

    /// Registers this device for pushes at `endpoint` on the current relay,
    /// or with none, stops them (§6). `device_id` is random per device.
    pub fn set_push(&mut self, device_id: [u8; 32], endpoint: Option<String>) -> Result<()> {
        let creds = self.ready_creds()?;
        self.enqueue(Request::new(creds.destination(), Op::SetPush { device_id, endpoint }));
        Ok(())
    }

    fn event_to(&mut self, env: &mut Env, conv: Id, kind: &str, body: &impl Serialize, to: &[Recipient]) -> Result<(Event, Vec<Request>)> {
        let (ev, signed) = self.sign(env, conv, kind, body)?;
        let mut reqs = self.submits(env, &signed, kind, to)?;
        self.tag_requests(conv, kind, &mut reqs);
        Ok((ev, reqs))
    }

    /// Marks what each submission belongs to, for a refused request's message.
    fn tag_requests(&self, conv: Id, event_kind: &str, reqs: &mut [Request]) {
        let group =
            matches!(event_kind, kind::TEXT | kind::REACTION | kind::EDIT | kind::DELETE | kind::RECEIPT | kind::TYPING | kind::GROUP_STATE | kind::GROUP_JOIN)
                && self.state.groups.contains_key(&conv);
        for r in reqs {
            r.kind = if self.is_own_mailbox(&r.dest) {
                RefusedKind::Mailbox
            } else if group {
                RefusedKind::Group
            } else {
                RefusedKind::Peer
            };
        }
    }

    fn self_event(&mut self, env: &mut Env, kind: &str, body: &impl Serialize) -> Result<Vec<Request>> {
        let to = [self.self_recipient()?];
        Ok(self.event_to(env, event::self_conversation_id(&self.me()), kind, body, &to)?.1)
    }

    // --- device sync (§5.2) --------------------------------------------------

    fn self_record(&self) -> SyncRecord {
        SyncRecord::Profile(SelfRecord {
            bio: self.state.me.bio.clone(),
            name: self.state.me.name.clone(),
            r#type: SelfRecord::TYPE.into(),
            relay: self.creds().ok().map(|c| c.destination()),
            avatar: self.state.me.avatar.clone(),
            settings: self.state.me.settings.clone(),
            updated_at: self.state.me.updated_at,
            settings_at: self.state.me.settings_at,
        })
    }

    fn peer_record(&self, key: &ProfileKey) -> Option<SyncRecord> {
        let p = self.state.peers.get(key)?;
        Some(SyncRecord::Peer(PeerRecord {
            bio: p.bio.clone(),
            name: p.name.clone(),
            r#type: PeerRecord::TYPE.into(),
            relay: p.relay.clone(),
            avatar: p.avatar.clone(),
            blocked: p.blocked,
            profile: *key,
            removed: p.removed,
            blocked_at: p.blocked_at,
            removed_at: p.removed_at,
            send_token: p.send_token,
            updated_at: p.updated_at,
        }))
    }

    fn invite_record(inv: &Invite) -> SyncRecord {
        SyncRecord::Invite(InviteRecord { r#type: InviteRecord::TYPE.into(), invite: inv.invite.clone(), consumed: inv.consumed, consumed_by: inv.consumed_by })
    }

    fn group_record(g: &Group) -> SyncRecord {
        SyncRecord::Group(GroupRecord { r#type: GroupRecord::TYPE.into(), event: g.signed.clone(), status: g.status, status_at: g.status_at })
    }

    /// Every record, peers before groups so group owners are known first.
    fn all_records(&self) -> Vec<SyncRecord> {
        let mut out = vec![self.self_record()];
        out.extend(self.state.peers.keys().filter_map(|k| self.peer_record(k)));
        out.extend(self.state.invites.values().map(Self::invite_record));
        out.extend(self.state.groups.values().map(Self::group_record));
        out.extend(self.state.devices.keys().filter_map(|id| self.device_record(id)));
        out
    }

    /// `device-sync` events for `records`, split to stay within §0.2. A
    /// record too large for an event of its own is left out, not the rest:
    /// only a group's can be, and every device gets that from its owner.
    fn sync(&mut self, env: &mut Env, records: Vec<SyncRecord>) -> Result<Vec<Request>> {
        let mut out = vec![];
        let mut chunk: Vec<SyncRecord> = vec![];
        let mut size = 0;
        for r in records {
            let n = cbor::to_vec(&DeviceSync::new(std::slice::from_ref(&r))).len();
            if n > SYNC_CHUNK {
                continue;
            }
            if !chunk.is_empty() && (size + n > SYNC_CHUNK || chunk.len() == bounds::SYNC_RECORDS) {
                out.extend(self.self_event(env, kind::DEVICE_SYNC, &DeviceSync::new(&chunk))?);
                chunk.clear();
                size = 0;
            }
            size += n;
            chunk.push(r);
        }
        if !chunk.is_empty() {
            out.extend(self.self_event(env, kind::DEVICE_SYNC, &DeviceSync::new(&chunk))?);
        }
        Ok(out)
    }

    fn sync_now(&mut self, env: &mut Env, records: Vec<SyncRecord>) -> Result<()> {
        for r in self.sync(env, records)? {
            self.enqueue(r);
        }
        Ok(())
    }

    // --- relay (§2) ----------------------------------------------------------

    /// Sets up the mailbox from a provisioning record or an invitation
    /// (§2.1), and registers `self_token`. Replaces one whose mailbox was
    /// never created (for example after the relay refused it). For an
    /// invitation, returns the inviter's key: once the relay is ready,
    /// accept the same invitation to add them.
    pub fn provision(&mut self, env: &mut Env, record: &[u8]) -> Result<Option<ProfileKey>> {
        if self.state.relay.as_ref().is_some_and(|r| r.ready) {
            return Err(ActionError::AlreadyProvisioned);
        }
        let (origin, invite_cap, inviter) = Self::relay_invite(record)?;
        let mut kept = vec![];
        if let Some(old) = self.state.relay.take() {
            // A retry replaces the old setup, so its queued requests go too:
            // they would only 401 against a mailbox not made yet. A recover's
            // Register to the same relay stays, after the creation attempt,
            // to confirm a mailbox that was already there.
            let old_self = RelayCredentials::derive(&self.state.seed, &old.origin).ok().map(|c| c.self_token());
            let same = old.origin == origin;
            self.state.outbox.retain(|r| {
                if r.dest.url != old.origin {
                    return true;
                }
                if same && kept.is_empty() && old_self.is_some() && matches!(&r.op, Op::Register { token } if Some(*token) == old_self) {
                    kept.push(r.clone());
                }
                false
            });
        }
        let creds = RelayCredentials::derive(&self.state.seed, &origin)?;
        let dest = creds.destination();
        self.state.relay = Some(RelayState { origin, cursor: 0, ready: false, max_ttl: 0 });
        (self.state.mailbox_gone, self.state.expiry) = (false, None);
        // Create first; only a created mailbox gets its token and sync, so a
        // refused invitation leaves nothing behind to 401.
        let rec = self.self_record();
        let sync = self.sync(env, vec![rec])?;
        let register = Request::new(dest.clone(), Op::Register { token: creds.self_token() }).then_enqueue(sync);
        self.enqueue(Request::new(dest, Op::CreateMailbox { invite_cap }).then_enqueue(vec![register]));
        for r in kept {
            self.enqueue(r);
        }
        Ok(inviter)
    }

    /// The relay origin and `invite_cap` in a provisioning record or an
    /// invitation, and the inviter if it is an invitation.
    fn relay_invite(record: &[u8]) -> Result<(String, [u8; 32], Option<ProfileKey>)> {
        if let Ok(inv) = PeerInvite::decode(record) {
            return Ok((inv.relay.url.clone(), invitation_invite_cap(&inv.secret), Some(inv.profile)));
        }
        let rec = ProvisioningRecord::decode(record)?;
        Ok((rec.origin, rec.invite_cap, None))
    }

    /// Sends the self record and a profile-update to every peer.
    fn announce(&mut self, env: &mut Env) -> Result<()> {
        let to = [self.self_recipient()?];
        let body = DeviceSync::new(&[self.self_record()]);
        let (_, reqs) = self.event_to(env, event::self_conversation_id(&self.me()), kind::DEVICE_SYNC, &body, &to)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));

        let peers: Vec<ProfileKey> = self.state.peers.keys().copied().collect();
        for k in peers {
            if let Some(to) = self.peer_recipient(&k) {
                let body = self.profile_update();
                let (_, reqs) = self.event_to(env, event::dm_conversation_id(&self.me(), &k), kind::PROFILE_UPDATE, &body, &[to])?;
                reqs.into_iter().for_each(|r| self.enqueue(r));
            }
        }
        Ok(())
    }

    // --- profile (§3.2) ------------------------------------------------------

    fn profile_update(&self) -> ProfileUpdate {
        ProfileUpdate { bio: self.state.me.bio.clone(), name: self.state.me.name.clone(), avatar: self.state.me.avatar.clone() }
    }

    /// Sets name, bio, and avatar (absent ones are cleared) and tells peers,
    /// groups, and the other devices.
    pub fn set_profile(&mut self, env: &mut Env, name: Option<String>, bio: Option<String>, avatar: Option<Vec<u8>>) -> Result<()> {
        let up = ProfileUpdate { bio, name, avatar };
        up.validate()?;
        self.ready_creds()?;
        let me = &mut self.state.me;
        (me.name, me.bio, me.avatar, me.updated_at, me.profile_unknown) = (up.name, up.bio, up.avatar, env.now, false);
        self.announce(env)
    }

    /// The version key of the settings map (§5.2); clients write it.
    const SETTINGS_VERSION: &'static str = "v";
    const SETTINGS_VERSION_VALUE: i128 = 1;

    /// The settings map, or none when the blob is present but cannot be read
    /// (malformed or a version this client does not know).
    fn settings_map(&self) -> Option<Vec<(cbor::Value, cbor::Value)>> {
        let Some(bytes) = self.state.me.settings.as_deref() else { return Some(vec![]) };
        let Ok(cbor::Value::Map(m)) = cbor::from_slice::<cbor::Value>(bytes, bounds::SETTINGS) else { return None };
        if !m.iter().all(|(k, _)| matches!(k, cbor::Value::Text(_)) && matches!(k.as_text(), Some(t) if !t.is_empty())) {
            return None;
        }
        let keys: Vec<Vec<u8>> = m.iter().map(|(k, _)| cbor::to_vec(k)).collect();
        if !keys.windows(2).all(|w| w[0] < w[1]) {
            return None;
        }
        match m.iter().find(|(k, _)| k.as_text() == Some(Self::SETTINGS_VERSION)) {
            Some((_, cbor::Value::Integer(v))) if i128::from(*v) == Self::SETTINGS_VERSION_VALUE => Some(m.clone()),
            None => Some(m.clone()),
            _ => None,
        }
    }

    /// The settings map (§5.2), empty if there is none or it is not one this
    /// client can read.
    pub fn settings(&self) -> Vec<(cbor::Value, cbor::Value)> {
        self.settings_map().unwrap_or_default()
    }

    /// Sets one setting (removes it with `None`), keeping the others, even
    /// those of other clients, and tells the other devices (§5.2). A stored
    /// blob this client cannot read is left untouched: the change is ignored.
    pub fn set_setting(&mut self, env: &mut Env, key: &str, value: Option<cbor::Value>) -> Result<()> {
        self.ready_creds()?;
        let Some(mut map) = self.settings_map() else { return Ok(()) };
        map.retain(|(k, _)| k.as_text() != Some(key) && k.as_text() != Some(Self::SETTINGS_VERSION));
        if let Some(v) = value {
            map.push((cbor::Value::Text(key.into()), v));
        }
        map.push((cbor::Value::Text(Self::SETTINGS_VERSION.into()), cbor::Value::Integer(1u64.into())));
        map.sort_by_cached_key(|(k, _)| cbor::to_vec(k));
        let bytes = cbor::to_vec(&cbor::Value::Map(map));
        if bytes.len() > bounds::SETTINGS {
            return Err(qxp_protocol::Error::TooLarge("settings").into());
        }
        self.state.me.settings = Some(bytes);
        self.state.me.settings_at = env.now;
        let record = self.self_record();
        self.sync_now(env, vec![record])
    }

    // --- peers (§3.1) --------------------------------------------------------

    /// Creates an invitation. `Effect::InviteReady` carries it once it is
    /// registered and synced. Returns its secret.
    pub fn create_invite(&mut self, env: &mut Env) -> Result<Id> {
        let creds = self.ready_creds()?;
        if !self.knows_profile() {
            return Err(ActionError::Unsynced);
        }
        let invite = PeerInvite {
            v: 0,
            bio: self.state.me.bio.clone(),
            name: self.state.me.name.clone(),
            r#type: PeerInvite::TYPE.into(),
            relay: creds.destination(),
            secret: (env.random)(),
            profile: self.me(),
            send_token: (env.random)(),
        };
        let secret = invite.secret;
        let inv = Invite { invite, consumed: false, consumed_by: None };
        let record = Self::invite_record(&inv);
        let token = inv.invite.send_token;
        self.state.invites.insert(secret, inv);
        let mut sync = self.sync(env, vec![record])?;
        let last = sync.pop().expect("one record").then(Followup::InviteReady(secret));
        sync.push(last);
        // The invitation also lets one new profile join this relay (§3.1).
        let add = Request::new(creds.destination(), Op::AddInvite { cap_hash: cap_hash(&invitation_invite_cap(&secret)) });
        self.enqueue(Request::new(creds.destination(), Op::Register { token }).then_enqueue(vec![add.then_enqueue(sync)]));
        Ok(secret)
    }

    /// Scans an invitation (§3.1 Hello). Returns the inviter's key.
    pub fn accept_invite(&mut self, env: &mut Env, invite: &[u8]) -> Result<ProfileKey> {
        let creds = self.ready_creds()?;
        let inv = PeerInvite::decode(invite)?;
        let k = inv.profile;
        if k == self.me() {
            return Err(ActionError::Invalid("own invitation"));
        }
        // This is also how a peer that lost track of the inviter's relay
        // finds it again (§3.3).
        let hello = self.hello_for(env, &k, &inv.relay, inv.name.clone(), inv.bio.clone(), Some(inv.secret))?;
        let to = [(k, inv.relay, inv.send_token)];
        let (_, reqs) = self.event_to(env, event::dm_conversation_id(&self.me(), &k), kind::PEER_HELLO, &hello, &to)?;
        let reqs: Vec<Request> = reqs.into_iter().map(|r| r.tagged(RefusedKind::Invitation)).collect();
        self.enqueue(Request::new(creds.destination(), Op::Register { token: hello.send_token }).then_enqueue(reqs));
        Ok(k)
    }

    /// Sends a contact request to the profile on a contact card (§3.4),
    /// storing it as a peer that has not answered yet. Returns its key.
    pub fn send_request(&mut self, env: &mut Env, contact: &Contact) -> Result<ProfileKey> {
        let creds = self.ready_creds()?;
        contact.validate()?;
        let k = contact.profile;
        if k == self.me() {
            return Err(ActionError::Invalid("own contact"));
        }
        let hello = self.hello_for(env, &k, &contact.relay, contact.name.clone(), None, None)?;
        let submit = self.request_to(env, &k, &contact.relay, &hello)?;
        self.enqueue(Request::new(creds.destination(), Op::Register { token: hello.send_token }).then_enqueue(vec![submit]));
        Ok(k)
    }

    /// Posts `hello` (without secret) to `k`'s request inbox at `relay` (§3.4).
    fn request_to(&mut self, env: &mut Env, k: &ProfileKey, relay: &Destination, hello: &PeerHello) -> Result<Request> {
        let (_, signed) = self.sign(env, event::dm_conversation_id(&self.me(), k), kind::PEER_HELLO, hello)?;
        let packet = packet::seal(&signed, k, (env.random)())?;
        Ok(Request::new(relay.clone(), Op::SubmitRequest { packet }).tagged(RefusedKind::ContactRequest))
    }

    /// The initiator's side of §3.1 Hello, before sending: stores `k` as a
    /// peer and syncs it, then returns the hello. An invitation or a card is
    /// not signed, so it never changes a known peer's data: only a new peer
    /// takes its `relay`, `name`, and `bio`; a removed one is added again.
    fn hello_for(
        &mut self,
        env: &mut Env,
        k: &ProfileKey,
        relay: &Destination,
        name: Option<String>,
        bio: Option<String>,
        secret: Option<Id>,
    ) -> Result<PeerHello> {
        let creds = self.ready_creds()?;
        if !self.knows_profile() {
            return Err(ActionError::Unsynced);
        }
        match self.state.peers.get_mut(k) {
            Some(p) if p.blocked => return Err(ActionError::Unreachable),
            Some(p) if env.now >= p.removed_at && (p.removed || env.now > p.removed_at) => {
                // A handshake dated at or after a removal adds the peer again (§5.2).
                p.removed = false;
                p.removed_at = env.now;
            }
            Some(_) => {}
            None => {
                self.state.peers.insert(*k, Peer { relay: Some(relay.clone()), name, bio, ..Peer::default() });
            }
        }
        let record = self.peer_record(k).expect("just stored");
        self.sync_now(env, vec![record])?;
        let me = &self.state.me;
        Ok(PeerHello {
            bio: me.bio.clone(),
            name: me.name.clone(),
            relay: creds.destination(),
            avatar: me.avatar.clone(),
            secret,
            send_token: creds.peer_token(k),
        })
    }

    /// A contact card for this profile or a peer, to send in a `text` (§5.4).
    pub fn contact_card(&self, key: &ProfileKey) -> Result<Contact> {
        if *key == self.me() {
            let relay = self.ready_creds()?.destination();
            return Ok(Contact { profile: *key, relay, name: self.state.me.name.clone() });
        }
        let p = self.state.peers.get(key).filter(|p| p.is_active()).ok_or(ActionError::UnknownPeer)?;
        Ok(Contact { profile: *key, relay: p.relay.clone().ok_or(ActionError::Unreachable)?, name: p.name.clone() })
    }

    /// A fellow member's card, from a joined group's record (§5.3): enough
    /// to send them a contact request (§3.4). The name is left out; they
    /// send theirs with their answer.
    pub fn member_card(&self, key: &ProfileKey) -> Result<Contact> {
        self.state
            .groups
            .values()
            .filter(|g| g.status == GroupStatus::Joined)
            .find_map(|g| g.state.member(key)?.relay.clone())
            .map(|relay| Contact { profile: *key, relay, name: None })
            .ok_or(ActionError::UnknownPeer)
    }

    /// Accepts a waiting contact request (§3.4): the sender becomes a peer
    /// on every device.
    pub fn accept_request(&mut self, env: &mut Env, sender: &ProfileKey) -> Result<()> {
        if !self.knows_profile() {
            return Err(ActionError::Unsynced);
        }
        let req = self.state.requests.remove(sender).ok_or(ActionError::UnknownPeer)?;
        self.enqueue(Request::new(req.mailbox.clone(), Op::ReleaseRequest { position: req.position }));
        if self.state.peers.get(sender).is_some_and(|p| p.blocked) {
            return Ok(());
        }
        self.answer_hello(env, sender, req.hello, req.at, true);
        Ok(())
    }

    /// Declines a waiting contact request (§3.4); the sender is not told.
    pub fn decline_request(&mut self, sender: &ProfileKey) -> Result<()> {
        let req = self.state.requests.remove(sender).ok_or(ActionError::UnknownPeer)?;
        self.enqueue(Request::new(req.mailbox, Op::ReleaseRequest { position: req.position }));
        Ok(())
    }

    /// Removes a peer on all of this profile's devices (§5.2): it may no
    /// longer send here, and it counts as no peer until a new handshake.
    pub fn remove_peer(&mut self, env: &mut Env, peer: &ProfileKey) -> Result<()> {
        let creds = self.ready_creds()?;
        let p = self.state.peers.get_mut(peer).ok_or(ActionError::UnknownPeer)?;
        if !p.blocked {
            self.enqueue(Request::new(creds.destination(), Op::Revoke { token: creds.peer_token(peer) }));
        }
        let p = self.state.peers.get_mut(peer).expect("known");
        p.removed = true;
        p.removed_at = env.now;
        let record = self.peer_record(peer).expect("known");
        self.sync_now(env, vec![record])
    }

    pub fn set_blocked(&mut self, env: &mut Env, peer: &ProfileKey, blocked: bool) -> Result<()> {
        let creds = self.ready_creds()?;
        let p = self.state.peers.get_mut(peer).ok_or(ActionError::UnknownPeer)?;
        let removed = p.removed;
        p.blocked = blocked;
        p.blocked_at = env.now;
        let token = creds.peer_token(peer);
        // A removed peer's token stays revoked, blocked or not (§5.1).
        let mut register = Request::new(creds.destination(), if blocked || removed { Op::Revoke { token } } else { Op::Register { token } });
        // While blocked it heard no profile-update, so send the current
        // profile, after the token that signs it.
        if !blocked && let Some(to) = self.peer_recipient(peer).filter(|_| self.knows_profile()) {
            let body = self.profile_update();
            let (_, reqs) = self.event_to(env, event::dm_conversation_id(&self.me(), peer), kind::PROFILE_UPDATE, &body, &[to])?;
            register = register.then_enqueue(reqs);
        }
        self.enqueue(register);
        if blocked && let Some(req) = self.state.requests.remove(peer) {
            self.enqueue(Request::new(req.mailbox, Op::ReleaseRequest { position: req.position }));
        }
        let record = self.peer_record(peer).expect("known");
        self.sync_now(env, vec![record])?;
        Ok(())
    }

    // --- messages (§5.4) -----------------------------------------------------

    /// Sends text in a direct conversation (`dm_conversation_id`) or a joined
    /// group (its ID).
    pub fn send_text(&mut self, env: &mut Env, conversation: Id, text: TextBody) -> Result<Id> {
        text.validate()?;
        let ev = self.send_content(env, conversation, kind::TEXT, &text)?;
        self.effects.push(Effect::Message(Message { conversation, sender: ev.sender, message_id: ev.message_id, created_at: ev.created_at, text }));
        Ok(ev.message_id)
    }

    /// The upload of a blob to this profile's relay (§2.4), and the origin
    /// to name in its `FileRef`. The adapter seals the file with
    /// `qxp_protocol::blob::seal`, sends the ciphertext as the body, and on
    /// success sends the message with `send_text`.
    pub fn blob_upload(&self, id: &qxp_protocol::blob::BlobId) -> Result<(String, HttpRequest)> {
        let creds = self.ready_creds()?;
        Ok((creds.origin.clone(), net::blob_put(&self.state.seed, &creds.destination(), id)))
    }

    /// Reacts to a message; an empty `emoji` removes the reaction.
    pub fn react(&mut self, env: &mut Env, conversation: Id, target: Id, emoji: String) -> Result<()> {
        let body = ReactionBody { emoji, message: target };
        body.validate()?;
        self.send_change(env, conversation, target, kind::REACTION, &body, ChangeKind::React(body.emoji.clone()))
    }

    /// Replaces the text of one of this profile's messages.
    pub fn edit(&mut self, env: &mut Env, conversation: Id, target: Id, text: String) -> Result<()> {
        let body = EditBody { text, message: target };
        body.validate()?;
        self.send_change(env, conversation, target, kind::EDIT, &body, ChangeKind::Edit(body.text.clone()))
    }

    /// Deletes one of this profile's messages for everyone.
    pub fn delete(&mut self, env: &mut Env, conversation: Id, target: Id) -> Result<()> {
        self.send_change(env, conversation, target, kind::DELETE, &DeleteBody { message: target }, ChangeKind::Delete)
    }

    /// Tells `author` that this profile has their messages in `conversation`
    /// up to `target`, and has read them when `read` (§5.4). Goes to the
    /// author and to self only, also in groups.
    pub fn receipt(&mut self, env: &mut Env, conversation: Id, author: ProfileKey, target: Id, read: bool) -> Result<()> {
        let mut to = vec![self.self_recipient()?];
        if author != self.me() {
            if let Some(g) = self.state.groups.get(&conversation) {
                let m = g.state.member(&author).filter(|_| g.status == GroupStatus::Joined).ok_or(ActionError::Unreachable)?;
                to.push((m.profile, m.relay.clone().ok_or(ActionError::Unreachable)?, m.send_token.ok_or(ActionError::Unreachable)?));
            } else if self.dm_peer(&conversation) == Some(author) {
                to.push(self.peer_recipient(&author).ok_or(ActionError::Unreachable)?);
            } else {
                return Err(ActionError::UnknownPeer);
            }
        }
        let (ev, reqs) = self.event_to(env, conversation, kind::RECEIPT, &ReceiptBody { read, message: target }, &to)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));
        self.effects.push(Effect::Receipt(Receipt { conversation, sender: ev.sender, target, read, created_at: ev.created_at }));
        Ok(())
    }

    fn send_change<B: Serialize>(&mut self, env: &mut Env, conversation: Id, target: Id, kind: &str, body: &B, change: ChangeKind) -> Result<()> {
        let ev = self.send_content(env, conversation, kind, body)?;
        self.effects.push(Effect::Change(Change { conversation, sender: ev.sender, target, created_at: ev.created_at, kind: change }));
        Ok(())
    }

    /// Sends conversation content (§5.4) to its members and to self.
    fn send_content<B: Serialize>(&mut self, env: &mut Env, conversation: Id, kind: &str, body: &B) -> Result<Event> {
        let mut to = vec![self.self_recipient()?];
        to.extend(self.others(conversation)?);
        let (ev, reqs) = self.event_to(env, conversation, kind, body, &to)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));
        Ok(ev)
    }

    /// A conversation's other members: the peer, or the group's.
    fn others(&self, conversation: Id) -> Result<Vec<Recipient>> {
        if let Some(g) = self.state.groups.get(&conversation) {
            if g.status != GroupStatus::Joined {
                return Err(ActionError::Unreachable);
            }
            Ok(g.state.members.iter().filter(|m| m.profile != self.me()).filter_map(|m| Some((m.profile, m.relay.clone()?, m.send_token?))).collect())
        } else {
            let peer = self.dm_peer(&conversation).ok_or(ActionError::UnknownPeer)?;
            Ok(vec![self.peer_recipient(&peer).ok_or(ActionError::Unreachable)?])
        }
    }

    /// Tells every contact this device came to the foreground or left it
    /// (§5.4): quiet, kept a minute (online) or a day (left), and not kept
    /// as seen.
    pub fn presence(&mut self, env: &mut Env, online: bool) -> Result<()> {
        let to: Vec<Recipient> = self.state.peers.keys().filter_map(|k| self.peer_recipient(k)).collect();
        for (key, dest, token) in to {
            let conv = event::dm_conversation_id(&self.me(), &key);
            let ev = Event::new(self.me(), conv, (env.random)(), env.now, kind::PRESENCE, &PresenceBody { online });
            let signed = event::sign(&self.keys, &ev)?;
            let packet = packet::seal(&signed, &key, (env.random)())?;
            self.enqueue(
                Request::new(dest, Op::Submit { token, packet, quiet: true, ttl: Some(if online { PRESENCE_ONLINE_TTL } else { PRESENCE_TTL }) })
                    .tagged(RefusedKind::Peer),
            );
        }
        Ok(())
    }

    /// Tells the conversation's other members this profile is typing
    /// (§5.4): quiet, short-lived, and not kept as seen.
    pub fn typing(&mut self, env: &mut Env, conversation: Id) -> Result<()> {
        let to = self.others(conversation)?;
        let tag = if self.state.groups.contains_key(&conversation) { RefusedKind::Group } else { RefusedKind::Peer };
        let ev = Event::new(self.me(), conversation, (env.random)(), env.now, kind::TYPING, &TypingBody {});
        let signed = event::sign(&self.keys, &ev)?;
        for (key, dest, token) in to {
            let packet = packet::seal(&signed, &key, (env.random)())?;
            self.enqueue(Request::new(dest, Op::Submit { token, packet, quiet: true, ttl: Some(TYPING_TTL) }).tagged(tag));
        }
        Ok(())
    }

    /// The peer whose direct conversation this is.
    fn dm_peer(&self, conv: &Id) -> Option<ProfileKey> {
        self.state.peers.keys().find(|k| event::dm_conversation_id(&self.me(), k) == *conv).copied()
    }

    // --- groups (§5.3) -------------------------------------------------------

    /// This profile's own member entry for the group `group_id`.
    fn my_member(&self, group_id: &Id) -> Result<Member> {
        let c = self.creds()?;
        Ok(Member { relay: Some(c.destination()), profile: self.me(), send_token: Some(c.group_token(group_id)) })
    }

    /// The real `group_id` of the group with conversation ID `conv`.
    fn group_id(&self, conv: &Id) -> Result<Id> {
        Ok(self.state.groups.get(conv).ok_or(ActionError::UnknownGroup)?.state.group_id)
    }

    pub fn create_group(&mut self, env: &mut Env, name: Option<String>, members: &[ProfileKey]) -> Result<Id> {
        let creds = self.ready_creds()?;
        let gid = (env.random)();
        let st = GroupState { v: 0, name, owner: self.me(), avatar: None, members: self.member_list(&gid, &[], members)?, group_id: gid };
        st.validate()?;
        let reqs = self.publish(env, st)?;
        self.enqueue(Request::new(creds.destination(), Op::Register { token: creds.group_token(&gid) }).then_enqueue(reqs));
        Ok(event::group_conversation_id(&gid))
    }

    /// Owner: replace the member list (§5.3), keeping known entries.
    pub fn set_group_members(&mut self, env: &mut Env, gid: &Id, members: &[ProfileKey]) -> Result<()> {
        let mut st = self.owned_group(gid)?;
        st.members = self.member_list(&st.group_id, &st.members, members)?;
        self.republish(env, st)
    }

    /// Owner: set or remove the group's picture (§5.3). The adapter seals
    /// and uploads the picture's blob first, like a file's.
    pub fn set_group_avatar(&mut self, env: &mut Env, gid: &Id, avatar: Option<GroupAvatar>) -> Result<()> {
        let mut st = self.owned_group(gid)?;
        st.avatar = avatar;
        self.republish(env, st)
    }

    /// A copy of the state of a group this profile owns, to change.
    fn owned_group(&self, gid: &Id) -> Result<GroupState> {
        self.ready_creds()?;
        let g = self.state.groups.get(gid).ok_or(ActionError::UnknownGroup)?;
        if g.state.owner != self.me() {
            return Err(ActionError::NotOwner);
        }
        Ok(g.state.clone())
    }

    fn republish(&mut self, env: &mut Env, st: GroupState) -> Result<()> {
        st.validate()?;
        let reqs = self.publish(env, st)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));
        Ok(())
    }

    /// Sorted members: self, plus each listed peer with any entry it had.
    fn member_list(&self, group_id: &Id, old: &[Member], keys: &[ProfileKey]) -> Result<Vec<Member>> {
        let mut out = vec![self.my_member(group_id)?];
        for k in keys.iter().filter(|k| **k != self.me()) {
            // A blocked peer is still a peer; only a removed one is no peer.
            if self.state.peers.get(k).is_none_or(|p| p.removed) {
                return Err(ActionError::UnknownPeer);
            }
            let m = old.iter().find(|m| m.profile == *k).cloned();
            out.push(m.unwrap_or(Member { relay: None, profile: *k, send_token: None }));
        }
        out.sort_by_key(|a| a.profile);
        out.dedup_by(|a, b| a.profile == b.profile);
        Ok(out)
    }

    /// Owner: sign and store a new state; returns its submissions to the old
    /// and new members and self.
    fn publish(&mut self, env: &mut Env, st: GroupState) -> Result<Vec<Request>> {
        let gid = event::group_conversation_id(&st.group_id);
        let mut keys: Vec<ProfileKey> = st.members.iter().map(|m| m.profile).collect();
        if let Some(g) = self.state.groups.get(&gid) {
            keys.extend(g.state.members.iter().map(|m| m.profile));
        }
        keys.sort();
        keys.dedup();
        let mut to = vec![self.self_recipient()?];
        to.extend(keys.iter().filter(|k| **k != self.me()).filter_map(|k| self.member_recipient(k)));
        let (ev, signed) = self.sign(env, gid, kind::GROUP_STATE, &st)?;
        if let Some(g) = self.state.groups.get(&gid) {
            self.notice(&g.state.clone(), &st, &ev, ev.created_at);
        }
        let status_at = self.state.groups.get(&gid).map_or(env.now, |g| g.status_at);
        self.state.groups.insert(gid, Group { signed: signed.clone(), state: st, created_at: ev.created_at, status: GroupStatus::Joined, status_at });
        let mut reqs = self.submits(env, &signed, kind::GROUP_STATE, &to)?;
        self.tag_requests(gid, kind::GROUP_STATE, &mut reqs);
        Ok(reqs)
    }

    /// Member: register the group token, then send `group-join` to the owner.
    fn join_requests(&mut self, env: &mut Env, gid: &Id) -> Result<Vec<Request>> {
        let creds = self.creds()?;
        let owner = self.state.groups.get(gid).ok_or(ActionError::UnknownGroup)?.state.owner;
        let to = self.peer_recipient(&owner).ok_or(ActionError::Unreachable)?;
        let group_id = self.group_id(gid)?;
        let me = self.my_member(&group_id)?;
        let join = GroupJoin { relay: me.relay, send_token: me.send_token };
        let (_, reqs) = self.event_to(env, *gid, kind::GROUP_JOIN, &join, &[to])?;
        Ok(vec![Request::new(creds.destination(), Op::Register { token: creds.group_token(&group_id) }).then_enqueue(reqs)])
    }

    /// Member: accept a pending group.
    pub fn join_group(&mut self, env: &mut Env, gid: &Id) -> Result<()> {
        let creds = self.ready_creds()?;
        let g = self.state.groups.get(gid).ok_or(ActionError::UnknownGroup)?;
        if g.state.owner == self.keys.profile_key {
            return Err(ActionError::IsOwner);
        }
        // Removed or left: only a new state listing it lets it back (§5.3).
        let listed = g.state.member(&self.keys.profile_key).cloned().ok_or(ActionError::NotMember)?;
        let (owner, group_id) = (g.state.owner, g.state.group_id);
        // A refused join leaves the group as it was.
        let to = self.peer_recipient(&owner).ok_or(ActionError::Unreachable)?;
        let mine = self.my_member(&group_id)?;
        let listed_ours = listed == mine;
        // The relay re-activates an existing token, so registering is idempotent.
        let mut register = Request::new(creds.destination(), Op::Register { token: creds.group_token(&group_id) });
        if !listed_ours {
            let join = GroupJoin { relay: mine.relay, send_token: mine.send_token };
            let (_, reqs) = self.event_to(env, *gid, kind::GROUP_JOIN, &join, &[to])?;
            register = register.then_enqueue(reqs);
        }
        self.enqueue(register);
        let g = self.state.groups.get_mut(gid).expect("known");
        g.status = GroupStatus::Joined;
        g.status_at = env.now;
        let record = Self::group_record(g);
        self.sync_now(env, vec![record])
    }

    /// Member: decline or leave a group.
    pub fn leave_group(&mut self, env: &mut Env, gid: &Id) -> Result<()> {
        let creds = self.ready_creds()?;
        let g = self.state.groups.get_mut(gid).ok_or(ActionError::UnknownGroup)?;
        if g.state.owner == self.keys.profile_key {
            return Err(ActionError::IsOwner);
        }
        g.status = GroupStatus::Left;
        g.status_at = env.now;
        let (owner, record) = (g.state.owner, Self::group_record(g));
        self.enqueue(Request::new(creds.destination(), Op::Revoke { token: creds.group_token(&self.group_id(gid)?) }));
        if let Some(to) = self.peer_recipient(&owner) {
            let (_, reqs) = self.event_to(env, *gid, kind::GROUP_JOIN, &GroupJoin::default(), &[to])?;
            reqs.into_iter().for_each(|r| self.enqueue(r));
        }
        self.sync_now(env, vec![record])
    }
}
