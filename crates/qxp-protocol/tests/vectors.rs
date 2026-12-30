//! Reproduces every value in `test-vectors.json` and rejects
//! every `must_reject` input (SPEC.md §8).

use qxp_protocol::Error;
use qxp_protocol::b64;
use qxp_protocol::blob;
use qxp_protocol::cbor::{self, is_deterministic};
use qxp_protocol::event::{self, Event, kind};
use qxp_protocol::keys::{self, ProfileKeys};
use qxp_protocol::origin::is_valid_origin;
use qxp_protocol::packet;
use qxp_protocol::relay::{RelayCredentials, cap_hash, invitation_invite_cap};
use qxp_protocol::types::*;
use serde_json::Value as J;

fn vectors() -> J {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-vectors.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn h(v: &J) -> Vec<u8> {
    let s = v.as_str().unwrap_or_else(|| panic!("not a hex string: {v}"));
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn h32(v: &J) -> [u8; 32] {
    h(v).try_into().unwrap()
}

/// Encodes `x`, checks it equals the vector and is deterministic, and that
/// decoding the vector gives `x` back.
fn same<T>(x: &T, v: &J)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let want = h(v);
    assert_eq!(hex(&cbor::to_vec(x)), hex(&want));
    assert!(is_deterministic(&want));
    assert_eq!(&cbor::from_slice::<T>(&want, usize::MAX).unwrap(), x);
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

struct Ctx {
    alice: ProfileKeys,
    bob: ProfileKeys,
    a_relay: RelayCredentials,
    b_relay: RelayCredentials,
    group_id: [u8; 32],
}

fn ctx(v: &J) -> Ctx {
    let seed = |n: &str| h(&v["profiles"][n]["profile_seed"]).try_into().unwrap();
    let alice = ProfileKeys::from_seed(seed("alice"));
    let bob = ProfileKeys::from_seed(seed("bob"));
    let origin = v["relay"]["origin"].as_str().unwrap();
    Ctx {
        a_relay: RelayCredentials::derive(&alice.seed, origin).unwrap(),
        b_relay: RelayCredentials::derive(&bob.seed, origin).unwrap(),
        alice,
        bob,
        group_id: h32(&v["relay"]["group_id"]),
    }
}

#[test]
fn origins() {
    let v = vectors();
    for o in v["origins"].as_array().unwrap() {
        let s = o["origin"].as_str().unwrap();
        assert_eq!(is_valid_origin(s), o["valid"].as_bool().unwrap(), "{s}");
    }
}

#[test]
fn profiles() {
    let v = vectors();
    let c = ctx(&v);
    for (name, k) in [("alice", &c.alice), ("bob", &c.bob)] {
        let p = &v["profiles"][name];
        assert_eq!(k.sign_seed, h32(&p["sign_seed"]));
        assert_eq!(k.profile_key, h32(&p["profile_key"]));
        assert_eq!(k.encrypt_key, h32(&p["encrypt_key"]));
        assert_eq!(k.decrypt_key, h32(&p["decrypt_key"]));
        assert_eq!(keys::parse_recovery_phrase(&k.recovery_phrase()).unwrap(), k.seed);
    }
}

#[test]
fn relay() {
    let v = vectors();
    let c = ctx(&v);
    let r = &v["relay"];
    for (name, rc) in [("alice", &c.a_relay), ("bob", &c.b_relay)] {
        let x = &r[name];
        assert_eq!(rc.relay_root, h32(&x["relay_root"]));
        assert_eq!(rc.mailbox_id, h32(&x["mailbox_id"]));
        assert_eq!(rc.owner_cap, h32(&x["owner_cap"]));
        assert_eq!(cap_hash(&rc.owner_cap), h32(&x["owner_cap_hash"]));
        assert_eq!(rc.self_token(), h32(&x["self_token"]));
        assert_eq!(rc.group_token(&c.group_id), h32(&x["group_token"]));
    }
    let a2b = c.a_relay.peer_token(&c.bob.profile_key);
    assert_eq!(a2b, h32(&r["alice_peer_token_for_bob"]));
    assert_eq!(cap_hash(&a2b), h32(&r["alice_peer_token_for_bob_hash"]));
    assert_eq!(c.b_relay.peer_token(&c.alice.profile_key), h32(&r["bob_peer_token_for_alice"]));
    assert_eq!(event::group_conversation_id(&c.group_id), h32(&r["group_conversation_id"]));
    same(&CreateMailbox { mailbox_id: c.a_relay.mailbox_id, owner_cap_hash: cap_hash(&c.a_relay.owner_cap) }, &r["alice_create_mailbox_body"]);
    same(&SendTokenBody { send_token: a2b }, &r["alice_register_send_token_body"]);
    same(&SubmitPacket { ttl: 604_800_000, quiet: true, packet: vec![1, 2, 3] }, &r["submit_quiet_body"]);
    let endpoint = "https://fcm.googleapis.com/fcm/send/abc";
    same(&PushRegistration { token: Some(endpoint.into()), provider: Some("webpush".into()), device_id: [9; 32] }, &r["push_register_body"]);
    same(&PushRegistration { token: None, provider: None, device_id: [9; 32] }, &r["push_remove_body"]);
    let created_at = v["direct_message"]["created_at"].as_u64().unwrap();
    same(&CreateMailboxResponse { limits: Limits { max_ttl: 604_800_000, max_blob: 67_108_864, max_packet: 66_560 } }, &r["create_mailbox_response_body"]);
    // A relay that predates `max_blob` leaves it out: the blob bound (§0.2).
    let old = h(&r["create_mailbox_response_body_before_max_blob"]);
    assert_eq!(
        cbor::from_slice::<CreateMailboxResponse>(&old, usize::MAX).unwrap().limits,
        Limits { max_ttl: 604_800_000, max_blob: 67_108_864, max_packet: 66_560 }
    );
    let expires_at = created_at + 604_800_000;
    same(&SubmitResponse { position: 7, expires_at, accepted_at: created_at }, &r["submit_response_body"]);
    let item = ReadItem { packet: vec![1, 2, 3], request: true, position: 7, expires_at, accepted_at: created_at };
    same(&ReadResponse { last: 7, items: vec![item] }, &r["read_response_body"]);
    same(&ExpiryRequest { inactive_after: 15_552_000_000 }, &r["expiry_request_body"]);
    same(&ExpiryResponse { active_at: created_at, inactive_after: 15_552_000_000 }, &r["expiry_response_body"]);
    same(&PushKey { key: [&[4u8][..], &(0..64).collect::<Vec<u8>>()].concat() }, &r["push_key_response_body"]);
    same(
        &ProvisioningRecord { v: 0, r#type: ProvisioningRecord::TYPE.into(), origin: r["origin"].as_str().unwrap().into(), invite_cap: [0x55; 32] },
        &r["provisioning_record_body"],
    );
    same(&InviteResponse { invite_cap: [0x66; 32] }, &r["invite_response_body"]);
    let bare: SubmitPacket = cbor::from_slice(&h(&r["submit_body_bare"]), usize::MAX).unwrap();
    assert_eq!(bare, SubmitPacket { ttl: 604_800_000, quiet: false, packet: vec![1, 2, 3] });
}

#[test]
fn direct_message() {
    let v = vectors();
    let c = ctx(&v);
    let d = &v["direct_message"];
    let conv = event::dm_conversation_id(&c.alice.profile_key, &c.bob.profile_key);
    assert_eq!(conv, h32(&d["conversation_id"]));
    assert_eq!(conv, event::dm_conversation_id(&c.bob.profile_key, &c.alice.profile_key));
    let ev = Event::new(
        c.alice.profile_key,
        conv,
        h32(&d["message_id"]),
        d["created_at"].as_u64().unwrap(),
        kind::TEXT,
        &TextBody { file: None, text: "hello qxp".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None },
    );
    assert_eq!(hex(&cbor::to_vec(&ev)), hex(&h(&d["event_bytes"])));
    assert_eq!(event::signature_transcript(&h(&d["event_bytes"])), h(&d["signature_transcript"]));
    let signed = event::sign(&c.alice, &ev).unwrap();
    assert_eq!(hex(&signed), hex(&h(&d["signed_event"])));
    assert!(is_deterministic(&signed));
    let se: event::SignedEvent = cbor::from_slice(&signed, usize::MAX).unwrap();
    assert_eq!(se.signature.to_vec(), h(&d["signature"]));

    let verified = event::verify(&signed).unwrap();
    assert_eq!(verified.event, ev);
    assert_eq!(verified.event.body_as::<TextBody>().unwrap().text, "hello qxp");

    let ikm_e = h32(&d["hpke_ikm_e"]);
    for (name, to) in [("bob", &c.bob), ("alice_self", &c.alice)] {
        let p = &d["packets"][name];
        assert_eq!(packet::info(&to.profile_key), h(&p["hpke_info"]));
        let pkt = packet::seal(&signed, &to.profile_key, ikm_e).unwrap();
        assert_eq!(hex(&pkt), hex(&h(&p["delivery_packet"])));
        assert!(is_deterministic(&pkt));
        let parsed: packet::Packet = cbor::from_slice(&pkt, usize::MAX).unwrap();
        assert_eq!(parsed.enc.to_vec(), h(&p["hpke_enc"]));
        assert_eq!(parsed.sealed, h(&p["hpke_sealed"]));
        use sha2::Digest;
        assert_eq!(sha2::Sha256::digest(&pkt).to_vec(), h(&p["delivery_packet_sha256"]));
        assert_eq!(packet::open(&pkt, to).unwrap(), signed);
    }
    // §0.1: `null` reads as absent.
    let nulls: TextBody = cbor::from_slice(&h(&d["null_optionals_body"]), usize::MAX).unwrap();
    assert_eq!(nulls, ev.body_as::<TextBody>().unwrap());
}

#[test]
fn group() {
    let v = vectors();
    let c = ctx(&v);
    let g = &v["group"];
    let mut members = [(&c.alice, &c.a_relay), (&c.bob, &c.b_relay)];
    members.sort_by_key(|(k, _)| k.profile_key);
    let state0 = GroupState {
        v: 0,
        name: Some("Example Group".into()),
        owner: c.alice.profile_key,
        avatar: None,
        members: members.iter().map(|(k, _)| Member { relay: None, profile: k.profile_key, send_token: None, relay_epoch: 0 }).collect(),
        group_id: c.group_id,
    };
    state0.validate().unwrap();
    same(&state0, &g["initial_state"]);
    let join = GroupJoin { relay: Some(c.b_relay.destination()), send_token: Some(c.b_relay.group_token(&c.group_id)), relay_epoch: 0 };
    join.validate().unwrap();
    assert!(!join.is_leave());
    same(&join, &g["bob_group_join_body"]);
    same(&GroupJoin::default(), &g["bob_group_leave_body"]);
    assert!(cbor::from_slice::<GroupJoin>(&h(&g["bob_group_leave_body"]), usize::MAX).unwrap().is_leave());
    let state1 = GroupState {
        members: members
            .iter()
            .map(|(k, r)| Member { relay: Some(r.destination()), profile: k.profile_key, send_token: Some(r.group_token(&c.group_id)), relay_epoch: 0 })
            .collect(),
        ..state0
    };
    state1.validate().unwrap();
    same(&state1, &g["successor_state"]);
    // A save from before group pictures were blobs held the picture's bytes
    // inline: it still reads, with the picture absent.
    let mut old = cbor::to_value(&state1);
    if let cbor::Value::Map(m) = &mut old {
        m.push((cbor::Value::Text("avatar".into()), cbor::Value::Bytes(vec![0xff, 0xd8, 0xff, 0xd9])));
    }
    let decoded: GroupState = cbor::from_slice(&cbor::to_vec(&old), usize::MAX).unwrap();
    assert_eq!(decoded, state1);
    // §0.1: a `null` picture is absent.
    if let cbor::Value::Map(m) = &mut old {
        for (k, v) in m.iter_mut() {
            if k.as_text() == Some("avatar") {
                *v = cbor::Value::Null;
            }
        }
    }
    let decoded: GroupState = cbor::from_slice(&cbor::to_vec(&old), usize::MAX).unwrap();
    assert_eq!(decoded, state1);
    let state2 = GroupState { avatar: Some(GroupAvatar { id: [0x77; 32], key: [0x78; 32], url: c.a_relay.origin.clone(), size: 24 }), ..state1 };
    state2.validate().unwrap();
    same(&state2, &g["state_with_avatar"]);
}

fn invite(c: &Ctx) -> PeerInvite {
    PeerInvite {
        v: 0,
        bio: None,
        name: Some("Alice".into()),
        r#type: PeerInvite::TYPE.into(),
        relay: c.a_relay.destination(),
        secret: std::array::from_fn(|i| 0x60 + i as u8),
        profile: c.alice.profile_key,
        send_token: std::array::from_fn(|i| i as u8),
    }
}

#[test]
fn handshake() {
    let v = vectors();
    let c = ctx(&v);
    let hs = &v["handshake"];
    let inv = invite(&c);
    same(&inv, &hs["peer_invite"]);
    assert_eq!(PeerInvite::decode(&h(&hs["peer_invite"])).unwrap(), inv);
    let invite_cap = invitation_invite_cap(&inv.secret);
    assert_eq!(invite_cap, h32(&hs["invite_cap"]));
    same(&InviteBody { invite_cap_hash: cap_hash(&invite_cap) }, &hs["add_invite_body"]);
    let hello = PeerHello {
        bio: None,
        name: Some("Bob".into()),
        relay: c.b_relay.destination(),
        avatar: None,
        secret: Some(inv.secret),
        send_token: c.b_relay.peer_token(&c.alice.profile_key),
        relay_epoch: 0,
    };
    hello.validate().unwrap();
    assert!(hello.matches(&inv));
    same(&hello, &hs["peer_hello_body"]);
    let accept = PeerAccept {
        bio: None,
        name: Some("Alice".into()),
        relay: c.a_relay.destination(),
        avatar: None,
        send_token: c.a_relay.peer_token(&c.bob.profile_key),
        relay_epoch: 0,
    };
    accept.validate().unwrap();
    same(&accept, &hs["peer_accept_body"]);
}

#[test]
fn contact_request() {
    let v = vectors();
    let c = ctx(&v);
    let cr = &v["contact_request"];
    let mailbox = b64::encode(&c.a_relay.mailbox_id);
    assert_eq!(cr["request_path"], format!("/v0/mailboxes/{mailbox}/requests"));
    assert_eq!(cr["release_path"], format!("/v0/mailboxes/{mailbox}/requests/release"));
    same(&SubmitRequest { packet: vec![1, 2, 3] }, &cr["submit_request_body"]);
    same(&ReleaseRequest { position: 7 }, &cr["release_body"]);
    let created_at = v["direct_message"]["created_at"].as_u64().unwrap();
    let item = ReadItem { packet: vec![1, 2, 3], position: 7, accepted_at: created_at, expires_at: created_at + REQUEST_TTL, request: true };
    same(&item, &cr["read_item"]);
    let bare: ReadItem = cbor::from_slice(&h(&cr["read_item_bare"]), usize::MAX).unwrap();
    assert_eq!(bare, ReadItem { request: false, ..item });
    let hello = PeerHello {
        bio: None,
        name: Some("Bob".into()),
        relay: c.b_relay.destination(),
        avatar: None,
        secret: None,
        send_token: c.b_relay.peer_token(&c.alice.profile_key),
        relay_epoch: 0,
    };
    hello.validate().unwrap();
    assert!(!hello.matches(&invite(&c)), "a request matches no invitation");
    same(&hello, &cr["peer_hello_body"]);
    let contact = Contact { profile: c.alice.profile_key, relay: c.a_relay.destination(), name: Some("Alice".into()) };
    let card = TextBody { file: None, text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact: Some(contact) };
    card.validate().unwrap();
    same(&card, &cr["text_contact_body"]);
    let place = Location { lat: 0, lon: 0, accuracy: None };
    assert!(TextBody { location: Some(place), ..card.clone() }.validate().is_err());
    let mut bad = card.clone();
    bad.contact.as_mut().unwrap().profile = [0; 32];
    assert!(bad.validate().is_err());
}

#[test]
fn message_changes() {
    let v = vectors();
    let mc = &v["message_changes"];
    let message = h32(&v["direct_message"]["message_id"]);
    same(&ReactionBody { message, emoji: "👍".into() }, &mc["reaction_body"]);
    same(&ReactionBody { message, emoji: String::new() }, &mc["reaction_remove_body"]);
    same(&EditBody { message, text: "hello, qxp".into() }, &mc["edit_body"]);
    same(&DeleteBody { message }, &mc["delete_body"]);
    same(&ReceiptBody { message, read: false }, &mc["receipt_delivered_body"]);
    same(&ReceiptBody { message, read: true }, &mc["receipt_read_body"]);
    same(&TypingBody {}, &mc["typing_body"]);
    same(&PresenceBody { online: true }, &mc["presence_online_body"]);
    assert_eq!(ReactionBody { message, emoji: "x".repeat(65) }.validate(), Err(Error::TooLarge("emoji")));
    // Unknown map keys are ignored (§0.1).
    let unknown = cbor::to_vec(&cbor::Value::Map(vec![
        (cbor::Value::Text("text".into()), cbor::Value::Text("hi".into())),
        (cbor::Value::Text("zzz".into()), cbor::Value::Integer(1u64.into())),
    ]));
    let body: TextBody = cbor::from_slice(&unknown, usize::MAX).unwrap();
    assert_eq!(body.text, "hi");
    assert!(body.validate().is_ok());
}

#[test]
fn profile_update_and_self() {
    let v = vectors();
    let c = ctx(&v);
    let up = ProfileUpdate { bio: None, name: Some("Alice".into()), relay: None, avatar: None, send_token: None, relay_epoch: 0 };
    up.validate().unwrap();
    same(&up, &v["profile_update"]["profile_update_body"]);
    let moved =
        ProfileUpdate { relay: Some(c.a_relay.destination()), send_token: Some(c.a_relay.peer_token(&c.bob.profile_key)), relay_epoch: 1, ..up.clone() };
    moved.validate().unwrap();
    same(&moved, &v["profile_update"]["profile_update_move_body"]);
    // With a picture: only the first bytes of a JPEG, enough for the format.
    let with = ProfileUpdate { avatar: Some(h(&v["profile_update"]["avatar"])), ..up.clone() };
    with.validate().unwrap();
    same(&with, &v["profile_update"]["profile_update_avatar_body"]);
    let not_image = ProfileUpdate { avatar: Some(b"GIF89a".to_vec()), ..up.clone() };
    assert!(not_image.validate().is_err());
    let too_big = ProfileUpdate { avatar: Some([[0xff, 0xd8, 0xff].as_slice(), &[0; 49_150]].concat()), ..up };
    assert_eq!(too_big.validate(), Err(Error::TooLarge("avatar")));
    assert_eq!(event::self_conversation_id(&c.alice.profile_key), h32(&v["self_conversation"]["alice_self_conversation_id"]));
}

#[test]
fn must_reject() {
    let v = vectors();
    let c = ctx(&v);
    let r = &v["must_reject"];
    for k in r["profile_keys"].as_array().unwrap() {
        let key = h32(&k["key"]);
        assert!(keys::validate_profile_key(&key).is_err(), "{}", k["reason"]);
        assert!(keys::encrypt_key(&key).is_err(), "{}", k["reason"]);
    }
    let signed: Vec<_> = r["signed_events"].as_array().unwrap().iter().map(|s| event::verify(&h(&s["signed_event"]))).collect();
    // Duplicate `signature` key, non-canonical S, tampered body.
    assert!(matches!(&signed[0], Err(Error::DuplicateKey(_))), "{:?}", signed[0]);
    assert_eq!(signed[1], Err(Error::BadSignature));
    assert_eq!(signed[2], Err(Error::BadSignature));
    assert_eq!(signed.len(), 3);
    for p in r["packet_opens"].as_array().unwrap() {
        let res = packet::open_with_info(&h(&p["delivery_packet"]), &h32(&p["decrypt_key"]), &h(&p["hpke_info"]));
        assert_eq!(res, Err(Error::Crypto), "{}", p["reason"]);
    }
    for b in r["blobs"].as_array().unwrap() {
        let res = blob::open(&h(&b["ciphertext"]), &h32(&b["blob_key"]), b["size"].as_u64().unwrap());
        assert!(res.is_err(), "{}", b["reason"]);
    }
    let inv = invite(&c);
    for p in r["peer_hellos"].as_array().unwrap() {
        let hello: PeerHello = cbor::from_slice(&h(&p["peer_hello_body"]), usize::MAX).unwrap();
        assert!(!hello.matches(&inv), "{}", p["reason"]);
    }
    for b in r["bodies"].as_array().unwrap() {
        assert!(body_rejected(b["kind"].as_str().unwrap(), &h(&b["body"])), "{} {}", b["kind"], b["reason"]);
    }
    for s in r["base64url"].as_array().unwrap() {
        assert_eq!(b64::decode32(s["value"].as_str().unwrap()), None, "{}", s["reason"]);
    }
}

/// True if a receiver rejects `body` as the body of a `kind` event.
fn body_rejected(kind: &str, body: &[u8]) -> bool {
    fn bad<T: serde::de::DeserializeOwned>(b: &[u8], validate: fn(&T) -> qxp_protocol::Result<()>) -> bool {
        cbor::from_slice::<T>(b, qxp_protocol::bounds::OBJECT).and_then(|x| validate(&x)).is_err()
    }
    match kind {
        kind::TEXT => bad(body, TextBody::validate),
        kind::EDIT => bad(body, EditBody::validate),
        kind::REACTION => bad(body, ReactionBody::validate),
        kind::PROFILE_UPDATE => bad(body, ProfileUpdate::validate),
        kind::PEER_HELLO => bad(body, PeerHello::validate),
        kind::PEER_ACCEPT => bad(body, PeerAccept::validate),
        kind::GROUP_STATE => bad(body, GroupState::validate),
        kind::GROUP_JOIN => bad(body, GroupJoin::validate),
        kind::DEVICE_SYNC => cbor::from_slice::<qxp_protocol::types::DeviceSync>(body, qxp_protocol::bounds::OBJECT).and_then(|d| d.records()).is_err(),
        kind::HISTORY => bad(body, qxp_protocol::types::HistoryBody::validate),
        "create_mailbox" => cbor::from_slice::<CreateMailbox>(body, qxp_protocol::bounds::OBJECT).is_err(),
        k => panic!("no rule for kind {k}"),
    }
}

#[test]
fn device_sync() {
    let v = vectors();
    let c = ctx(&v);
    let d = &v["device_sync"];
    let created_at = v["direct_message"]["created_at"].as_u64().unwrap();

    // Alice's signed group-state for the successor state.
    let successor: GroupState = cbor::from_slice(&h(&v["group"]["successor_state"]), usize::MAX).unwrap();
    let conv = event::group_conversation_id(&c.group_id);
    let ev = Event::new(c.alice.profile_key, conv, std::array::from_fn(|i| 0xc0 + i as u8), created_at, kind::GROUP_STATE, &successor);
    let signed = event::sign(&c.alice, &ev).unwrap();
    assert_eq!(hex(&signed), hex(&h(&d["group_state_signed_event"])));
    assert_eq!(event::verify(&signed).unwrap().event.body_as::<GroupState>().unwrap(), successor);

    let group = |status| GroupRecord { r#type: GroupRecord::TYPE.into(), event: signed.clone(), status, status_at: created_at };
    let records = [
        SyncRecord::Profile(SelfRecord {
            bio: None,
            name: Some("Alice".into()),
            r#type: SelfRecord::TYPE.into(),
            relay: Some(c.a_relay.destination()),
            relay_epoch: 1,
            avatar: None,
            settings: Some(h(&d["self_settings"])),
            updated_at: created_at,
            settings_at: created_at,
        }),
        SyncRecord::Peer(PeerRecord {
            bio: None,
            name: Some("Bob".into()),
            r#type: PeerRecord::TYPE.into(),
            relay: Some(c.b_relay.destination()),
            avatar: None,
            blocked: false,
            profile: c.bob.profile_key,
            removed: false,
            blocked_at: 0,
            removed_at: 0,
            send_token: Some(c.b_relay.peer_token(&c.alice.profile_key)),
            updated_at: created_at,
            relay_epoch: 0,
        }),
        SyncRecord::Invite(InviteRecord { r#type: InviteRecord::TYPE.into(), invite: invite(&c), consumed: true, consumed_by: Some(c.bob.profile_key) }),
        SyncRecord::Group(group(GroupStatus::Joined)),
    ];
    let body = DeviceSync::new(&records);
    let want = h(&d["device_sync_body"]);
    assert_eq!(hex(&cbor::to_vec(&body)), hex(&want));
    assert!(is_deterministic(&want));
    let parsed: DeviceSync = cbor::from_slice(&want, usize::MAX).unwrap();
    assert_eq!(parsed.records().unwrap(), records);

    for (name, status) in [("pending", GroupStatus::Pending), ("joined", GroupStatus::Joined), ("left", GroupStatus::Left)] {
        same(&group(status), &d["group_records"][name]);
    }
    let SyncRecord::Peer(bob) = &records[1] else { unreachable!() };
    same(&PeerRecord { removed: true, removed_at: created_at + 1, ..bob.clone() }, &d["peer_removed_record"]);
    // §5.2: a malformed record is skipped; the others apply.
    let skip: DeviceSync = cbor::from_slice(&h(&d["skip_malformed_record_body"]), usize::MAX).unwrap();
    assert_eq!(skip.records().unwrap(), records[..1]);
}

#[test]
fn blobs() {
    let v = vectors();
    let c = ctx(&v);
    let b = &v["blob"];
    let (plain, key, id) = (h(&b["plaintext"]), h32(&b["blob_key"]), h32(&b["blob_id"]));
    let (got_id, ct) = blob::seal(&plain, &key).unwrap();
    assert_eq!(hex(&ct), hex(&h(&b["ciphertext"])));
    assert_eq!(got_id, id);
    assert_eq!(blob::blob_id(&ct), id);
    assert_eq!(blob::open(&ct, &key, plain.len() as u64).unwrap(), plain);
    assert_eq!(b["upload_path"].as_str().unwrap(), format!("/v0/mailboxes/{}/blobs/{}", b64::encode(&c.a_relay.mailbox_id), b64::encode(&id)));
    assert_eq!(b["fetch_path"].as_str().unwrap(), format!("/v0/blobs/{}", b64::encode(&id)));
    let created_at = v["direct_message"]["created_at"].as_u64().unwrap();
    same(&BlobResponse { expires_at: created_at + 604_800_000 }, &b["upload_response_body"]);
    let file = FileRef {
        id,
        key,
        url: c.a_relay.origin.clone(),
        name: Some("photo.jpg".into()),
        size: plain.len() as u64,
        r#type: "image/jpeg".into(),
        thumb: None,
        voice: false,
        width: None,
        height: None,
        duration: None,
    };
    let photo = TextBody { file: Some(file.clone()), text: "the view".into(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    photo.validate().unwrap();
    same(&photo, &b["text_photo_body"]);
    // Bounds (§0.2, §5.4).
    let bad = |f: FileRef| {
        TextBody { file: Some(f), text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact: None }.validate().is_err()
    };
    assert!(bad(FileRef { url: "http://relay.example".into(), ..file.clone() }));
    assert!(bad(FileRef { size: blob::MAX_PLAINTEXT as u64 + 1, ..file.clone() }));
    assert!(bad(FileRef { r#type: "x".repeat(257), ..file.clone() }));
    assert!(bad(FileRef { name: Some("x".repeat(257)), ..file.clone() }));
    // Client conventions (CLIENT-CONVENTIONS.md), not vectors.
    let place = Location { lat: 141_507_400, lon: 179_872_200, accuracy: Some(12) };
    assert_eq!(Location::from_degrees(51.5074, -0.1278, Some(12)), place);
    let (lat, lon) = place.degrees();
    assert!((lat - 51.5074).abs() < 1e-9 && (lon + 0.1278).abs() < 1e-9);
    let here = TextBody { file: None, text: String::new(), reply_to: None, forwarded: false, location: Some(place.clone()), gif: None, contact: None };
    here.validate().unwrap();
    let far = TextBody { location: Some(Location { lat: 180_000_001, ..place.clone() }), ..here.clone() };
    assert!(far.validate().is_err());
    assert!(TextBody { file: Some(file.clone()), ..here.clone() }.validate().is_err());
    let gif = Gif { id: "qxpTestGif0".into(), width: Some(356), height: Some(200) };
    let moving = TextBody { location: None, gif: Some(gif.clone()), ..here.clone() };
    moving.validate().unwrap();
    assert_eq!(gif.url(), "https://media.giphy.com/media/qxpTestGif0/200.mp4");
    for id in ["", "a/b", "a.mp4", &"x".repeat(65)] {
        assert!(TextBody { gif: Some(Gif { id: id.into(), ..gif.clone() }), ..moving.clone() }.validate().is_err(), "{id:?}");
    }
    assert!(TextBody { location: Some(place.clone()), ..moving.clone() }.validate().is_err());
    assert!(TextBody { file: Some(file.clone()), ..moving }.validate().is_err());
    let voice = FileRef { name: None, r#type: "audio/webm".into(), voice: true, duration: Some(4200), ..file.clone() };
    let voice = TextBody { file: Some(voice), text: String::new(), reply_to: None, forwarded: false, location: None, gif: None, contact: None };
    voice.validate().unwrap();
    assert!(bad(FileRef { thumb: Some(b"GIF89a".to_vec()), ..file }));
}

#[test]
fn history() {
    let v = vectors();
    let c = ctx(&v);
    let d = &v["history"];
    let s = &v["device_sync"];
    let created_at = v["direct_message"]["created_at"].as_u64().unwrap();
    let conv = h32(&v["direct_message"]["conversation_id"]);
    let message_id = h32(&v["direct_message"]["message_id"]);
    let asker: [u8; 32] = std::array::from_fn(|i| 0x90 + i as u8);
    let asked: [u8; 32] = std::array::from_fn(|i| 0xa0 + i as u8);
    let request: [u8; 32] = std::array::from_fn(|i| 0xd0 + i as u8);

    // §5.2: device records.
    let device = DeviceRecord { id: asker, name: None, r#type: DeviceRecord::TYPE.into(), removed: false, seen_at: 0, updated_at: created_at };
    same(&device, &s["device_record"]);
    same(&DeviceRecord { removed: true, updated_at: created_at + 1, ..device.clone() }, &s["device_removed_record"]);
    let body: DeviceSync = cbor::from_slice(&cbor::to_vec(&DeviceSync::new(&[SyncRecord::Device(device.clone())])), usize::MAX).unwrap();
    assert_eq!(body.records().unwrap(), [SyncRecord::Device(device)]);

    // §5.5: request and answers.
    same(&HistoryRequest { to: asked, from: asker, since: created_at }, &d["history_request_body"]);
    let part_ct = h(&d["part_ciphertext"]);
    same(&HistoryAnswer { bytes: 0, files: 0, request, accepted: true }, &d["history_answer_body"]);
    same(&HistoryAnswer { bytes: 0, files: 0, request, accepted: false }, &d["history_declined_body"]);
    // Client-convention progress hint still round-trips.
    let hinted = HistoryAnswer { bytes: 12, files: 1, request, accepted: true };
    let back: HistoryAnswer = cbor::from_slice(&cbor::to_vec(&hinted), usize::MAX).unwrap();
    assert_eq!(back, hinted);

    // The part: a blob (§2.4) whose plaintext decodes and re-encodes exactly.
    let part_key = h32(&d["part_key"]);
    let plain = h(&d["part_plaintext"]);
    let (part_id, ct) = blob::seal(&plain, &part_key).unwrap();
    assert_eq!(hex(&ct), hex(&part_ct));
    let file = HistoryFile::decode(&plain).unwrap();
    assert_eq!(hex(&cbor::to_vec(&file)), hex(&plain));
    assert!(is_deterministic(&plain));
    let photo: TextBody = cbor::from_slice(&h(&v["blob"]["text_photo_body"]), usize::MAX).unwrap();
    let moved = FileRef { url: "https://relay.two.example".into(), ..photo.file.clone().unwrap() };
    let first = &file.messages[0];
    assert_eq!(first.body.file.as_ref(), Some(&moved));
    assert_eq!((first.sender, first.message_id, first.conversation_id), (c.alice.profile_key, message_id, conv));
    assert_eq!((first.edited_at, first.received_at), (Some(created_at + 5), created_at + 1));
    assert_eq!(first.reactions, [HistoryReaction { at: created_at + 9, emoji: "👍".into(), profile: c.bob.profile_key }]);
    assert!(file.messages[1].deleted && file.messages[1].body.text.is_empty());
    // §2.4: the same file sealed again under its key is the same blob.
    let (again, _) = blob::seal(&h(&v["blob"]["plaintext"]), &h32(&v["blob"]["blob_key"])).unwrap();
    assert_eq!(again, moved.id);

    let part = HistoryPart { id: part_id, key: part_key, url: "https://relay.two.example".into(), size: plain.len() as u64 };
    let body = HistoryBody { parts: vec![part], request };
    same(&body, &d["history_body"]);
    body.validate().unwrap();
}
