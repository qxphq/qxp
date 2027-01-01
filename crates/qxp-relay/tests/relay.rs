//! The relay's API: every status code of §2's table, idempotent retries,
//! positions and `last`, `ttl`
//! clamping, size bounds, and expiry. Open-read push suppression (§6) is
//! tested in `push`.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use qxp_protocol::relay::cap_hash;
use qxp_protocol::types::*;
use qxp_protocol::{b64, bounds, cbor};
use qxp_relay::push::{PUSH_EVERY_MS, PUSH_GRACE_MS, PushJob, is_push_endpoint, vapid_header};
use qxp_relay::{DEFAULT_LIMITS, Relay, Throttle, router};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const T0: u64 = 1_800_000_000_000;

struct Harness {
    relay: Arc<Relay>,
    now: Arc<AtomicU64>,
}

/// A mailbox created through the API.
struct Mb {
    id: [u8; 32],
    owner: [u8; 32],
}

impl Harness {
    fn new() -> Self {
        Self::build(false).0
    }

    /// With pushes on: also the queue of pushes the relay asks for.
    fn build(push: bool) -> (Self, Option<tokio::sync::mpsc::UnboundedReceiver<PushJob>>) {
        Self::with(DEFAULT_LIMITS, push)
    }

    /// With these limits, pushes off.
    fn limited(limits: Limits) -> Self {
        Self::with(limits, false).0
    }

    fn with(limits: Limits, push: bool) -> (Self, Option<tokio::sync::mpsc::UnboundedReceiver<PushJob>>) {
        let now = Arc::new(AtomicU64::new(T0));
        let n = now.clone();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let mut relay = Relay::open(conn, limits, Arc::new(move || n.load(Ordering::SeqCst))).unwrap();
        let jobs = push.then(|| relay.enable_push([7; 32]).unwrap());
        (Harness { relay: Arc::new(relay), now }, jobs)
    }

    /// With these rate limits (§2.1, §2.3), pushes off.
    fn throttled(throttle: Throttle) -> Self {
        Self::throttle_open(throttle, false)
    }

    /// With these rate limits, and open invites if `open_invites`.
    fn throttle_open(throttle: Throttle, open_invites: bool) -> Self {
        let now = Arc::new(AtomicU64::new(T0));
        let n = now.clone();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let relay =
            Relay::open(conn, DEFAULT_LIMITS, Arc::new(move || n.load(Ordering::SeqCst))).unwrap().with_throttle(throttle).with_open_invites(open_invites);
        Harness { relay: Arc::new(relay), now }
    }

    /// A relay whose `push` table has the wrong shape: using it fails in
    /// SQLite.
    fn broken() -> Self {
        let now = Arc::new(AtomicU64::new(T0));
        let n = now.clone();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE push (x INTEGER);").unwrap();
        let mut relay = Relay::open(conn, DEFAULT_LIMITS, Arc::new(move || n.load(Ordering::SeqCst))).unwrap();
        relay.enable_push([7; 32]).unwrap();
        Harness { relay: Arc::new(relay), now }
    }

    fn advance(&self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }

