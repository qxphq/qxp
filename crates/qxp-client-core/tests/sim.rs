//! A deterministic simulator with several profiles and devices, in-memory
//! relays served through the real HTTP router, and a controlled clock.
//!
//! A scenario: start from `alice_and_bob()` (a1, a2, b1, b2, contacts on
//! relay one) or build one with `World::new`, `profile`, `recover` and
//! `handshake`. Act with `send` or `with(dev, |core, env| ...)`, which saves
//! and reloads the core after the call, as an adapter would. Deliver with
//! `settle()` (every online device until nothing changes) or `step(dev)` (one
//! round for one device); set `devices[dev].online = false` to hold a device
//! back (or `w.offline(dev, true)`), `skew(dev, ms)` for a clock running
//! ahead (§0.4), and `advance(ms)` to move the clock. Deliver a raw signed
//! event of any kind with `deliver_signed`. Check with `texts`, `peer`,
//! `changes`, `receipts`, `presence`, `typing`, `key`, `dm`, `peek`, and
//! `failed`; `jpeg(n)` makes a tiny image. For faults, `relays[origin].admin`
//! is a second connection to the relay's database.

use axum::body::Body;
use axum::http::Request as HttpReq;
use http_body_util::BodyExt;
use qxp_client_core::net::{HttpRequest, Outcome};
use qxp_client_core::state::Peer;
use qxp_client_core::{ActionError, ChangeKind, Core, Effect, Env, GroupChange, Message, Receipt, RefusedKind};
use qxp_protocol::event::dm_conversation_id;
use qxp_protocol::keys::ProfileKey;
use qxp_protocol::types::{Contact, Destination, Gif, GroupStatus, PeerInvite, ProvisioningRecord, TextBody};
use qxp_protocol::{b64, cbor};
use qxp_relay::{DEFAULT_LIMITS, Relay, Throttle, router};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tower::ServiceExt;

const T0: u64 = 1_800_000_000_000;
const R1: &str = "https://relay.one";
const R2: &str = "https://relay.two";
const R3: &str = "https://relay.three";

/// A group picture's descriptor: a blob like a file's (§5.3).
fn group_avatar(n: u8) -> qxp_protocol::types::GroupAvatar {
    qxp_protocol::types::GroupAvatar { id: [n; 32], key: [n + 1; 32], url: R1.into(), size: 7 }
}

/// Submits a signed event to `to_seed`'s mailbox at `origin`, as a peer
/// with no legitimate role might.
async fn deliver_signed(w: &World, to_seed: u8, sender_seed: u8, kind: &str, conv: [u8; 32], body: &cbor::Value, created_at: u64) {
    let sender = qxp_protocol::keys::ProfileKeys::from_seed([sender_seed; 16]);
    let to = qxp_protocol::keys::ProfileKeys::from_seed([to_seed; 16]).profile_key;
    let mut id = [0u8; 32];
    id[..8].copy_from_slice(&created_at.to_le_bytes());
    id[8] = sender_seed;
    let ev = qxp_protocol::event::Event::new(sender.profile_key, conv, id, created_at, kind, body);
    let signed = qxp_protocol::event::sign(&sender, &ev).unwrap();
    let packet = qxp_protocol::packet::seal(&signed, &to, [9; 32]).unwrap();
    let creds = qxp_protocol::relay::RelayCredentials::derive(&[to_seed; 16], R1).unwrap();
    let req = qxp_protocol::types::SubmitPacket { ttl: 7 * qxp_protocol::types::DAY_MS, quiet: true, packet };
    w.relays[R1].relay.submit(&creds.mailbox_id, &creds.self_token(), &req).unwrap();
}

struct SimRelay {
    relay: Arc<Relay>,
    /// Second connection to the same in-memory database, for faults.
    admin: rusqlite::Connection,
}

struct Device {
    core: Core,
    online: bool,
    /// How far this device's clock runs ahead of the world's (§0.4).
    skew: i64,
    messages: Vec<Message>,
    effects: Vec<Effect>,
}

struct World {
    now: Arc<AtomicU64>,
    counter: u64,
    relays: BTreeMap<String, SimRelay>,
    devices: BTreeMap<&'static str, Device>,
}

impl World {
    fn new() -> Self {
        Self::with_throttle(Throttle::OFF)
    }

    /// A world whose relays rate-limit as this says (§2.1, §2.3).
    fn with_throttle(throttle: Throttle) -> Self {
        let mut w = World { now: Arc::new(AtomicU64::new(T0)), counter: 0, relays: BTreeMap::new(), devices: BTreeMap::new() };
        w.add_relay_full(R1, DEFAULT_LIMITS, throttle);
        w.add_relay_limits(R2, DEFAULT_LIMITS);
        w
    }

    fn add_relay(&mut self, origin: &str) {
        self.add_relay_limits(origin, DEFAULT_LIMITS);
    }

    fn add_relay_limits(&mut self, origin: &str, limits: qxp_protocol::types::Limits) {
        self.add_relay_full(origin, limits, Throttle::OFF);
    }

    fn add_relay_full(&mut self, origin: &str, limits: qxp_protocol::types::Limits, throttle: Throttle) {
        static WORLDS: AtomicU64 = AtomicU64::new(0);
        let n = WORLDS.fetch_add(1, Ordering::SeqCst);
        let uri = format!("file:sim{n}?mode=memory&cache=shared");
        let open = || rusqlite::Connection::open(&uri).unwrap();
        let admin = open();
        let now = self.now.clone();
        let relay = Relay::open(open(), limits, Arc::new(move || now.load(Ordering::SeqCst))).unwrap().with_throttle(throttle);
        self.relays.insert(origin.into(), SimRelay { relay: Arc::new(relay), admin });
    }

    fn advance(&self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }

    fn random(&mut self) -> [u8; 32] {
        self.counter += 1;
        let mut out = [0x5a; 32];
        out[..8].copy_from_slice(&self.counter.to_be_bytes());
        out
    }

    /// Runs `f` with an `Env` and keeps the device's state as it would be
    /// after a save and reload.
    fn with<T>(&mut self, dev: &'static str, f: impl FnOnce(&mut Core, &mut Env) -> T) -> T {
        // Every call takes a millisecond, so dated values always move forward.
        self.advance(1);
        let mut d = self.devices.remove(dev).unwrap();
        let now = (self.now.load(Ordering::SeqCst) as i64 + d.skew) as u64;
        let mut seeds: Vec<[u8; 32]> = (0..256).map(|_| self.random()).collect();
        let mut random = move || seeds.pop().expect("enough randomness per call");
        let mut env = Env { now, random: &mut random };
        let out = f(&mut d.core, &mut env);
        let effects = d.core.take_effects();
        d.core = Core::load(&d.core.save()).unwrap();
        for e in effects {
            if let Effect::Message(m) = &e {
                d.messages.push(m.clone());
            }
            d.effects.push(e);
        }
        self.devices.insert(dev, d);
        out
    }

    fn add_device(&mut self, name: &'static str, core: Core) {
        self.devices.insert(name, Device { core, online: true, skew: 0, messages: vec![], effects: vec![] });
    }

    /// Makes `dev`'s clock run `ms` ahead of the world's (§0.4).
    fn skew(&mut self, dev: &'static str, ms: i64) {
        self.devices.get_mut(dev).unwrap().skew = ms;
    }

    /// Holds `dev` back from the network (`false` lets it back on).
    fn offline(&mut self, dev: &'static str, on: bool) {
        self.devices.get_mut(dev).unwrap().online = !on;
    }

    fn provision_record(&self, origin: &str) -> Vec<u8> {
        let cap = {
            let mut c = [0u8; 32];
            c[..8].copy_from_slice(&(self.counter + 1_000_000).to_be_bytes());
            c[8] = origin.len() as u8;
            c
        };
        self.relays[origin].relay.add_invite(&cap).unwrap();
        cbor::to_vec(&ProvisioningRecord::new(origin.into(), cap))
    }

    /// A new profile on `dev`, provisioned at `origin`, named `name`.
    async fn profile(&mut self, dev: &'static str, seed: u8, origin: &str, name: &str) {
        self.add_device(dev, Core::create([seed; 16]));
        let rec = self.provision_record(origin);
        self.counter += 1;
        self.with(dev, |c, env| c.provision(env, &rec)).unwrap();
        self.settle().await;
        let name = name.to_string();
        self.with(dev, |c, env| c.set_profile(env, Some(name), None, None)).unwrap();
        self.settle().await;
    }

    async fn recover(&mut self, dev: &'static str, seed: u8, origin: &str) {
        self.add_device(dev, Core::recover([seed; 16], origin).unwrap());
        self.settle().await;
    }

    async fn http(&self, req: &HttpRequest) -> (u16, Vec<u8>) {
        let (origin, r) = self.relays.iter().find(|(o, _)| req.url.starts_with(o.as_str())).expect("known relay");
        let mut b = HttpReq::builder().method(req.method).uri(&req.url[origin.len()..]);
        if let Some(a) = &req.authorization {
            b = b.header("authorization", a);
        }
        if req.body.is_some() {
            b = b.header("content-type", "application/cbor");
        }
        let resp = router(r.relay.clone()).oneshot(b.body(Body::from(req.body.clone().unwrap_or_default())).unwrap()).await.unwrap();
        let status = resp.status().as_u16();
        (status, resp.into_body().collect().await.unwrap().to_bytes().to_vec())
    }

    /// One round for one device: send each lane's head, then read once.
    async fn step(&mut self, dev: &'static str) -> bool {
        if !self.devices[dev].online {
            return false;
        }
        let before = self.devices[dev].core.save();
        for (id, req) in self.devices[dev].core.pending() {
            let (status, body) = self.http(&req).await;
            self.with(dev, |c, env| c.on_response(env, id, Outcome::from_status(status, body)));
        }
        let read = self.devices[dev].core.read_request(0, None);
        if let Some(req) = read {
            let origin = self.devices[dev].core.state().relay.as_ref().unwrap().origin.clone();
            let (status, body) = self.http(&req).await;
            self.with(dev, |c, env| c.on_read(env, &origin, Outcome::from_status(status, body)));
        }
        // `seen` timestamps change on every read; compare what matters.
        let after = self.devices[dev].core.save();
        before != after
    }

    /// Runs every online device until nothing changes.
    async fn settle(&mut self) {
        for _ in 0..200 {
            let mut progress = false;
            let names: Vec<_> = self.devices.keys().copied().collect();
            for d in names {
                progress |= self.step(d).await;
            }
            if !progress {
                return;
            }
        }
        panic!("simulation did not settle");
    }

    fn key(&self, dev: &str) -> ProfileKey {
        self.devices[dev].core.profile_key()
    }

    fn peer(&self, dev: &str, of: &str) -> Option<Peer> {
        self.devices[dev].core.state().peers.get(&self.key(of)).cloned()
    }

    /// Changes `dev` saw: (sender device's profile, target, kind).
    fn changes(&self, dev: &str) -> Vec<(ProfileKey, [u8; 32], ChangeKind)> {
        self.devices[dev]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Change(c) => Some((c.sender, c.target, c.kind.clone())),
                _ => None,
            })
            .collect()
    }

    /// Receipts `dev` saw: (sender, target, read).
    fn receipts(&self, dev: &str) -> Vec<(ProfileKey, [u8; 32], bool)> {
        self.devices[dev]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Receipt(Receipt { sender, target, read, .. }) => Some((*sender, *target, *read)),
                _ => None,
            })
            .collect()
    }

    /// Presence `dev` saw: (sender, online).
    fn presence(&self, dev: &str) -> Vec<(ProfileKey, bool)> {
        self.devices[dev]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Presence { sender, online, .. } => Some((*sender, *online)),
                _ => None,
            })
            .collect()
    }

    /// Who `dev` saw typing, and where.
    fn typing(&self, dev: &str) -> Vec<(ProfileKey, [u8; 32])> {
        self.devices[dev]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Typing { conversation, sender } => Some((*sender, *conversation)),
                _ => None,
            })
            .collect()
    }

    fn texts(&self, dev: &str) -> Vec<String> {
        self.devices[dev].messages.iter().map(|m| m.text.text.clone()).collect()
    }

    fn send(&mut self, dev: &'static str, conv: [u8; 32], text: &str) {
        let body = TextBody { file: None, text: text.into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
        self.with(dev, |c, env| c.send_text(env, conv, body)).unwrap();
    }

    fn dm(&self, a: &str, b: &str) -> [u8; 32] {
        dm_conversation_id(&self.key(a), &self.key(b))
    }

    /// `inviter` shows an invitation and `scanner` scans it.
    async fn handshake(&mut self, inviter: &'static str, scanner: &'static str) {
        self.with(inviter, |c, env| c.create_invite(env)).unwrap();
        self.settle().await;
        let invite = self.devices.get_mut(inviter).unwrap().effects.iter().rev().find_map(|e| match e {
            Effect::InviteReady(b) => Some(b.clone()),
            _ => None,
        });
        let invite = invite.unwrap_or_else(|| {
            panic!(
                "invite not ready: effects {:?} outbox {:?} relay {:?}",
                self.devices[inviter].effects.iter().map(|e| format!("{e:?}").chars().take(120).collect::<String>()).collect::<Vec<_>>(),
                self.devices[inviter]
                    .core
                    .state()
                    .outbox
                    .iter()
                    .map(|r| (&r.op, r.then.len()))
                    .map(|x| format!("{x:?}").chars().take(80).collect::<String>())
                    .collect::<Vec<_>>(),
                self.devices[inviter].core.state().relay
            )
        });
        self.with(scanner, |c, env| c.accept_invite(env, &invite)).unwrap();
        self.settle().await;
    }

    fn failed(&self, dev: &str) -> Vec<u16> {
        self.devices[dev]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::RequestFailed { status, .. } => Some(*status),
                _ => None,
            })
            .collect()
    }
}

/// `dev`'s previews of what waits in its mailbox.
async fn peek(w: &World, dev: &str) -> Vec<qxp_client_core::Preview> {
    let req = w.devices[dev].core.peek_request().unwrap();
    assert!(!req.url.contains("device="));
    let (_, body) = w.http(&req).await;
    w.devices[dev].core.peek(&body)
}

/// A tiny stand-in JPEG, different per `n`.
fn jpeg(n: u8) -> Vec<u8> {
    vec![0xff, 0xd8, 0xff, 0xe0, n, 0xff, 0xd9]
}

