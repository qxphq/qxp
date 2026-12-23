#!/usr/bin/env python3
"""Emit the normative test vectors (SPEC.md §8) as JSON to stdout.

Regenerate with `python3 -I scripts/gen-test-vectors.py > test-vectors.json`
(see AGENTS.md). Requires the `cryptography` package.

Guarantees before any qxp value is printed:
- The HPKE implementation below (RFC 9180 base mode, DHKEM(X25519)/
  HKDF-SHA256/ChaCha20-Poly1305 — not shipped by the installed cryptography
  release) first validates against RFC 9180 §A.2.1 published vectors.
- The Ed25519 -> X25519 public-key conversion matches the X25519 public key
  of the converted private key.
- Every produced delivery packet is opened again end-to-end before printing,
  every signature is verified, and every must-reject input is checked to
  fail.

CBOR encoding is RFC 8949 core deterministic: minimal ints, definite
lengths, maps sorted bytewise by encoded keys.
"""
import base64
import datetime
import hashlib
import hmac
import json
import re
import sys

from cryptography.hazmat.primitives.asymmetric.ed25519 import (
    Ed25519PrivateKey,
    Ed25519PublicKey,
)
from cryptography.hazmat.primitives.asymmetric.x25519 import (
    X25519PrivateKey,
    X25519PublicKey,
)
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
from cryptography.exceptions import InvalidSignature, InvalidTag


def sha256(b):
    return hashlib.sha256(b).digest()


def hkdf_extract(salt, ikm):
    return hmac.new(salt, ikm, hashlib.sha256).digest()


def hkdf_expand(prk, info, length):
    out, t, i = b"", b"", 1
    while len(out) < length:
        t = hmac.new(prk, t + info + bytes([i]), hashlib.sha256).digest()
        out += t
        i += 1
    return out[:length]


def hkdf(salt, ikm, info, length):
    """HKDF-SHA256(salt, ikm, info, L) exactly as SPEC.md §0 defines."""
    return hkdf_expand(hkdf_extract(salt, ikm), info, length)


# --- deterministic CBOR (RFC 8949) ------------------------------------------


def _head(major, val):
    if val < 24:
        return bytes([(major << 5) | val])
    if val <= 0xFF:
        return bytes([(major << 5) | 24, val])
    if val <= 0xFFFF:
        return bytes([(major << 5) | 25]) + val.to_bytes(2, "big")
    if val <= 0xFFFFFFFF:
        return bytes([(major << 5) | 26]) + val.to_bytes(4, "big")
    return bytes([(major << 5) | 27]) + val.to_bytes(8, "big")


def cbor(o):
    if o is None:
        return b"\xf6"
    if o is True:
        return b"\xf5"
    if o is False:
        return b"\xf4"
    if isinstance(o, int):
        return _head(0, o) if o >= 0 else _head(1, -1 - o)
    if isinstance(o, bytes):
        return _head(2, len(o)) + o
    if isinstance(o, str):
        b = o.encode("utf-8")
        return _head(3, len(b)) + b
    if isinstance(o, (list, tuple)):
        return _head(4, len(o)) + b"".join(cbor(x) for x in o)
    if isinstance(o, dict):
        items = sorted(((cbor(k), cbor(v)) for k, v in o.items()), key=lambda kv: kv[0])
        return _head(5, len(items)) + b"".join(k + v for k, v in items)
    raise TypeError(type(o))


# --- HPKE RFC 9180, base mode, DHKEM(X25519)/HKDF-SHA256/ChaCha20Poly1305 ----

KEM_ID, KDF_ID, AEAD_ID = 0x0020, 0x0001, 0x0003
KEM_SUITE = b"KEM" + KEM_ID.to_bytes(2, "big")
HPKE_SUITE = b"HPKE" + KEM_ID.to_bytes(2, "big") + KDF_ID.to_bytes(2, "big") + AEAD_ID.to_bytes(2, "big")
NSK, NSECRET, NK, NN, NH = 32, 32, 32, 12, 32


def i2osp(x, n):
    return x.to_bytes(n, "big")


def labeled_extract(salt, suite_id, label, ikm):
    # RFC 9180 §4: Extract(salt, "HPKE-v1" || suite_id || label || ikm).
    return hkdf_extract(salt, b"HPKE-v1" + suite_id + label + ikm)


def labeled_expand(prk, suite_id, label, info, length):
    # RFC 9180 §4: Expand(prk, I2OSP(L,2) || "HPKE-v1" || suite_id || label || info).
    return hkdf_expand(prk, i2osp(length, 2) + b"HPKE-v1" + suite_id + label + info, length)


def x25519_pub(sk):
    return X25519PrivateKey.from_private_bytes(sk).public_key().public_bytes_raw()


def x25519_dh(sk, pk):
    return X25519PrivateKey.from_private_bytes(sk).exchange(X25519PublicKey.from_public_bytes(pk))


def kem_derive_sk(ikm):
    # RFC 9180 §7.1.2 (X25519); suite_id inside DHKEM is the KEM suite.
    dkp_prk = labeled_extract(b"", KEM_SUITE, b"dkp_prk", ikm)
    return labeled_expand(dkp_prk, KEM_SUITE, b"sk", b"", NSK)


def kem_encap(ikm_e, pk_r):
    sk_e = kem_derive_sk(ikm_e)
    enc = x25519_pub(sk_e)
    dh = x25519_dh(sk_e, pk_r)
    eae_prk = labeled_extract(b"", KEM_SUITE, b"eae_prk", dh)
    return enc, labeled_expand(eae_prk, KEM_SUITE, b"shared_secret", enc + pk_r, NSECRET)


