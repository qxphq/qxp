//! Receiving (§4 steps 1–4): step 1 `packet::open`, step 2 `event::verify`,
//! step 3 the authorization chain below, step 4 apply (here) and then the
//! cursor advance in `lib.rs`'s `on_read`. By §5.4 kind: `peer-hello` /
//! `peer-accept` to `on_hello` / `on_accept`, `profile-update` to
//! `on_profile_update`, content (`is_content`) to `emit_content`, `typing`
//! and `presence` to their handlers, `group-state` / group content to
//! `groups.rs`, `device-sync` / `device-sync-request` and device records to
//! `sync.rs`, and the three `history-*` kinds to `history.rs`.

use crate::net::{Op, Request};
use crate::state::*;
use crate::{Change, ChangeKind, Core, Effect, Env, Message, Receipt};
use qxp_protocol::event::{self, Event, kind};
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::packet;
use qxp_protocol::types::*;

/// Conversation content (§5.4): text, reactions, edits, deletes and
/// receipts — every kind any member of the conversation may send, routed
/// per membership (not the author-only kinds).
pub(crate) fn is_content(kind: &str) -> bool {
    matches!(kind, kind::TEXT | kind::REACTION | kind::EDIT | kind::DELETE | kind::RECEIPT)
}

fn is_bootstrap(kind: &str) -> bool {
    kind == kind::PEER_HELLO || kind == kind::PEER_ACCEPT
}

impl Core {
    /// `request`: the item's position, if it is a contact request (§3.4).
    pub(crate) fn receive(&mut self, env: &mut Env, packet: &[u8], request: Option<u64>) {
        // §4 step 1: open the packet for this profile; step 2: verify the
        // event's signature. A failure of either is ignored, not fatal.
        let opened = packet::open(packet, &self.keys).ok().and_then(|s| event::verify(&s).ok());
        if let Some(position) = request {
            return self.on_request(env, opened.map(|v| v.event), position);
        }
        let Some(v) = opened else { return };
        let signed = v.signed;
        let ev = v.event;
        // §5.4: any event from a contact says when they were last seen.
        if ev.kind != kind::PRESENCE && ev.sender != self.me() && self.state.peers.get(&ev.sender).is_some_and(Peer::is_active) {
            self.effects.push(Effect::Seen { sender: ev.sender, at: ev.created_at.min(env.now) });
        }
        if ev.kind == kind::TYPING {
            return self.on_typing(env, &ev);
        }
        if ev.kind == kind::PRESENCE {
            return self.on_presence(env, &ev);
        }
        // §0.4: a sender clock ahead of ours counts as ours.
        let at = ev.created_at.min(env.now);
        let me = self.me();
        let self_conv = ev.conversation_id == event::self_conversation_id(&me);
        // Events this device cannot apply yet (unknown sender or group) are
        // not marked seen, so a re-read after device sync (§1.2) applies them.
        // §4 step 3: the authorization chain. A bootstrap event is accepted
        // only where it belongs; content only from a peer that is active (or
        // self-copy), and so on.
        let applies = if self.state.me.profile_unknown {
            self_conv && ev.sender == me && ev.kind == kind::DEVICE_SYNC
        } else if self_conv {
            ev.sender == me
        } else if ev.kind == kind::GROUP_STATE {
            self.state.groups.contains_key(&ev.conversation_id) || ev.sender == me || self.state.peers.get(&ev.sender).is_some_and(Peer::is_active)
        } else if self.state.groups.contains_key(&ev.conversation_id) {
            true
        } else if ev.sender == me {
            is_content(&ev.kind)
        } else if ev.conversation_id == event::dm_conversation_id(&me, &ev.sender) {
            match ev.kind.as_str() {
                kind::PEER_HELLO | kind::PEER_ACCEPT => true,
                _ if self.state.peers.get(&ev.sender).is_none_or(|p| !p.is_active()) => false,
                k if is_content(k) => true,
                kind::PROFILE_UPDATE => true,
                _ => false,
            }
        } else {
            false
        };
        // §4 step 4: apply (duplicates are dropped here, by `seen`).
        if !applies || self.state.seen.insert((ev.sender, ev.message_id), env.now).is_some() {
            return;
        }
        if ev.sender != me && !is_bootstrap(&ev.kind) {
            self.retire_invites(&ev.sender);
        }
        if self_conv {
            if ev.sender == me {
                match ev.kind.as_str() {
                    kind::DEVICE_SYNC => self.on_sync(env, &ev),
                    kind::DEVICE_SYNC_REQUEST => self.on_sync_request(env),
                    _ => self.on_history(&ev, at),
                }
            }
        } else if ev.kind == kind::GROUP_STATE {
            self.accept_group_state(env, &signed, &ev, at, false);
        } else if self.state.groups.contains_key(&ev.conversation_id) {
            self.on_group_content(&ev, at);
        } else if ev.sender == me {
            // Self-copy of direct-message content.
            if is_content(&ev.kind) {
                self.emit_content(&ev, at);
            }
        } else if ev.conversation_id == event::dm_conversation_id(&me, &ev.sender) {
            match ev.kind.as_str() {
                kind::PEER_HELLO => self.on_hello(env, &ev, at),
                kind::PEER_ACCEPT => self.on_accept(&ev, at),
                _ if self.state.peers.get(&ev.sender).is_none_or(|p| !p.is_active()) => {}
                k if is_content(k) => self.emit_content(&ev, at),
                kind::PROFILE_UPDATE => self.on_profile_update(&ev, at),
                _ => {}
            }
        }
    }

