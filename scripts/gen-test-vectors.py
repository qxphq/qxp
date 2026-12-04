#!/usr/bin/env python3
"""Emit the normative test-vector section (SPEC.md §8) as markdown to stdout.

Regenerate by replacing everything from `## 8. Test vectors` to the end of
SPEC.md with this script's output (see AGENTS.md). Requires the
`cryptography` package.

Guarantees before any qxp value is printed:
- The HPKE implementation below (RFC 9180 base mode, DHKEM(X25519)/
  HKDF-SHA256/ChaCha20-Poly1305 — not shipped by the installed cryptography
  release) first validates against RFC 9180 §A.2.1 published vectors.
- The Ed25519 -> X25519 public-key conversion matches the X25519 public key
  of the converted private key.
- Every produced delivery packet is opened again end-to-end before printing,
  and every signature is verified.

CBOR encoding is RFC 8949 core deterministic: minimal ints, definite
lengths, maps sorted bytewise by encoded keys.
"""
import datetime
import hashlib
import hmac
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
from cryptography.exceptions import InvalidSignature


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
        return _head(3, len(o)) + o.encode("utf-8")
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


def valid_profile_key(b):
    """§0.3: canonical encoding of a point of prime order L."""
    pt = ed_decode(b)
    if pt is None or pt == (0, 1):
        return False
    return ed_mul(L_ORDER, pt) == (0, 1)


def ed_to_x25519_public(b):
    assert valid_profile_key(b)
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
    encrypt_key = ed_to_x25519_public(profile_key)
    # the converted public key must match the converted private key
    assert x25519_pub(decrypt_key) == encrypt_key, "Ed25519 -> X25519 conversion mismatch"
    return {
        "seed": seed,
        "sign_seed": sign_seed,
        "profile_key": profile_key,
        "decrypt_key": decrypt_key,
        "encrypt_key": encrypt_key,
    }


def cap_hash(cap):
    return sha256(b"qxp-relay-cap-v0" + cap)


def relay_credentials(profile_seed, origin):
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


def conversation_id(a, b):
    lo, hi = (a, b) if a < b else (b, a)
    return sha256(b"qxp-dm-v0" + lo + hi)


def destination(origin, mailbox_id):
    return {"v": 0, "url": origin, "mailbox_id": mailbox_id}


LABEL = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
ORIGIN_RE = re.compile(rf"https://({LABEL}(?:\.{LABEL})*)(?::([1-9][0-9]{{0,4}}))?")


def valid_origin(s):
    """§2.1: exact spelling only, no normalization."""
    m = ORIGIN_RE.fullmatch(s)
    if not m or len(m.group(1)) > 253 or len(s.encode()) > 512:
        return False
    return m.group(2) is None or (int(m.group(2)) <= 65535 and int(m.group(2)) != 443)


# --- markdown emission -------------------------------------------------------


def hx(b):
    return b.hex()


def kv(name, b, label=None):
    n = f" ({len(b)} B)" if label is None else label
    print(f"{name}{n}: {hx(b)}")