    /// Waits until `n` reads are in progress: a fixed sleep would let a
    /// test pass with the waiter not yet registered.
    async fn wait_reads(&self, n: usize) {
        for _ in 0..500 {
            if self.relay.open_reads() == n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the relay never had {n} open reads");
    }

    async fn raw(&self, method: &str, path: &str, auth: Option<&str>, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(a) = auth {
            req = req.header(header::AUTHORIZATION, a);
        }
        let resp = router(self.relay.clone()).oneshot(req.body(Body::from(body)).unwrap()).await.unwrap();
        let status = resp.status();
        if status.is_success() {
            assert_eq!(resp.headers()[header::CONTENT_TYPE], "application/cbor");
        }
        (status, resp.into_body().collect().await.unwrap().to_bytes().to_vec())
    }

    async fn call(&self, method: &str, path: &str, cap: Option<&[u8; 32]>, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
        let auth = cap.map(|c| format!("qxp {}", b64::encode(c)));
        self.raw(method, path, auth.as_deref(), body).await
    }

    fn invite(&self, seed: u8) -> [u8; 32] {
        let cap = [seed; 32];
        self.relay.add_invite(&cap).unwrap();
        cap
    }

    async fn create(&self, invite: &[u8; 32], id: [u8; 32], owner: [u8; 32]) -> StatusCode {
        let body = cbor::to_vec(&CreateMailbox { mailbox_id: id, owner_cap_hash: cap_hash(&owner) });
        self.call("POST", "/v0/mailboxes", Some(invite), body).await.0
    }

    async fn mailbox(&self, seed: u8) -> Mb {
        let inv = self.invite(seed);
        let mb = Mb { id: [seed + 1; 32], owner: [seed + 2; 32] };
        assert_eq!(self.create(&inv, mb.id, mb.owner).await, StatusCode::OK);
        mb
    }

    async fn token_op(&self, mb: &Mb, op: &str, cap: &[u8; 32], token: &[u8; 32]) -> StatusCode {
        let path = format!("/v0/mailboxes/{}/send-tokens{op}", b64::encode(&mb.id));
        self.call("POST", &path, Some(cap), cbor::to_vec(&SendTokenBody { send_token: *token })).await.0
    }

    async fn submit_raw(&self, mb: &Mb, token: &[u8; 32], body: Vec<u8>) -> (StatusCode, Vec<u8>) {
        self.call("POST", &format!("/v0/mailboxes/{}/packets", b64::encode(&mb.id)), Some(token), body).await
    }

    async fn submit(&self, mb: &Mb, token: &[u8; 32], packet: Vec<u8>, ttl: u64) -> Result<SubmitResponse, StatusCode> {
        match self.submit_raw(mb, token, cbor::to_vec(&SubmitPacket { ttl, quiet: false, packet })).await {
            (StatusCode::OK, b) => Ok(cbor::from_slice(&b, bounds::OBJECT).unwrap()),
            (s, _) => Err(s),
        }
    }

    async fn read(&self, mb: &Mb, query: &str) -> Result<(ReadResponse, usize), StatusCode> {
        let path = format!("/v0/mailboxes/{}/packets{query}", b64::encode(&mb.id));
        match self.call("GET", &path, Some(&mb.owner), vec![]).await {
            (StatusCode::OK, b) => Ok((cbor::from_slice(&b, bounds::READ_BODY).unwrap(), b.len())),
            (s, _) => Err(s),
        }
    }
}

const DAY: u64 = 86_400_000;

#[tokio::test]
async fn create_mailbox() {
    let h = Harness::new();
    let inv = h.invite(1);
    let (id, owner) = ([2; 32], [3; 32]);
    let body = |id, owner: [u8; 32]| cbor::to_vec(&CreateMailbox { mailbox_id: id, owner_cap_hash: cap_hash(&owner) });

    // Auth and body failures leave the invite unused.
    assert_eq!(h.call("POST", "/v0/mailboxes", None, body(id, owner)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.create(&[9; 32], id, owner).await, StatusCode::UNAUTHORIZED);
    assert_eq!(h.raw("POST", "/v0/mailboxes", Some("Bearer x"), body(id, owner)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.raw("POST", "/v0/mailboxes", Some("qxp AAAA"), body(id, owner)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.call("POST", "/v0/mailboxes", Some(&inv), vec![0xff]).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.call("POST", "/v0/mailboxes", Some(&inv), vec![]).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.call("POST", "/v0/mailboxes", Some(&inv), vec![0; bounds::OBJECT + 1]).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(h.call("POST", "/v0/mailboxes", Some(&inv), vec![0; bounds::SUBMIT_BODY + 1]).await.0, StatusCode::PAYLOAD_TOO_LARGE);

    let (s, b) = h.call("POST", "/v0/mailboxes", Some(&inv), body(id, owner)).await;
    assert_eq!(s, StatusCode::OK);
    let resp: CreateMailboxResponse = cbor::from_slice(&b, bounds::OBJECT).unwrap();
    assert_eq!(resp.limits, DEFAULT_LIMITS);
    assert!(cbor::is_deterministic(&b));

    // Retry with the same invite and body is idempotent; anything else conflicts.
    assert_eq!(h.create(&inv, id, owner).await, StatusCode::OK);
    assert_eq!(h.create(&inv, id, [4; 32]).await, StatusCode::CONFLICT);
    assert_eq!(h.create(&inv, [5; 32], [6; 32]).await, StatusCode::CONFLICT);

    // A fresh invite cannot take an existing mailbox ID or a used capability hash.
    let inv2 = h.invite(10);
    assert_eq!(h.create(&inv2, id, owner).await, StatusCode::CONFLICT);
    assert_eq!(h.create(&inv2, id, [4; 32]).await, StatusCode::CONFLICT);
    assert_eq!(h.create(&inv2, [5; 32], owner).await, StatusCode::CONFLICT);
    assert_eq!(h.create(&inv2, [5; 32], inv2).await, StatusCode::CONFLICT);
    assert_eq!(h.create(&inv2, [5; 32], [6; 32]).await, StatusCode::OK);

    // Invites themselves are unique.
    assert!(h.relay.add_invite(&inv).is_err());
}

#[tokio::test]
async fn member_invites() {
    let h = Harness::new();
    let alice = h.mailbox(10).await;
    let path = format!("/v0/mailboxes/{}/invites", b64::encode(&alice.id));
    let add = |cap: [u8; 32]| cbor::to_vec(&InviteBody { invite_cap_hash: cap_hash(&cap) });
    let invite = [20; 32];

    // Only the owner may add one; then it creates exactly one mailbox.
    assert_eq!(h.call("POST", &path, None, add(invite)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("POST", &path, Some(&[99; 32]), add(invite)).await.0, StatusCode::UNAUTHORIZED);
    // An unknown mailbox is refused too, with any capability.
    let unknown = format!("/v0/mailboxes/{}/invites", b64::encode(&[9; 32]));
    assert_eq!(h.call("POST", &unknown, Some(&alice.owner), add(invite)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("POST", &path, Some(&alice.owner), add(invite)).await.0, StatusCode::OK);
    assert_eq!(h.call("POST", &path, Some(&alice.owner), add(invite)).await.0, StatusCode::OK);
    assert_eq!(h.create(&invite, [21; 32], [22; 32]).await, StatusCode::OK);
    assert_eq!(h.create(&invite, [23; 32], [24; 32]).await, StatusCode::CONFLICT);
    // Adding a used invite again changes nothing.
    assert_eq!(h.call("POST", &path, Some(&alice.owner), add(invite)).await.0, StatusCode::OK);
    assert_eq!(h.create(&invite, [23; 32], [24; 32]).await, StatusCode::CONFLICT);
    // A hash already used by another capability is refused.
    assert_eq!(h.call("POST", &path, Some(&alice.owner), add(alice.owner)).await.0, StatusCode::CONFLICT);
    assert_eq!(h.call("POST", &path, Some(&alice.owner), vec![0xa0]).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn ban() {
    let h = Harness::new();
    let alice = h.mailbox(10).await;
    let add = |mb: &Mb, cap: [u8; 32]| {
        let path = format!("/v0/mailboxes/{}/invites", b64::encode(&mb.id));
        (path, cbor::to_vec(&InviteBody { invite_cap_hash: cap_hash(&cap) }))
    };
    // Alice brings in Bob; Bob registers two invites and one gets used.
    let (p, b) = add(&alice, [20; 32]);
    assert_eq!(h.call("POST", &p, Some(&alice.owner), b).await.0, StatusCode::OK);
    let bob = Mb { id: [21; 32], owner: [22; 32] };
    assert_eq!(h.create(&[20; 32], bob.id, bob.owner).await, StatusCode::OK);
    for cap in [[30; 32], [31; 32]] {
        let (p, b) = add(&bob, cap);
        assert_eq!(h.call("POST", &p, Some(&bob.owner), b).await.0, StatusCode::OK);
    }
    let carol = Mb { id: [32; 32], owner: [33; 32] };
    assert_eq!(h.create(&[30; 32], carol.id, carol.owner).await, StatusCode::OK);
    let token = [40; 32];
    assert_eq!(h.token_op(&bob, "", &bob.owner, &token).await, StatusCode::OK);
    h.submit(&bob, &token, vec![1, 2, 3], DAY).await.unwrap();

    let members = h.relay.members().unwrap();
    let by = |id: [u8; 32]| members.iter().find(|m| m.mailbox == id).unwrap();
    assert_eq!((by(alice.id).invited_by, by(alice.id).joined_at), (None, Some(T0)));
    assert_eq!(by(bob.id).invited_by, Some(alice.id));
    assert_eq!(by(carol.id).invited_by, Some(bob.id));

    assert!(h.relay.ban(&bob.id).unwrap());
    assert!(!h.relay.ban(&[99; 32]).unwrap());
    assert!(h.relay.members().unwrap().iter().find(|m| m.mailbox == bob.id).unwrap().banned);
    // Bob can no longer read, receive, or invite, and cannot come back.
    assert_eq!(h.read(&bob, "").await.err(), Some(StatusCode::UNAUTHORIZED));
    assert_eq!(h.submit(&bob, &token, vec![1], DAY).await.err(), Some(StatusCode::UNAUTHORIZED));
    let (p, b) = add(&bob, [34; 32]);
    assert_eq!(h.call("POST", &p, Some(&bob.owner), b).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.create(&[31; 32], [35; 32], [36; 32]).await, StatusCode::UNAUTHORIZED);
    let again = h.invite(50);
    assert_eq!(h.create(&again, bob.id, bob.owner).await, StatusCode::CONFLICT);
    // Not even as a retry with the invite that created it.
    assert_eq!(h.create(&[20; 32], bob.id, bob.owner).await, StatusCode::CONFLICT);
    // Carol, whom Bob brought in, stays.
    assert!(h.read(&carol, "").await.is_ok());
}

#[tokio::test]
async fn send_tokens() {
    let h = Harness::new();
    let a = h.mailbox(1).await;
    let b = h.mailbox(20).await;
    let (t1, t2) = ([100; 32], [101; 32]);

    assert_eq!(h.token_op(&a, "", &a.owner, &t1).await, StatusCode::OK);
    assert_eq!(h.token_op(&a, "", &a.owner, &t1).await, StatusCode::OK, "register is idempotent");
    assert_eq!(h.token_op(&a, "", &a.owner, &t2).await, StatusCode::OK);
    assert!(h.submit(&a, &t1, vec![1], DAY).await.is_ok());

    // Wrong owner, other mailbox's owner, unknown mailbox, bad path, no auth.
    assert_eq!(h.token_op(&a, "", &[7; 32], &t1).await, StatusCode::UNAUTHORIZED);
    assert_eq!(h.token_op(&a, "", &b.owner, &t1).await, StatusCode::UNAUTHORIZED);
    let ghost = Mb { id: [77; 32], owner: a.owner };
    assert_eq!(h.token_op(&ghost, "", &a.owner, &t1).await, StatusCode::UNAUTHORIZED);
    let path = "/v0/mailboxes/not-base64!/send-tokens";
    let body = cbor::to_vec(&SendTokenBody { send_token: t1 });
    assert_eq!(h.call("POST", path, Some(&a.owner), body.clone()).await.0, StatusCode::BAD_REQUEST);
    let path = format!("/v0/mailboxes/{}/send-tokens", b64::encode(&a.id));
    assert_eq!(h.call("POST", &path, None, body).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("POST", &path, Some(&a.owner), vec![0xa0]).await.0, StatusCode::BAD_REQUEST);

    // A capability hash belongs to one use only.
    assert_eq!(h.token_op(&b, "", &b.owner, &t1).await, StatusCode::CONFLICT);
    assert_eq!(h.token_op(&b, "", &b.owner, &a.owner).await, StatusCode::CONFLICT);
    assert_eq!(h.token_op(&b, "", &b.owner, &[1; 32]).await, StatusCode::CONFLICT, "consumed invite");

    // A token only works for its own mailbox.
    assert_eq!(h.submit(&b, &t1, vec![1], DAY).await, Err(StatusCode::UNAUTHORIZED));
    assert_eq!(h.submit(&a, &a.owner, vec![1], DAY).await, Err(StatusCode::UNAUTHORIZED));

    // Revoke, idempotently; unknown or foreign tokens are unaffected.
    assert_eq!(h.token_op(&a, "/revoke", &a.owner, &t1).await, StatusCode::OK);
    assert_eq!(h.token_op(&a, "/revoke", &a.owner, &t1).await, StatusCode::OK);
    assert_eq!(h.token_op(&a, "/revoke", &a.owner, &[55; 32]).await, StatusCode::OK);
    assert_eq!(h.token_op(&a, "/revoke", &b.owner, &t2).await, StatusCode::UNAUTHORIZED);
    assert_eq!(h.submit(&a, &t1, vec![1], DAY).await, Err(StatusCode::UNAUTHORIZED));
    assert!(h.submit(&a, &t2, vec![1], DAY).await.is_ok());

    // Registering a revoked token makes it active again.
    assert_eq!(h.token_op(&a, "", &a.owner, &t1).await, StatusCode::OK);
    assert!(h.submit(&a, &t1, vec![1], DAY).await.is_ok());
}

#[tokio::test]
async fn positions_last_and_expiry() {
    let h = Harness::new();
    let a = h.mailbox(1).await;
    let b = h.mailbox(20).await;
    let t = [100; 32];
    h.token_op(&a, "", &a.owner, &t).await;
    h.token_op(&b, "", &b.owner, &[101; 32]).await;

    let (r, _) = h.read(&a, "").await.unwrap();
    assert_eq!((r.last, r.items.len()), (0, 0));

    let p1 = h.submit(&a, &t, vec![1], 1000).await.unwrap();
    h.advance(10);
    let p2 = h.submit(&a, &t, vec![2], DAY).await.unwrap();
    let p3 = h.submit(&a, &t, vec![2], DAY).await.unwrap(); // duplicates are kept
    assert_eq!((p1.position, p2.position, p3.position), (1, 2, 3));
    assert_eq!((p1.accepted_at, p1.expires_at), (T0, T0 + 1000));
    assert_eq!(p2.expires_at, p2.accepted_at + DAY);
    // Positions are per mailbox.
    assert_eq!(h.submit(&b, &[101; 32], vec![1], DAY).await.unwrap().position, 1);

    let (r, _) = h.read(&a, "?after=0&wait=0").await.unwrap();
    assert_eq!(r.last, 3);
    assert_eq!(r.items.iter().map(|i| i.position).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(r.items[0], ReadItem { packet: vec![1], position: 1, accepted_at: T0, expires_at: T0 + 1000, request: false });
    let (r, _) = h.read(&a, "?after=2").await.unwrap();
    assert_eq!((r.last, r.items.len(), r.items[0].position), (3, 1, 3));
    let (r, _) = h.read(&a, "?after=3").await.unwrap();
    assert_eq!((r.last, r.items.len()), (3, 0));
    let (r, _) = h.read(&a, "?after=18446744073709551615&x=1").await.unwrap();
    assert_eq!((r.last, r.items.len()), (3, 0));

    // Expired packets are absent; `last` and later positions are unaffected.
    h.advance(990);
    let (r, _) = h.read(&a, "").await.unwrap();
    assert_eq!((r.last, r.items[0].position), (3, 2));
    assert_eq!(h.relay.purge_expired().unwrap(), 1);
    assert_eq!(h.submit(&a, &t, vec![4], DAY).await.unwrap().position, 4);
    h.advance(DAY);
    let (r, _) = h.read(&a, "").await.unwrap();
    assert_eq!((r.last, r.items.len()), (4, 0));
    assert_eq!(h.relay.purge_expired().unwrap(), 4);
    assert_eq!(h.submit(&a, &t, vec![5], DAY).await.unwrap().position, 5, "positions are never reused");

    // Read failures.
    for q in ["?after=x", "?after=-1", "?after=", "?after=1&after=2", "?wait=26", "?wait=1.5", "?after=99999999999999999999"] {
        assert_eq!(h.read(&a, q).await.err(), Some(StatusCode::BAD_REQUEST), "{q}");
    }
    let path = format!("/v0/mailboxes/{}/packets", b64::encode(&a.id));
    assert_eq!(h.call("GET", &path, None, vec![]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("GET", &path, Some(&t), vec![]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("GET", &path, Some(&b.owner), vec![]).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn contact_requests() {
    let h = Harness::new();
    let a = h.mailbox(1).await;
    let t = [100; 32];
    h.token_op(&a, "", &a.owner, &t).await;
    let path = format!("/v0/mailboxes/{}/requests", b64::encode(&a.id));
    let request = |n: u8| cbor::to_vec(&SubmitRequest { packet: vec![n] });
    let release_path = format!("{path}/release");
    let release = |position| h.call("POST", &release_path, Some(&a.owner), cbor::to_vec(&ReleaseRequest { position }));

    // No capability needed; an unknown mailbox is 401, an oversized packet 413.
    assert_eq!(h.call("POST", &path, None, request(1)).await, (StatusCode::OK, cbor::to_vec(&Empty {})));
    let unknown = format!("/v0/mailboxes/{}/requests", b64::encode(&[9; 32]));
    assert_eq!(h.call("POST", &unknown, None, request(1)).await.0, StatusCode::UNAUTHORIZED);
    let big = cbor::to_vec(&SubmitRequest { packet: vec![0; bounds::PACKET + 1] });
    assert_eq!(h.call("POST", &path, None, big).await.0, StatusCode::PAYLOAD_TOO_LARGE);

    // Requests share the log, marked, and keep 7 days whatever the relay's ttl.
    h.submit(&a, &t, vec![9], DAY).await.unwrap();
    h.call("POST", &path, None, request(2)).await;
    h.call("POST", &path, None, request(3)).await;
    let (r, _) = h.read(&a, "").await.unwrap();
    assert_eq!(r.items.iter().map(|i| (i.position, i.request)).collect::<Vec<_>>(), [(1, true), (2, false), (3, true), (4, true)]);
    assert_eq!(r.items[0].expires_at, T0 + REQUEST_TTL);

    // Seven at once (§0.2): then 409 until one is released or expires.
    for n in 10..14 {
        assert_eq!(h.call("POST", &path, None, request(n)).await.0, StatusCode::OK);
    }
    assert_eq!(h.call("POST", &path, None, request(4)).await.0, StatusCode::CONFLICT);
    assert_eq!(release(2).await.0, StatusCode::OK); // not a request: nothing happens
    assert_eq!(h.call("POST", &path, None, request(4)).await.0, StatusCode::CONFLICT);
    assert_eq!(release(3).await.0, StatusCode::OK);
    assert_eq!(release(3).await.0, StatusCode::OK);
    // A position above SQLite's range deletes nothing.
    assert_eq!(release(u64::MAX).await, (StatusCode::OK, cbor::to_vec(&Empty {})));
    let (r, _) = h.read(&a, "").await.unwrap();
    assert_eq!(r.items.iter().map(|i| i.position).collect::<Vec<_>>(), [1, 2, 4, 5, 6, 7, 8]);
    assert_eq!(h.call("POST", &path, None, request(4)).await.0, StatusCode::OK);
    assert_eq!(h.call("POST", &path, None, request(5)).await.0, StatusCode::CONFLICT);
    h.advance(REQUEST_TTL);
    assert_eq!(h.call("POST", &path, None, request(5)).await.0, StatusCode::OK);

    // Releasing needs the owner, and a body that decodes.
    assert_eq!(h.call("POST", &format!("{path}/release"), Some(&t), cbor::to_vec(&ReleaseRequest { position: 1 })).await.0, StatusCode::UNAUTHORIZED);
    // A stranger is refused before its body is parsed.
    assert_eq!(h.call("POST", &release_path, Some(&[9; 32]), vec![0xff]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("POST", &release_path, Some(&a.owner), vec![0xff]).await.0, StatusCode::BAD_REQUEST);

    // A removed mailbox takes none.
    assert!(h.relay.ban(&a.id).unwrap());
    assert_eq!(h.call("POST", &path, None, request(6)).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_relay_with_a_short_max_ttl() {
    use qxp_protocol::blob;
    let limits = Limits { max_ttl: 3_600_000, ..DEFAULT_LIMITS };
    let h = Harness::limited(limits);
    // The creation answer advertises the relay's limits (§2.1).
    let inv = h.invite(1);
    let mb = Mb { id: [2; 32], owner: [3; 32] };
    let create = cbor::to_vec(&CreateMailbox { mailbox_id: mb.id, owner_cap_hash: cap_hash(&mb.owner) });
    let (s, b) = h.call("POST", "/v0/mailboxes", Some(&inv), create).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(cbor::from_slice::<CreateMailboxResponse>(&b, bounds::OBJECT).unwrap().limits, limits);

    // A packet's ttl is clamped to max_ttl (§2.3), and then it is gone.
    let t = [100; 32];
    h.token_op(&mb, "", &mb.owner, &t).await;
    let p = h.submit(&mb, &t, vec![1], DAY).await.unwrap();
    assert_eq!(p.expires_at, T0 + limits.max_ttl);
    h.advance(limits.max_ttl);
    assert_eq!(h.read(&mb, "").await.unwrap().0.items.len(), 0);

    // Blobs expire with the same ttl (§2.4).
    let (id, ct) = blob::seal(b"a photo", &[5; 32]).unwrap();
    let put = format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&mb.id), b64::encode(&id));
    let get = format!("/v0/blobs/{}", b64::encode(&id));
    assert_eq!(h.call("PUT", &put, Some(&mb.owner), ct).await.0, StatusCode::OK);
    h.advance(limits.max_ttl - 1000);
    assert_eq!(raw_status(&h, &get).await, StatusCode::OK);
    h.advance(1000);
    assert_eq!(raw_status(&h, &get).await, StatusCode::NOT_FOUND);

    // A contact request keeps 7 days whatever max_ttl is (§3.4).
    let path = format!("/v0/mailboxes/{}/requests", b64::encode(&mb.id));
    let now = T0 + 2 * limits.max_ttl;
    assert_eq!(h.call("POST", &path, None, cbor::to_vec(&SubmitRequest { packet: vec![2] })).await.0, StatusCode::OK);
    h.advance(limits.max_ttl - 1);
    let (r, _) = h.read(&mb, "").await.unwrap();
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].expires_at, now + REQUEST_TTL);
}

async fn raw_status(h: &Harness, path: &str) -> StatusCode {
    let req = Request::builder().method("GET").uri(path).body(Body::empty()).unwrap();
    router(h.relay.clone()).oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn ttl_and_size_bounds() {
    let h = Harness::new();
    let a = h.mailbox(1).await;
    let t = [100; 32];
    h.token_op(&a, "", &a.owner, &t).await;

    let p = h.submit(&a, &t, vec![1], u64::MAX).await.unwrap();
    assert_eq!(p.expires_at, p.accepted_at + DEFAULT_LIMITS.max_ttl, "ttl clamped");
    assert_eq!(h.submit(&a, &t, vec![1], 0).await, Err(StatusCode::BAD_REQUEST));

    // max_packet is exactly the delivery packet bound.
    assert!(h.submit(&a, &t, vec![0; bounds::PACKET], DAY).await.is_ok());
    assert_eq!(h.submit(&a, &t, vec![0; bounds::PACKET + 1], DAY).await, Err(StatusCode::PAYLOAD_TOO_LARGE));
    assert_eq!(h.submit_raw(&a, &t, vec![0; bounds::SUBMIT_BODY + 1]).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(h.submit_raw(&a, &t, vec![0xa0]).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.submit_raw(&a, &t, vec![]).await.0, StatusCode::BAD_REQUEST);

    // Read responses stay within 256 items and 1 MiB.
    let h = Harness::new();
    let a = h.mailbox(1).await;
    h.token_op(&a, "", &a.owner, &t).await;
    for _ in 0..300 {
        h.submit(&a, &t, vec![7; 10], DAY).await.unwrap();
    }
    let (r, _) = h.read(&a, "").await.unwrap();
    assert_eq!((r.items.len(), r.items[255].position, r.last), (256, 256, 300));
    let (r, _) = h.read(&a, "?after=256").await.unwrap();
    assert_eq!(r.items.len(), 44);

    for _ in 0..20 {
        h.submit(&a, &t, vec![8; bounds::PACKET], DAY).await.unwrap();
    }
    let (r, size) = h.read(&a, "?after=300").await.unwrap();
    assert!(size <= bounds::READ_BODY, "{size}");
    assert_eq!(r.items.len(), bounds::READ_BODY / (bounds::PACKET + 80));
    assert_eq!(r.items[0].position, 301);
}

#[tokio::test]
async fn long_poll() {
    let h = Harness::new();
    let a = h.mailbox(1).await;
    let t = [100; 32];
    h.token_op(&a, "", &a.owner, &t).await;

    // An empty read waits for `wait` seconds.
    let start = Instant::now();
    let (r, _) = h.read(&a, "?wait=1").await.unwrap();
    assert!(r.items.is_empty());
    assert!(start.elapsed() >= Duration::from_secs(1));

    // A packet wakes a waiting reader at once.
    let h = Arc::new(h);
    let (h2, id, owner) = (h.clone(), a.id, a.owner);
    let start = Instant::now();
    let device = format!("&device={}", b64::encode(&[1; 32]));
    let q = format!("?wait=25{device}");
    let reader = tokio::spawn(async move { h2.read(&Mb { id, owner }, &q).await.unwrap().0 });
    h.wait_reads(1).await;
    h.submit(&a, &t, vec![1], DAY).await.unwrap();
    let r = reader.await.unwrap();
    assert_eq!(r.items.len(), 1);
    assert!(start.elapsed() < Duration::from_secs(5));

    // Existing packets are returned without waiting.
    let start = Instant::now();
    assert_eq!(h.read(&a, "?wait=25").await.unwrap().0.items.len(), 1);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn cors() {
    let h = Harness::new();
    let send = |method: &str, path: &str| {
        let req = Request::builder().method(method).uri(path).header(header::ORIGIN, "https://app.example");
        router(h.relay.clone()).oneshot(req.body(Body::empty()).unwrap())
    };
    // Preflights succeed on any path, without a capability.
    for path in ["/v0/mailboxes", "/v0/mailboxes/x/packets", "/nowhere"] {
        let resp = send("OPTIONS", path).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NO_CONTENT, "{path}");
        let hd = resp.headers();
        assert_eq!(hd[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert_eq!(hd[header::ACCESS_CONTROL_ALLOW_METHODS], "GET, POST, PUT");
        assert_eq!(hd[header::ACCESS_CONTROL_ALLOW_HEADERS], "Authorization, Content-Type");
        assert_eq!(hd[header::ACCESS_CONTROL_MAX_AGE], "86400");
    }
    // Failures and unknown paths carry the headers too.
    for (method, path, status) in [("POST", "/v0/mailboxes", StatusCode::BAD_REQUEST), ("GET", "/nowhere", StatusCode::NOT_FOUND)] {
        let resp = send(method, path).await.unwrap();
        assert_eq!(resp.status(), status);
        assert_eq!(resp.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert!(resp.headers().get(header::ACCESS_CONTROL_EXPOSE_HEADERS).is_none(), "no extra header");
    }
}

#[tokio::test]
async fn push() {
    const FCM: &str = "https://fcm.googleapis.com/fcm/send/abc";
    // Off: no key, no registration.
    let h = Harness::new();
    let mb = h.mailbox(1).await;
    assert_eq!(h.call("GET", "/v0/push-key", None, vec![]).await.0, StatusCode::NOT_FOUND);
    let reg =
        |token: Option<&str>| cbor::to_vec(&PushRegistration { token: token.map(Into::into), provider: token.map(|_| "webpush".into()), device_id: [9; 32] });
    let path = format!("/v0/mailboxes/{}/push", b64::encode(&mb.id));
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), reg(Some(FCM))).await.0, StatusCode::NOT_FOUND);

    let (h, jobs) = Harness::build(true);
    let mut jobs = jobs.unwrap();
    let mb = h.mailbox(1).await;
    let (s, b) = h.call("GET", "/v0/push-key", None, vec![]).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(cbor::from_slice::<PushKey>(&b, bounds::OBJECT).unwrap().key.len(), 65);
    let path = format!("/v0/mailboxes/{}/push", b64::encode(&mb.id));
    assert_eq!(h.call("PUT", &path, Some(&[0; 32]), reg(Some(FCM))).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), reg(Some("https://example.com/x"))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), reg(Some(FCM))).await.0, StatusCode::OK);

    let token = [50; 32];
    assert_eq!(h.token_op(&mb, "", &mb.owner, &token).await, StatusCode::OK);
    let quiet = |q| cbor::to_vec(&SubmitPacket { ttl: DAY, quiet: q, packet: vec![1] });
    // Quiet packets never push; others do, at most once per PUSH_EVERY_MS.
    assert_eq!(h.submit_raw(&mb, &token, quiet(true)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_err());
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert_eq!(jobs.try_recv().unwrap(), PushJob { mailbox: mb.id, device_id: [9; 32], endpoint: FCM.into() });
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_err());
    h.advance(PUSH_EVERY_MS);
    // A device with a read in progress gets no push: it is open.
    let device = format!("?device={}", b64::encode(&[9; 32]));
    let last = h.read(&mb, "").await.unwrap().0.last;
    let q = format!("{device}&after={last}&wait=5");
    let poll = h.read(&mb, &q);
    let submit = async {
        h.wait_reads(1).await;
        h.submit_raw(&mb, &token, quiet(false)).await.0
    };
    let (polled, submitted) = tokio::join!(poll, submit);
    assert_eq!((polled.unwrap().0.items.len(), submitted), (1, StatusCode::OK));
    assert!(jobs.try_recv().is_err());
    // Nor just after one ended, between long polls.
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_err());
    h.advance(PUSH_GRACE_MS);
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_ok());
    // Nor while another device of the mailbox is open, even one that gets
    // no pushes.
    h.advance(PUSH_EVERY_MS);
    let last = h.read(&mb, "").await.unwrap().0.last;
    let q = format!("?device={}&after={last}&wait=5", b64::encode(&[8; 32]));
    let poll = h.read(&mb, &q);
    let submit = async {
        h.wait_reads(1).await;
        h.submit_raw(&mb, &token, quiet(false)).await.0
    };
    let (polled, submitted) = tokio::join!(poll, submit);
    assert_eq!((polled.unwrap().0.items.len(), submitted), (1, StatusCode::OK));
    assert!(jobs.try_recv().is_err(), "pushed while another device was open");
    // A read whose client goes away, as an app going to the background
    // does, ends at once: over a real connection, closed mid-poll.
    h.advance(PUSH_EVERY_MS);
    let last = h.read(&mb, "").await.unwrap().0.last;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router(h.relay.clone())).into_future());
    let mut conn = std::net::TcpStream::connect(addr).unwrap();
    let get = format!(
        "GET /v0/mailboxes/{}/packets{device}&after={last}&wait=25 HTTP/1.1\r\nHost: x\r\nAuthorization: qxp {}\r\n\r\n",
        b64::encode(&mb.id),
        b64::encode(&mb.owner)
    );
    std::io::Write::write_all(&mut conn, get.as_bytes()).unwrap();
    h.wait_reads(1).await;
    h.advance(PUSH_GRACE_MS);
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_err(), "pushed while a read was open");
    h.advance(PUSH_EVERY_MS);
    drop(conn);
    h.wait_reads(0).await;
    h.advance(PUSH_GRACE_MS);
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_ok(), "no push after the client went away");
    assert_eq!(h.read(&mb, "?device=x").await.err(), Some(StatusCode::BAD_REQUEST));
    // Removed: no more pushes.
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), reg(None)).await.0, StatusCode::OK);
    h.advance(PUSH_EVERY_MS);
    assert_eq!(h.submit_raw(&mb, &token, quiet(false)).await.0, StatusCode::OK);
    assert!(jobs.try_recv().is_err());

    // Only known push services; the VAPID header is a JWT for its origin.
    for (url, ok) in [
        (FCM, true),
        ("https://web.push.apple.com/abc", true),
        ("https://updates.push.services.mozilla.com/wpush/v2/x", true),
        ("http://fcm.googleapis.com/x", false),
        ("https://evil.com/fcm.googleapis.com", false),
        ("https://fcm.googleapis.com:444/x", false),
        ("https://user@fcm.googleapis.com/x", false),
        ("https://push.apple.com.evil.com/x", false),
    ] {
        assert_eq!(is_push_endpoint(url), ok, "{url}");
    }
    let key = h.relay.push_signing_key().unwrap();
    let auth = vapid_header(key, "https://qxp.example", FCM, T0);
    let jwt = auth.strip_prefix("vapid t=").unwrap().split(", k=").next().unwrap();
    let claims = String::from_utf8(b64::decode(jwt.split('.').nth(1).unwrap()).unwrap()).unwrap();
    assert_eq!(claims, format!(r#"{{"aud":"https://fcm.googleapis.com","exp":{},"sub":"https://qxp.example"}}"#, T0 / 1000 + 43200));
    use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
    let (unsigned, sig) = jwt.rsplit_once('.').unwrap();
    let k = auth.split(", k=").nth(1).unwrap();
    let vk = VerifyingKey::from_sec1_bytes(&b64::decode(k).unwrap()).unwrap();
    assert_eq!(b64::decode(k).unwrap(), cbor::from_slice::<PushKey>(&b, bounds::OBJECT).unwrap().key);
    vk.verify(unsigned.as_bytes(), &Signature::from_slice(&b64::decode(sig).unwrap()).unwrap()).unwrap();
}

/// §6: two devices of one mailbox both register, and a push goes to each.
#[tokio::test]
async fn two_push_registrations_on_one_mailbox() {
    const FCM: &str = "https://fcm.googleapis.com/fcm/send/abc";
    let (h, jobs) = Harness::build(true);
    let mut jobs = jobs.unwrap();
    let mb = h.mailbox(1).await;
    let path = format!("/v0/mailboxes/{}/push", b64::encode(&mb.id));
    let reg = |device: [u8; 32]| cbor::to_vec(&PushRegistration { token: Some(FCM.into()), provider: Some("webpush".into()), device_id: device });
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), reg([9; 32])).await.0, StatusCode::OK);
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), reg([8; 32])).await.0, StatusCode::OK);
    let token = [50; 32];
    assert_eq!(h.token_op(&mb, "", &mb.owner, &token).await, StatusCode::OK);
    let notify = cbor::to_vec(&SubmitPacket { ttl: DAY, quiet: false, packet: vec![1] });
    assert_eq!(h.submit_raw(&mb, &token, notify).await.0, StatusCode::OK);
    let mut got = vec![jobs.try_recv().unwrap(), jobs.try_recv().unwrap()];
    got.sort_by_key(|j| j.device_id);
    assert_eq!(
        got,
        vec![PushJob { mailbox: mb.id, device_id: [8; 32], endpoint: FCM.into() }, PushJob { mailbox: mb.id, device_id: [9; 32], endpoint: FCM.into() },],
        "one push per registered device"
    );
    assert!(jobs.try_recv().is_err());
}