    /// Shows that a member is typing, if it is recent (§5.4). A repeat
    /// does no harm, so it is not kept as seen.
    fn on_typing(&mut self, env: &Env, ev: &Event) {
        let me = self.me();
        if ev.sender == me || ev.created_at.saturating_add(TYPING_TTL) < env.now {
            return;
        }
        let conv = ev.conversation_id;
        let member = match self.state.groups.get(&conv) {
            Some(g) => g.status == GroupStatus::Joined && g.state.member(&ev.sender).is_some(),
            None => conv == event::dm_conversation_id(&me, &ev.sender) && self.state.peers.get(&ev.sender).is_some_and(Peer::is_active),
        };
        if member {
            self.effects.push(Effect::Typing { conversation: conv, sender: ev.sender });
        }
    }

    /// A contact came to the foreground or left it (§5.4). Only in its
    /// direct conversation; repeats do no harm, so it is not kept as seen.
    fn on_presence(&mut self, env: &Env, ev: &Event) {
        let me = self.me();
        let Ok(b) = ev.body_as::<PresenceBody>() else { return };
        if ev.conversation_id == event::dm_conversation_id(&me, &ev.sender) && self.state.peers.get(&ev.sender).is_some_and(Peer::is_active) {
            // §0.4: a sender clock ahead of ours counts as ours.
            self.effects.push(Effect::Presence { sender: ev.sender, online: b.online, at: ev.created_at.min(env.now) });
        }
    }

    /// Hands text, or a change to it, to the adapter (§5.4), dated `at`:
    /// `created_at` capped at this device's clock (§0.4).
    pub(crate) fn emit_content(&mut self, ev: &Event, at: u64) {
        let change = |target, kind| Effect::Change(Change { conversation: ev.conversation_id, sender: ev.sender, target, created_at: at, kind });
        let effect = match ev.kind.as_str() {
            kind::TEXT => {
                let Ok(text) = ev.body_as::<TextBody>() else { return };
                if text.validate().is_err() {
                    return;
                }
                Effect::Message(Message { conversation: ev.conversation_id, sender: ev.sender, message_id: ev.message_id, created_at: at, text })
            }
            kind::REACTION => {
                let Ok(b) = ev.body_as::<ReactionBody>() else { return };
                if b.validate().is_err() {
                    return;
                }
                change(b.message, ChangeKind::React(b.emoji))
            }
            kind::EDIT => {
                let Ok(b) = ev.body_as::<EditBody>() else { return };
                if b.validate().is_err() {
                    return;
                }
                change(b.message, ChangeKind::Edit(b.text))
            }
            kind::DELETE => {
                let Ok(b) = ev.body_as::<DeleteBody>() else { return };
                change(b.message, ChangeKind::Delete)
            }
            kind::RECEIPT => {
                let Ok(b) = ev.body_as::<ReceiptBody>() else { return };
                Effect::Receipt(Receipt { conversation: ev.conversation_id, sender: ev.sender, target: b.message, read: b.read, created_at: at })
            }
            _ => return,
        };
        self.effects.push(effect);
    }

    /// §3.1: the initiator moved past bootstrap, so its invitation token goes.
    fn retire_invites(&mut self, sender: &ProfileKey) {
        let Ok(creds) = self.creds() else { return };
        // `consumed_by` stays: it is the initiator that consumed the
        // invitation, and a record that omits it does not unlearn it (§5.2).
        let tokens: Vec<_> = self
            .state
            .invites
            .values_mut()
            .filter(|inv| !inv.revoked && inv.consumed_by.as_ref() == Some(sender))
            .map(|inv| {
                inv.revoked = true;
                inv.invite.send_token
            })
            .collect();
        for token in tokens {
            self.enqueue(Request::new(creds.destination(), Op::Revoke { token }));
        }
    }

    // --- handshake (§3.1) ----------------------------------------------------

    fn on_hello(&mut self, env: &mut Env, ev: &Event, at: u64) {
        let Ok(hello) = ev.body_as::<PeerHello>() else { return };
        let k = ev.sender;
        if hello.validate().is_err() || self.state.peers.get(&k).is_some_and(|p| p.blocked) {
            return;
        }
        let Some(inv) = self.state.invites.values_mut().find(|i| hello.matches(&i.invite) && (!i.consumed || i.consumed_by == Some(k))) else {
            return;
        };
        inv.consumed = true;
        inv.consumed_by = Some(k);
        let record = Self::invite_record(inv);
        let _ = self.sync_now(env, vec![record]);
        self.answer_hello(env, &k, hello, at, false);
    }