/// Alice (a1, a2) and Bob (b1, b2) on relay one, peers of each other.
async fn alice_and_bob() -> World {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.recover("a2", 1, R1).await;
    w.profile("b1", 2, R1, "Bob").await;
    w.recover("b2", 2, R1).await;
    w.handshake("a1", "b1").await;
    w
}

#[tokio::test]
async fn profile_recovery_handshake_and_direct_messages() {
    let mut w = alice_and_bob().await;
    // Recovered devices learn the profile from device sync.
    assert_eq!(w.devices["a2"].core.state().me.name.as_deref(), Some("Alice"));
    assert_eq!(w.devices["b2"].core.recovery_phrase(), w.devices["b1"].core.recovery_phrase());

    // Every device of each profile ends with the same complete peer record.
    for (d, other, name) in [("a1", "b1", "Bob"), ("a2", "b1", "Bob"), ("b1", "a1", "Alice"), ("b2", "a1", "Alice")] {
        let p = w.peer(d, other).unwrap_or_else(|| panic!("{d} knows {other}"));
        assert!(p.send_token.is_some() && p.relay.is_some(), "{d}: {p:?}");
        assert_eq!(p.name.as_deref(), Some(name));
    }
    assert_eq!(w.peer("a1", "b1"), w.peer("a2", "b1"));
    assert_eq!(w.peer("b1", "a1"), w.peer("b2", "a1"));

    let conv = w.dm("a1", "b1");
    w.send("a1", conv, "hi bob");
    w.settle().await;
    w.send("b2", conv, "hi alice");
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        assert_eq!(w.texts(d), ["hi bob", "hi alice"], "{d}");
    }

    // Profile update reaches the peer and the other device.
    w.with("a2", |c, env| c.set_profile(env, Some("Alicia".into()), Some("hi".into()), Some(jpeg(1)))).unwrap();
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().me.name.as_deref(), Some("Alicia"));
    assert_eq!(w.devices["a1"].core.state().me.avatar, Some(jpeg(1)));
    for d in ["b1", "b2"] {
        let p = w.peer(d, "a1").unwrap();
        assert_eq!((p.name.as_deref(), p.bio.as_deref()), (Some("Alicia"), Some("hi")));
        assert_eq!(p.avatar, Some(jpeg(1)), "{d}");
    }
    assert!(w.with("a1", |c, env| c.set_profile(env, None, None, Some(b"GIF89a".to_vec()))).is_err());

    // Settings reach the other device, survive a later profile change, and
    // keep the keys of other clients.
    use qxp_protocol::cbor::Value;
    let text = |s: &str| Value::Text(s.into());
    w.with("a1", |c, env| c.set_setting(env, "zz-other-client", Some(Value::Bool(true)))).unwrap();
    w.with("a1", |c, env| c.set_setting(env, "accent", Some(text("purple")))).unwrap();
    w.settle().await;
    w.with("a2", |c, env| c.set_profile(env, Some("Alicia".into()), Some("hi!".into()), Some(jpeg(1)))).unwrap();
    w.with("a2", |c, env| c.set_setting(env, "accent", Some(text("pink")))).unwrap();
    w.settle().await;
    let want = vec![(text("v"), Value::Integer(1u64.into())), (text("accent"), text("pink")), (text("zz-other-client"), Value::Bool(true))];
    assert_eq!(w.devices["a1"].core.settings(), want);
    assert_eq!(w.devices["a1"].core.state().me.name.as_deref(), Some("Alicia"));
    assert!(w.with("a1", |c, env| c.set_setting(env, "big", Some(Value::Bytes(vec![0; 5000])))).is_err());

    // A new contact gets the inviter's picture with the accept, and the
    // inviter the scanner's with the hello.
    w.profile("c1", 3, R1, "Carol").await;
    w.with("c1", |c, env| c.set_profile(env, Some("Carol".into()), None, Some(jpeg(3)))).unwrap();
    w.settle().await;
    w.handshake("a1", "c1").await;
    assert_eq!(w.peer("c1", "a1").unwrap().avatar, Some(jpeg(1)));
    assert_eq!(w.peer("a2", "c1").unwrap().avatar, Some(jpeg(3)));
    assert!(w.failed("a1").is_empty() && w.failed("b1").is_empty());
}

/// §1.2: a recovered device that has not learned the profile's own profile
/// data yet sends no snapshot, so its peers keep the stored name and picture.
/// Once a device answers its sync, it can.
#[tokio::test]
async fn a_recovered_device_without_profile_data_changes_nothing() {
    let mut w = alice_and_bob().await;
    w.with("a1", |c, env| c.set_profile(env, Some("Alice".into()), Some("hi".into()), Some(jpeg(1)))).unwrap();
    w.settle().await;
    // The other devices are away, and the packets that would tell a3 the
    // profile data expire before it recovers.
    for d in ["a1", "a2"] {
        w.devices.get_mut(d).unwrap().online = false;
    }
    w.advance(8 * 86_400_000);
    w.relays[R1].relay.purge_expired().unwrap();
    w.recover("a3", 1, R1).await;
    assert_eq!(w.devices["a3"].core.state().me.name, None);
    w.with("b1", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let invite = w.devices["b1"].effects.iter().rev().find_map(|e| match e {
        Effect::InviteReady(b) => Some(b.clone()),
        _ => None,
    });
    let invite = invite.unwrap();
    assert_eq!(w.with("a3", |c, env| c.create_invite(env)), Err(ActionError::Unsynced));
    assert_eq!(w.with("a3", |c, env| c.accept_invite(env, &invite)), Err(ActionError::Unsynced));
    w.settle().await;
    let bob_sees = w.peer("b1", "a1").unwrap();
    assert_eq!((bob_sees.name.as_deref(), bob_sees.avatar), (Some("Alice"), Some(jpeg(1))));

    // Once another device answers, a3 knows the profile and can invite.
    w.devices.get_mut("a1").unwrap().online = true;
    w.settle().await;
    assert_eq!(w.devices["a3"].core.state().me.name.as_deref(), Some("Alice"));
    assert_eq!(w.devices["a3"].core.state().me.avatar, Some(jpeg(1)));
    w.with("a3", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let bob_sees = w.peer("b1", "a1").unwrap();
    assert_eq!((bob_sees.name.as_deref(), bob_sees.avatar), (Some("Alice"), Some(jpeg(1))));
}

/// §1.2: a recovered device re-reads its mailbox from the start once device
/// sync has given it its contacts, so messages already there are kept.
#[tokio::test]
async fn a_recovered_device_rereads_its_mailbox_after_device_sync() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.handshake("a1", "b1").await;
    w.devices.get_mut("a1").unwrap().online = false;
    let conv = w.dm("a1", "b1");
    w.send("b1", conv, "while away");
    w.settle().await;
    w.recover("a2", 1, R1).await;
    w.settle().await;
    assert_eq!(w.texts("a2"), ["while away"], "re-read after sync");
    // The same holds when the contacts come from another device afterwards.
    let conv = w.dm("a1", "b1");
    w.send("b1", conv, "later");
    w.settle().await;
    assert!(w.texts("a2").contains(&"later".to_string()));
}

#[tokio::test]
async fn a_packet_delivered_twice_or_read_again_after_a_crash_is_one_message() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    w.send("b1", conv, "once");
    // Bob's sends reach the relay, but their answers are lost: each is sent
    // again, and the relay keeps both copies (§2.3).
    for (id, req) in w.devices["b1"].core.pending() {
        w.http(&req).await;
        let (status, body) = w.http(&req).await;
        w.with("b1", |c, env| c.on_response(env, id, Outcome::from_status(status, body)));
    }
    let saved = w.devices["a1"].core.save();
    w.step("a1").await;
    assert_eq!(w.texts("a1"), ["once"]);
    // Alice crashes before her save lands: she reads again from the last one.
    let a1 = w.devices.get_mut("a1").unwrap();
    a1.core = Core::load(&saved).unwrap();
    a1.messages.clear();
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        assert_eq!(w.texts(d), ["once"], "{d}");
    }
}

#[tokio::test]
async fn reactions_edits_and_deletes() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    let body = TextBody { file: None, text: "hi bob".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    let id = w.with("a1", |c, env| c.send_text(env, conv, body)).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.react(env, conv, id, "👍".into())).unwrap();
    w.with("a1", |c, env| c.edit(env, conv, id, "hi, bob".into())).unwrap();
    w.with("a2", |c, env| c.delete(env, conv, id)).unwrap();
    w.settle().await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let want = [(bob, id, ChangeKind::React("👍".into())), (alice, id, ChangeKind::Edit("hi, bob".into())), (alice, id, ChangeKind::Delete)];
    // Every device of both profiles, the sender's included, sees each change.
    for d in ["a1", "a2", "b1", "b2"] {
        let got = w.changes(d);
        for c in &want {
            assert!(got.contains(c), "{d} misses {c:?}: {got:?}");
        }
    }
    assert_eq!(w.with("a1", |c, env| c.react(env, conv, id, "x".repeat(65))), Err(ActionError::Protocol(qxp_protocol::Error::TooLarge("emoji"))));

    // In a group, members see reactions too.
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    let body = TextBody { file: None, text: "group".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    let gm = w.with("a1", |c, env| c.send_text(env, gid, body)).unwrap();
    w.settle().await;
    w.with("b2", |c, env| c.react(env, gid, gm, "❤️".into())).unwrap();
    w.settle().await;
    assert!(w.changes("a2").contains(&(bob, gm, ChangeKind::React("❤️".into()))));
}

#[tokio::test]
async fn typing_reaches_the_others_while_fresh() {
    let mut w = alice_and_bob().await;
    let alice = w.key("a1");
    let conv = w.dm("a1", "b1");
    w.with("a1", |c, env| c.typing(env, conv)).unwrap();
    w.settle().await;
    // Bob's devices, not Alice's other one.
    assert_eq!(w.typing("b1"), vec![(alice, conv)]);
    assert_eq!(w.typing("b2"), vec![(alice, conv)]);
    assert!(w.typing("a2").is_empty());
    // Sent but read too late: ignored.
    w.with("a1", |c, env| c.typing(env, conv)).unwrap();
    w.advance(31_000);
    w.settle().await;
    assert_eq!(w.typing("b1").len(), 1);
}

#[tokio::test]
async fn presence_reaches_contacts_not_blocked_ones() {
    let mut w = alice_and_bob().await;
    let alice = w.key("a1");
    w.with("a1", |c, env| c.presence(env, true)).unwrap();
    w.settle().await;
    assert_eq!(w.presence("b1"), vec![(alice, true)]);
    assert_eq!(w.presence("b2"), vec![(alice, true)]);
    assert!(w.presence("a2").is_empty());
    // Read hours later, it still says when she was last seen.
    w.with("a1", |c, env| c.presence(env, false)).unwrap();
    w.advance(3 * 3_600_000);
    w.settle().await;
    assert_eq!(w.presence("b1").last(), Some(&(alice, false)));
    // Not from someone Bob blocked.
    w.with("b1", |c, env| c.set_blocked(env, &alice, true)).unwrap();
    w.settle().await;
    let before = w.presence("b1").len();
    w.with("a1", |c, env| c.presence(env, true)).unwrap();
    w.settle().await;
    assert_eq!(w.presence("b1").len(), before);
}

#[tokio::test]
async fn presence_heartbeats_expire_after_a_minute() {
    let mut w = alice_and_bob().await;
    let alice = w.key("a1");
    for d in ["b1", "b2"] {
        w.devices.get_mut(d).unwrap().online = false;
    }
    // A heartbeat matters only while fresh (§5.4): read 2 minutes later, it is gone.
    w.with("a1", |c, env| c.presence(env, true)).unwrap();
    w.settle().await;
    w.advance(120_000);
    w.devices.get_mut("b1").unwrap().online = true;
    w.settle().await;
    assert!(w.presence("b1").is_empty());
    // A leave stays a day, for last seen.
    w.devices.get_mut("b1").unwrap().online = false;
    w.with("a1", |c, env| c.presence(env, false)).unwrap();
    w.settle().await;
    w.advance(3_600_000);
    w.devices.get_mut("b1").unwrap().online = true;
    w.settle().await;
    assert_eq!(w.presence("b1"), vec![(alice, false)]);
}

#[tokio::test]
async fn any_event_from_a_contact_says_when_last_seen() {
    let mut w = alice_and_bob().await;
    let alice = w.key("a1");
    let conv = w.dm("a1", "b1");
    w.with("a1", |c, env| {
        c.send_text(env, conv, TextBody { file: None, text: "hi".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None })
    })
    .unwrap();
    w.settle().await;
    let seen = |dev: &str| -> Vec<ProfileKey> {
        w.devices[dev]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::Seen { sender, .. } => Some(*sender),
                _ => None,
            })
            .collect()
    };
    assert!(seen("b1").contains(&alice));
    assert!(seen("b2").contains(&alice));
    assert!(!seen("a2").contains(&alice));
}

#[tokio::test]
async fn receipts_go_to_the_author_and_self_only() {
    let mut w = alice_and_bob().await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let conv = w.dm("a1", "b1");
    let id = w
        .with("a1", |c, env| {
            c.send_text(env, conv, TextBody { file: None, text: "hi".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None })
        })
        .unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.receipt(env, conv, alice, id, false)).unwrap();
    w.with("b1", |c, env| c.receipt(env, conv, alice, id, true)).unwrap();
    w.settle().await;
    // Alice's devices, and Bob's other device, which learns what Bob read.
    for d in ["a1", "a2", "b2"] {
        let got = w.receipts(d);
        assert!(got.contains(&(bob, id, false)) && got.contains(&(bob, id, true)), "{d}: {got:?}");
    }
    assert_eq!(w.with("b1", |c, env| c.receipt(env, conv, [9; 32], id, true)), Err(ActionError::UnknownPeer));

    // In a group, only the author gets it, not the other members.
    w.profile("c1", 3, R2, "Carol").await;
    w.handshake("a1", "c1").await;
    let carol = w.key("c1");
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob, carol])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.with("c1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    let gm = w
        .with("a1", |c, env| {
            c.send_text(env, gid, TextBody { file: None, text: "all".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None })
        })
        .unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.receipt(env, gid, alice, gm, true)).unwrap();
    w.settle().await;
    assert!(w.receipts("a2").contains(&(bob, gm, true)));
    assert!(w.receipts("c1").is_empty());
}

