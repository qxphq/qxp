//! Device sync (§5.2): this profile's own profile data, peers, invites, groups
//! and devices as `SyncRecord`s — built here, sent between its devices in
//! `device-sync` events, and applied here (`on_sync`). `recv.rs` routes
//! `DEVICE_SYNC` and `DEVICE_SYNC_REQUEST` here; `lib.rs` holds the fields the
//! records copy; `history.rs` keeps §5.5 (message history). Invariant: the
//! newer record wins, capped at the reader's clock (§0.4); a device's own
//! record about itself wins a tie.

use crate::history::{REQUEST_LIFE, truncate};
use crate::net::Request;
use crate::state::{Group, Id, Invite, RelayState};
use crate::{ActionError, Core, Env, Recipient, Result, SYNC_CHUNK};
use qxp_protocol::event::{self, Event, kind};
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::*;
use qxp_protocol::{bounds, cbor};

impl Core {
    // --- device sync (§5.2) --------------------------------------------------

    pub(crate) fn self_record(&self) -> SyncRecord {
        SyncRecord::Profile(SelfRecord {
            bio: self.state.me.bio.clone(),
            name: self.state.me.name.clone(),
            r#type: SelfRecord::TYPE.into(),
            relay: self.creds().ok().map(|c| c.destination()),
            avatar: self.state.me.avatar.clone(),
            settings: self.state.me.settings.clone(),
            updated_at: self.state.me.updated_at,
            relay_epoch: self.state.me.relay_epoch,
            settings_at: self.state.me.settings_at,
        })
    }