    /// A contact request (§3.4): only a `peer-hello` without `secret`, in the
    /// direct conversation. From a peer it is answered at once; from anyone
    /// else it waits for the user. Anything else, and repeats, are released.
    fn on_request(&mut self, env: &mut Env, ev: Option<Event>, position: u64) {
        let Ok(mailbox) = self.creds().map(|c| c.destination()) else { return };
        let release = Request::new(mailbox.clone(), Op::ReleaseRequest { position });
        let me = self.me();
        let hello = ev.as_ref().and_then(|ev| {
            let ok = ev.kind == kind::PEER_HELLO && ev.sender != me && ev.conversation_id == event::dm_conversation_id(&me, &ev.sender);
            ok.then(|| ev.body_as::<PeerHello>().ok()).flatten()
        });
        let (Some(ev), Some(hello)) = (ev, hello) else { return self.enqueue(release) };
        if hello.secret.is_some() || hello.validate().is_err() || self.state.seen.insert((ev.sender, ev.message_id), env.now).is_some() {
            return self.enqueue(release);
        }
        let k = ev.sender;
        let at = ev.created_at.min(env.now);
        match self.state.peers.get(&k) {
            Some(p) if p.blocked => self.enqueue(release),
            Some(p) if !p.removed => {
                self.answer_hello(env, &k, hello, at, false);
                self.enqueue(release);
            }
            _ => {
                // A newer request from the same sender replaces the older one.
                if let Some(old) = self.state.requests.insert(k, PendingRequest { hello, at, received_at: env.now, mailbox, position }) {
                    self.enqueue(Request::new(old.mailbox, Op::ReleaseRequest { position: old.position }));
                }
                self.effects.push(Effect::ContactRequest(k));
            }
        }
    }

    /// §3.1 Accept: stores the hello's sender as a peer and answers it with
    /// `peer-accept`. `sync`: tell this profile's other devices, which did
    /// not see an invitation consumed.
    pub(crate) fn answer_hello(&mut self, env: &mut Env, k: &ProfileKey, hello: PeerHello, at: u64, sync: bool) {
        // Without its own profile data the accept would clear them for the peer (§1.2).
        if !self.knows_profile() {
            return;
        }
        let k = *k;
        let p = self.state.peers.entry(k).or_default();
        // Removed earlier: a handshake dated at or after the removal adds
        // it again, on every device (§5.2).
        let readded = p.readds(at);
        if readded {
            p.removed = false;
            p.removed_at = at;
        }
        p.apply_destination(at, hello.relay.clone(), hello.send_token, hello.relay_epoch);
        let data = ProfileUpdate { bio: hello.bio, name: hello.name, relay: None, avatar: hello.avatar, send_token: None, relay_epoch: 0 };
        p.apply_profile(at, data);
        let Ok(creds) = self.creds() else { return };
        let me = &self.state.me;
        let accept = PeerAccept {
            bio: me.bio.clone(),
            name: me.name.clone(),
            relay: creds.destination(),
            avatar: me.avatar.clone(),
            send_token: creds.peer_token(&k),
            relay_epoch: me.relay_epoch,
        };
        let to = [(k, hello.relay, hello.send_token)];
        let conv = event::dm_conversation_id(&self.me(), &k);
        let Ok((_, reqs)) = self.event_to(env, conv, kind::PEER_ACCEPT, &accept, &to) else { return };
        self.enqueue(Request::new(creds.destination(), Op::Register { token: accept.send_token }).then_enqueue(reqs));
        if (readded || sync)
            && let Some(record) = self.peer_record(&k)
            && let Ok(reqs) = self.sync(env, vec![record])
        {
            reqs.into_iter().for_each(|r| self.enqueue(r));
        }
    }

    /// §3.1: the inviter's signed snapshot, taken like a profile-update.
    /// It is what changes an existing peer's record after a new scan.
    fn on_accept(&mut self, ev: &Event, at: u64) {
        let Ok(accept) = ev.body_as::<PeerAccept>() else { return };
        if accept.validate().is_err() {
            return;
        }
        if let Some(p) = self.state.peers.get_mut(&ev.sender).filter(|p| p.is_active()) {
            p.apply_destination(at, accept.relay, accept.send_token, accept.relay_epoch);
            let data = ProfileUpdate { bio: accept.bio, name: accept.name, relay: None, avatar: accept.avatar, send_token: None, relay_epoch: 0 };
            p.apply_profile(at, data);
        }
    }

    fn on_profile_update(&mut self, ev: &Event, at: u64) {
        let Ok(up) = ev.body_as::<ProfileUpdate>() else { return };
        if up.validate().is_err() {
            return;
        }
        if let Some(p) = self.state.peers.get_mut(&ev.sender) {
            p.apply_profile(at, up);
        }
    }
}