#[tokio::test]
async fn only_text_to_others_is_worth_a_push() {
    use qxp_client_core::net::Op;
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let conv = w.dm("a1", "b1");
    let quiet = |w: &World| -> Vec<bool> {
        let out = &w.devices["a1"].core.state().outbox;
        out.iter()
            .filter_map(|r| match &r.op {
                Op::Submit { quiet, .. } => Some(*quiet),
                _ => None,
            })
            .collect()
    };
    let before = quiet(&w).len();
    let id = w
        .with("a1", |c, env| {
            c.send_text(env, conv, TextBody { file: None, text: "hi".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None })
        })
        .unwrap();
    // The self-copy is quiet, the copy to Bob is not.
    let mut got = quiet(&w)[before..].to_vec();
    got.sort();
    assert_eq!(got, [false, true]);
    w.settle().await;
    w.with("a1", |c, env| c.react(env, conv, id, "👍".into())).unwrap();
    w.with("a1", |c, env| c.receipt(env, conv, bob, id, true)).unwrap();
    assert!(quiet(&w).iter().all(|q| *q), "only text pushes");
    // A device the user is at names itself when it reads.
    let url = w.devices["a1"].core.read_request(0, Some(&[5; 32])).unwrap().url;
    assert!(url.ends_with(&format!("&device={}", qxp_protocol::b64::encode(&[5; 32]))), "{url}");
    assert!(!w.devices["a1"].core.read_request(0, None).unwrap().url.contains("device="));
}

#[tokio::test]
async fn peek_previews_new_texts_without_changing_state() {
    let mut w = alice_and_bob().await;
    let (alice, conv) = (w.key("a1"), w.dm("a1", "b1"));
    w.with("a1", |c, env| {
        c.send_text(
            env,
            conv,
            TextBody { file: None, text: "for the lock screen".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None },
        )
    })
    .unwrap();
    w.with("a1", |c, env| c.react(env, conv, [1; 32], "👍".into())).unwrap();
    for _ in 0..5 {
        w.step("a1").await;
    }
    let before = w.devices["b1"].core.save();
    let got = peek(&w, "b1").await;
    assert_eq!(got.len(), 1, "only the text: {got:?}");
    assert_eq!((got[0].from.as_deref(), got[0].group.clone(), got[0].text.as_str()), (Some("Alice"), None, "for the lock screen"));
    assert_eq!((got[0].sender, got[0].conversation), (alice, conv));
    assert!(got[0].position > 0, "positioned in the mailbox");
    assert_eq!(w.devices["b1"].core.save(), before, "peek changes nothing");
    // Once the app has read it, there is nothing new to show.
    w.settle().await;
    assert!(peek(&w, "b1").await.is_empty());
}

#[tokio::test]
async fn peek_leaves_out_texts_read_on_another_device() {
    let mut w = alice_and_bob().await;
    let (alice, conv) = (w.key("a1"), w.dm("a1", "b1"));
    w.devices.get_mut("b1").unwrap().online = false;
    w.send("a1", conv, "one");
    w.advance(1000);
    w.send("a1", conv, "two");
    w.settle().await;
    let ids: Vec<_> = w.devices["b2"].messages.iter().map(|m| m.message_id).collect();
    assert_eq!(w.texts("b2"), ["one", "two"]);
    assert_eq!(peek(&w, "b1").await.len(), 2);
    // Bob reads "one" on b2: b1's preview keeps only "two".
    w.with("b2", |c, env| c.receipt(env, conv, alice, ids[0], true)).unwrap();
    w.settle().await;
    let got = peek(&w, "b1").await;
    assert_eq!(got.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["two"]);
    // Delivered is not read; read up to "two" covers both.
    w.with("b2", |c, env| c.receipt(env, conv, alice, ids[1], false)).unwrap();
    w.settle().await;
    assert_eq!(peek(&w, "b1").await.len(), 1);
    w.with("b2", |c, env| c.receipt(env, conv, alice, ids[1], true)).unwrap();
    w.settle().await;
    assert!(peek(&w, "b1").await.is_empty());
}

#[tokio::test]
async fn handshake_race_other_devices_keep_first_messages() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.recover("a2", 1, R1).await;
    w.profile("b1", 2, R1, "Bob").await;
    w.recover("b2", 2, R1).await;

    // a2 and b2 stay offline through the whole handshake and first messages.
    w.devices.get_mut("a2").unwrap().online = false;
    w.devices.get_mut("b2").unwrap().online = false;
    w.handshake("a1", "b1").await;
    let conv = w.dm("a1", "b1");
    w.send("a1", conv, "first from alice");
    w.send("b1", conv, "first from bob");
    w.settle().await;

    w.devices.get_mut("a2").unwrap().online = true;
    w.devices.get_mut("b2").unwrap().online = true;
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        let mut t = w.texts(d);
        t.sort();
        assert_eq!(t, ["first from alice", "first from bob"], "{d}");
    }
    assert_eq!(w.peer("b2", "a1"), w.peer("b1", "a1"));
    assert_eq!(w.peer("a2", "b1"), w.peer("a1", "b1"));

    // The invitation token was revoked after Bob's first ordinary event.
    let inv = w.devices["a1"].core.state().invites.values().next().unwrap().clone();
    assert!(inv.consumed && inv.consumed_by.is_some());
    let mb = w.devices["a1"].core.state().invites.values().next().unwrap().invite.relay.mailbox_id;
    let r = &w.relays[R1].relay;
    let res = r.submit(&mb, &inv.invite.send_token, &qxp_protocol::types::SubmitPacket { ttl: 1, quiet: false, packet: vec![1] });
    assert!(res.is_err(), "invitation token still active");
}

#[tokio::test]
async fn a_device_offline_longer_than_packets_live_asks_for_a_sync() {
    let mut w = alice_and_bob().await;
    w.profile("c1", 3, R1, "Carol").await;
    // a2 misses the handshake with Carol, and its packets expire meanwhile.
    w.devices.get_mut("a2").unwrap().online = false;
    w.handshake("a1", "c1").await;
    w.advance(8 * 86_400_000);
    w.relays[R1].relay.purge_expired().unwrap();
    w.devices.get_mut("a2").unwrap().online = true;
    w.settle().await;
    assert_eq!(w.peer("a2", "c1"), w.peer("a1", "c1"));
    assert!(w.peer("a2", "c1").is_some_and(|p| p.send_token.is_some()));
}

/// A handshake dated after a removal adds the peer again, even on the
/// device that did the removing and missed the other device's state.
#[tokio::test]
async fn a_handshake_after_a_removal_adds_the_peer_on_every_device() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.recover("a2", 1, R1).await;
    w.profile("b1", 2, R1, "Bob").await;
    w.handshake("a1", "b1").await;
    let bob = w.key("b1");
    assert!(w.peer("a2", "b1").is_some_and(|p| !p.removed));
    // a1 removes Bob; a2 misses it.
    w.with("a1", |c, env| c.remove_peer(env, &bob)).unwrap();
    w.devices.get_mut("a2").unwrap().online = false;
    w.settle().await;
    assert!(w.peer("a1", "b1").is_some_and(|p| p.removed));
    assert!(w.peer("a2", "b1").is_some_and(|p| !p.removed));
    // a2 sends a fresh hello to Bob, dated after the removal, and syncs it.
    let card = w.with("a2", |c, _| c.contact_card(&bob)).unwrap();
    w.with("a2", |c, env| c.send_request(env, &card)).unwrap();
    w.devices.get_mut("a2").unwrap().online = true;
    w.settle().await;
    for d in ["a1", "a2"] {
        assert!(w.peer(d, "b1").is_some_and(|p| !p.removed), "{d}");
    }
}

/// A relay whose `max_ttl` is shorter than a packet's life decides how long
/// a device may be away before it asks for a sync (§2.1, §5.2).
#[tokio::test]
async fn a_device_offline_longer_than_the_relays_max_ttl_asks_for_a_sync() {
    let mut w = World::new();
    w.add_relay_limits(R3, qxp_protocol::types::Limits { max_ttl: qxp_protocol::types::DAY_MS, ..DEFAULT_LIMITS });
    w.profile("a1", 1, R3, "Alice").await;
    w.profile("b1", 2, R3, "Bob").await;
    w.devices.get_mut("a1").unwrap().online = false;
    w.handshake("b1", "a1").await;
    w.advance(2 * qxp_protocol::types::DAY_MS);
    w.relays[R3].relay.purge_expired().unwrap();
    w.devices.get_mut("a1").unwrap().online = true;
    w.settle().await;
    assert!(w.peer("a1", "b1").is_some_and(|p| p.send_token.is_some()));
}

/// A relay advertises its `max_blob` (§2.1): a device clamps files to it,
/// keeps the blob bound while it has not heard one, and takes the next
/// relay's on a move.
#[tokio::test]
async fn a_relay_advertises_its_max_blob() {
    let mut w = World::new();
    w.add_relay_limits(R3, qxp_protocol::types::Limits { max_blob: 49_168, ..DEFAULT_LIMITS });
    w.profile("a1", 1, R3, "Alice").await;
    assert_eq!(w.devices["a1"].core.max_blob(), 49_168);
    assert_eq!(w.devices["a1"].core.max_file(), 49_152);
    // A device restored from the seed alone has not heard them yet.
    w.recover("a2", 1, R3).await;
    assert_eq!(w.devices["a2"].core.max_blob(), qxp_protocol::bounds::BLOB as u64);
    // Moving takes the new relay's limit.
    let rec = w.provision_record(R1);
    w.counter += 1;
    w.with("a1", |c, env| c.move_relay(env, &rec)).unwrap();
    w.settle().await;
    assert_eq!(w.devices["a1"].core.max_blob(), DEFAULT_LIMITS.max_blob);
}

/// A sync answer with more records than one event holds arrives in two.
#[tokio::test]
async fn a_sync_answer_splits_by_count() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    let me = w.key("a1");
    let mut st = w.devices["a1"].core.state().clone();
    let relay = w.devices["a1"].core.state().relay.clone().unwrap();
    let creds = qxp_protocol::relay::RelayCredentials::derive(&[1; 16], &relay.origin).unwrap();
    for n in 0..257u16 {
        let mut secret = [0u8; 32];
        secret[..2].copy_from_slice(&n.to_le_bytes());
        let invite = qxp_protocol::types::PeerInvite {
            v: 0,
            bio: None,
            name: None,
            r#type: qxp_protocol::types::PeerInvite::TYPE.into(),
            relay: creds.destination(),
            secret,
            profile: me,
            send_token: [n as u8; 32],
        };
        st.invites.insert(secret, qxp_client_core::state::Invite { invite, consumed: false, consumed_by: None, revoked: false });
    }
    w.devices.get_mut("a1").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    w.recover("a2", 1, R1).await;
    assert_eq!(w.devices["a2"].core.state().invites.len(), 257);
}

/// A sync answer whose records are too big for one event arrives in two.
#[tokio::test]
async fn a_sync_answer_splits_by_size() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.profile("c1", 3, R1, "Carol").await;
    let mut st = w.devices["a1"].core.state().clone();
    for (n, dev) in ["b1", "c1"].into_iter().enumerate() {
        let mut avatar = vec![0xff, 0xd8, 0xff];
        avatar.resize(48000, n as u8);
        st.peers.insert(w.key(dev), Peer { avatar: Some(avatar), ..Peer::default() });
    }
    w.devices.get_mut("a1").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    w.recover("a2", 1, R1).await;
    let peers = &w.devices["a2"].core.state().peers;
    assert_eq!(peers.len(), 2);
    for (n, dev) in ["b1", "c1"].into_iter().enumerate() {
        let key = w.key(dev);
        assert_eq!(peers.get(&key).and_then(|p| p.avatar.as_ref()).map(|a| (a.len(), a[3])), Some((48000, n as u8)));
    }
}

/// A group record too large to sync is left out of a sync answer, not the
/// whole answer: a new device still learns the contacts.
#[tokio::test]
async fn an_oversized_group_record_does_not_stop_a_sync() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, Some("big".into()), &[bob])).unwrap();
    w.settle().await;
    // The handshake's packets expire, so a new device needs the sync answer.
    w.advance(8 * 86_400_000);
    w.relays[R1].relay.purge_expired().unwrap();
    let mut st = w.devices["a1"].core.state().clone();
    st.groups.get_mut(&gid).unwrap().signed = vec![0; 65_400];
    w.devices.get_mut("a1").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    w.devices.get_mut("a2").unwrap().online = false;
    w.recover("a3", 1, R1).await;
    assert!(w.peer("a3", "b1").is_some_and(|p| p.send_token.is_some()));
}

#[tokio::test]
async fn simultaneous_mutual_scan() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.with("a1", |c, env| c.create_invite(env)).unwrap();
    w.with("b1", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let inv = |w: &World, d: &str| w.devices[d].effects.iter().find_map(|e| if let Effect::InviteReady(b) = e { Some(b.clone()) } else { None }).unwrap();
    let (ia, ib) = (inv(&w, "a1"), inv(&w, "b1"));
    w.with("a1", |c, env| c.accept_invite(env, &ib)).unwrap();
    w.with("b1", |c, env| c.accept_invite(env, &ia)).unwrap();
    w.settle().await;
    assert!(w.peer("a1", "b1").unwrap().send_token.is_some());
    assert!(w.peer("b1", "a1").unwrap().send_token.is_some());
    let conv = w.dm("a1", "b1");
    w.send("a1", conv, "x");
    w.settle().await;
    assert_eq!(w.texts("b1"), ["x"]);
}

#[tokio::test]
async fn blocking() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    let alice = w.key("a1");
    w.with("b1", |c, env| c.set_blocked(env, &alice, true)).unwrap();
    w.settle().await;
    assert!(w.peer("b2", "a1").unwrap().blocked);
    w.send("a1", conv, "blocked?");
    w.settle().await;
    let failed = w.failed("a1");
    assert!(!failed.is_empty() && failed.iter().all(|s| *s == 401), "{failed:?}");
    let kinds: Vec<_> = w.devices["a1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect();
    assert!(!kinds.is_empty() && kinds.iter().all(|k| *k == RefusedKind::Peer), "{kinds:?}");
    assert!(w.texts("b1").is_empty() && w.texts("b2").is_empty());

    w.with("b2", |c, env| c.set_blocked(env, &alice, false)).unwrap();
    w.settle().await;
    assert!(!w.peer("b1", "a1").unwrap().blocked);
    w.send("a1", conv, "back");
    w.settle().await;
    assert_eq!(w.texts("b1"), ["back"]);
}