/// §2.4: upload with the owner capability, fetch without one, expiry,
/// bounds, and removal with the mailbox.
#[tokio::test]
async fn blobs() {
    use qxp_protocol::blob;
    let h = Harness::new();
    let alice = h.mailbox(10).await;
    let bob = h.mailbox(20).await;
    let (id, ct) = blob::seal(b"a photo", &[5; 32]).unwrap();
    let put = format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&alice.id), b64::encode(&id));
    let get = format!("/v0/blobs/{}", b64::encode(&id));
    let fetch = |path: String| {
        let r = router(h.relay.clone());
        async move {
            let req = Request::builder().method("GET").uri(path).body(Body::empty()).unwrap();
            let resp = r.oneshot(req).await.unwrap();
            let status = resp.status();
            if status.is_success() {
                assert_eq!(resp.headers()[header::CONTENT_TYPE], "application/octet-stream");
            }
            (status, resp.into_body().collect().await.unwrap().to_bytes().to_vec())
        }
    };
    assert_eq!(fetch(get.clone()).await.0, StatusCode::NOT_FOUND);
    // Only the mailbox's owner may upload, and only bytes matching the ID.
    assert_eq!(h.call("PUT", &put, Some(&bob.owner), ct.clone()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("PUT", &put, None, ct.clone()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("PUT", &put, Some(&alice.owner), ct[1..].to_vec()).await.0, StatusCode::BAD_REQUEST);
    let (s, b) = h.call("PUT", &put, Some(&alice.owner), ct.clone()).await;
    assert_eq!(s, StatusCode::OK);
    let first: BlobResponse = cbor::from_slice(&b, bounds::OBJECT).unwrap();
    assert_eq!(first.expires_at, T0 + DEFAULT_LIMITS.max_ttl);
    assert_eq!(fetch(get.clone()).await, (StatusCode::OK, ct.clone()));
    // Uploading again is idempotent and moves the expiry later.
    h.advance(DAY);
    let (s, b) = h.call("PUT", &put, Some(&alice.owner), ct.clone()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(cbor::from_slice::<BlobResponse>(&b, bounds::OBJECT).unwrap().expires_at, first.expires_at + DAY);
    h.advance(DEFAULT_LIMITS.max_ttl);
    assert_eq!(fetch(get.clone()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(h.relay.purge_expired().unwrap(), 1);
    // Bodies larger than packets are accepted up to the blob bound.
    let (big_id, big) = blob::seal(&vec![7; 1 << 20], &[6; 32]).unwrap();
    let big_put = format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&alice.id), b64::encode(&big_id));
    assert_eq!(h.call("PUT", &big_put, Some(&alice.owner), big).await.0, StatusCode::OK);
    let over = vec![0; bounds::BLOB + 1];
    let over_put = format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&alice.id), b64::encode(&blob::blob_id(&over)));
    assert_eq!(h.call("PUT", &over_put, Some(&alice.owner), over).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(fetch("/v0/blobs/nope".into()).await.0, StatusCode::BAD_REQUEST);
    // Removing the mailbox leaves its blobs until they expire (§2.4).
    assert!(h.relay.ban(&alice.id).unwrap());
    assert_eq!(fetch(format!("/v0/blobs/{}", b64::encode(&big_id))).await.0, StatusCode::OK);
    h.advance(DEFAULT_LIMITS.max_ttl);
    h.relay.purge_expired().unwrap();
    assert_eq!(fetch(format!("/v0/blobs/{}", b64::encode(&big_id))).await.0, StatusCode::NOT_FOUND);
}

/// §2.1, §2.4: a relay advertises its `max_blob` and answers 413 to a body
/// over it.
#[tokio::test]
async fn a_relay_with_a_small_max_blob() {
    use qxp_protocol::blob;
    let limits = Limits { max_blob: 49_168, ..DEFAULT_LIMITS };
    let h = Harness::limited(limits);
    let inv = h.invite(1);
    let mb = Mb { id: [2; 32], owner: [3; 32] };
    let create = cbor::to_vec(&CreateMailbox { mailbox_id: mb.id, owner_cap_hash: cap_hash(&mb.owner) });
    let (s, b) = h.call("POST", "/v0/mailboxes", Some(&inv), create).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(cbor::from_slice::<CreateMailboxResponse>(&b, bounds::OBJECT).unwrap().limits, limits);

    // A group picture fits exactly; one byte more is too large (§5.3).
    let put = |plain: &[u8], key: [u8; 32]| {
        let (id, ct) = blob::seal(plain, &key).unwrap();
        let path = format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&mb.id), b64::encode(&id));
        let h = &h;
        async move { h.call("PUT", &path, Some(&mb.owner), ct).await.0 }
    };
    assert_eq!(put(&vec![1; bounds::AVATAR], [5; 32]).await, StatusCode::OK);
    assert_eq!(put(&vec![1; bounds::AVATAR + 1], [6; 32]).await, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn unused_mailboxes_are_deleted() {
    let h = Harness::new();
    let mb = h.mailbox(1).await;
    let path = format!("/v0/mailboxes/{}/expiry", b64::encode(&mb.id));
    let get = || async {
        let (s, b) = h.call("GET", &path, Some(&mb.owner), vec![]).await;
        assert_eq!(s, StatusCode::OK);
        cbor::from_slice::<ExpiryResponse>(&b, bounds::OBJECT).unwrap()
    };
    // Six months unless the owner picks another period, within bounds.
    assert_eq!(h.call("GET", &path, None, vec![]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get().await, ExpiryResponse { active_at: T0, inactive_after: INACTIVE_DEFAULT });
    let set = |ms: u64| cbor::to_vec(&ExpiryRequest { inactive_after: ms });
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), set(INACTIVE_MIN - 1)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), set(INACTIVE_MAX + 1)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(h.call("PUT", &path, Some(&[0; 32]), set(INACTIVE_MIN)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), set(INACTIVE_MIN)).await.0, StatusCode::OK);
    let token = [50; 32];
    assert_eq!(h.token_op(&mb, "", &mb.owner, &token).await, StatusCode::OK);

    // A read by the owner is activity; others' packets are not.
    h.advance(INACTIVE_MIN - DAY);
    assert!(h.read(&mb, "").await.is_ok());
    assert_eq!(get().await.active_at, T0 + INACTIVE_MIN - DAY);
    h.advance(INACTIVE_MIN - DAY);
    assert!(h.submit(&mb, &token, b"hi".to_vec(), DAY).await.is_ok());
    h.relay.purge_expired().unwrap();
    assert!(h.read(&mb, "").await.is_ok());

    // Unused past its period: deleted, and it says so from then on.
    h.advance(INACTIVE_MIN + 1);
    h.relay.purge_expired().unwrap();
    assert_eq!(h.submit(&mb, &token, b"hi".to_vec(), DAY).await.err(), Some(StatusCode::GONE));
    assert_eq!(h.read(&mb, "").await.err(), Some(StatusCode::GONE));
    assert_eq!(h.call("GET", &path, Some(&mb.owner), vec![]).await.0, StatusCode::GONE);
    // A tombstone is forever: no capability creates that ID again (§2.5).
    let inv = h.invite(9);
    assert_eq!(h.create(&inv, mb.id, mb.owner).await, StatusCode::GONE);
    let body = cbor::to_vec(&CreateMailbox { mailbox_id: mb.id, owner_cap_hash: cap_hash(&mb.owner) });
    assert_eq!(h.call("POST", "/v0/mailboxes", Some(&[7; 32]), body.clone()).await.0, StatusCode::GONE);
    assert_eq!(h.call("POST", "/v0/mailboxes", Some(&mb.owner), body).await.0, StatusCode::GONE);
    // Its tokens are dead everywhere.
    let other = h.mailbox(20).await;
    assert_eq!(h.submit(&other, &token, b"hi".to_vec(), DAY).await.err(), Some(StatusCode::UNAUTHORIZED));
}