def kem_decap(enc, sk_r, pk_r):
    dh = x25519_dh(sk_r, enc)
    eae_prk = labeled_extract(b"", KEM_SUITE, b"eae_prk", dh)
    return labeled_expand(eae_prk, KEM_SUITE, b"shared_secret", enc + pk_r, NSECRET)


def key_schedule(shared_secret, info):
    psk_id_hash = labeled_extract(b"", HPKE_SUITE, b"psk_id_hash", b"")
    info_hash = labeled_extract(b"", HPKE_SUITE, b"info_hash", info)
    context = b"\x00" + psk_id_hash + info_hash  # mode 0 = base
    secret = labeled_extract(shared_secret, HPKE_SUITE, b"secret", b"")
    key = labeled_expand(secret, HPKE_SUITE, b"key", context, NK)
    base_nonce = labeled_expand(secret, HPKE_SUITE, b"base_nonce", context, NN)
    exporter = labeled_expand(secret, HPKE_SUITE, b"exp", context, NH)
    return key, base_nonce, exporter


def hpke_seal(info, pk_r, ikm_e, pt):
    enc, ss = kem_encap(ikm_e, pk_r)
    key, base_nonce, _ = key_schedule(ss, info)
    return enc, ChaCha20Poly1305(key).encrypt(base_nonce, pt, b"")  # sequence 0


def hpke_open(info, sk_r, enc, ct):
    ss = kem_decap(enc, sk_r, x25519_pub(sk_r))
    key, base_nonce, _ = key_schedule(ss, info)
    return ChaCha20Poly1305(key).decrypt(base_nonce, ct, b"")


def check_hpke():
    """Asserts against RFC 9180 §A.2.1 Base Setup (X25519/HKDF-SHA256/ChaCha20)."""
    info = bytes.fromhex("4f6465206f6e2061204772656369616e2055726e")
    ikm_e = bytes.fromhex("909a9b35d3dc4713a5e72a4da274b55d3d3821a37e5d099e74a647db583a904b")
    sk_r = bytes.fromhex("8057991eef8f1f1af18f4a9491d16a1ce333f695d4db8e38da75975c4478e0fb")
    pk_r = bytes.fromhex("4310ee97d88cc1f088a5576c77ab0cf5c3ac797f3d95139c6c84b5429c59662a")
    pk_e = bytes.fromhex("1afa08d3dec047a643885163f1180476fa7ddb54c6a8029ea33f95796bf2ac4a")
    enc, ss = kem_encap(ikm_e, pk_r)
    assert enc == pk_e, "enc mismatch"
    assert ss.hex() == "0bbe78490412b4bbea4812666f7916932b828bba79942424abb65244930d69a7", "shared_secret mismatch"
    key, base_nonce, exporter = key_schedule(ss, info)
    assert key.hex() == "ad2744de8e17f4ebba575b3f5f5a8fa1f69c2a07f6e7500bc60ca6e3e3ec1c91", "key mismatch"
    assert base_nonce.hex() == "5c4d98150661b848853b547f", "base_nonce mismatch"
    assert exporter.hex() == "a3b010d4994890e2c6968a36f64470d3c824c8f5029942feb11e7a74b2921922", "exporter mismatch"
    pt = bytes.fromhex("4265617574792069732074727574682c20747275746820626561757479")
    ct = ChaCha20Poly1305(key).encrypt(base_nonce, pt, b"Count-0")
    assert ct.hex() == (
        "1c5250d8034ec2b784ba2cfd69dbdb8af406cfe3ff938e131f0def8c8b60b4db"
        "21993c62ce81883d2dd1b51a28"
    ), "ct mismatch"
    assert kem_decap(enc, sk_r, pk_r) == ss


# --- Ed25519 point helpers (key validation and Ed25519 -> X25519 conversion) --