#[tokio::test]
async fn a_forged_invitation_does_not_change_a_peer() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let before = w.peer("a1", "b1").unwrap();
    let forged = PeerInvite {
        v: 0,
        r#type: PeerInvite::TYPE.into(),
        secret: [7; 32],
        profile: bob,
        relay: qxp_protocol::relay::RelayCredentials::derive(&[9; 16], R2).unwrap().destination(),
        send_token: [8; 32],
        name: Some("Bob".into()),
        bio: None,
    };
    w.with("a1", |c, env| c.accept_invite(env, &cbor::to_vec(&forged))).unwrap();
    w.settle().await;
    // Only the handshake's own date moves (§5.2).
    let after = w.peer("a1", "b1").unwrap();
    assert_eq!(Peer { removed_at: before.removed_at, ..after }, before);
    let conv = w.dm("a1", "b1");
    w.send("a1", conv, "still here");
    w.settle().await;
    assert_eq!(w.texts("b1"), ["still here"]);
}

#[tokio::test]
async fn gifs_travel_by_id_and_forward() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    let gif = Gif { id: "qxpTestGif0".into(), width: Some(356), height: Some(200) };
    let body = TextBody { file: None, text: "lol".into(), reply_to: None, forwarded: false, location: None, gif: Some(gif.clone()), contact: None };
    w.with("a1", |c, env| c.send_text(env, conv, body)).unwrap();
    w.settle().await;
    let got = w.devices["b1"].messages.last().unwrap().text.clone();
    assert_eq!((got.gif.as_ref(), got.text.as_str()), (Some(&gif), "lol"));
    // Bob passes it on to Alice's chat with him; only the ID travels.
    let fwd = TextBody { forwarded: true, ..got };
    w.with("b1", |c, env| c.send_text(env, conv, fwd)).unwrap();
    w.settle().await;
    let back = &w.devices["a2"].messages.last().unwrap().text;
    assert!(back.forwarded && back.gif == Some(gif.clone()));
    // A bad ID is refused before anything is sent.
    let bad = TextBody { gif: Some(Gif { id: "../x".into(), ..gif }), ..back.clone() };
    assert!(w.with("a1", |c, env| c.send_text(env, conv, bad)).is_err());
}

#[tokio::test]
async fn a_blocked_member_still_gets_group_states() {
    let mut w = alice_and_bob().await;
    let alice = w.key("a1");
    let gid = w.with("b1", |c, env| c.create_group(env, None, &[alice])).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.set_blocked(env, &alice, true)).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.set_group_members(env, &gid, &[])).unwrap();
    w.settle().await;
    let g = &w.devices["a1"].core.state().groups[&gid];
    assert!(g.state.member(&alice).is_none());
    assert_eq!(g.status, GroupStatus::Pending);
}

#[tokio::test]
async fn removing_a_peer_and_adding_it_again() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    let alice = w.key("a1");
    w.with("b1", |c, env| c.remove_peer(env, &alice)).unwrap();
    w.settle().await;
    // Gone on Bob's other device too, and Alice can no longer send.
    assert!(w.peer("b2", "a1").unwrap().removed);
    w.send("a1", conv, "still there?");
    w.settle().await;
    assert!(w.failed("a1").contains(&401));
    assert!(w.texts("b1").is_empty() && w.texts("b2").is_empty());
    let body = TextBody { file: None, text: "no".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    assert_eq!(w.with("b1", |c, env| c.send_text(env, conv, body)), Err(ActionError::Unreachable));

    // A new invitation adds Alice again, on both of Bob's devices.
    w.handshake("a1", "b1").await;
    for d in ["b1", "b2"] {
        let p = w.peer(d, "a1").unwrap();
        assert!(!p.removed && p.send_token.is_some(), "{d}");
    }
    w.send("a1", conv, "back");
    w.settle().await;
    assert_eq!(w.texts("b1"), ["back"]);

    // Or one from Bob, after Alice removed him.
    let bob = w.key("b1");
    w.with("a2", |c, env| c.remove_peer(env, &bob)).unwrap();
    w.settle().await;
    assert!(w.peer("a1", "b1").unwrap().removed);
    w.handshake("b1", "a1").await;
    for d in ["a1", "a2"] {
        assert!(!w.peer(d, "b1").unwrap().removed, "{d}");
    }
    w.send("b1", conv, "hi again");
    w.settle().await;
    assert!(w.texts("a2").contains(&"hi again".to_string()));
}

#[tokio::test]
async fn a_mailbox_unused_for_months_is_gone_for_everyone() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    // Bob stops using qxp; Alice goes on, so only his mailbox goes.
    for d in ["b1", "b2"] {
        w.devices.get_mut(d).unwrap().online = false;
    }
    for _ in 0..7 {
        w.advance(30 * 86_400_000);
        w.settle().await;
        w.relays[R1].relay.purge_expired().unwrap();
    }
    w.send("a1", conv, "are you there?");
    w.settle().await;
    assert!(w.failed("a1").contains(&410));
    assert!(w.peer("a1", "b1").unwrap().gone);
    // Not synced: a2 learns it from its own 410 (§5.2).
    assert!(!w.peer("a2", "b1").unwrap().gone);
    w.send("a2", conv, "hello?");
    w.settle().await;
    assert!(w.peer("a2", "b1").unwrap().gone);
    let body = TextBody { file: None, text: "no".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    assert_eq!(w.with("a1", |c, env| c.send_text(env, conv, body)), Err(ActionError::Unreachable));
    // Bob's app, back, learns its mailbox is gone.
    w.devices.get_mut("b1").unwrap().online = true;
    w.settle().await;
    assert!(w.devices["b1"].core.state().mailbox_gone);
    assert!(!w.devices["a1"].core.state().mailbox_gone);
}

#[tokio::test]
async fn stale_device_sync_reply_does_not_overwrite_newer_data() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    // a2 goes offline. a1 blocks Bob and Bob renames himself; a2 misses both
    // because the packets expire before it reads again.
    w.devices.get_mut("a2").unwrap().online = false;
    w.with("b1", |c, env| c.set_profile(env, Some("Robert".into()), None, None)).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.settle().await;
    let newest = w.peer("a1", "b1").unwrap();
    assert!(newest.blocked && newest.name.as_deref() == Some("Robert"));
    w.advance(8 * 86_400_000);

    // a3 recovers and asks for sync. a1 answers first; then the stale a2
    // comes back, sees the request, and answers with its old records.
    w.recover("a3", 1, R1).await;
    assert_eq!(w.peer("a3", "b1"), Some(newest.clone()));
    let stale = w.peer("a2", "b1").unwrap();
    assert!(!stale.blocked && stale.name.as_deref() == Some("Bob"), "a2 is stale");
    w.devices.get_mut("a2").unwrap().online = true;
    w.settle().await;
    let stale_name = w.devices["a3"].core.state().peers[&bob].name.clone();
    assert_eq!(stale_name.as_deref(), Some("Robert"));
    for d in ["a1", "a2", "a3"] {
        assert_eq!(w.peer(d, "b1").unwrap(), newest, "{d}");
    }
}

#[tokio::test]
async fn groups_join_leave_and_readd() {
    let mut w = alice_and_bob().await;
    w.profile("c1", 3, R2, "Carol").await;
    w.handshake("a1", "c1").await;
    let (bob, carol) = (w.key("b1"), w.key("c1"));
    let gid = w.with("a1", |c, env| c.create_group(env, Some("trio".into()), &[bob, carol])).unwrap();
    w.settle().await;

    // Nobody joins without agreeing.
    for d in ["b1", "b2", "c1"] {
        assert_eq!(w.devices[d].core.state().groups[&gid].status, GroupStatus::Pending, "{d}");
        assert!(w.devices[d].effects.contains(&Effect::GroupInvite(gid)));
    }
    assert_eq!(w.devices["a2"].core.state().groups[&gid].status, GroupStatus::Joined);
    w.send("a1", gid, "before joining");
    w.settle().await;
    assert!(w.texts("b1").is_empty());

    w.with("b2", |c, env| c.join_group(env, &gid)).unwrap();
    w.with("c1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    assert_eq!(w.devices["b1"].core.state().groups[&gid].status, GroupStatus::Joined);
    let st = &w.devices["a2"].core.state().groups[&gid].state;
    assert!(st.members.iter().all(|m| m.send_token.is_some()), "{st:?}");
    assert_eq!(w.devices["a1"].core.state().groups[&gid].state, *st);

    // Carol and Bob are not peers, but the group lets them talk.
    w.send("c1", gid, "hi all");
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2", "c1"] {
        assert!(w.texts(d).contains(&"hi all".to_string()), "{d}");
    }

    // Bob leaves; the owner drops him and he stops receiving.
    w.with("b1", |c, env| c.leave_group(env, &gid)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().groups[&gid].state.member(&bob).is_none());
    for d in ["b1", "b2"] {
        assert_eq!(w.devices[d].core.state().groups[&gid].status, GroupStatus::Pending, "{d}");
    }
    // Not listed any more: he cannot join on his own.
    assert!(matches!(w.with("b1", |c, env| c.join_group(env, &gid)), Err(ActionError::NotMember)));
    w.send("c1", gid, "bob gone");
    w.settle().await;
    assert!(!w.texts("b1").contains(&"bob gone".to_string()));
    assert!(w.texts("a2").contains(&"bob gone".to_string()));

    // Added again: asked again, then back in.
    let n = w.devices["b1"].effects.iter().filter(|e| **e == Effect::GroupInvite(gid)).count();
    w.with("a2", |c, env| c.set_group_members(env, &gid, &[bob, carol])).unwrap();
    w.settle().await;
    let m = w.devices["b1"].effects.iter().filter(|e| **e == Effect::GroupInvite(gid)).count();
    assert!(m > n);
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    w.send("c1", gid, "welcome back");
    w.settle().await;
    for d in ["b1", "b2"] {
        assert!(w.texts(d).contains(&"welcome back".to_string()), "{d}");
    }
}

#[tokio::test]
async fn only_the_owner_renames_a_group() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, Some("duo".into()), &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    // A member cannot rename it.
    assert!(matches!(w.with("b1", |c, env| c.set_group_name(env, &gid, Some("ours".into()))), Err(ActionError::NotOwner)));
    // The owner renames it on one device; every device of both profiles follows,
    // and one notice on each shows the change.
    w.with("a2", |c, env| c.set_group_name(env, &gid, Some("trio".into()))).unwrap();
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        assert_eq!(w.devices[d].core.state().groups[&gid].state.name.as_deref(), Some("trio"), "{d}");
    }
    for d in ["a1", "a2", "b1", "b2"] {
        let notice = w.devices[d]
            .effects
            .iter()
            .fold(None, |last, e| match e {
                Effect::GroupNotice { changes, .. } => Some(changes.clone()),
                _ => last,
            })
            .unwrap();
        assert_eq!(notice, vec![GroupChange::Name(Some("trio".into()))], "{d}");
    }
    // Clearing the name reaches everyone too, whether it arrives as None or
    // as the empty string: the core owns that rule, not the clients.
    w.with("a1", |c, env| c.set_group_name(env, &gid, None)).unwrap();
    w.settle().await;
    assert_eq!(w.devices["b2"].core.state().groups[&gid].state.name, None);
    w.with("a1", |c, env| c.set_group_name(env, &gid, Some("named".into()))).unwrap();
    w.settle().await;
    w.with("a2", |c, env| c.set_group_name(env, &gid, Some(String::new()))).unwrap();
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        assert_eq!(w.devices[d].core.state().groups[&gid].state.name, None, "{d}");
    }
}

#[tokio::test]
async fn group_notices() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    // Each device's notices for the group: (state message ID, changes).
    let notices = |w: &World, d: &str| -> Vec<(qxp_client_core::state::Id, Vec<GroupChange>)> {
        w.devices[d]
            .effects
            .iter()
            .filter_map(|e| match e {
                Effect::GroupNotice { message_id, changes, .. } => Some((*message_id, changes.clone())),
                _ => None,
            })
            .collect()
    };
    let gid = w.with("a1", |c, env| c.create_group(env, Some("duo".into()), &[bob])).unwrap();
    w.settle().await;
    // The first state is the group itself, and an invited member sees none.
    for d in ["a1", "a2", "b1", "b2"] {
        assert!(notices(&w, d).is_empty(), "{d}");
    }

    // Bob accepts: everyone in the group sees him join.
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        assert_eq!(notices(&w, d).last().map(|n| n.1.clone()), Some(vec![GroupChange::Joined(bob)]), "{d}");
    }

    // A new picture: the same notice, under the same ID, on every device.
    w.with("a2", |c, env| c.set_group_avatar(env, &gid, Some(group_avatar(3)))).unwrap();
    w.settle().await;
    let pic = notices(&w, "a2").last().cloned().unwrap();
    assert_eq!(pic.1, vec![GroupChange::Avatar(true)]);
    for d in ["a1", "b1", "b2"] {
        assert_eq!(notices(&w, d).last(), Some(&pic), "{d}");
    }

    // Bob removed: he sees it too, then nothing more from the group.
    w.with("a1", |c, env| c.set_group_members(env, &gid, &[])).unwrap();
    w.settle().await;
    for d in ["a1", "a2", "b1", "b2"] {
        assert_eq!(notices(&w, d).last().map(|n| n.1.clone()), Some(vec![GroupChange::Gone(bob)]), "{d}");
    }
    w.with("a1", |c, env| c.set_group_avatar(env, &gid, None)).unwrap();
    w.settle().await;
    assert_eq!(notices(&w, "a2").last().map(|n| n.1.clone()), Some(vec![GroupChange::Avatar(false)]));
    assert_eq!(notices(&w, "b1").last().map(|n| n.1.clone()), Some(vec![GroupChange::Gone(bob)]));
}