    pub(crate) fn peer_record(&self, key: &ProfileKey) -> Option<SyncRecord> {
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
            relay_epoch: p.relay_epoch,
        }))
    }

    pub(crate) fn invite_record(inv: &Invite) -> SyncRecord {
        SyncRecord::Invite(InviteRecord { r#type: InviteRecord::TYPE.into(), invite: inv.invite.clone(), consumed: inv.consumed, consumed_by: inv.consumed_by })
    }

    pub(crate) fn group_record(g: &Group) -> SyncRecord {
        SyncRecord::Group(GroupRecord { r#type: GroupRecord::TYPE.into(), event: g.signed.clone(), status: g.status, status_at: g.status_at })
    }

    /// Every record, peers before groups so group owners are known first.
    pub(crate) fn all_records(&self) -> Vec<SyncRecord> {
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
    pub(crate) fn sync(&mut self, env: &mut Env, records: Vec<SyncRecord>) -> Result<Vec<Request>> {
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

    pub(crate) fn sync_now(&mut self, env: &mut Env, records: Vec<SyncRecord>) -> Result<()> {
        for r in self.sync(env, records)? {
            self.enqueue(r);
        }
        Ok(())
    }

    /// Sends the self record (also to `old_self`, the mailbox the other
    /// devices still read) and a profile-update to every peer; after a relay
    /// move also the waiting contact requests and new group entries.
    pub(crate) fn announce(&mut self, env: &mut Env, old_self: Option<Recipient>, moved: bool) -> Result<()> {
        let mut to = vec![self.self_recipient()?];
        to.extend(old_self);
        let body = DeviceSync::new(&[self.self_record()]);
        let (_, reqs) = self.event_to(env, event::self_conversation_id(&self.me()), kind::DEVICE_SYNC, &body, &to)?;
        reqs.into_iter().for_each(|r| self.enqueue(r));

        let peers: Vec<ProfileKey> = self.state.peers.keys().copied().collect();
        for k in peers {
            if let Some(to) = self.peer_recipient(&k) {
                let body = self.profile_update_for(&k, moved)?;
                let (_, reqs) = self.event_to(env, event::dm_conversation_id(&self.me(), &k), kind::PROFILE_UPDATE, &body, &[to])?;
                reqs.into_iter().for_each(|r| self.enqueue(r));
            }
        }
        if !moved {
            return Ok(());
        }
        // A contact that has not answered yet would answer to the old relay,
        // which this profile no longer reads: ask again from here (§3.3).
        let creds = self.creds()?;
        let waiting: Vec<(ProfileKey, Destination)> = self
            .state
            .peers
            .iter()
            .filter(|(_, p)| p.is_active() && !p.gone && p.send_token.is_none())
            .filter_map(|(k, p)| Some((*k, p.relay.clone()?)))
            .collect();
        for (k, relay) in waiting {
            let me = &self.state.me;
            let hello = PeerHello {
                bio: me.bio.clone(),
                name: me.name.clone(),
                relay: creds.destination(),
                avatar: me.avatar.clone(),
                secret: None,
                send_token: creds.peer_token(&k),
                relay_epoch: me.relay_epoch,
            };
            let req = self.request_to(env, &k, &relay, &hello)?;
            self.enqueue(req);
        }
        let joined: Vec<Id> = self.state.groups.iter().filter(|(_, g)| g.status == GroupStatus::Joined).map(|(id, _)| *id).collect();
        for gid in joined {
            if self.state.groups[&gid].state.owner == self.me() {
                let mut st = self.state.groups[&gid].state.clone();
                let me = self.my_member(&st.group_id)?;
                if let Ok(i) = st.members.binary_search_by(|m| m.profile.cmp(&me.profile)) {
                    st.members[i] = me;
                }
                let reqs = self.publish(env, st)?;
                reqs.into_iter().for_each(|r| self.enqueue(r));
            } else if let Ok(reqs) = self.join_requests(env, &gid) {
                // An owner this profile cannot reach (blocked, removed, gone)
                // is skipped; the other groups still learn the new relay.
                reqs.into_iter().for_each(|r| self.enqueue(r));
            }
        }
        Ok(())
    }

    // --- device sync (§5.2) --------------------------------------------------

    pub(crate) fn on_sync_request(&mut self, env: &mut Env) {
        let records = self.all_records();
        if let Ok(reqs) = self.sync(env, records) {
            reqs.into_iter().for_each(|r| self.enqueue(r));
        }
    }

    pub(crate) fn on_sync(&mut self, env: &mut Env, ev: &Event) {
        let Ok(records) = ev.body_as::<DeviceSync>().and_then(|s| s.records()) else { return };
        let mut has_profile = false;
        let now = env.now;
        for r in records {
            match r {
                SyncRecord::Profile(r) => {
                    has_profile = true;
                    let at = r.settings_at.min(now);
                    if at > self.state.me.settings_at {
                        self.state.me.settings = r.settings;
                        self.state.me.settings_at = at;
                    }
                    let at = r.updated_at.min(now);
                    if r.relay_epoch > self.state.me.relay_epoch
                        && let Some(d) = r.relay
                    {
                        self.state.me.relay_epoch = r.relay_epoch;
                        if self.state.relay.as_ref().is_none_or(|c| c.origin != d.url) {
                            self.state.relay = Some(RelayState { origin: d.url, cursor: 0, ready: true, max_ttl: 0, max_blob: 0 });
                            (self.state.mailbox_gone, self.state.expiry) = (false, None);
                            self.state.invites.retain(|_, i| i.consumed);
                        }
                    }
                    if at > self.state.me.updated_at {
                        let me = &mut self.state.me;
                        (me.name, me.bio, me.avatar, me.updated_at) = (r.name, r.bio, r.avatar, at);
                    }
                }
                SyncRecord::Peer(r) => {
                    let p = self.state.peers.entry(r.profile).or_default();
                    let at = r.updated_at.min(now);
                    if let (Some(relay), Some(token)) = (r.relay.clone(), r.send_token) {
                        p.apply_destination(at, relay, token, r.relay_epoch);
                    }
                    if at > p.updated_at || (p.updated_at == 0 && p.relay.is_none()) {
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
                    let inv =
                        self.state.invites.entry(r.invite.secret).or_insert(Invite { invite: r.invite, consumed: false, consumed_by: None, revoked: false });
                    inv.consumed |= r.consumed;
                    // Monotone like `consumed`: once a device knows who consumed
                    // the invitation, a record that omits it does not unlearn it.
                    if r.consumed_by.is_some() {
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
        if has_profile && self.state.me.profile_unknown {
            self.state.me.profile_unknown = false;
            self.state.reread = true;
        }
    }

    /// Gives this device its ID, once, and a name if it has none yet
    /// (`name`, such as "Firefox · Linux"). Its record goes out with the
    /// next mailbox read. Call on every start.
    pub fn start_device(&mut self, env: &mut Env, name: &str) {
        let id = *self.state.device.get_or_insert_with(|| (env.random)());
        let d = self.state.devices.entry(id).or_default();
        if d.name.is_none() && !name.is_empty() {
            d.name = Some(truncate(name, bounds::NAME));
        }
    }

    /// Renames one of the profile's devices.
    pub fn rename_device(&mut self, env: &mut Env, id: &Id, name: &str) -> Result<()> {
        self.ready_creds()?;
        let d = self.state.devices.get_mut(id).ok_or(ActionError::Invalid("unknown device"))?;
        d.name = Some(truncate(name, bounds::NAME));
        d.updated_at = env.now;
        let record = self.device_record(id).expect("known");
        self.sync_now(env, vec![record])
    }

    /// Removes a lost device from the list; not this one.
    pub fn remove_device(&mut self, env: &mut Env, id: &Id) -> Result<()> {
        self.ready_creds()?;
        if self.state.device == Some(*id) {
            return Err(ActionError::Invalid("this device"));
        }
        let d = self.state.devices.get_mut(id).ok_or(ActionError::Invalid("unknown device"))?;
        d.removed = true;
        d.updated_at = env.now;
        let record = self.device_record(id).expect("known");
        self.sync_now(env, vec![record])
    }

    pub(crate) fn device_record(&self, id: &Id) -> Option<SyncRecord> {
        let d = self.state.devices.get(id)?;
        Some(SyncRecord::Device(DeviceRecord {
            id: *id,
            name: d.name.clone(),
            r#type: DeviceRecord::TYPE.into(),
            removed: d.removed,
            seen_at: d.seen_at,
            updated_at: d.updated_at,
        }))
    }

    /// After a read: sends this device's record if it has not been sent yet;
    /// drops requests nobody answered in time.
    pub(crate) fn touch_device(&mut self, env: &mut Env) {
        let now = env.now;
        self.state.history_requests.retain(|_, a| now.saturating_sub(a.at) < REQUEST_LIFE);
        let Some(id) = self.state.device else { return };
        let d = self.state.devices.entry(id).or_default();
        if d.seen_at != 0 {
            return;
        }
        d.seen_at = now;
        let record = self.device_record(&id).expect("known");
        let _ = self.sync_now(env, vec![record]);
    }

    /// A device record from another device (§5.2).
    pub(crate) fn on_device_record(&mut self, env: &mut Env, r: DeviceRecord) {
        let now = env.now;
        let known = self.state.devices.contains_key(&r.id);
        let d = self.state.devices.entry(r.id).or_default();
        let at = r.updated_at.min(now);
        let own = self.state.device == Some(r.id);
        // A device's own record about itself wins a tie (§5.2).
        if !known || at > d.updated_at || (own && at == d.updated_at && !r.removed) {
            (d.name, d.removed, d.updated_at) = (r.name, r.removed, at);
        }
        d.seen_at = d.seen_at.max(r.seen_at.min(now));
        // Removed while it still runs: it is not lost. The reply is dated past
        // the removal, even if that is ahead of this device's clock.
        if own && d.removed {
            d.removed = false;
            d.updated_at = d.updated_at.max(r.updated_at.saturating_add(1)).max(now);
            let record = self.device_record(&r.id).expect("known");
            let _ = self.sync_now(env, vec![record]);
        }
    }
}