/// A stranger's upload is refused before its body is read: the relay never
/// holds 64 MiB for a request without the owner capability.
#[tokio::test]
async fn blob_upload_checks_the_capability_before_the_body() {
    use http_body_util::channel::Channel;
    let h = Harness::new();
    let mb = h.mailbox(10).await;
    // A body that never ends.
    let (_sender, body) = Channel::<axum::body::Bytes>::new(1);
    let req = Request::builder()
        .method("PUT")
        .uri(format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&mb.id), b64::encode(&[1; 32])))
        .header(header::AUTHORIZATION, format!("qxp {}", b64::encode(&[0; 32])))
        .body(Body::new(body))
        .unwrap();
    let resp = tokio::time::timeout(Duration::from_secs(5), router(h.relay.clone()).oneshot(req)).await.expect("answered before the body").unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn ban_forgets_push_registrations() {
    use rusqlite::{Connection, OpenFlags};
    let uri = "file:ban-push?mode=memory&cache=shared";
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_URI;
    let mut relay = Relay::open(Connection::open_with_flags(uri, flags).unwrap(), DEFAULT_LIMITS, Arc::new(|| T0)).unwrap();
    let _jobs = relay.enable_push([7; 32]).unwrap();
    let admin = Connection::open_with_flags(uri, flags).unwrap();
    let (invite, id, owner) = ([1; 32], [2; 32], [3; 32]);
    relay.add_invite(&invite).unwrap();
    relay.create_mailbox(&invite, &CreateMailbox { mailbox_id: id, owner_cap_hash: cap_hash(&owner) }).unwrap();
    let reg = PushRegistration { token: Some("https://fcm.googleapis.com/fcm/send/abc".into()), provider: Some("webpush".into()), device_id: [9; 32] };
    relay.set_push(&id, &owner, &reg).unwrap();
    let count = || admin.query_row("SELECT count(*) FROM push", [], |r| r.get::<_, u64>(0)).unwrap();
    assert_eq!(count(), 1);
    assert!(relay.ban(&id).unwrap());
    assert_eq!(count(), 0);
}