#[tokio::test]
async fn relay_loses_its_log() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    for i in 0..3 {
        w.send("a1", conv, &format!("m{i}"));
    }
    w.settle().await;
    assert_eq!(w.texts("b1"), ["m0", "m1", "m2"]);

    // Bob's mailbox loses its log except one old packet, which comes back
    // at position 1; the position counter restarts.
    let mb = qxp_protocol::relay::RelayCredentials::derive(&[2; 16], R1).unwrap().mailbox_id;
    let db = &w.relays[R1].admin;
    let mut q = db.prepare("SELECT MAX(position) FROM packets WHERE mailbox = ?1 AND packet IN (SELECT packet FROM packets WHERE mailbox = ?1)").unwrap();
    let keep: i64 = q.query_row([&mb], |r| r.get(0)).unwrap();
    drop(q);
    db.execute("DELETE FROM packets WHERE mailbox = ?1 AND position <> ?2", rusqlite::params![mb, keep]).unwrap();
    db.execute("UPDATE packets SET position = 1 WHERE mailbox = ?1", [&mb]).unwrap();
    db.execute("UPDATE mailboxes SET last = 1 WHERE id = ?1", [&mb]).unwrap();
    assert!(w.devices["b1"].core.state().relay.as_ref().unwrap().cursor > 2);
    w.send("a1", conv, "after loss");
    w.settle().await;
    for d in ["b1", "b2"] {
        assert_eq!(w.texts(d), ["m0", "m1", "m2", "after loss"], "{d}");
    }
}

/// §3.3: in-place relay migration creates the new mailbox, registers every
/// token there, tells peers, group owners, and the other devices, and moves
/// content to the new relay. It also keeps the old mailbox a moving device
/// left behind from clobbering the new destination with a stale update.
#[tokio::test]
async fn relay_migration_across_distinct_relays() {
    let mut w = alice_and_bob().await;
    // Bob owns a group with Alice as a joined member.
    let alice = w.key("a1");
    let gid = w.with("b1", |c, env| c.create_group(env, Some("pair".into()), &[alice])).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    // Alice owns a group too: moving re-publishes her own member entry.
    let bob = w.key("b1");
    let gid2 = w.with("a1", |c, env| c.create_group(env, Some("mine".into()), &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid2)).unwrap();
    w.settle().await;

    let rec = w.provision_record(R2);
    w.counter += 1;
    w.with("a1", |c, env| c.move_relay(env, &rec)).unwrap();
    w.settle().await;

    for d in ["a1", "a2"] {
        assert_eq!(w.devices[d].core.state().relay.as_ref().unwrap().origin, R2, "{d}");
    }
    for d in ["b1", "b2"] {
        assert_eq!(w.peer(d, "a1").unwrap().relay.unwrap().url, R2, "{d}");
    }
    let member = w.devices["b1"].core.state().groups[&gid].state.member(&alice).unwrap().clone();
    assert_eq!(member.relay.unwrap().url, R2);

    let same = w.provision_record(R2);
    w.counter += 1;
    assert_eq!(w.with("a1", |c, env| c.move_relay(env, &same)), Err(ActionError::AlreadyProvisioned));

    let conv = w.dm("a1", "b1");
    w.send("b1", conv, "to new relay");
    w.send("b2", gid, "group to new relay");
    w.settle().await;
    for d in ["a1", "a2"] {
        assert!(w.texts(d).contains(&"to new relay".to_string()), "{d}");
        assert!(w.texts(d).contains(&"group to new relay".to_string()), "{d}");
    }
    let member = w.devices["b1"].core.state().groups[&gid2].state.member(&alice).unwrap().clone();
    assert_eq!(member.relay.unwrap().url, R2);
    w.send("a1", gid2, "owned after move");
    w.settle().await;
    assert!(w.texts("b1").contains(&"owned after move".to_string()));
}

#[tokio::test]
async fn a_refused_relay_move_stays_on_the_old_relay() {
    let mut w = alice_and_bob().await;
    let bogus = cbor::to_vec(&ProvisioningRecord::new(R2.into(), [9; 32]));
    assert!(w.with("a1", |c, env| c.move_relay(env, &bogus)).is_ok());
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().relay.as_ref().unwrap().origin, R1);
    assert_eq!(w.peer("b1", "a1").unwrap().relay.unwrap().url, R1);
    assert_eq!(w.failed("a1").last(), Some(&401));
}

#[tokio::test]
async fn only_one_relay_move_is_in_flight() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    let r2 = w.provision_record(R2);
    w.add_relay(R3);
    let r3 = w.provision_record(R3);
    w.with("a1", |c, env| {
        assert!(c.move_relay(env, &r2).is_ok());
        assert_eq!(c.move_relay(env, &r3), Err(ActionError::Invalid("relay move in progress")));
    });
}