P = 2**255 - 19
L_ORDER = 2**252 + 27742317777372353535851937790883648493
D = (-121665 * pow(121666, P - 2, P)) % P
SQRT_M1 = pow(2, (P - 1) // 4, P)


def ed_decode(b):
    """RFC 8032 §5.1.3 decoding; returns (x, y) or None if non-canonical/invalid."""
    if len(b) != 32:
        return None
    n = int.from_bytes(b, "little")
    sign, y = n >> 255, n & ((1 << 255) - 1)
    if y >= P:
        return None
    u, v = (y * y - 1) % P, (D * y * y + 1) % P
    x = (u * pow(v, 3, P) * pow(u * pow(v, 7, P), (P - 5) // 8, P)) % P
    if (v * x * x - u) % P != 0:
        x = (x * SQRT_M1) % P
        if (v * x * x - u) % P != 0:
            return None
    if x == 0 and sign:
        return None
    if x & 1 != sign:
        x = P - x
    return x, y


def ed_add(a, b):
    (x1, y1), (x2, y2) = a, b
    t = D * x1 * x2 * y1 * y2 % P
    return ((x1 * y2 + x2 * y1) * pow(1 + t, P - 2, P) % P,
            (y1 * y2 + x1 * x2) * pow(1 - t, P - 2, P) % P)


def ed_mul(k, pt):
    acc = (0, 1)
    while k:
        if k & 1:
            acc = ed_add(acc, pt)
        pt = ed_add(pt, pt)
        k >>= 1
    return acc


def validate_profile_key(b):
    """§0.3: canonical encoding of a point of prime order L."""
    pt = ed_decode(b)
    if pt is None or pt == (0, 1):
        return False
    return ed_mul(L_ORDER, pt) == (0, 1)


def encrypt_key(b):
    assert validate_profile_key(b)
    _, y = ed_decode(b)
    return ((1 + y) * pow(1 - y, P - 2, P) % P).to_bytes(32, "little")


# --- qxp primitives ----------------------------------------------------------


def ed25519_sign(seed, msg):
    return Ed25519PrivateKey.from_private_bytes(seed).sign(msg)


def ed25519_verify(pub, sig, msg):
    try:
        Ed25519PublicKey.from_public_bytes(pub).verify(sig, msg)
        return True
    except InvalidSignature:
        return False


def profile_keys(seed):
    sign_seed = hkdf(b"", seed, b"qxp-profile-sign-v0", 32)
    profile_key = Ed25519PrivateKey.from_private_bytes(sign_seed).public_key().public_bytes_raw()
    h = bytearray(hashlib.sha512(sign_seed).digest()[:32])
    h[0] &= 248
    h[31] &= 127
    h[31] |= 64
    decrypt_key = bytes(h)  # clamped, as crypto_sign_ed25519_sk_to_curve25519 returns it
    ek = encrypt_key(profile_key)
    # the converted public key must match the converted private key
    assert x25519_pub(decrypt_key) == ek, "Ed25519 -> X25519 conversion mismatch"
    return {
        "seed": seed,
        "sign_seed": sign_seed,
        "profile_key": profile_key,
        "decrypt_key": decrypt_key,
        "encrypt_key": ek,
    }


def cap_hash(cap):
    return sha256(b"qxp-relay-cap-v0" + cap)


def relay_credentials_for(profile_seed, origin):
    relay_root = hkdf(sha256(b"qxp-relay-origin-v0" + origin.encode()), profile_seed, b"qxp-relay-root-v0", 32)
    mailbox_id = sha256(b"qxp-relay-mailbox-v0" + relay_root)
    owner_cap = hkdf(b"", relay_root, b"qxp-relay-owner-v0", 32)
    return relay_root, mailbox_id, owner_cap


def peer_token(relay_root, peer_key):
    return hkdf(b"", relay_root, cbor(["qxp-peer-token-v0", peer_key]), 32)


def group_token(relay_root, group_id):
    return hkdf(b"", relay_root, cbor(["qxp-group-token-v0", group_id]), 32)


def self_token(relay_root):
    return hkdf(b"", relay_root, b"qxp-self-token-v0", 32)


def dm_conversation_id(a, b):
    lo, hi = (a, b) if a < b else (b, a)
    return sha256(b"qxp-dm-v0" + lo + hi)


def destination(origin, mailbox_id):
    return {"v": 0, "url": origin, "mailbox_id": mailbox_id}


LABEL = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
ORIGIN_RE = re.compile(rf"https://({LABEL}(?:\.{LABEL})*)(?::([1-9][0-9]{{0,4}}))?")


def is_valid_origin(s):
    """§2.1: exact spelling only, no normalization."""
    m = ORIGIN_RE.fullmatch(s)
    if not m or len(m.group(1)) > 253 or len(s.encode()) > 512:
        return False
    return m.group(2) is None or (int(m.group(2)) <= 65535 and int(m.group(2)) != 443)


# --- JSON emission -----------------------------------------------------------


def decode32(s):
    """Strict unpadded base64url of exactly 32 bytes (§2), else None."""
    if not re.fullmatch(r"[A-Za-z0-9_-]*", s) or len(s) % 4 == 1:
        return None
    raw = base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))
    return raw if len(raw) == 32 and b64url(raw) == s else None


def hx(b):
    return b.hex()


B64URL = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"


def b64url(b):
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode()


ORIGINS = [
    "https://relay.example",
    "https://relay.example:8443",
    "https://xn--exmple-cua.com",
    "https://192.0.2.1",
    "https://a-b.c0.example",
    "https://Relay.example",
    "https://relay.example/",
    "http://relay.example",
    "https://relay.example:443",
    "https://relay.example:0",
    "https://relay.example:0443",
    "https://relay.example:",
    "https://relay.example:65536",
    "https://relay.example.",
    "https://-relay.example",
    "https://exämple.com",
    "https://[2001:db8::1]",
    "https://user@relay.example",
    "https://relay.example?x=1",
    "https://relay.example#frag",
    "https://localhost",
    "https://relay.example:65535",
    "https://" + "a" * 63 + ".example",
    "https://" + "a" * 64 + ".example",
    "https://" + ".".join(["a" * 63] * 3) + "." + "a" * 61,
    "https://" + ".".join(["a" * 63] * 3) + "." + "a" * 62,
    "https://a..b",
]


def main():
    check_hpke()
    v = {
        "description": (
            "qxp v0 test vectors (SPEC.md §8). Generated by "
            "scripts/gen-test-vectors.py; do not edit. Byte values are lowercase "
            "hex; CBOR values are their exact deterministic encoding."
        ),
    }

    # Relay origins (§2.1)
    v["origins"] = [{"origin": o, "valid": is_valid_origin(o)} for o in ORIGINS]

    # Profile keys (§1.1)
    alice = profile_keys(bytes(range(0x00, 0x10)))
    bob = profile_keys(bytes(range(0x10, 0x20)))
    A, B = alice["profile_key"], bob["profile_key"]
    v["profiles"] = {
        name: {
            "profile_seed": hx(p["seed"]),
            "sign_seed": hx(p["sign_seed"]),
            "profile_key": hx(p["profile_key"]),
            "encrypt_key": hx(p["encrypt_key"]),
            "decrypt_key": hx(p["decrypt_key"]),
        }
        for name, p in (("alice", alice), ("bob", bob))
    }

    # Relay credentials and send tokens (§2.1, §2.2)
    origin = "https://relay.example"
    assert is_valid_origin(origin)
    alice_root, alice_mb, alice_cap = relay_credentials_for(alice["seed"], origin)
    bob_root, bob_mb, bob_cap = relay_credentials_for(bob["seed"], origin)
    alice_dest, bob_dest = destination(origin, alice_mb), destination(origin, bob_mb)
    group_id = bytes(range(0x20, 0x40))
    group_conv = sha256(b"qxp-group-v0" + group_id)
    alice_to_bob_token = peer_token(alice_root, B)
    bob_to_alice_token = peer_token(bob_root, A)
    v["relay"] = {
        "origin": origin,
        **{
            name: {
                "relay_root": hx(root),
                "mailbox_id": hx(mb),
                "owner_cap": hx(cap),
                "owner_cap_hash": hx(cap_hash(cap)),
                "self_token": hx(self_token(root)),
                "group_token": hx(group_token(root, group_id)),
            }
            for name, root, mb, cap in (
                ("alice", alice_root, alice_mb, alice_cap),
                ("bob", bob_root, bob_mb, bob_cap),
            )
        },
        "group_id": hx(group_id),
        "group_conversation_id": hx(group_conv),
        "alice_peer_token_for_bob": hx(alice_to_bob_token),
        "alice_peer_token_for_bob_hash": hx(cap_hash(alice_to_bob_token)),
        "bob_peer_token_for_alice": hx(bob_to_alice_token),
        "alice_create_mailbox_body": hx(cbor({"mailbox_id": alice_mb, "owner_cap_hash": cap_hash(alice_cap)})),
        "alice_register_send_token_body": hx(cbor({"send_token": alice_to_bob_token})),
        # §2.3 and §6: a quiet submission, and push registration and removal.
        "submit_quiet_body": hx(cbor({"packet": bytes([1, 2, 3]), "ttl": 604800000, "quiet": True})),
        "push_register_body": hx(cbor({"device_id": bytes([9] * 32), "provider": "webpush",
                                       "token": "https://fcm.googleapis.com/fcm/send/abc"})),
        "push_remove_body": hx(cbor({"device_id": bytes([9] * 32)})),
    }

    # Direct message (§4, §5.1)
    message_id = bytes(range(0x40, 0x60))
    created_at = int(datetime.datetime(2026, 10, 12, tzinfo=datetime.timezone.utc).timestamp() * 1000)
    conv = dm_conversation_id(A, B)
    event = {
        "message_id": message_id,
        "conversation_id": conv,
        "sender": A,
        "created_at": created_at,
        "kind": "text",
        "body": {"text": "hello qxp"},
    }
    event_bytes = cbor(event)
    sig_transcript = cbor(["qxp-event-v0", event_bytes])
    signature = ed25519_sign(alice["sign_seed"], sig_transcript)
    assert ed25519_verify(A, signature, sig_transcript)
    event_b = cbor({"v": 0, "event": event_bytes, "signature": signature})
    ikm_e = bytes(range(0xA0, 0xC0))  # fixed only for reproducibility
    packets = {}
    for rname, r in (("bob", bob), ("alice_self", alice)):
        info = cbor(["qxp-packet-v0", r["profile_key"]])
        enc, ct = hpke_seal(info, r["encrypt_key"], ikm_e, event_b)
        packet_b = cbor({"v": 0, "enc": enc, "sealed": ct})
        assert hpke_open(info, r["decrypt_key"], enc, ct) == event_b, f"open round-trip failed for {rname}"
        packets[rname] = {
            "hpke_info": hx(info),
            "hpke_enc": hx(enc),
            "hpke_sealed": hx(ct),
            "delivery_packet": hx(packet_b),
            "delivery_packet_sha256": hx(sha256(packet_b)),
        }
    v["direct_message"] = {
        "note": "Alice sends Bob the text 'hello qxp' (no reply_to). "
                "hpke_ikm_e is the HPKE ephemeral key input (RFC 9180 DeriveKeyPair), "
                "fixed only for reproducibility.",
        "conversation_id": hx(conv),
        "message_id": hx(message_id),
        "created_at": created_at,
        "event_bytes": hx(event_bytes),
        "signature_transcript": hx(sig_transcript),
        "signature": hx(signature),
        "signed_event": hx(event_b),
        "hpke_ikm_e": hx(ikm_e),
        "packets": packets,
        # §0.1: a receiver reads null as absent.
        "null_optionals_body": hx(cbor({"text": "hello qxp", "reply_to": None, "forwarded": None})),
    }

    # Group state and join (§5.3)
    members = sorted([(alice, alice_root, alice_dest), (bob, bob_root, bob_dest)],
                     key=lambda m: m[0]["profile_key"])
    state0 = {
        "v": 0,
        "group_id": group_id,
        "owner": A,
        "members": [{"profile": p["profile_key"]} for p, _, _ in members],
        "name": "Example Group",
    }
    join = {"relay": bob_dest, "send_token": group_token(bob_root, group_id)}
    state1 = dict(state0, members=[
        {"profile": p["profile_key"], "relay": d, "send_token": group_token(r, group_id)}
        for p, r, d in members
    ])
    group_avatar = {"id": bytes([0x77]) * 32, "key": bytes([0x78]) * 32, "url": origin, "size": 24}
    v["group"] = {
        "note": "Alice (owner) creates a two-member group with no tokens yet; Bob "
                "sends group-join; Alice publishes a state with both entries filled, "
                "then one with a picture's blob descriptor (§5.3).",
        "initial_state": hx(cbor(state0)),
        "bob_group_join_body": hx(cbor(join)),
        "bob_group_leave_body": hx(cbor({})),
        "successor_state": hx(cbor(state1)),
        "state_with_avatar": hx(cbor(dict(state1, avatar=group_avatar))),
    }

    # Peer handshake (§3.1)
    secret = bytes(range(0x60, 0x80))
    invite_token = bytes(range(0x00, 0x20))
    invite = {
        "v": 0, "type": "peer-invite", "secret": secret, "profile": A,
        "relay": alice_dest, "send_token": invite_token, "name": "Alice",
    }
    invitation_cap = hkdf(b"", secret, b"qxp-relay-invite-v0", 32)
    hello = {"secret": secret, "relay": bob_dest, "send_token": bob_to_alice_token, "name": "Bob"}
    accept = {"relay": alice_dest, "send_token": alice_to_bob_token, "name": "Alice"}
    v["handshake"] = {
        "note": "Alice shows an invitation; Bob scans it and sends peer-hello; "
                "Alice answers with peer-accept.",
        "peer_invite": hx(cbor(invite)),
        "invite_cap": hx(invitation_cap),
        "add_invite_body": hx(cbor({"invite_cap_hash": cap_hash(invitation_cap)})),
        "peer_hello_body": hx(cbor(hello)),
        "peer_accept_body": hx(cbor(accept)),
    }

    # Contact requests (§3.4) and contact cards (§5.4).
    position = 7
    read_item = {"position": position, "packet": bytes([1, 2, 3]), "accepted_at": created_at,
                 "expires_at": created_at + 604800000, "request": True}
    v["contact_request"] = {
        "note": "Bob posts a contact request to Alice's inbox, a peer-hello without "
                "secret; Alice releases it once answered. The card is Alice's, as a "
                "peer would send it. Paths use unpadded base64url.",
        "request_path": f"/v0/mailboxes/{b64url(alice_mb)}/requests",
        "release_path": f"/v0/mailboxes/{b64url(alice_mb)}/requests/release",
        "submit_request_body": hx(cbor({"packet": bytes([1, 2, 3])})),
        "read_item": hx(cbor(read_item)),
        "read_item_bare": hx(cbor({k: v for k, v in read_item.items() if k != "request"})),
        "release_body": hx(cbor({"position": position})),
        "peer_hello_body": hx(cbor({"relay": bob_dest, "send_token": bob_to_alice_token, "name": "Bob"})),
        "text_contact_body": hx(cbor({"text": "", "contact": {"profile": A, "relay": alice_dest, "name": "Alice"}})),
    }
    # §2.1, §2.3, §2.5, §6: response bodies and the expiry request.
    v["relay"].update({
        "create_mailbox_response_body": hx(cbor({"limits": {"max_packet": 66560, "max_ttl": 604800000}})),
        "submit_response_body": hx(cbor({"position": position, "accepted_at": created_at,
                                         "expires_at": created_at + 604800000})),
        "read_response_body": hx(cbor({"items": [read_item], "last": position})),
        "expiry_request_body": hx(cbor({"inactive_after": 15552000000})),
        "expiry_response_body": hx(cbor({"active_at": created_at, "inactive_after": 15552000000})),
        "push_key_response_body": hx(cbor({"key": bytes([4]) + bytes(range(64))})),
        "provisioning_record_body": hx(cbor({"v": 0, "type": "relay-provisioning", "origin": origin, "invite_cap": bytes([0x55]) * 32})),
        "submit_body_bare": hx(cbor({"ttl": 604800000, "packet": bytes([1, 2, 3])})),
    })

    # Device sync (§5.2): Alice's records, including the group she owns.
    state_event = cbor({
        "message_id": bytes(range(0xC0, 0xE0)),
        "conversation_id": group_conv,
        "sender": A,
        "created_at": created_at,
        "kind": "group-state",
        "body": state1,
    })
    state_transcript = cbor(["qxp-event-v0", state_event])
    state_sig = ed25519_sign(alice["sign_seed"], state_transcript)
    assert ed25519_verify(A, state_sig, state_transcript)
    signed_state = cbor({"v": 0, "event": state_event, "signature": state_sig})
    # Settings are opaque to the protocol; clients keep a map of their own,
    # with a version key "v" (§5.2).
    settings = cbor({"v": 1, "accent": "blue"})
    records = [
        {"type": "self", "name": "Alice", "settings": settings,
         "updated_at": created_at, "settings_at": created_at},
        {"type": "peer", "profile": B, "relay": bob_dest, "send_token": bob_to_alice_token,
         "name": "Bob", "updated_at": created_at, "blocked": False, "blocked_at": 0},
        {"type": "invite", "invite": invite, "consumed": True, "consumed_by": B},
        {"type": "group", "status": "joined", "status_at": created_at, "event": signed_state},
    ]
    device_record = {"type": "device", "id": bytes(range(0x90, 0xB0)), "name": "Firefox · Linux",
                     "seen_at": created_at, "updated_at": created_at}
    v["device_sync"] = {
        "note": "Alice's device-sync body with one record of each type; the group "
                "record carries her signed group-state event for the successor state "
                "(message_id c0c1..df, created_at as in direct_message).",
        "group_state_signed_event": hx(signed_state),
        "self_settings": hx(settings),
        "device_sync_body": hx(cbor({"records": records})),
        "group_records": {
            status: hx(cbor(dict(records[3], status=status)))
            for status in ("pending", "joined", "left")
        },
        "peer_removed_record": hx(cbor(dict(records[1], removed=True, removed_at=created_at + 1))),
        # §5.2: one of Alice's devices, named, and one marked removed.
        "device_record": hx(cbor(device_record)),
        "device_removed_record": hx(cbor(dict(device_record, removed=True, updated_at=created_at + 1))),
        # §5.2: the malformed peer record (name too long) is skipped, the self record kept.
        "skip_malformed_record_body": hx(cbor({"records": [dict(records[1], name="x" * 257), records[0]]})),
    }

    # Profile update (§3.2) and self conversation (§5.2). The avatar is only
    # the start of a JPEG: receivers check the format by its first bytes.
    avatar = bytes.fromhex("ffd8ffe000104a46494600010100000100010000ffd9")
    v["profile_update"] = {
        "note": "Alice tells Bob her name.",
        "profile_update_body": hx(cbor({"name": "Alice"})),
        "avatar": hx(avatar),
        "profile_update_avatar_body": hx(cbor({"name": "Alice", "avatar": avatar})),
    }
    v["self_conversation"] = {"alice_self_conversation_id": hx(sha256(b"qxp-self-v0" + A))}

    # Reaction, edit, delete (§5.4), each naming direct_message's message.
    v["message_changes"] = {
        "note": "Bodies that change direct_message's message (message_id 4041..5f): "
                "Bob reacts and removes his reaction; Alice edits and deletes it; "
                "Bob confirms it delivered, then read.",
        "reaction_body": hx(cbor({"message": message_id, "emoji": "\U0001F44D"})),
        "reaction_remove_body": hx(cbor({"message": message_id, "emoji": ""})),
        "edit_body": hx(cbor({"message": message_id, "text": "hello, qxp"})),
        "delete_body": hx(cbor({"message": message_id})),
        "receipt_delivered_body": hx(cbor({"message": message_id, "read": False})),
        "receipt_read_body": hx(cbor({"message": message_id, "read": True})),
        "typing_body": hx(cbor({})),
        "presence_online_body": hx(cbor({"online": True})),
    }

    # Blobs (§2.4) and a text body with a file (§5.4)
    blob_key = bytes(range(0x60, 0x80))
    blob_plain = b"qxp blob test file\n"
    blob_ct = ChaCha20Poly1305(blob_key).encrypt(bytes(12), blob_plain, b"qxp-blob-v0")
    assert len(blob_ct) == len(blob_plain) + 16
    assert ChaCha20Poly1305(blob_key).decrypt(bytes(12), blob_ct, b"qxp-blob-v0") == blob_plain
    blob_id = sha256(b"qxp-blob-id-v0" + blob_ct)
    photo = {"url": origin, "id": blob_id, "key": blob_key, "size": len(blob_plain),
             "type": "image/jpeg", "name": "photo.jpg", "width": 1600, "height": 1200, "thumb": avatar}
    voice = {"url": origin, "id": blob_id, "key": blob_key, "size": len(blob_plain),
             "type": "audio/webm", "duration": 4200, "voice": True}
    v["blob"] = {
        "note": "Alice uploads a blob to her mailbox and sends it in direct_message's "
                "conversation as a captioned photo, and as a voice message. Paths use "
                "unpadded base64url; expires_at is created_at plus 7 days.",
        "plaintext": hx(blob_plain),
        "blob_key": hx(blob_key),
        "ciphertext": hx(blob_ct),
        "blob_id": hx(blob_id),
        "upload_path": f"/v0/mailboxes/{b64url(alice_mb)}/blobs/{b64url(blob_id)}",
        "fetch_path": f"/v0/blobs/{b64url(blob_id)}",
        "upload_response_body": hx(cbor({"expires_at": created_at + 604800000})),
        "text_photo_body": hx(cbor({"text": "the view", "file": photo})),
        "text_voice_body": hx(cbor({"text": "", "file": voice})),
        "text_forwarded_photo_body": hx(cbor({"text": "the view", "file": photo, "forwarded": True})),
        "text_location_body": hx(cbor({"text": "", "location": {"lat": 141507400, "lon": 179872200, "accuracy": 12}})),
        "text_gif_body": hx(cbor({"text": "", "gif": {"id": "qxpTestGif0", "width": 356, "height": 200}})),
    }
    # Message history (§5.5): device 9091..af asks device a0a1..bf; the
    # history holds a photo moved to Alice's relay, with an edit and Bob's
    # reaction, and a deleted text.
    asker, asked = bytes(range(0x90, 0xB0)), bytes(range(0xA0, 0xC0))
    request_id = bytes(range(0xD0, 0xF0))
    part_key = bytes(range(0x70, 0x90))
    moved = dict(photo, url="https://relay.two.example")
    entries = [
        {"body": {"text": "the view, edited", "file": moved}, "sender": A, "edited_at": created_at + 5,
         "reactions": [{"at": created_at + 9, "emoji": "👍", "profile": B}], "created_at": created_at,
         "message_id": message_id, "received_at": created_at + 1, "conversation_id": conv},
        {"body": {"text": ""}, "sender": B, "deleted": True, "created_at": created_at + 2,
         "message_id": bytes(range(0xE0, 0x100)), "received_at": created_at + 3, "conversation_id": conv},
    ]
    part_plain = cbor({"messages": entries})
    part_ct = ChaCha20Poly1305(part_key).encrypt(bytes(12), part_plain, b"qxp-blob-v0")
    part = {"id": sha256(b"qxp-blob-id-v0" + part_ct), "key": part_key, "url": "https://relay.two.example",
            "size": len(part_plain)}
    v["history"] = {
        "note": "Alice's device 9091..af asks her device a0a1..bf for everything since "
                "created_at; the request event's message_id is d0d1..ef. The part holds "
                "direct_message's photo (blob), moved to her new relay, edited and with "
                "Bob's reaction, and a message Bob deleted.",
        "history_request_body": hx(cbor({"to": asked, "from": asker, "since": created_at})),
        "history_answer_body": hx(cbor({"bytes": len(part_ct) + len(blob_ct), "files": 1,
                                        "request": request_id, "accepted": True})),
        "history_declined_body": hx(cbor({"bytes": 0, "files": 0, "request": request_id, "accepted": False})),
        "part_plaintext": hx(part_plain),
        "part_key": hx(part_key),
        "part_ciphertext": hx(part_ct),
        "history_body": hx(cbor({"parts": [part], "request": request_id})),
    }

    tampered_blob = bytearray(blob_ct)
    tampered_blob[0] ^= 1
    tampered_blob = bytes(tampered_blob)
    try:
        ChaCha20Poly1305(blob_key).decrypt(bytes(12), tampered_blob, b"qxp-blob-v0")
        raise AssertionError("tampered blob opened")
    except InvalidTag:
        pass

    # Inputs that MUST be rejected
    sig_entry = cbor("signature") + cbor(signature)
    dup_b = bytes([0xA4]) + cbor("v") + cbor(0) + cbor("event") + cbor(event_bytes) + sig_entry + sig_entry
    assert event_b == bytes([0xA3]) + dup_b[1:-len(sig_entry)]

    bad_s = bytearray(signature)
    s = int.from_bytes(bad_s[32:], "little") + L_ORDER
    bad_s[32:] = s.to_bytes(32, "little")
    bad_s = bytes(bad_s)
    assert not ed25519_verify(A, bad_s, sig_transcript)
    bad_sig_event = cbor({"v": 0, "event": event_bytes, "signature": bad_s})

    tampered = cbor(dict(event, body={"text": "hello qxq"}))
    assert len(tampered) == len(event_bytes)
    assert not ed25519_verify(A, signature, cbor(["qxp-event-v0", tampered]))
    tampered_event = cbor({"v": 0, "event": tampered, "signature": signature})

    bob_pkt = packets["bob"]
    wrong_info = cbor(["qxp-packet-v0", A])
    try:
        hpke_open(wrong_info, bob["decrypt_key"], bytes.fromhex(bob_pkt["hpke_enc"]),
                  bytes.fromhex(bob_pkt["hpke_sealed"]))
        raise AssertionError("opened with wrong info")
    except AssertionError:
        raise
    except Exception:
        pass

    bad_keys = [
        ("0100000000000000000000000000000000000000000000000000000000000000", "identity point (small order)"),
        ("ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f", "point of order 2 (small order)"),
        ("edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f", "non-canonical: y = 2^255 - 19"),
        ("9599999999999999999999999999999999999999999999999999999999999999", "base point plus a point of order 2 (not of order L)"),
    ]
    for k, _ in bad_keys:
        assert not validate_profile_key(bytes.fromhex(k))
    assert validate_profile_key(A) and validate_profile_key(B)

    wrong_hello = dict(hello, secret=bytes(range(0x80, 0xA0)))

    # Event bodies that break one rule each (§0.2, §3.2, §5.3, §5.4).
    gif = {"id": "qxpTestGif0"}
    contact = {"profile": A, "relay": alice_dest}
    location = {"lat": 141507400, "lon": 179872200}
    up = {"name": "Alice"}
    dup_text = bytes([0xa2]) + cbor("text") + cbor("a") + cbor("text") + cbor("b")
    dup_mailbox = bytes([0xa2]) + cbor("mailbox_id") + cbor(bytes(32)) + cbor("mailbox_id") + cbor(bytes(32))
    bad_bodies = [
        ("text", dup_text, "text key repeated (duplicate key, §0.1)"),
        ("create_mailbox", dup_mailbox, "mailbox_id key repeated (duplicate key, §0.1)"),
        ("text", {"text": "x" * 8193}, "text over 8192 bytes"),
        ("text", {"text": "", "location": dict(location, lat=180000001)}, "lat over 180000000"),
        ("text", {"text": "", "location": dict(location, lon=360000001)}, "lon over 360000000"),
        ("text", {"text": "", "location": dict(location, accuracy=20000001)}, "accuracy over 20000000"),
        ("text", {"text": "", "location": location, "file": photo}, "location with file"),
        ("text", {"text": "", "gif": gif, "file": photo}, "gif with file"),
        ("text", {"text": "", "gif": gif, "location": location}, "gif with location"),
        ("text", {"text": "", "gif": {"id": "qxp-gif"}}, "gif id not alphanumeric"),
        ("text", {"text": "", "gif": {"id": "a" * 65}}, "gif id over 64 characters"),
        ("text", {"text": "", "contact": contact, "gif": gif}, "contact with gif"),
        ("text", {"text": "", "contact": dict(contact, profile=bytes.fromhex(bad_keys[0][0]))},
         "contact with an invalid profile key"),
        ("text", {"text": "", "contact": dict(contact, name="x" * 257)}, "contact name over 256 bytes"),
        ("text", {"text": "", "file": dict(photo, type="x" * 257)}, "file type over 256 bytes"),
        ("text", {"text": "", "file": dict(photo, name="x" * 257)}, "file name over 256 bytes"),
        ("text", {"text": "", "file": dict(photo, size=67108864 - 15)}, "file size over the blob bound"),
        ("text", {"text": "", "file": dict(photo, thumb=b"GIF89a")}, "thumb not JPEG or WebP"),
        ("text", {"text": "", "file": dict(photo, thumb=bytes([0xff, 0xd8, 0xff]) + bytes(16384))}, "thumb over 16384 bytes"),
        ("text", {"text": "", "file": dict(photo, url="http://relay.example")}, "file url not a valid origin"),
        ("edit", {"message": message_id, "text": "x" * 8193}, "text over 8192 bytes"),
        ("reaction", {"message": message_id, "emoji": "x" * 65}, "emoji over 64 bytes"),
        ("profile-update", dict(up, name="x" * 257), "name over 256 bytes"),
        ("profile-update", dict(up, bio="x" * 257), "bio over 256 bytes"),
        ("profile-update", dict(up, avatar=b"GIF89a"), "avatar not JPEG or WebP"),
        ("profile-update", dict(up, avatar=avatar[:3] + bytes(49150)), "avatar over 49152 bytes"),
        ("device-sync", {"records": [{} for _ in range(257)]}, "257 device-sync records"),
        ("history", {"parts": [part] * 257, "request": request_id}, "257 history parts"),
        ("peer-hello", dict(hello, relay=dict(bob_dest, url="https://Relay.example")), "relay url not a valid origin"),
        ("peer-hello", dict(hello, relay=dict(bob_dest, v=1)), "destination v is not 0"),
        ("peer-accept", dict(accept, name="x" * 257), "name over 256 bytes"),
        ("group-state", dict(state1, v=1), "v is not 0"),
        ("group-state", dict(state1, members=state1["members"][::-1]), "members not sorted"),
        ("group-state", dict(state1, members=state1["members"][:1] * 2), "member repeated"),
        ("group-state", dict(state1, owner=B, members=[m for m in state1["members"] if m["profile"] != B]),
         "owner not a member"),
        ("group-state", dict(state1, members=[{"profile": m["profile"], "relay": m["relay"]} for m in state1["members"]]),
         "member relay without send_token"),
        ("group-state", dict(state1, members=[{"profile": m["profile"], "send_token": m["send_token"]} for m in state1["members"]]),
         "member send_token without relay"),
        ("group-state", dict(state0, members=[{"profile": bytes([i]) * 32} for i in range(1, 130)]), "129 members"),
        ("group-state", dict(state1, avatar=dict(group_avatar, url="https://Relay.example")), "avatar url not a valid origin"),
        ("group-state", dict(state1, avatar=dict(group_avatar, size=49153)), "avatar size over 49152 bytes"),
        ("group-join", {"send_token": group_token(bob_root, group_id)}, "send_token without relay"),
    ]

    # Strings that are not the unpadded base64url of 32 bytes (§2).
    good = b64url(alice_mb)
    flipped = good[:-1] + B64URL[B64URL.index(good[-1]) | 1]
    bad_b64 = [
        (good + "=", "padded"),
        (flipped, "non-zero trailing bits"),
        (good[:-1] + "+", "standard alphabet"),
        (good + " ", "trailing whitespace"),
        (b64url(alice_mb[:31]), "31 bytes"),
        (b64url(alice_mb + b"\x00"), "33 bytes"),
    ]
    assert decode32(good) == alice_mb
    for b, _ in bad_b64:
        assert decode32(b) is None, b


    v["must_reject"] = {
        "profile_keys": [{"key": k, "reason": why} for k, why in bad_keys],
        "signed_events": [
            {"signed_event": hx(dup_b), "reason": "signature entry repeated (duplicate key, §0.1)"},
            {"signed_event": hx(bad_sig_event),
             "reason": "signature has the same R and S + L (non-canonical S, §0.3); a lenient verifier accepts it"},
            {"signed_event": hx(tampered_event),
             "reason": "one byte of the body text changed, signature unchanged"},
        ],
        "packet_opens": [
            {"delivery_packet": bob_pkt["delivery_packet"], "decrypt_key": hx(bob["decrypt_key"]),
             "hpke_info": hx(wrong_info), "reason": "info names alice_profile_key, not the recipient's"},
        ],
        "blobs": [
            {"ciphertext": hx(tampered_blob), "blob_key": hx(blob_key), "size": len(blob_plain),
             "reason": "first ciphertext byte flipped: decryption fails"},
            {"ciphertext": hx(blob_ct[:-1]), "blob_key": hx(blob_key), "size": len(blob_plain),
             "reason": "one byte short: length is not size plus 16"},
        ],
        "peer_hellos": [
            {"peer_hello_body": hx(cbor(wrong_hello)),
             "reason": "secret does not match the handshake peer_invite"},
        ],
        "bodies": [{"kind": k, "body": hx(b if isinstance(b, bytes) else cbor(b)), "reason": why} for k, b, why in bad_bodies],
        "base64url": [{"value": b, "reason": why} for b, why in bad_b64],
    }

    sys.stdout.write(json.dumps(v, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
