//! Groups (§5.3): the owner's actions (`create_group`, `set_group_members`,
//! `set_group_name`, `set_group_avatar`), the member's (`join_group`, `leave_group`) and the
//! receive path (`accept_group_state`, `notice`, `on_group_content`,
//! `apply_joins`). Invariants: only the owner changes a group; only a state
//! newer than the held one is accepted; every device derives the same notice
//! from the same state change. `recv.rs` routes `GROUP_STATE`, `GROUP_JOIN`
//! and group content here.

use crate::net::{Op, Request};
use crate::recv::is_content;
use crate::state::{Group, Id, Peer};
use crate::{ActionError, Core, Effect, Env, GroupChange, Result};
use qxp_protocol::event::{self, Event, kind};
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::*;

impl Core {
    // --- groups (§5.3) -------------------------------------------------------

    /// This profile's own member entry for the group `group_id`.
    pub(crate) fn my_member(&self, group_id: &Id) -> Result<Member> {
        let c = self.creds()?;
        Ok(Member { relay: Some(c.destination()), profile: self.me(), send_token: Some(c.group_token(group_id)), relay_epoch: self.state.me.relay_epoch })
    }

    /// The real `group_id` of the group with conversation ID `conv`.
    fn group_id(&self, conv: &Id) -> Result<Id> {
        Ok(self.state.groups.get(conv).ok_or(ActionError::UnknownGroup)?.state.group_id)
    }

    /// Owner: creates a group named `name` with `members` (§5.3), registers
    /// the group token and publishes the first state. Returns the group's
    /// conversation ID (as `join_group` and `set_group_members` take it).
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

    /// Owner: rename the group (§5.3). An empty name clears it, so no client
    /// has to normalize and `Some("")` never reaches the wire.
    pub fn set_group_name(&mut self, env: &mut Env, gid: &Id, name: Option<String>) -> Result<()> {
        let mut st = self.owned_group(gid)?;
        st.name = name.filter(|n| !n.is_empty());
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
            out.push(m.unwrap_or(Member { relay: None, profile: *k, send_token: None, relay_epoch: 0 }));
        }
        out.sort_by_key(|a| a.profile);
        out.dedup_by(|a, b| a.profile == b.profile);
        Ok(out)
    }

    /// Owner: sign and store a new state; returns its submissions to the old
    /// and new members and self.
    pub(crate) fn publish(&mut self, env: &mut Env, st: GroupState) -> Result<Vec<Request>> {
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
    pub(crate) fn join_requests(&mut self, env: &mut Env, gid: &Id) -> Result<Vec<Request>> {
        let creds = self.creds()?;
        let owner = self.state.groups.get(gid).ok_or(ActionError::UnknownGroup)?.state.owner;
        let to = self.peer_recipient(&owner).ok_or(ActionError::Unreachable)?;
        let group_id = self.group_id(gid)?;
        let me = self.my_member(&group_id)?;
        let join = GroupJoin { relay: me.relay, send_token: me.send_token, relay_epoch: me.relay_epoch };
        let (_, reqs) = self.event_to(env, *gid, kind::GROUP_JOIN, &join, &[to])?;
        Ok(vec![Request::new(creds.destination(), Op::Register { token: creds.group_token(&group_id) }).then_enqueue(reqs)])
    }

    /// Member: accepts a pending group (§5.3): registers the group token
    /// and, unless the group already lists this profile with its own entry,
    /// sends `group-join` to the owner; syncs the new status to the
    /// profile's other devices.
    pub fn join_group(&mut self, env: &mut Env, gid: &Id) -> Result<()> {
        let creds = self.ready_creds()?;
        let g = self.state.groups.get(gid).ok_or(ActionError::UnknownGroup)?;
        if g.state.owner == self.keys.profile_key {
            return Err(ActionError::IsOwner);
        }
        // Removed or left: only a new state listing it lets it back (§5.3).
        let listed = g.state.member(&self.keys.profile_key).cloned().ok_or(ActionError::NotMember)?;
        let group_id = g.state.group_id;
        let mine = self.my_member(&group_id)?;
        let listed_ours = listed == mine;
        if listed_ours {
            // The relay re-activates an existing token, so registering is idempotent.
            self.enqueue(Request::new(creds.destination(), Op::Register { token: creds.group_token(&group_id) }));
        } else {
            let reqs = self.join_requests(env, gid)?;
            reqs.into_iter().for_each(|r| self.enqueue(r));
        }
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

    // --- groups (§5.3) -------------------------------------------------------

    /// Applies a group-state event if §5.3 accepts it. From device sync, the
    /// other device already did the relay work, so only the state is stored.
    pub(crate) fn accept_group_state(&mut self, env: &mut Env, signed: &[u8], ev: &Event, at: u64, from_sync: bool) {
        let me = self.me();
        let Ok(mut st) = ev.body_as::<GroupState>() else { return };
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
        // A stale device's group state must not downgrade newer member relays.
        if let Some(old) = self.state.groups.get(&gid) {
            for m in &mut st.members {
                if let Some(o) = old.state.member(&m.profile)
                    && o.relay_epoch > m.relay_epoch
                {
                    *m = o.clone();
                }
            }
        }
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

    pub(crate) fn on_group_content(&mut self, ev: &Event, at: u64) {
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
                } else if join.relay_epoch >= st.members[i].relay_epoch {
                    st.members[i].relay = join.relay;
                    st.members[i].send_token = join.send_token;
                    st.members[i].relay_epoch = join.relay_epoch;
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