/// A second device that sleeps through the move still switches when it reads
/// the old mailbox: the self record carries the new relay even over newer
/// local edits. A stranded device must not point peers or groups back to the
/// old relay through any destination-carrying path.
#[tokio::test]
async fn a_device_left_on_the_old_relay_does_not_point_peers_back() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let alice = w.key("a1");
    let gid = w.with("a1", |c, env| c.create_group(env, Some("pair".into()), &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    let stale = w.devices["a2"].core.save();
    w.devices.get_mut("a2").unwrap().online = false;

    let rec = w.provision_record(R2);
    w.counter += 1;
    w.with("a1", |c, env| c.move_relay(env, &rec)).unwrap();
    w.settle().await;

    // A device offline across the move edits its profile later; when it reads
    // the old mailbox, the higher relay epoch still switches it.
    w.with("a2", |c, env| c.set_profile(env, Some("Alicia".into()), None, None)).unwrap();
    w.devices.get_mut("a2").unwrap().online = true;
    w.settle().await;
    assert_eq!(w.devices["a2"].core.state().relay.as_ref().unwrap().origin, R2);

    // Restore the stale device (old relay, epoch 0) and erase the move
    // record from the old mailbox, as a lost old relay would.
    w.devices.get_mut("a2").unwrap().core = Core::load(&stale).unwrap();
    let mb = qxp_protocol::relay::RelayCredentials::derive(&[1; 16], R1).unwrap().mailbox_id;
    w.relays[R1].admin.execute("DELETE FROM packets WHERE mailbox = ?1", [&mb]).unwrap();
    w.settle().await;
    assert_eq!(w.devices["a2"].core.state().relay.as_ref().unwrap().origin, R1);

    // Ordinary edit, unblock, invitation hello/accept, and group publish all
    // carry the old destination with epoch 0; peers keep the newer R2 entry.
    let before = w.peer("b1", "a1").unwrap().relay.unwrap();
    w.with("a2", |c, env| c.set_profile(env, Some("Alicia".into()), None, None)).unwrap();
    w.settle().await;
    assert_eq!(w.peer("b1", "a1").unwrap().relay.unwrap(), before);

    w.with("a2", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.settle().await;
    w.with("a2", |c, env| c.set_blocked(env, &bob, false)).unwrap();
    w.settle().await;
    assert_eq!(w.peer("b1", "a1").unwrap().relay.unwrap(), before);

    w.with("b1", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let invite = w.devices["b1"].effects.iter().rev().find_map(|e| match e {
        Effect::InviteReady(b) => Some(b.clone()),
        _ => None,
    });
    w.with("a2", |c, env| c.accept_invite(env, &invite.expect("invite"))).unwrap();
    w.settle().await;
    assert_eq!(w.peer("b1", "a1").unwrap().relay.unwrap(), before);

    w.with("a2", |c, env| c.set_group_name(env, &gid, Some("renamed".into()))).unwrap();
    w.settle().await;
    let member = w.devices["b1"].core.state().groups[&gid].state.member(&alice).unwrap().clone();
    assert_eq!(member.relay.unwrap().url, R2);
}

/// §1.2: a recovered device does not assume its mailbox exists; the first
/// successful relay request confirms it, and an unknown mailbox stays unready.
#[tokio::test]
async fn recover_confirms_the_mailbox() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.add_device("a2", Core::recover([1; 16], R1).unwrap());
    assert!(!w.devices["a2"].core.state().relay.as_ref().unwrap().ready);
    w.settle().await;
    assert!(w.devices["a2"].core.state().relay.as_ref().unwrap().ready);

    // A seed the relay never saw has no mailbox: Register 401, never ready.
    w.add_device("c1", Core::recover([3; 16], R1).unwrap());
    w.settle().await;
    assert!(!w.devices["c1"].core.state().relay.as_ref().unwrap().ready);
    assert_eq!(w.failed("c1").first(), Some(&401));

    // Provisioning from a record creates it, and the relay confirms.
    let rec = w.provision_record(R1);
    w.counter += 1;
    w.with("c1", |c, env| c.provision(env, &rec)).unwrap();
    w.settle().await;
    assert!(w.devices["c1"].core.state().relay.as_ref().unwrap().ready);
}

#[tokio::test]
async fn a_refused_invitation_leaves_nothing_queued() {
    let mut w = World::new();
    w.add_device("a1", Core::create([1; 16]));
    let bogus = cbor::to_vec(&ProvisioningRecord::new(R1.into(), [9; 32]));
    w.with("a1", |c, env| c.provision(env, &bogus)).unwrap();
    w.settle().await;
    // Only the mailbox creation failed; no Register or sync followed it.
    assert_eq!(w.failed("a1"), vec![401]);
    let kinds: Vec<_> = w.devices["a1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, vec![RefusedKind::Mailbox]);
    assert!(w.devices["a1"].core.state().outbox.is_empty());
    assert!(!w.devices["a1"].core.state().relay.as_ref().unwrap().ready);

    // Retried with a valid record on the same relay before anything drains:
    // the old setup is replaced, so no stray 401 arrives first.
    let rec = w.provision_record(R1);
    w.counter += 1;
    w.with("a1", |c, env| {
        c.provision(env, &bogus).unwrap();
        c.provision(env, &rec).unwrap();
    });
    assert_eq!(w.devices["a1"].core.state().outbox.len(), 1);
    w.settle().await;
    assert!(w.devices["a1"].core.state().relay.as_ref().unwrap().ready);
    assert_eq!(w.failed("a1"), vec![401]);
}

#[tokio::test]
async fn a_refused_contact_request_is_a_contact_request_refusal() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.add_device("z1", Core::create([9; 16]));
    let stranger = w.key("z1");
    // A card whose relay knows no such mailbox: the request is refused.
    let card = Contact { name: None, relay: Destination { v: 0, url: R1.into(), mailbox_id: [4; 32] }, profile: stranger };
    w.with("a1", |c, env| c.send_request(env, &card)).unwrap();
    w.settle().await;
    let kinds: Vec<_> = w.devices["a1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { status, kind, .. } => Some((*status, *kind)),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, vec![(401, RefusedKind::ContactRequest)]);
}

#[tokio::test]
async fn rescanning_a_used_invitation_is_an_invitation_refusal() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.with("a1", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let invite = w.devices["a1"].effects.iter().rev().find_map(|e| match e {
        Effect::InviteReady(b) => Some(b.clone()),
        _ => None,
    });
    let invite = invite.expect("invite ready");
    w.with("b1", |c, env| c.accept_invite(env, &invite)).unwrap();
    w.settle().await;
    let conv = w.dm("a1", "b1");
    w.send("b1", conv, "hi");
    w.settle().await;
    // Alice revoked the invitation token after Bob's first ordinary event.
    w.devices.get_mut("b1").unwrap().effects.clear();
    w.with("b1", |c, env| c.accept_invite(env, &invite)).unwrap();
    w.settle().await;
    let kinds: Vec<_> = w.devices["b1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { status, kind, .. } => Some((*status, *kind)),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, vec![(401, RefusedKind::Invitation)]);
    assert!(w.peer("b1", "a1").is_some_and(|p| p.is_active()));
}

#[tokio::test]
async fn joining_with_an_invitation() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.with("a1", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let invite = w.devices["a1"].effects.iter().rev().find_map(|e| match e {
        Effect::InviteReady(b) => Some(b.clone()),
        _ => None,
    });
    let invite = invite.expect("invite ready");

    // Bob has no relay: the invitation creates his mailbox on Alice's relay.
    w.add_device("b1", Core::create([2; 16]));
    let inviter = w.with("b1", |c, env| c.provision(env, &invite)).unwrap();
    assert_eq!(inviter, Some(w.key("a1")));
    w.settle().await;
    let relay = w.devices["b1"].core.state().relay.clone().unwrap();
    assert!(relay.ready && relay.origin == R1, "{relay:?}");
    w.with("b1", |c, env| c.accept_invite(env, &invite)).unwrap();
    w.settle().await;
    assert!(w.peer("a1", "b1").unwrap().send_token.is_some());
    assert!(w.peer("b1", "a1").unwrap().send_token.is_some());
    let conv = w.dm("b1", "a1");
    w.send("b1", conv, "hi Alice");
    w.settle().await;
    assert_eq!(w.texts("a1"), ["hi Alice"]);

    // The same invitation creates no second mailbox.
    w.add_device("c1", Core::create([3; 16]));
    w.with("c1", |c, env| c.provision(env, &invite)).unwrap();
    w.settle().await;
    assert!(!w.devices["c1"].core.state().relay.as_ref().unwrap().ready);
    assert_eq!(w.failed("c1").first(), Some(&409));
}

#[tokio::test]
async fn provisioning_again_after_a_refused_record() {
    let mut w = World::new();
    w.add_device("a1", Core::create([1; 16]));
    // A record whose invite the relay does not know.
    let bogus = cbor::to_vec(&ProvisioningRecord::new(R1.into(), [9; 32]));
    w.with("a1", |c, env| c.provision(env, &bogus)).unwrap();
    w.settle().await;
    let failed = w.failed("a1");
    assert!(!failed.is_empty() && failed.iter().all(|s| *s == 401), "{failed:?}");
    assert!(!w.devices["a1"].core.state().relay.as_ref().unwrap().ready);

    let rec = w.provision_record(R2);
    w.with("a1", |c, env| c.provision(env, &rec)).unwrap();
    w.settle().await;
    let relay = w.devices["a1"].core.state().relay.clone().unwrap();
    assert!(relay.ready && relay.origin == R2, "{relay:?}");
    assert!(w.devices["a1"].core.state().outbox.is_empty());
    w.with("a1", |c, env| c.set_profile(env, Some("Alice".into()), None, None)).unwrap();
}

#[tokio::test]
async fn a_malformed_expiry_response_keeps_the_previous_expiry() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.with("a1", |c, _| c.fetch_expiry()).unwrap();
    w.settle().await;
    let before = w.devices["a1"].core.state().expiry.clone();
    assert!(before.is_some());
    w.with("a1", |c, _| c.fetch_expiry()).unwrap();
    let id = w.with("a1", |c, _| c.pending()[0].0);
    w.with("a1", |c, env| {
        c.on_response(env, id, Outcome::Ok(b"not cbor".to_vec()));
        // The bad answer is reported, not swallowed.
        let failed = c.take_effects().iter().any(|e| matches!(e, Effect::RequestFailed { status: 200, .. }));
        assert!(failed, "an undecodable 2xx expiry is a RequestFailed");
    });
    assert_eq!(w.devices["a1"].core.state().expiry, before);
}

#[test]
fn recover_register_url_names_the_mailbox_b64() {
    // The HTTP form names mailboxes in unpadded base64url.
    let c = Core::recover([1; 16], R1).unwrap();
    let (_, req) = &c.pending()[0];
    let mb = qxp_protocol::relay::RelayCredentials::derive(&[1; 16], R1).unwrap().mailbox_id;
    assert_eq!(req.url, format!("{R1}/v0/mailboxes/{}/send-tokens", b64::encode(&mb)));
}

/// §2.4: Alice uploads a sealed file to her relay and sends it; every
/// device of Bob's fetches it without a capability and decrypts it.
#[tokio::test]
async fn files_travel_as_blobs() {
    use qxp_protocol::blob;
    use qxp_protocol::types::FileRef;
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    let photo = b"not really a jpeg".to_vec();
    let key = w.random();
    let (id, ct) = blob::seal(&photo, &key).unwrap();
    let (origin, mut put) = w.devices["a1"].core.blob_upload(&id).unwrap();
    put.body = Some(ct);
    assert_eq!(w.http(&put).await.0, 200);
    let file = FileRef {
        id,
        key,
        url: origin,
        name: Some("a.jpg".into()),
        size: photo.len() as u64,
        r#type: "image/jpeg".into(),
        thumb: None,
        voice: false,
        width: Some(4),
        height: Some(3),
        duration: None,
    };
    let body = TextBody { file: Some(file.clone()), text: "look".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    let mid = w.with("a1", |c, env| c.send_text(env, conv, body)).unwrap();
    w.settle().await;
    for d in ["a2", "b1", "b2"] {
        let m = w.devices[d].messages.iter().find(|m| m.message_id == mid).unwrap_or_else(|| panic!("{d} misses it"));
        let f = m.text.file.as_ref().unwrap();
        assert_eq!(f, &file);
        let get = HttpRequest { method: "GET", url: qxp_client_core::net::blob_url(f), authorization: None, body: None };
        let (status, got) = w.http(&get).await;
        assert_eq!(status, 200);
        assert_eq!(blob::open(&got, &f.key, f.size).unwrap(), photo);
    }
    // A blob for a file of another size, or under another key, is refused.
    let get = HttpRequest { method: "GET", url: qxp_client_core::net::blob_url(&file), authorization: None, body: None };
    let got = w.http(&get).await.1;
    assert!(blob::open(&got, &file.key, file.size + 1).is_err());
    assert!(blob::open(&got, &[0; 32], file.size).is_err());
}

/// Contact requests (§3.4): a card from Alice lets Bob ask Carol, on another
/// relay; Carol accepts on one device and both of hers end with Bob. A
/// request from a peer is answered at once, a declined one tells the sender
/// nothing, and every answer frees its place in the inbox.
#[tokio::test]
async fn contact_requests() {
    let mut w = alice_and_bob().await;
    w.profile("c1", 3, R2, "Carol").await;
    w.recover("c2", 3, R2).await;
    w.handshake("c1", "a1").await;
    let (bob, carol) = (w.key("b1"), w.key("c1"));

    // Alice shares Carol's card with Bob.
    let card = w.devices["a1"].core.contact_card(&carol).unwrap();
    assert_eq!((card.relay.url.as_str(), card.name.as_deref()), (R2, Some("Carol")));
    let conv = w.dm("a1", "b1");
    let body = TextBody { file: None, text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact: Some(card) };
    w.with("a1", |c, env| c.send_text(env, conv, body)).unwrap();
    w.settle().await;
    let card = w.devices["b1"].messages.last().unwrap().text.contact.clone().expect("a card");

    // Bob asks; a push shows it, then both of Carol's devices ask her, and
    // Bob waits.
    w.with("b1", |c, env| c.send_request(env, &card)).unwrap();
    for _ in 0..3 {
        w.step("b1").await;
    }
    let got = peek(&w, "c1").await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].request);
    assert_eq!((got[0].sender, got[0].from.as_deref(), got[0].conversation), (bob, Some("Bob"), w.dm("c1", "b1")));
    w.settle().await;
    assert!(peek(&w, "c1").await.is_empty(), "answered requests show no more");
    for d in ["c1", "c2"] {
        assert!(w.devices[d].core.state().requests.contains_key(&bob), "{d}");
        assert!(w.devices[d].effects.contains(&Effect::ContactRequest(bob)), "{d}");
        assert!(w.peer(d, "b1").is_none(), "{d}");
    }
    assert!(w.peer("b2", "c1").is_some_and(|p| p.send_token.is_none()));

    // Carol accepts on c2: both her devices and both of Bob's end as peers.
    w.with("c2", |c, env| c.accept_request(env, &bob)).unwrap();
    w.settle().await;
    for (d, other) in [("c1", "b1"), ("c2", "b1"), ("b1", "c1"), ("b2", "c1")] {
        let p = w.peer(d, other).unwrap_or_else(|| panic!("{d} knows {other}"));
        assert!(p.send_token.is_some() && p.relay.is_some(), "{d}: {p:?}");
        assert!(w.devices[d].core.state().requests.is_empty(), "{d}");
    }
    let bc = w.dm("b1", "c1");
    w.send("b1", bc, "hi carol");
    w.settle().await;
    assert_eq!(w.texts("c1").last().map(String::as_str), Some("hi carol"));

    // From a peer, a request is answered without asking.
    let before = w.peer("c1", "b1").unwrap().updated_at;
    let card = w.devices["b1"].core.contact_card(&carol).unwrap();
    w.with("b2", |c, env| c.send_request(env, &card)).unwrap();
    w.settle().await;
    assert!(w.devices["c1"].core.state().requests.is_empty());
    assert!(w.peer("c1", "b1").unwrap().updated_at > before);

    // Declined: the sender keeps waiting and is not told.
    w.profile("d1", 4, R1, "Dave").await;
    let dave = w.key("d1");
    w.with("d1", |c, env| c.send_request(env, &card)).unwrap();
    w.settle().await;
    assert_eq!(w.with("c1", |c, _| c.decline_request(&bob)), Err(ActionError::UnknownPeer));
    w.with("c1", |c, _| c.decline_request(&dave)).unwrap();
    w.settle().await;
    assert!(w.peer("c1", "d1").is_none());
    assert!(w.peer("d1", "c1").is_some_and(|p| p.send_token.is_none()));

    // Every request was released; nobody got a refusal.
    let held: u64 = w.relays[R2].admin.query_row("SELECT count(*) FROM packets WHERE request = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(held, 0);
    assert!(w.failed("b1").is_empty() && w.failed("d1").is_empty());
}

#[tokio::test]
async fn a_contact_request_is_released_when_its_sender_becomes_a_peer() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let card_alice = w.with("a1", |c, _| c.contact_card(&alice)).unwrap();
    w.with("b1", |c, env| c.send_request(env, &card_alice)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().requests.contains_key(&bob));

    // Alice asks Bob too: Bob becomes an active peer on Alice's side by her
    // own request, so her waiting request from Bob must be released.
    let card_bob = w.with("b1", |c, _| c.contact_card(&bob)).unwrap();
    w.with("a1", |c, env| c.send_request(env, &card_bob)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().requests.is_empty());
    assert!(w.peer("a1", "b1").is_some_and(|p| p.is_active()));
    assert!(w.peer("b1", "a1").is_some_and(|p| p.is_active()));
    let held: u64 = w.relays[R1].admin.query_row("SELECT count(*) FROM packets WHERE request = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(held, 0);
}

#[tokio::test]
async fn group_members_can_ask_each_other() {
    let mut w = alice_and_bob().await;
    w.profile("c1", 3, R2, "Carol").await;
    w.handshake("a1", "c1").await;
    let (bob, carol) = (w.key("b1"), w.key("c1"));
    assert_eq!(w.devices["b1"].core.member_card(&carol), Err(ActionError::UnknownPeer));
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob, carol])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.with("c1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;

    // Bob met Carol in the group: her record there is enough to ask her.
    let card = w.devices["b1"].core.member_card(&carol).unwrap();
    assert_eq!(card.relay.url.as_str(), R2);
    w.with("b1", |c, env| c.send_request(env, &card)).unwrap();
    w.settle().await;
    w.with("c1", |c, env| c.accept_request(env, &bob)).unwrap();
    w.settle().await;
    assert!(w.peer("b1", "c1").is_some_and(|p| p.send_token.is_some()));
    assert!(w.peer("c1", "b1").is_some_and(|p| p.send_token.is_some()));
}

#[tokio::test]
async fn a_group_id_equal_to_a_direct_chat_does_not_take_it_over() {
    let mut w = alice_and_bob().await;
    w.profile("c1", 3, R1, "Carol").await;
    w.handshake("a1", "c1").await;
    let dm = w.dm("a1", "c1");
    let alice = w.key("a1");
    // Bob picks Alice's direct chat with Carol as his group's ID.
    let conv = w
        .with("b1", |c, env| {
            let mut first = Some(dm);
            let mut r = &mut *env.random;
            let mut random = || first.take().unwrap_or_else(&mut r);
            c.create_group(&mut Env { now: env.now, random: &mut random }, Some("Party".into()), &[alice])
        })
        .unwrap();
    assert_ne!(conv, dm);
    w.settle().await;
    w.with("a1", |c, env| c.join_group(env, &conv)).unwrap();
    w.settle().await;
    w.send("c1", dm, "carol to alice");
    w.settle().await;
    w.send("a1", dm, "alice to carol");
    w.settle().await;
    assert_eq!(w.texts("a1"), ["carol to alice", "alice to carol"]);
    assert_eq!(w.texts("c1"), ["carol to alice", "alice to carol"]);
    assert!(w.texts("b1").is_empty());
}

#[tokio::test]
async fn groups_from_before_derived_conversation_ids_are_dropped() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let conv = w.with("a1", |c, env| c.create_group(env, None, &[bob])).unwrap();
    w.settle().await;
    // The old form: the group stored under its own group_id.
    let mut st = w.devices["a1"].core.state().clone();
    let g = st.groups.remove(&conv).unwrap();
    st.groups.insert(g.state.group_id, g);
    let mut bytes = vec![];
    ciborium::into_writer(&st, &mut bytes).unwrap();
    assert!(Core::load(&bytes).unwrap().state().groups.is_empty());
    assert!(Core::load(&w.devices["a1"].core.save()).unwrap().state().groups.contains_key(&conv));
}

#[tokio::test]
async fn a_state_saved_with_an_inline_group_avatar_loads() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let conv = w.with("a1", |c, env| c.create_group(env, Some("Party".into()), &[bob])).unwrap();
    w.settle().await;
    let mut st = w.devices["a1"].core.state().clone();
    st.groups.get_mut(&conv).unwrap().state.avatar = Some(group_avatar(1));
    // A save an older build made: the picture's bytes inline, not a blob.
    let mut v = cbor::to_value(&st);
    let cbor::Value::Map(m) = &mut v else { panic!() };
    let (_, cbor::Value::Map(groups)) = m.iter_mut().find(|(k, _)| k.as_text() == Some("groups")).unwrap() else { panic!() };
    let (_, cbor::Value::Map(fields)) = groups.first_mut().unwrap() else { panic!() };
    let (_, cbor::Value::Map(state)) = fields.iter_mut().find(|(k, _)| k.as_text() == Some("state")).unwrap() else { panic!() };
    let (_, avatar) = state.iter_mut().find(|(k, _)| k.as_text() == Some("avatar")).unwrap();
    *avatar = cbor::Value::Bytes(vec![0xff, 0xd8, 0xff, 0xd9]);
    let loaded = Core::load(&cbor::to_vec(&v)).unwrap();
    let g = loaded.state().groups.get(&conv).unwrap();
    assert_eq!(g.state.avatar, None);
}

/// Each device's ID, after `start_device` with `name`.
async fn start_devices(w: &mut World, names: &[(&'static str, &'static str)]) -> BTreeMap<&'static str, [u8; 32]> {
    for (dev, name) in names {
        w.with(dev, |c, env| c.start_device(env, name));
    }
    w.settle().await;
    names.iter().map(|(dev, _)| (*dev, w.devices[dev].core.state().device.unwrap())).collect()
}

fn history_effects(w: &World, dev: &str) -> Vec<Effect> {
    w.devices[dev]
        .effects
        .iter()
        .filter(|e| matches!(e, Effect::HistoryRequest { .. } | Effect::HistoryAnswer { .. } | Effect::History { .. }))
        .cloned()
        .collect()
}