#[tokio::test]
async fn a_contact_request_pushes() {
    const FCM: &str = "https://fcm.googleapis.com/fcm/send/abc";
    let (h, jobs) = Harness::build(true);
    let mut jobs = jobs.unwrap();
    let mb = h.mailbox(1).await;
    let reg = cbor::to_vec(&PushRegistration { token: Some(FCM.into()), provider: Some("webpush".into()), device_id: [9; 32] });
    assert_eq!(h.call("PUT", &format!("/v0/mailboxes/{}/push", b64::encode(&mb.id)), Some(&mb.owner), reg).await.0, StatusCode::OK);
    let path = format!("/v0/mailboxes/{}/requests", b64::encode(&mb.id));
    let request = cbor::to_vec(&SubmitRequest { packet: vec![1] });
    assert_eq!(h.call("POST", &path, None, request).await.0, StatusCode::OK);
    assert_eq!(jobs.try_recv().unwrap(), PushJob { mailbox: mb.id, device_id: [9; 32], endpoint: FCM.into() });
}

#[tokio::test]
async fn two_reads_of_one_device_keep_it_open() {
    let h = Arc::new(Harness::new());
    let a = h.mailbox(1).await;
    let device = format!("&device={}", b64::encode(&[1; 32]));
    let (h1, id, owner, q1) = (h.clone(), a.id, a.owner, format!("?wait=1{device}"));
    let short = tokio::spawn(async move { h1.read(&Mb { id, owner }, &q1).await });
    let (h2, id, owner, q) = (h.clone(), a.id, a.owner, format!("?wait=25{device}"));
    let long = tokio::spawn(async move { h2.read(&Mb { id, owner }, &q).await });
    h.wait_reads(2).await;
    assert_eq!(h.relay.open_reads(), 2);
    short.await.unwrap().unwrap();
    // The one that ended must not close the mailbox while the other waits.
    for _ in 0..500 {
        if h.relay.open_reads() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(h.relay.open_reads(), 1);
    let t = [100; 32];
    h.token_op(&a, "", &a.owner, &t).await;
    h.submit(&a, &t, vec![1], DAY).await.unwrap();
    let r = long.await.unwrap().unwrap();
    assert_eq!(r.0.items.len(), 1);
}

#[tokio::test]
async fn wrong_method_is_405() {
    let h = Harness::new();
    assert_eq!(h.call("POST", "/v0/blobs/AA", None, vec![]).await.0, StatusCode::METHOD_NOT_ALLOWED);
}

/// §2: a failure inside the relay (here a SQL error) answers 500, not a crash.
#[tokio::test]
async fn a_sql_failure_is_a_500() {
    let h = Harness::broken();
    let mb = h.mailbox(1).await;
    let reg = PushRegistration { token: Some("https://fcm.googleapis.com/fcm/send/abc".into()), provider: Some("webpush".into()), device_id: [9; 32] };
    let path = format!("/v0/mailboxes/{}/push", b64::encode(&mb.id));
    assert_eq!(h.call("PUT", &path, Some(&mb.owner), cbor::to_vec(&reg)).await.0, StatusCode::INTERNAL_SERVER_ERROR);
}

/// §2.1: a relay with open invites mints one for anyone; the mints and
/// the mailboxes they create share the hour's new-user cap.
#[tokio::test]
async fn open_invites_are_minted_for_anyone() {
    let throttle = Throttle { new_users_per_hour: 2, msgs_per_minute: 0 };
    // Off, the path does not exist. A client tells by a GET: 404 here, 405
    // where the relay mints.
    let h = Harness::throttled(throttle);
    assert_eq!(h.raw("POST", "/v0/invites", None, vec![]).await.0, StatusCode::NOT_FOUND);
    assert_eq!(h.raw("GET", "/v0/invites", None, vec![]).await.0, StatusCode::NOT_FOUND);

    let h = Harness::throttle_open(throttle, true);
    assert_eq!(h.raw("GET", "/v0/invites", None, vec![]).await.0, StatusCode::METHOD_NOT_ALLOWED);
    let (s, b) = h.raw("POST", "/v0/invites", None, vec![]).await;
    assert_eq!(s, StatusCode::OK);
    assert!(cbor::is_deterministic(&b));
    let one: InviteResponse = cbor::from_slice(&b, bounds::OBJECT).unwrap();
    // Each request is a fresh invite, and it creates a mailbox like any other.
    let (_, b2) = h.raw("POST", "/v0/invites", None, vec![]).await;
    let two: InviteResponse = cbor::from_slice(&b2, bounds::OBJECT).unwrap();
    assert_ne!(one.invite_cap, two.invite_cap);
    // Two mints used up the hour's two, even before any mailbox exists.
    assert_eq!(h.raw("POST", "/v0/invites", None, vec![]).await.0, StatusCode::TOO_MANY_REQUESTS);
    // The invites already handed out still create mailboxes, up to the cap.
    assert_eq!(h.create(&one.invite_cap, [1; 32], [2; 32]).await, StatusCode::OK);
    assert_eq!(h.create(&two.invite_cap, [3; 32], [4; 32]).await, StatusCode::OK);
    // The hour turns: minting and joining start over.
    h.advance(HOUR);
    let (s, b) = h.raw("POST", "/v0/invites", None, vec![]).await;
    assert_eq!(s, StatusCode::OK);
    let three: InviteResponse = cbor::from_slice(&b, bounds::OBJECT).unwrap();
    assert_eq!(h.create(&three.invite_cap, [5; 32], [6; 32]).await, StatusCode::OK);

    // With no cap, it mints without end.
    let h = Harness::throttle_open(Throttle::OFF, true);
    for _ in 0..10 {
        assert_eq!(h.raw("POST", "/v0/invites", None, vec![]).await.0, StatusCode::OK);
    }

    // The operator's listing tells a minted invite's mailbox from one the
    // operator provisioned.
    let h = Harness::throttle_open(Throttle::OFF, true);
    let (_, b) = h.raw("POST", "/v0/invites", None, vec![]).await;
    let minted: InviteResponse = cbor::from_slice(&b, bounds::OBJECT).unwrap();
    assert_eq!(h.create(&minted.invite_cap, [7; 32], [8; 32]).await, StatusCode::OK);
    let inv = h.invite(9);
    assert_eq!(h.create(&inv, [10; 32], [11; 32]).await, StatusCode::OK);
    let members = h.relay.members().unwrap();
    let by = |id: [u8; 32]| members.iter().find(|m| m.mailbox == id).unwrap();
    assert_eq!((by([7; 32]).invited_by, by([7; 32]).minted), (None, true));
    assert_eq!((by([10; 32]).invited_by, by([10; 32]).minted), (None, false));
}

const HOUR: u64 = 3_600_000;
const MINUTE: u64 = 60_000;

/// §2.1: new mailboxes an hour are capped, and a refusal uses up no invite.
#[tokio::test]
async fn new_mailboxes_are_capped_per_hour() {
    let h = Harness::throttled(Throttle { new_users_per_hour: 2, msgs_per_minute: 0 });
    let _a = h.mailbox(1).await;
    let _b = h.mailbox(10).await;
    let inv = h.invite(20);
    let third = Mb { id: [21; 32], owner: [22; 32] };
    assert_eq!(h.create(&inv, third.id, third.owner).await, StatusCode::TOO_MANY_REQUESTS);
    // The invite is still good when the hour turns.
    h.advance(HOUR);
    assert_eq!(h.create(&inv, third.id, third.owner).await, StatusCode::OK);
    // It counts as one of the next hour's two, which the window slides over.
    let inv = h.invite(30);
    assert_eq!(h.create(&inv, [31; 32], [32; 32]).await, StatusCode::OK);
    let inv = h.invite(40);
    assert_eq!(h.create(&inv, [41; 32], [42; 32]).await, StatusCode::TOO_MANY_REQUESTS);
    h.advance(HOUR);
    assert_eq!(h.create(&inv, [41; 32], [42; 32]).await, StatusCode::OK, "an hour after the third, room again");
}

/// §2.3: packets a minute are capped per send token, not per mailbox.
#[tokio::test]
async fn packets_are_capped_per_send_token_per_minute() {
    let h = Harness::throttled(Throttle { new_users_per_hour: 0, msgs_per_minute: 3 });
    let a = h.mailbox(1).await;
    let (t1, t2) = ([100; 32], [101; 32]);
    assert_eq!(h.token_op(&a, "", &a.owner, &t1).await, StatusCode::OK);
    assert_eq!(h.token_op(&a, "", &a.owner, &t2).await, StatusCode::OK);
    for _ in 0..3 {
        assert!(h.submit(&a, &t1, vec![1], DAY).await.is_ok());
    }
    assert_eq!(h.submit(&a, &t1, vec![1], DAY).await, Err(StatusCode::TOO_MANY_REQUESTS));
    // Another token on the same mailbox is counted on its own.
    assert!(h.submit(&a, &t2, vec![1], DAY).await.is_ok());
    // A token the mailbox never had is still 401.
    assert_eq!(h.submit(&a, &[66; 32], vec![1], DAY).await, Err(StatusCode::UNAUTHORIZED));
    // The minute turns and the same token sends again.
    h.advance(MINUTE);
    assert!(h.submit(&a, &t1, vec![1], DAY).await.is_ok());
}

/// A relay with neither cap set takes anything, as relays did before.
#[tokio::test]
async fn no_throttle_means_no_cap() {
    let h = Harness::throttled(Throttle::OFF);
    let a = h.mailbox(1).await;
    let t = [100; 32];
    assert_eq!(h.token_op(&a, "", &a.owner, &t).await, StatusCode::OK);
    for _ in 0..121 {
        assert!(h.submit(&a, &t, vec![1], DAY).await.is_ok());
    }
    for s in [10, 20, 30, 40, 50, 60] {
        let _ = h.mailbox(s).await;
    }
}

async fn scrape(h: &Harness) -> String {
    let req = Request::builder().uri("/v0/metrics").body(Body::empty()).unwrap();
    let resp = router(h.relay.clone()).oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()[header::CONTENT_TYPE], "text/plain; version=0.0.4; charset=utf-8");
    String::from_utf8(resp.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

/// `GET /v0/metrics`: Prometheus text of request counts by route template
/// and of what the relay holds now. No capability: the deploy's proxy gates
/// it.
#[tokio::test]
async fn metrics_report_requests_and_stored_state() {
    use qxp_protocol::blob;
    let h = Harness::new();
    let a = h.mailbox(1).await;
    let t = [100; 32];
    assert_eq!(h.token_op(&a, "", &a.owner, &t).await, StatusCode::OK);
    assert!(h.submit(&a, &t, vec![1, 2, 3], DAY).await.is_ok());
    let (id, ct) = blob::seal(b"a photo", &[5; 32]).unwrap();
    let put = format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&a.id), b64::encode(&id));
    assert_eq!(h.call("PUT", &put, Some(&a.owner), ct.clone()).await.0, StatusCode::OK);
    // A path no route matches is counted under `(unmatched)`.
    assert_eq!(raw_status(&h, "/v0/nope").await, StatusCode::NOT_FOUND);

    let text = scrape(&h).await;
    let line = |needle: &str| text.lines().find(|l| l.starts_with(needle)).unwrap_or_else(|| panic!("no line {needle} in:\n{text}")).to_owned();
    // Requests are counted by route template, method and status.
    assert_eq!(
        line("qxp_relay_requests_total{route=\"/v0/mailboxes\",method=\"POST\",status=\"200\"}"),
        "qxp_relay_requests_total{route=\"/v0/mailboxes\",method=\"POST\",status=\"200\"} 1"
    );
    assert!(text.contains("qxp_relay_requests_total{route=\"/v0/mailboxes/{id}/packets\",method=\"POST\",status=\"200\"} 1\n"), "{text}");
    assert_eq!(
        line("qxp_relay_requests_total{route=\"(unmatched)\",method=\"GET\",status=\"404\"}"),
        "qxp_relay_requests_total{route=\"(unmatched)\",method=\"GET\",status=\"404\"} 1"
    );
    // Gauges: what the relay holds now.
    assert!(text.contains("# TYPE qxp_relay_requests_total counter\n"));
    assert!(text.contains("# TYPE qxp_relay_mailboxes gauge\nqxp_relay_mailboxes 1\n"), "{text}");
    assert!(text.contains("qxp_relay_packets 1\n"), "{text}");
    assert!(text.contains(&format!("qxp_relay_blob_bytes {}\n", ct.len())), "{text}");
    assert!(text.contains("qxp_relay_open_reads 0\n"), "{text}");
    assert!(text.contains("qxp_relay_waits 0\n"), "{text}");
    assert!(text.contains(&format!("qxp_relay_build_info{{version=\"{}\"}} 1\n", env!("CARGO_PKG_VERSION"))), "{text}");
    // Expired packets and blobs are not counted.
    h.advance(DEFAULT_LIMITS.max_ttl);
    let text = scrape(&h).await;
    assert!(text.contains("qxp_relay_packets 0\n"), "{text}");
    assert!(text.contains("qxp_relay_blob_bytes 0\n"), "{text}");
    // The scrape just now counted itself: it is the second one.
    assert!(text.contains("qxp_relay_requests_total{route=\"/v0/metrics\",method=\"GET\",status=\"200\"} 1\n"), "{text}");
}