def main():
    check_hpke()
    out = sys.stdout.write

    out("""## 8. Test vectors

These vectors are normative: a compliant v0 implementation MUST reproduce
every value in §8.1–§8.8 and MUST reject every input in §8.9. Unless a rule
says otherwise, each hex value is the exact deterministic-CBOR encoding of the
structure named at its left. Fixed inputs (seeds, secrets, IDs, the HPKE
ephemeral key) are byte patterns such as `0001020304…` for reproducibility;
production MUST generate them randomly. Optional keys marked `?` are either
present or absent, never `null`. The HPKE implementation used to produce this
section validates against RFC 9180 §A.2.1 (X25519/HKDF-SHA256/ChaCha20-Poly1305
base mode) before any qxp value is computed, the Ed25519-to-X25519 conversion
is checked against the converted private key, and every emitted delivery
packet is reopened end-to-end before printing. The generator is
`scripts/gen-test-vectors.py`.

### 8.1 Relay origins

| Origin | Valid |
|---|---|
""")

    for o in [
        "https://relay.example",
        "https://relay.example:8443",
        "https://xn--exmple-cua.com",
        "https://192.0.2.1",
        "https://a-b.c0.example",
        "https://Relay.example",
        "https://relay.example/",
        "http://relay.example",
        "https://relay.example:443",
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
    ]:
        out(f"| `{o}` | {'yes' if valid_origin(o) else 'REJECTED'} |\n")

    alice = profile_keys(bytes(range(0x00, 0x10)))
    bob = profile_keys(bytes(range(0x10, 0x20)))
    A, B = alice["profile_key"], bob["profile_key"]
    origin = "https://relay.example"
    assert valid_origin(origin)
    alice_root, alice_mb, alice_cap = relay_credentials(alice["seed"], origin)
    bob_root, bob_mb, bob_cap = relay_credentials(bob["seed"], origin)
    alice_dest, bob_dest = destination(origin, alice_mb), destination(origin, bob_mb)

    out("\n### 8.2 Profile keys\n\n")
    for name, p in (("alice", alice), ("bob", bob)):
        out(f"`{name}` — all values below derive from `{name}_profile_seed`:\n\n```text\n")
        print(f"{name}_profile_seed:  {hx(p['seed'])}")
        print(f"{name}_sign_seed:     {hx(p['sign_seed'])}")
        print(f"{name}_profile_key:   {hx(p['profile_key'])}")
        print(f"{name}_encrypt_key:   {hx(p['encrypt_key'])}")
        print(f"{name}_decrypt_key:   {hx(p['decrypt_key'])}")
        out("```\n\n")

    out("### 8.3 Relay credentials and send tokens\n\n")
    out(f"Both profiles are provisioned on `{origin}`:\n\n```text\n")
    for name, root, mb, cap in (
        ("alice", alice_root, alice_mb, alice_cap),
        ("bob", bob_root, bob_mb, bob_cap),
    ):
        print(f"{name}_relay_root:     {hx(root)}")
        print(f"{name}_mailbox_id:     {hx(mb)}")
        print(f"{name}_owner_cap:      {hx(cap)}")
        print(f"{name}_owner_cap_hash: {hx(cap_hash(cap))}")
    out("```\n\n")
    out("Alice's mailbox-creation request body:\n\n```text\n")
    kv("create_mailbox_body", cbor({"mailbox_id": alice_mb, "owner_cap_hash": cap_hash(alice_cap)}))
    out("```\n\n")

    group_id = bytes(range(0x20, 0x40))
    alice_to_bob_token = peer_token(alice_root, B)
    bob_to_alice_token = peer_token(bob_root, A)
    out("Derived send tokens (§2.2). `group_id` is the §8.5 group:\n\n```text\n")
    print(f"group_id:                      {hx(group_id)}")
    print(f"alice_peer_token_for_bob:      {hx(alice_to_bob_token)}")
    print(f"alice_peer_token_for_bob_hash: {hx(cap_hash(alice_to_bob_token))}")
    print(f"bob_peer_token_for_alice:      {hx(bob_to_alice_token)}")
    print(f"alice_group_token:             {hx(group_token(alice_root, group_id))}")
    print(f"bob_group_token:               {hx(group_token(bob_root, group_id))}")
    print(f"alice_self_token:              {hx(self_token(alice_root))}")
    kv("register_send_token_body", cbor({"send_token": alice_to_bob_token}))
    out("```\n\n")

    # 8.4
    message_id = bytes(range(0x40, 0x60))
    created_at = int(datetime.datetime(2026, 10, 12, tzinfo=datetime.timezone.utc).timestamp() * 1000)
    conv = conversation_id(A, B)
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

    out("### 8.4 Direct message event and delivery packets\n\n")
    out("Alice sends Bob the text `hello qxp` (no `reply_to`):\n\n```text\n")
    print(f"conversation_id:           {hx(conv)}")
    print(f"message_id:                {hx(message_id)}")
    print(f"created_at:                {created_at}   # 2026-10-12T00:00:00Z")
    kv("event_bytes", event_bytes)
    kv("signature_transcript", sig_transcript)
    print(f"signature:                 {hx(signature)}")
    kv("signed_event", event_b)
    out("```\n\n")

    ikm_e = bytes(range(0xA0, 0xC0))  # fixed only for reproducibility
    for rname, r in (("bob", bob), ("alice_self", alice)):
        info = cbor(["qxp-packet-v0", r["profile_key"]])
        enc, ct = hpke_seal(info, r["encrypt_key"], ikm_e, event_b)
        packet_b = cbor({"v": 0, "enc": enc, "sealed": ct})
        assert hpke_open(info, r["decrypt_key"], enc, ct) == event_b, f"open round-trip failed for {rname}"
        out(f"Recipient `{rname}` — sealed to `{rname.split('_')[0]}_encrypt_key`:\n\n```text\n")
        kv("hpke_info", info)
        print(f"hpke_enc:                  {hx(enc)}")
        kv("hpke_sealed", ct)
        kv("delivery_packet", packet_b)
        kv("delivery_packet_sha256", sha256(packet_b), label="  (32 B)")
        out("```\n\n")

    # 8.5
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
    first, second = members[0][0], members[1][0]
    out("### 8.5 Group state and join\n\n")
    out("Alice (owner) creates a two-member group. Members are sorted by profile key,\n"
        f"so `{'bob' if first is bob else 'alice'}` (`{first['profile_key'][:2].hex()}…`) precedes"
        f" `{'bob' if second is bob else 'alice'}` (`{second['profile_key'][:2].hex()}…`)."
        " The first state has no tokens yet:\n\n```text\n")
    kv("initial_state", cbor(state0))
    out("```\n\n")
    out("Bob sends Alice `group-join`; Alice fills in both entries and publishes a\nnew state:\n\n```text\n")
    kv("bob_group_join_body", cbor(join))
    kv("successor_state", cbor(state1))
    out("```\n\n")

    # 8.6
    secret = bytes(range(0x60, 0x80))
    invite_token = bytes(range(0x00, 0x20))
    invite = {
        "v": 0, "type": "peer-invite", "secret": secret, "profile": A,
        "relay": alice_dest, "send_token": invite_token, "name": "Alice",
    }
    hello = {"secret": secret, "relay": bob_dest, "send_token": bob_to_alice_token, "name": "Bob"}
    accept = {"send_token": alice_to_bob_token}
    out("### 8.6 Peer handshake\n\n")
    out("Alice shows an invitation; Bob scans it and sends `peer-hello`; Alice\nanswers with `peer-accept`:\n\n```text\n")
    kv("peer_invite", cbor(invite))
    kv("peer_hello_body", cbor(hello))
    kv("peer_accept_body", cbor(accept))
    out("```\n\n")

    # 8.7
    update = {"relay": alice_dest, "send_token": alice_to_bob_token, "name": "Alice"}
    out("### 8.7 Profile update\n\n")
    out("Alice tells Bob her name:\n\n```text\n")
    kv("profile_update_body", cbor(update))
    out("```\n\n")

    # 8.8
    out("### 8.8 Self conversation\n\n```text\n")
    print(f"alice_self_conversation_id: {hx(sha256(b'qxp-self-v0' + A))}")
    out("```\n\n")

    # 8.9
    out("### 8.9 Inputs that MUST be rejected\n\n")
    # Signed event map with its "signature" entry repeated (§0.1 duplicate key).
    sig_entry = cbor("signature") + cbor(signature)
    dup_b = bytes([0xA4]) + cbor("v") + cbor(0) + cbor("event") + cbor(event_bytes) + sig_entry + sig_entry
    assert event_b == bytes([0xA3]) + dup_b[1:-len(sig_entry)]
    out("- The §8.4 signed event with its `signature` entry repeated (duplicate\n"
        "  key, §0.1):\n\n```text\n")
    kv("duplicate_key_signed_event", dup_b)
    out("```\n")

    bad_s = bytearray(signature)
    s = int.from_bytes(bad_s[32:], "little") + L_ORDER
    bad_s[32:] = s.to_bytes(32, "little")
    bad_s = bytes(bad_s)
    assert not ed25519_verify(A, bad_s, sig_transcript)
    bad_keys = [
        ("0100000000000000000000000000000000000000000000000000000000000000", "identity point (small order)"),
        ("ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f", "point of order 2 (small order)"),
        ("edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f", "non-canonical: y = 2^255 − 19"),
        ("9599999999999999999999999999999999999999999999999999999999999999", "base point plus a point of order 2 (not of order L)"),
    ]
    for k, _ in bad_keys:
        assert not valid_profile_key(bytes.fromhex(k))
    assert valid_profile_key(A) and valid_profile_key(B)

    out("\n- The §8.4 signed event with `signature` replaced by the same `R` and `S + L`\n"
        "  (non-canonical `S`; a lenient verifier accepts it):\n\n```text\n")
    print(f"non_canonical_signature:   {hx(bad_s)}")
    out("```\n\n")
    out("- These profile keys:\n\n| Key | Reason |\n|---|---|\n")
    for k, why in bad_keys:
        out(f"| `{k}` | {why} |\n")
    out("\n- The §8.4 signed event with any byte of `event` changed and `signature`\n"
        "  unchanged.\n"
        "- The §8.4 Bob delivery packet opened with the HPKE info naming\n"
        "  `alice_profile_key`.\n"
        "- The §8.6 `peer-hello` with a different `secret`.\n")


if __name__ == "__main__":
    main()
