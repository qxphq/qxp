//! Receiving: open, verify, authorize, apply (§4 steps 1–3).

use crate::net::{Op, Request};
use crate::state::*;
use crate::{Change, ChangeKind, Core, Effect, Env, GroupChange, Message, Receipt};
use qxp_protocol::event::{self, Event, kind};
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::packet;
use qxp_protocol::types::*;

/// Conversation content (§5.4): text and changes to it.
fn is_content(kind: &str) -> bool {
    matches!(kind, kind::TEXT | kind::REACTION | kind::EDIT | kind::DELETE | kind::RECEIPT)
}

fn is_bootstrap(kind: &str) -> bool {
    kind == kind::PEER_HELLO || kind == kind::PEER_ACCEPT
}

impl Core {
    /// `request`: the item's position, if it is a contact request (§3.4).
    pub(crate) fn receive(&mut self, env: &mut Env, packet: &[u8], request: Option<u64>) {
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
        if !applies || self.state.seen.insert((ev.sender, ev.message_id), env.now).is_some() {
            return;
        }
        if ev.sender != me && !is_bootstrap(&ev.kind) {
            self.retire_invites(env, &ev.sender);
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
    fn emit_content(&mut self, ev: &Event, at: u64) {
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
    fn retire_invites(&mut self, env: &mut Env, sender: &ProfileKey) {
        let Ok(creds) = self.creds() else { return };
        let mut tokens = vec![];
        let mut records = vec![];
        for inv in self.state.invites.values_mut() {
            if inv.consumed_by.as_ref() == Some(sender) {
                inv.consumed_by = None;
                tokens.push(inv.invite.send_token);
                records.push(Self::invite_record(inv));
            }
        }
        for token in tokens {
            self.enqueue(Request::new(creds.destination(), Op::Revoke { token }));
        }
        for record in records {
            let _ = self.sync_now(env, vec![record]);
        }
    }

    // --- handshake (§3.1) ----------------------------------------------------

    fn on_hello(&mut self, env: &mut Env, ev: &Event, at: u64) {
        let Ok(hello) = ev.body_as::<PeerHello>() else { return };
        let k = ev.sender;
        if hello.validate().is_err() {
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
                if let Some(old) = self.state.requests.insert(k, PendingRequest { hello, at, mailbox, position }) {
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
        let readded = !p.blocked && at >= p.removed_at && (p.removed || at > p.removed_at);
        if readded {
            p.removed = false;
            p.removed_at = at;
        }
        p.apply_destination(at, hello.relay.clone(), hello.send_token);
        let data = ProfileUpdate { bio: hello.bio, name: hello.name, avatar: hello.avatar };
        p.apply_profile(at, data);
        let Ok(creds) = self.creds() else { return };
        let me = &self.state.me;
        let accept =
            PeerAccept { bio: me.bio.clone(), name: me.name.clone(), relay: creds.destination(), avatar: me.avatar.clone(), send_token: creds.peer_token(&k) };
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
            p.apply_destination(at, accept.relay, accept.send_token);
            let data = ProfileUpdate { bio: accept.bio, name: accept.name, avatar: accept.avatar };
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

    // --- device sync (§5.2) --------------------------------------------------

    fn on_sync_request(&mut self, env: &mut Env) {
        let records = self.all_records();
        if let Ok(reqs) = self.sync(env, records) {
            reqs.into_iter().for_each(|r| self.enqueue(r));
        }
    }

    fn on_sync(&mut self, env: &mut Env, ev: &Event) {
        let Ok(records) = ev.body_as::<DeviceSync>().and_then(|s| s.records()) else { return };
        let had = !records.is_empty();
        let now = env.now;
        for r in records {
            match r {
                SyncRecord::Profile(r) => {
                    let at = r.settings_at.min(now);
                    if at > self.state.me.settings_at {
                        self.state.me.settings = r.settings;
                        self.state.me.settings_at = at;
                    }
                    let at = r.updated_at.min(now);
                    if at > self.state.me.updated_at {
                        let me = &mut self.state.me;
                        (me.name, me.bio, me.avatar, me.updated_at) = (r.name, r.bio, r.avatar, at);
                        let moved = r.relay.filter(|d| self.state.relay.as_ref().is_none_or(|c| c.origin != d.url));
                        if let Some(d) = moved {
                            self.state.relay = Some(RelayState { origin: d.url, cursor: 0, ready: true, max_ttl: 0 });
                            self.state.mailbox_gone = false;
                            self.state.expiry = None;
                        }
                    }
                }
                SyncRecord::Peer(r) => {
                    let p = self.state.peers.entry(r.profile).or_default();
                    let at = r.updated_at.min(now);
                    if at > p.updated_at || (p.updated_at == 0 && p.relay.is_none()) {
                        p.relay = r.relay;
                        p.send_token = r.send_token;
                        p.name = r.name;
                        p.bio = r.bio;
                        p.avatar = r.avatar;
                        p.updated_at = at;
                    }
                    let at = r.blocked_at.min(now);
                    if at > p.blocked_at {
                        p.blocked = r.blocked;
                        p.blocked_at = at;
                    }
                    let at = r.removed_at.min(now);
                    if at > p.removed_at {
                        p.removed = r.removed;
                        p.removed_at = at;
                    }
                }
                SyncRecord::Invite(r) => {
                    if r.invite.profile != self.me() {
                        continue;
                    }
                    let inv = self.state.invites.entry(r.invite.secret).or_insert(Invite { invite: r.invite, consumed: false, consumed_by: None });
                    inv.consumed |= r.consumed;
                    if r.consumed_by.is_some() || inv.consumed_by.is_some() {
                        inv.consumed_by = r.consumed_by;
                    }
                }
                SyncRecord::Device(r) => self.on_device_record(env, r),
                SyncRecord::Group(r) => {
                    let Ok(v) = event::verify(&r.event) else { continue };
                    let at = v.event.created_at.min(now);
                    let gid = v.event.conversation_id;
                    if v.event.kind == kind::GROUP_STATE {
                        self.accept_group_state(env, &r.event, &v.event, at, true);
                    }
                    let Some(g) = self.state.groups.get_mut(&gid) else { continue };
                    let status_at = r.status_at.min(now);
                    if status_at > g.status_at && g.state.owner != self.keys.profile_key {
                        g.status = r.status;
                        g.status_at = status_at;
                    }
                }
            }
        }
        if had && self.state.me.profile_unknown {
            self.state.me.profile_unknown = false;
            self.state.reread = true;
        }
    }

    // --- groups (§5.3) -------------------------------------------------------

    /// Applies a group-state event if §5.3 accepts it. From device sync, the
    /// other device already did the relay work, so only the state is stored.
    pub(crate) fn accept_group_state(&mut self, env: &mut Env, signed: &[u8], ev: &Event, at: u64, from_sync: bool) {
        let me = self.me();
        let Ok(st) = ev.body_as::<GroupState>() else { return };
        if st.validate().is_err() || ev.sender != st.owner || ev.conversation_id != event::group_conversation_id(&st.group_id) {
            return;
        }
        let gid = ev.conversation_id;
        let (status, status_at) = match self.state.groups.get(&gid) {
            None => {
                let owner_ok = st.owner == me || self.state.peers.get(&st.owner).is_some_and(Peer::is_active);
                if !owner_ok || st.member(&me).is_none() {
                    return;
                }
                if st.owner == me { (GroupStatus::Joined, at) } else { (GroupStatus::Pending, 0) }
            }
            Some(g) => {
                if g.state.owner != st.owner || at <= g.created_at {
                    return;
                }
                (g.status, g.status_at)
            }
        };
        // Shown only to members in the group: not while still asked or after leaving.
        if let Some(old) = self.state.groups.get(&gid)
            && status == GroupStatus::Joined
        {
            self.notice(&old.state.clone(), &st, ev, at);
        }
        let listed = st.member(&me).cloned();
        let mut g = Group { signed: signed.to_vec(), state: st, created_at: at, status, status_at };
        if g.state.owner == me {
            self.state.groups.insert(gid, g);
            return;
        }
        let mut join = false;
        match (listed, g.status) {
            (None, s) => {
                if s == GroupStatus::Joined
                    && !from_sync
                    && let Ok(c) = self.creds()
                {
                    self.enqueue(Request::new(c.destination(), Op::Revoke { token: c.group_token(&g.state.group_id) }));
                }
                if at > g.status_at {
                    g.status = GroupStatus::Pending;
                    g.status_at = at;
                }
            }
            // Blocking or removing the owner stops the asking (§5.3).
            (Some(_), GroupStatus::Pending) => {
                if self.state.peers.get(&g.state.owner).is_some_and(Peer::is_active) {
                    self.effects.push(Effect::GroupInvite(gid));
                }
            }
            (Some(m), GroupStatus::Joined) => join = !from_sync && self.my_member(&g.state.group_id).is_ok_and(|me| me != m),
            (Some(_), GroupStatus::Left) => {}
        }
        self.state.groups.insert(gid, g);
        if join && let Ok(reqs) = self.join_requests(env, &gid) {
            reqs.into_iter().for_each(|r| self.enqueue(r));
        }
    }

    /// Notes what changed from `old` to `new`, if anything (§5.3).
    pub(crate) fn notice(&mut self, old: &GroupState, new: &GroupState, ev: &Event, at: u64) {
        let mut changes = Vec::new();
        if old.name != new.name {
            changes.push(GroupChange::Name(new.name.clone()));
        }
        if old.avatar != new.avatar {
            changes.push(GroupChange::Avatar(new.avatar.is_some()));
        }
        for m in &new.members {
            match old.member(&m.profile) {
                None => changes.push(GroupChange::Added(m.profile)),
                Some(o) if o.relay.is_none() && m.relay.is_some() => changes.push(GroupChange::Joined(m.profile)),
                Some(_) => {}
            }
        }
        changes.extend(old.members.iter().filter(|m| new.member(&m.profile).is_none()).map(|m| GroupChange::Gone(m.profile)));
        if !changes.is_empty() {
            self.effects.push(Effect::GroupNotice {
                conversation: event::group_conversation_id(&new.group_id),
                sender: ev.sender,
                message_id: ev.message_id,
                created_at: at,
                changes,
            });
        }
    }

    fn on_group_content(&mut self, ev: &Event, at: u64) {
        let me = self.me();
        let g = &self.state.groups[&ev.conversation_id];
        if g.state.member(&ev.sender).is_none() {
            return;
        }
        match ev.kind.as_str() {
            k if is_content(k) && g.status == GroupStatus::Joined => self.emit_content(ev, at),
            kind::GROUP_JOIN if g.state.owner == me && ev.sender != me => {
                let Ok(join) = ev.body_as::<GroupJoin>() else { return };
                if join.validate().is_err() {
                    return;
                }
                // Applied when read up to date (`apply_joins`): the latest
                // state may still be on its way.
                self.state.joins.entry(ev.conversation_id).or_default().insert(ev.sender, join);
            }
            _ => {}
        }
    }
}

impl Core {
    /// Owner, once the mailbox is read up to date: puts the noted joins
    /// into each group's latest state, and publishes it if that changes it
    /// (§5.3). A device that was behind now holds the latest state, so it
    /// does not undo changes made since.
    pub(crate) fn apply_joins(&mut self, env: &mut Env) {
        let me = self.me();
        for (gid, joins) in std::mem::take(&mut self.state.joins) {
            let Some(g) = self.state.groups.get(&gid).filter(|g| g.state.owner == me) else { continue };
            let mut st = g.state.clone();
            for (k, join) in joins {
                let Some(i) = st.members.iter().position(|m| m.profile == k) else { continue };
                if join.is_leave() {
                    st.members.remove(i);
                } else {
                    st.members[i].relay = join.relay;
                    st.members[i].send_token = join.send_token;
                }
            }
            if st != g.state
                && let Ok(reqs) = self.publish(env, st)
            {
                reqs.into_iter().for_each(|r| self.enqueue(r));
            }
        }
    }
}