#[tokio::test]
async fn devices_are_listed_renamed_and_removed() {
    let mut w = alice_and_bob().await;
    let ids = start_devices(&mut w, &[("a1", "Firefox · Linux"), ("a2", "Safari · iPhone")]).await;
    // A second start keeps the ID and the name.
    w.with("a1", |c, env| c.start_device(env, "Other"));
    assert_eq!(w.devices["a1"].core.state().device, Some(ids["a1"]));
    for d in ["a1", "a2"] {
        let devices = &w.devices[d].core.state().devices;
        assert_eq!(devices.len(), 2, "{d}");
        assert_eq!(devices[&ids["a1"]].name.as_deref(), Some("Firefox · Linux"));
        assert_eq!(devices[&ids["a2"]].name.as_deref(), Some("Safari · iPhone"));
        assert!(devices.values().all(|x| x.seen_at > 0 && !x.removed));
    }
    // Bob's devices never see Alice's.
    assert!(w.devices["b1"].core.state().devices.is_empty());

    // A rename on any device reaches the others.
    w.with("a1", |c, env| c.rename_device(env, &ids["a2"], "Phone")).unwrap();
    w.settle().await;
    assert_eq!(w.devices["a2"].core.state().devices[&ids["a2"]].name.as_deref(), Some("Phone"));

    // seen_at is when the device last started; it is not resent daily.
    let seen = w.devices["a1"].core.state().devices[&ids["a2"]].seen_at;
    w.advance(3_600_000);
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().devices[&ids["a2"]].seen_at, seen);
    w.advance(86_400_000);
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().devices[&ids["a2"]].seen_at, seen);

    // A device is not removed from itself; one removed while it runs comes back.
    assert!(w.with("a1", |c, env| c.remove_device(env, &ids["a1"])).is_err());
    w.with("a1", |c, env| c.remove_device(env, &ids["a2"])).unwrap();
    w.devices.get_mut("a2").unwrap().online = false;
    w.settle().await;
    assert!(w.devices["a1"].core.state().devices[&ids["a2"]].removed);
    w.devices.get_mut("a2").unwrap().online = true;
    w.settle().await;
    for d in ["a1", "a2"] {
        assert!(!w.devices[d].core.state().devices[&ids["a2"]].removed, "{d}");
    }

    // A recovered device learns the list from device sync, and adds itself.
    w.recover("a3", 1, R1).await;
    let a3 = start_devices(&mut w, &[("a3", "Chrome · Android")]).await["a3"];
    for d in ["a1", "a2", "a3"] {
        let devices = &w.devices[d].core.state().devices;
        assert_eq!(devices.len(), 3, "{d}");
        assert_eq!(devices[&a3].name.as_deref(), Some("Chrome · Android"));
        assert_eq!(devices[&ids["a2"]].name.as_deref(), Some("Phone"));
    }
}

#[tokio::test]
async fn history_is_asked_answered_and_sent() {
    let mut w = alice_and_bob().await;
    w.recover("a3", 1, R1).await;
    let ids = start_devices(&mut w, &[("a1", "old"), ("a2", "new"), ("a3", "other")]).await;
    // Not to itself, nor to a device it does not know.
    assert!(w.with("a2", |c, env| c.request_history(env, &ids["a2"], 0)).is_err());
    assert!(w.with("a2", |c, env| c.request_history(env, &[7; 32], 0)).is_err());

    let req = w.with("a2", |c, env| c.request_history(env, &ids["a1"], 1234)).unwrap();
    w.settle().await;
    // Only the device asked keeps it and tells its user.
    assert_eq!(history_effects(&w, "a1"), [Effect::HistoryRequest { request: req }]);
    let ask = &w.devices["a1"].core.state().history_requests[&req];
    assert_eq!((ask.from, ask.since, ask.accepted), (ids["a2"], 1234, false));
    for d in ["a2", "a3", "b1"] {
        assert!(history_effects(&w, d).is_empty(), "{d}");
        assert!(w.devices[d].core.state().history_requests.is_empty(), "{d}");
    }

    // Not sent before the user says yes.
    let part = qxp_protocol::types::HistoryPart { id: [1; 32], key: [2; 32], url: R1.into(), size: 99 };
    assert!(w.with("a1", |c, env| c.send_history(env, &req, vec![part.clone()])).is_err());
    w.with("a1", |c, env| c.answer_history(env, &req, true, 5000, 3)).unwrap();
    w.settle().await;
    assert!(history_effects(&w, "a2").contains(&Effect::HistoryAnswer { request: req, accepted: true, bytes: 5000, files: 3 }));
    // Accepted, it waits for the upload, also across a restart.
    assert!(w.devices["a1"].core.state().history_requests[&req].accepted);
    w.with("a1", |c, env| c.send_history(env, &req, vec![part.clone()])).unwrap();
    w.settle().await;
    assert!(history_effects(&w, "a2").contains(&Effect::History { request: req, parts: vec![part] }));
    assert!(w.devices["a1"].core.state().history_requests.is_empty());
    assert!(!history_effects(&w, "b1").iter().any(|e| matches!(e, Effect::History { .. })));

    // Declined: the request goes, and the asking device hears so with no counts.
    let req = w.with("a2", |c, env| c.request_history(env, &ids["a1"], 0)).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.answer_history(env, &req, false, 5000, 3)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().history_requests.is_empty());
    assert!(history_effects(&w, "a2").contains(&Effect::HistoryAnswer { request: req, accepted: false, bytes: 0, files: 0 }));

    // Unanswered for 7 days, it goes.
    let req = w.with("a2", |c, env| c.request_history(env, &ids["a1"], 0)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().history_requests.contains_key(&req));
    w.advance(7 * 86_400_000);
    w.settle().await;
    assert!(w.devices["a1"].core.state().history_requests.is_empty());
    assert!(w.with("a1", |c, env| c.answer_history(env, &req, true, 1, 1)).is_err());
}

/// Whether `dev` holds the group with a picture, and how many times it was
/// told the picture was removed.
fn photo(w: &World, dev: &str, gid: &[u8; 32]) -> (bool, usize) {
    let has = w.devices[dev].core.state().groups.get(gid).is_some_and(|g| g.state.avatar.is_some());
    let removed = w.devices[dev]
        .effects
        .iter()
        .filter(|e| matches!(e, Effect::GroupNotice { changes, .. } if changes.iter().any(|c| matches!(c, qxp_client_core::GroupChange::Avatar(false)))))
        .count();
    (has, removed)
}

/// A group of Alice's with Bob in it and a picture set after he joined.
async fn group_with_photo(w: &mut World, offline: Option<&'static str>) -> [u8; 32] {
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, Some("g".into()), &[bob])).unwrap();
    w.settle().await;
    if let Some(d) = offline {
        w.devices.get_mut(d).unwrap().online = false;
    }
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.set_group_avatar(env, &gid, Some(group_avatar(7)))).unwrap();
    w.settle().await;
    gid
}

/// A new device of the owner reads an old `group-join` before the state
/// with the picture: it must not republish the old state (§5.3).
#[tokio::test]
async fn a_restored_owner_device_keeps_the_group_picture() {
    let mut w = alice_and_bob().await;
    let gid = group_with_photo(&mut w, None).await;
    w.recover("a3", 1, R1).await;
    w.settle().await;
    for d in ["a1", "a2", "a3", "b1", "b2"] {
        assert_eq!(photo(&w, d, &gid), (true, 0), "{d}");
    }
}

/// The same for an owner device that was offline while it changed.
#[tokio::test]
async fn an_owner_device_back_online_keeps_the_group_picture() {
    let mut w = alice_and_bob().await;
    let gid = group_with_photo(&mut w, Some("a2")).await;
    w.devices.get_mut("a2").unwrap().online = true;
    w.settle().await;
    for d in ["a1", "a2", "b1"] {
        assert_eq!(photo(&w, d, &gid), (true, 0), "{d}");
    }
    // Bob's join still reached the state.
    let st = &w.devices["a1"].core.state().groups[&gid].state;
    assert!(st.member(&w.key("b1")).is_some_and(|m| m.relay.is_some()));
}

#[tokio::test]
async fn group_content_to_a_departed_member_is_a_group_refusal() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.profile("c1", 3, R1, "Carol").await;
    w.handshake("a1", "b1").await;
    w.handshake("a1", "c1").await;
    let (bob, carol) = (w.key("b1"), w.key("c1"));
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob, carol])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.with("c1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;

    // Bob stays offline while Carol leaves and Alice republishes.
    w.devices.get_mut("b1").unwrap().online = false;
    w.with("c1", |c, env| c.leave_group(env, &gid)).unwrap();
    w.settle().await;
    w.devices.get_mut("b1").unwrap().online = true;
    w.devices.get_mut("b1").unwrap().effects.clear();
    let body = TextBody { file: None, text: "stale".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    w.with("b1", |c, env| c.send_text(env, gid, body)).unwrap();
    w.settle().await;
    let kinds: Vec<_> = w.devices["b1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { status, kind, .. } => Some((*status, *kind)),
            _ => None,
        })
        .collect();
    assert!(kinds.contains(&(401, RefusedKind::Group)), "{kinds:?}");
}

/// §5.3: a group-state from a non-owner or dated before the current state is
/// ignored, and group content from a stranger or an ex-member is dropped.
#[tokio::test]
async fn group_state_and_content_are_authorized() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.profile("c1", 3, R1, "Carol").await;
    w.handshake("a1", "b1").await;
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, Some("G".into()), &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    let now = w.now.load(Ordering::SeqCst) + 10;

    // Bob is a member but not the owner: his state is ignored.
    let mut st = w.devices["a1"].core.state().groups[&gid].state.clone();
    st.name = Some("evil".into());
    deliver_signed(&w, 1, 2, "group-state", gid, &cbor::to_value(&st), now).await;
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().groups[&gid].state.name.as_deref(), Some("G"));

    // A valid owner state dated before the current one is ignored.
    let created = w.devices["a1"].core.state().groups[&gid].created_at;
    let mut old = w.devices["a1"].core.state().groups[&gid].state.clone();
    old.name = Some("old".into());
    deliver_signed(&w, 1, 1, "group-state", gid, &cbor::to_value(&old), created.saturating_sub(5)).await;
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().groups[&gid].state.name.as_deref(), Some("G"));

    // Carol is no member at all: her group text is dropped.
    let text = cbor::to_value(&TextBody { file: None, text: "spam".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None });
    deliver_signed(&w, 1, 3, "text", gid, &text, now + 5).await;
    w.settle().await;
    assert!(w.texts("a1").is_empty(), "{:?}", w.texts("a1"));

    // Bob leaves: his later group text is dropped too.
    w.with("b1", |c, env| c.leave_group(env, &gid)).unwrap();
    w.settle().await;
    deliver_signed(&w, 1, 2, "text", gid, &text, now + 10).await;
    w.settle().await;
    assert!(w.texts("a1").is_empty(), "{:?}", w.texts("a1"));
}

#[tokio::test]
async fn blocking_a_sender_releases_their_waiting_request() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let card_alice = w.with("a1", |c, _| c.contact_card(&alice)).unwrap();
    w.with("b1", |c, env| c.send_request(env, &card_alice)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().requests.contains_key(&bob));

    // Alice asks Bob too, so he becomes a pending peer, then blocks him
    // before her next read answers his waiting request.
    let card_bob = w.with("b1", |c, _| c.contact_card(&bob)).unwrap();
    w.with("a1", |c, env| c.send_request(env, &card_bob)).unwrap();
    w.with("a1", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.settle().await;
    assert!(!w.devices["a1"].core.state().requests.contains_key(&bob));
    let held: u64 = w.relays[R1].admin.query_row("SELECT count(*) FROM packets WHERE request = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(held, 0);
}

#[tokio::test]
async fn a_blocked_peer_repeating_its_hello_is_ignored() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.with("a1", |c, env| c.create_invite(env)).unwrap();
    w.settle().await;
    let invite = w.devices["a1"].effects.iter().rev().find_map(|e| match e {
        Effect::InviteReady(b) => Some(b.clone()),
        _ => None,
    });
    let invite = invite.expect("invite ready");
    w.add_device("b1", Core::create([2; 16]));
    w.with("b1", |c, env| c.provision(env, &invite)).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.accept_invite(env, &invite)).unwrap();
    w.settle().await;
    let bob = w.key("b1");
    w.with("a1", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.settle().await;
    let before = w.peer("a1", "b1").unwrap();
    assert!(before.blocked);
    // The invitation is still consumed by Bob: a repeated hello must not
    // answer him (no peer-accept, no rewrite of his record).
    w.with("b1", |c, env| c.accept_invite(env, &invite)).unwrap();
    w.settle().await;
    assert_eq!(w.peer("a1", "b1").unwrap(), before);
}

#[tokio::test]
async fn a_consumed_invitation_is_revoked_once() {
    use qxp_client_core::net::Op;
    let mut w = alice_and_bob().await;
    let revokes = |w: &World| w.devices["a1"].core.state().outbox.iter().filter(|r| matches!(r.op, Op::Revoke { .. })).count();
    let conv = w.dm("b1", "a1");
    // The first non-bootstrap event from the initiator revokes the invitation.
    w.send("b1", conv, "first");
    w.settle().await;
    let invite = w.devices["a1"].core.state().invites.values().next().cloned().expect("a handshake consumed an invitation");
    assert!(invite.consumed && invite.consumed_by.is_some() && invite.revoked);
    assert_eq!(revokes(&w), 0, "already sent and settled");
    // Another event from the same initiator revokes nothing again.
    w.send("b1", conv, "second");
    w.step("b1").await;
    w.step("a1").await;
    assert_eq!(revokes(&w), 0);
}

#[tokio::test]
async fn an_unsorted_settings_map_is_read() {
    use qxp_protocol::cbor::Value;
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    let mut st = w.devices["a1"].core.state().clone();
    let map = vec![(Value::Text("b".into()), Value::Integer(1.into())), (Value::Text("a".into()), Value::Integer(2.into()))];
    st.me.settings = Some(cbor::to_vec(&Value::Map(map)));
    w.devices.get_mut("a1").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    assert_eq!(w.devices["a1"].core.settings().len(), 2);
}

#[tokio::test]
async fn a_listed_member_joins_again_without_reaching_the_owner() {
    let mut w = alice_and_bob().await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let gid = w.with("a1", |c, env| c.create_group(env, Some("duo".into()), &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    // The state now lists Bob with his own entry; the owner is unreachable.
    w.with("b1", |c, env| c.set_blocked(env, &alice, true)).unwrap();
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    assert_eq!(w.devices["b1"].core.state().groups[&gid].status, GroupStatus::Joined);
}

#[tokio::test]
async fn a_waiting_request_is_pruned_by_this_device_clock() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    // Bob's clock is far behind: his hello's date is older than the request life.
    w.skew("b1", -(qxp_protocol::types::REQUEST_TTL as i64) - 1000);
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let card = w.with("a1", |c, _| c.contact_card(&alice)).unwrap();
    w.with("b1", |c, env| c.send_request(env, &card)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().requests.contains_key(&bob));
}

#[tokio::test]
async fn a_waiting_request_older_than_the_relay_life_is_dropped() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let card = w.with("a1", |c, _| c.contact_card(&alice)).unwrap();
    w.with("b1", |c, env| c.send_request(env, &card)).unwrap();
    w.settle().await;
    assert!(w.devices["a1"].core.state().requests.contains_key(&bob));
    w.advance(qxp_protocol::types::REQUEST_TTL + 1);
    w.settle().await;
    assert!(w.devices["a1"].core.state().requests.is_empty());
}

#[tokio::test]
async fn group_state_and_group_join_refusals_are_group_kind() {
    // Owner's group-state to a member who blocked it.
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.handshake("a1", "b1").await;
    let (alice, bob) = (w.key("a1"), w.key("b1"));
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.set_blocked(env, &alice, true)).unwrap();
    w.settle().await;
    w.devices.get_mut("a1").unwrap().effects.clear();
    w.with("a1", |c, env| c.set_group_avatar(env, &gid, Some(group_avatar(1)))).unwrap();
    w.settle().await;
    let kinds: Vec<_> = w.devices["a1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { status, kind, .. } => Some((*status, *kind)),
            _ => None,
        })
        .collect();
    assert!(kinds.contains(&(401, RefusedKind::Group)), "{kinds:?}");

    // A member's group-join to an owner who blocked it.
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.handshake("a1", "b1").await;
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.settle().await;
    w.devices.get_mut("b1").unwrap().effects.clear();
    w.with("b1", |c, env| c.leave_group(env, &gid)).unwrap();
    w.settle().await;
    let kinds: Vec<_> = w.devices["b1"]
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestFailed { status, kind, .. } => Some((*status, *kind)),
            _ => None,
        })
        .collect();
    assert!(kinds.contains(&(401, RefusedKind::Group)), "{kinds:?}");
}

#[tokio::test]
async fn provisioning_over_a_recover_keeps_its_register() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.add_device("a2", Core::recover([1; 16], R1).unwrap());
    let rec = w.provision_record(R1);
    w.counter += 1;
    w.with("a2", |c, env| c.provision(env, &rec)).unwrap();
    w.settle().await;
    assert!(w.devices["a2"].core.state().relay.as_ref().unwrap().ready);
    assert!(w.failed("a2").contains(&409));
}

/// §0.4: a record stamped in the future by a fast clock is read as the
/// reader's clock at receipt, so the fast device's edit does not jump ahead of
/// the slow device's later ones on the slow device. The fast device keeps its
/// own stamp, so its own view stays until its clock is right.
#[tokio::test]
async fn skewed_clocks_cap_records_at_the_readers_clock() {
    let mut w = alice_and_bob().await;
    w.skew("a2", 3_600_000);
    let t = w.now.load(Ordering::SeqCst);
    // a2 renames the profile first, stamped an hour ahead.
    w.with("a2", |c, env| c.set_profile(env, Some("Alice Fast".into()), None, None)).unwrap();
    w.settle().await;
    let a1 = w.devices["a1"].core.state().me.clone();
    assert_eq!(a1.name.as_deref(), Some("Alice Fast"));
    assert!(a1.updated_at <= t + 60_000, "capped at receipt, not an hour ahead: {}", a1.updated_at);
    // A minute on, a1 makes the newer edit; it wins on a1.
    w.advance(60_000);
    w.with("a1", |c, env| c.set_profile(env, Some("Alice Slow".into()), None, None)).unwrap();
    w.settle().await;
    assert_eq!(w.devices["a1"].core.state().me.name.as_deref(), Some("Alice Slow"));
    // a2's own record is still stamped an hour ahead: §0.4 caps at the
    // reader, so a2 keeps its value until its clock is right or it edits again.
    assert_eq!(w.devices["a2"].core.state().me.name.as_deref(), Some("Alice Fast"));
}

/// §0.4: a message stamped in the future by a fast device is stored with the
/// reader's clock at receipt.
#[tokio::test]
async fn a_future_created_at_is_stored_as_the_readers_clock() {
    let mut w = alice_and_bob().await;
    w.skew("a1", 3_600_000);
    let conv = w.dm("a1", "b1");
    let t = w.now.load(Ordering::SeqCst);
    w.send("a1", conv, "from the future");
    w.settle().await;
    for d in ["b1", "b2"] {
        let m = w.devices[d].messages.iter().find(|m| m.text.text == "from the future").unwrap_or_else(|| panic!("{d}: delivered"));
        assert!(m.created_at >= t && m.created_at < t + 60_000, "{d}: capped to the reader's clock: {}", m.created_at);
    }
}

/// §2.3: a 5xx or dropped connection keeps the request at its lane's
/// head, with no follow-up sent, and the same request goes out next round.
#[tokio::test]
async fn a_retry_keeps_the_same_request_at_the_head() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    w.offline("a1", true);
    w.send("a1", conv, "after retry");
    let ids: Vec<u64> = w.devices["a1"].core.pending().into_iter().map(|(id, _)| id).collect();
    assert!(!ids.is_empty());
    let queued = w.devices["a1"].core.state().outbox.len();
    let effects = w.devices["a1"].effects.len();
    // Each lane's head: a retry leaves every request where it was.
    w.with("a1", |c, env| {
        for id in &ids {
            c.on_response(env, *id, Outcome::Retry);
        }
    });
    let after: Vec<u64> = w.devices["a1"].core.pending().into_iter().map(|(id, _)| id).collect();
    assert_eq!(after, ids, "the same request ids are sent again");
    assert_eq!(w.devices["a1"].core.state().outbox.len(), queued, "nothing dropped or followed up");
    assert_eq!(w.devices["a1"].effects.len(), effects, "a retry has no effect");
    // A retried read leaves the cursor where it was.
    let cursor = w.devices["a1"].core.state().relay.as_ref().unwrap().cursor;
    w.with("a1", |c, env| c.on_read(env, R1, Outcome::Retry));
    assert_eq!(w.devices["a1"].core.state().relay.as_ref().unwrap().cursor, cursor);
    assert_eq!(w.devices["a1"].effects.len(), effects);
    // Online again: the request goes out and arrives.
    w.offline("a1", false);
    w.settle().await;
    assert_eq!(w.texts("b1"), ["after retry"]);
}

/// §5.3: a group state older than the one held is not accepted again, so a
/// removed member is not resurrected by a re-read old packet.
#[tokio::test]
async fn a_superseded_group_state_is_ignored() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, Some("club".into()), &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    let old = w.devices["b1"].core.state().groups[&gid].state.clone();
    let old_at = w.devices["b1"].core.state().groups[&gid].created_at;
    // The owner removes Bob: state N+1.
    w.with("a1", |c, env| c.set_group_members(env, &gid, &[])).unwrap();
    w.settle().await;
    let now = w.devices["b1"].core.state().groups[&gid].clone();
    assert!(now.state.member(&bob).is_none());
    // State N arrives again, as an old packet re-read would bring it.
    deliver_signed(&w, 2, 1, qxp_protocol::event::kind::GROUP_STATE, qxp_protocol::event::group_conversation_id(&gid), &cbor::to_value(&old), old_at).await;
    w.settle().await;
    let after = &w.devices["b1"].core.state().groups[&gid];
    assert_eq!(after.state, now.state, "the old state is not accepted again");
    assert_eq!(after.created_at, now.created_at);
    assert_eq!(after.status, now.status);
}

/// §5.4: an event of an unknown kind, or a packet sealed for another
/// profile, does not stop the rest of the read.
#[tokio::test]
async fn an_unknown_kind_or_foreign_packet_does_not_stop_a_read() {
    let mut w = alice_and_bob().await;
    let conv = w.dm("a1", "b1");
    let t = w.now.load(Ordering::SeqCst);
    let body = cbor::to_value(&TextBody { text: "unknown".into(), file: None, reply_to: None, forwarded: false, location: None, gif: None, contact: None });
    // A kind the core does not know.
    deliver_signed(&w, 2, 1, "future-kind", conv, &body, t).await;
    // A packet sealed for someone else, in Bob's mailbox.
    let sender = qxp_protocol::keys::ProfileKeys::from_seed([1; 16]);
    let other = qxp_protocol::keys::ProfileKeys::from_seed([3; 16]).profile_key;
    let ev = qxp_protocol::event::Event::new(sender.profile_key, conv, [7; 32], t, qxp_protocol::event::kind::TEXT, &body);
    let signed = qxp_protocol::event::sign(&sender, &ev).unwrap();
    let packet = qxp_protocol::packet::seal(&signed, &other, [9; 32]).unwrap();
    let creds = qxp_protocol::relay::RelayCredentials::derive(&[2; 16], R1).unwrap();
    let req = qxp_protocol::types::SubmitPacket { ttl: 7 * qxp_protocol::types::DAY_MS, quiet: true, packet };
    w.relays[R1].relay.submit(&creds.mailbox_id, &creds.self_token(), &req).unwrap();
    // A real message behind them still arrives, and later reads work.
    w.send("a1", conv, "still delivered");
    w.settle().await;
    assert_eq!(w.texts("b1"), ["still delivered"]);
    assert_eq!(w.texts("b2"), ["still delivered"]);
    w.send("a1", conv, "and again");
    w.settle().await;
    assert_eq!(w.texts("b1"), ["still delivered", "and again"]);
}

/// §5.2: an invite record that omits `consumed_by` does not unlearn who
/// consumed the invitation.
#[tokio::test]
async fn an_invite_record_without_consumed_by_does_not_unlearn_it() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.recover("a2", 1, R1).await;
    w.profile("b1", 2, R1, "Bob").await;
    w.handshake("a1", "b1").await;
    w.settle().await;
    let bob = w.key("b1");
    for d in ["a1", "a2"] {
        let inv = w.devices[d].core.state().invites.values().next().expect("invite");
        assert_eq!(inv.consumed_by, Some(bob), "{d} knows who consumed it");
    }
    // a1 synced before the hello: its record says consumed, but not by whom.
    let mut st = w.devices["a1"].core.state().clone();
    for inv in st.invites.values_mut() {
        inv.consumed_by = None;
    }
    w.devices.get_mut("a1").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    // a2 asks again, and a1 answers with its records.
    let mut st = w.devices["a2"].core.state().clone();
    st.needs_sync_request = true;
    w.devices.get_mut("a2").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    w.settle().await;
    let inv = w.devices["a2"].core.state().invites.values().next().expect("invite");
    assert_eq!(inv.consumed_by, Some(bob), "a2 keeps who consumed it");
}

/// §1.2: only a `self` record ends the state of not knowing the profile's own
/// data; a device record (or an invite, a peer, a group) does not.
#[tokio::test]
async fn only_a_profile_record_ends_the_unknown_profile_state() {
    let mut w = World::new();
    w.profile("a1", 1, R1, "Alice").await;
    w.recover("a2", 1, R1).await;
    w.settle().await;
    // a2 as after a partial sync that carried no self record.
    let mut st = w.devices["a2"].core.state().clone();
    st.me.profile_unknown = true;
    w.devices.get_mut("a2").unwrap().core = Core::load(&cbor::to_vec(&st)).unwrap();
    w.with("a1", |c, env| c.start_device(env, "laptop"));
    let id = w.devices["a1"].core.state().device.expect("device id");
    w.with("a1", |c, env| c.rename_device(env, &id, "laptop")).unwrap();
    w.settle().await;
    assert!(w.devices["a2"].core.state().me.profile_unknown, "a device record is not profile data");
    w.with("a1", |c, env| c.set_profile(env, Some("Alice2".into()), None, None)).unwrap();
    w.settle().await;
    assert!(!w.devices["a2"].core.state().me.profile_unknown, "a self record is");
}

/// §5.3: blocking a peer hides its messages, not the peer; an owner may still
/// list it in a group state.
#[tokio::test]
async fn a_blocked_peer_can_still_be_a_group_member() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    w.with("a1", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.settle().await;
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob])).unwrap();
    w.settle().await;
    assert!(w.devices["a2"].core.state().groups[&gid].state.member(&bob).is_some(), "listed while blocked");
    // Removed from the group and put back while still blocked.
    w.with("a1", |c, env| c.set_group_members(env, &gid, &[])).unwrap();
    w.settle().await;
    w.with("a1", |c, env| c.set_group_members(env, &gid, &[bob])).unwrap();
    w.settle().await;
    assert!(w.devices["a2"].core.state().groups[&gid].state.member(&bob).is_some(), "listed again while blocked");
}

/// §5.3: a member that leaves and is listed again rejoins with a working group
/// token, so the group's messages reach it again.
#[tokio::test]
async fn rejoining_a_group_makes_its_messages_arrive_again() {
    let mut w = alice_and_bob().await;
    let bob = w.key("b1");
    let gid = w.with("a1", |c, env| c.create_group(env, None, &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    // The owner blocks Bob and drops him; Bob leaves.
    w.with("a1", |c, env| c.set_blocked(env, &bob, true)).unwrap();
    w.with("a1", |c, env| c.set_group_members(env, &gid, &[])).unwrap();
    w.with("b1", |c, env| c.leave_group(env, &gid)).unwrap();
    w.settle().await;
    // Unblocked and listed again: Bob rejoins and hears the group again.
    w.with("a1", |c, env| c.set_blocked(env, &bob, false)).unwrap();
    w.with("a1", |c, env| c.set_group_members(env, &gid, &[bob])).unwrap();
    w.settle().await;
    w.with("b1", |c, env| c.join_group(env, &gid)).unwrap();
    w.settle().await;
    w.send("a1", gid, "welcome back");
    w.settle().await;
    assert!(w.texts("b1").contains(&"welcome back".to_string()), "b1 hears the group again");
}

const MINUTE: u64 = 60_000;

/// §2.3: a send the relay rate-limits is no refusal. It waits at the head
/// of its lane and goes once the minute turns.
#[tokio::test]
async fn a_rate_limited_send_waits_for_the_minute_to_turn() {
    let mut w = World::with_throttle(Throttle { new_users_per_hour: 0, msgs_per_minute: 40 });
    w.profile("a1", 1, R1, "Alice").await;
    w.profile("b1", 2, R1, "Bob").await;
    w.handshake("a1", "b1").await;
    let conv = w.dm("a1", "b1");
    for i in 0..60 {
        w.send("b1", conv, &format!("m{i}"));
    }
    w.settle().await;
    let delivered = w.texts("a1").len();
    assert!(delivered > 0 && delivered < 60, "delivered {delivered}");
    assert!(w.failed("b1").is_empty(), "429 is no refusal: {:?}", w.failed("b1"));
    // Each minute, another 40 get through.
    for _ in 0..3 {
        w.advance(MINUTE);
        w.settle().await;
    }
    assert_eq!(w.texts("a1").len(), 60);
}
