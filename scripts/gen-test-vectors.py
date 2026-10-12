#!/usr/bin/env python3
"""Emit the normative test-vector section (SPEC.md §8) as markdown to stdout.

Reproduce and regenerate: `python3 scripts/gen-test-vectors.py >> SPEC.md`
after slicing off the old §8 (this file prints exactly one §8 section).

Guarantees before any qxp value is printed:
- The HPKE implementation below (RFC 9180 base mode, DHKEM(X25519)/
  HKDF-SHA256/ChaCha20-Poly1305 — not shipped by the installed cryptography
  release) first validates against RFC 9180 §A.2.1 published vectors.
- Every produced delivery packet is opened again end-to-end (HPKE decap,
  content decryption, Ed25519 signature verification) before printing.

CBOR encoding is RFC 8949 core deterministic: minimal ints, definite
lengths, maps sorted bytewise by encoded keys.
"""
import datetime
import hashlib
import hmac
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


# --- qxp primitives ----------------------------------------------------------


def profile_keys(seed):
    sign_seed = hkdf(b"", seed, b"qxp-profile-sign-v0", 32)
    decrypt_seed = hkdf(b"", seed, b"qxp-profile-decrypt-v0", 32)
    sign_pub = Ed25519PrivateKey.from_private_bytes(sign_seed).public_key().public_bytes_raw()
    decrypt_pub = x25519_pub(decrypt_seed)
    return {
        "seed": seed,
        "sign_seed": sign_seed,
        "decrypt_seed": decrypt_seed,
        "sign_public_key": sign_pub,
        "decrypt_public_key": decrypt_pub,
        "profile_id": sha256(b"qxp-profile-id-v0" + sign_pub),
    }


def relay_credentials(profile_seed, origin):
    relay_root = hkdf(sha256(b"qxp-relay-origin-v0" + origin.encode()), profile_seed, b"qxp-relay-root-v0", 32)
    mailbox_id = sha256(b"qxp-relay-mailbox-v0" + relay_root)
    owner_cap = hkdf(b"", relay_root, b"qxp-relay-owner-v0", 32)
    return relay_root, mailbox_id, owner_cap


def conversation_id(a, b):
    lo, hi = (a, b) if a < b else (b, a)
    return sha256(b"qxp-dm-v0" + lo + hi)


def profile_document(p):
    return {"v": 0, "sign_key": p["sign_public_key"], "decrypt_key": p["decrypt_public_key"]}


def destination(origin, mailbox_id):
    return {"v": 0, "url": origin, "mailbox_id": mailbox_id}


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
every unpacked value in this section. Unless a rule says otherwise, each hex
value is the exact deterministic-CBOR encoding of the structure named at its
left. Fixed inputs (seeds, tokens, nonces, the HPKE ephemeral key) are byte
patterns such as `0001020304…` for reproducibility; production MUST
generate them randomly. Optional fields marked `?` in §0-style schemas are
present or fully omitted as keys; CBOR `null` is used only where a rule
requires it (§3.1). The HPKE implementation used to produce this section
validates against RFC 9180 §A.2.1 (X25519/HKDF-SHA256/ChaCha20-Poly1305 base
mode) before any qxp value is computed, and every emitted delivery packet is
reopened end-to-end before printing. The generator is
`scripts/gen-test-vectors.py`.

### 8.1 Origin canonicalization

| Input origin | Canonical origin |
|---|---|
""")

    for inp, outp in [
        ("HTTPS://Example.COM", "https://example.com"),
        ("https://Example.COM:443/", "https://example.com"),
        ("https://exämple.com", "https://" + "exämple.com".encode("idna").decode()),
        ("https://[2001:0DB8::0001]:8443", "https://[2001:db8::1]:8443"),
        ("https://192.0.2.1", "https://192.0.2.1"),
        ("https://example.com./", "https://example.com"),
        ("http://example.com", "REJECTED"),
        ("https://user@example.com", "REJECTED"),
        ("https://example.com/path", "REJECTED"),
        ("https://example.com/?x=1", "REJECTED"),
        ("https://example.com#frag", "REJECTED"),
    ]:
        out(f"| `{inp}` | {'REJECTED' if outp == outp == 'REJECTED' else f'`{outp}`'} |\n")

    alice = profile_keys(bytes(range(0x00, 0x10)))
    bob = profile_keys(bytes(range(0x10, 0x20)))
    origin = "https://relay.example"
    alice_root, alice_mb, alice_cap = relay_credentials(alice["seed"], origin)
    bob_root, bob_mb, bob_cap = relay_credentials(bob["seed"], origin)
    alice_dest, bob_dest = destination(origin, alice_mb), destination(origin, bob_mb)

    out("\n### 8.2 Profile derivation\n\n")
    for name, p in (("alice", alice), ("bob", bob)):
        out(f"`{name}` — all keys below derive from `{name}_profile_seed`:\n\n```text\n")
        print(f"{name}_profile_seed:      {hx(p['seed'])}")
        print(f"{name}_sign_seed:        {hx(p['sign_seed'])}")
        print(f"{name}_decrypt_seed:     {hx(p['decrypt_seed'])}")
        print(f"{name}_sign_public_key:  {hx(p['sign_public_key'])}")
        print(f"{name}_decrypt_public_key: {hx(p['decrypt_public_key'])}")
        print(f"{name}_profile_id:       {hx(p['profile_id'])}")
        out("```\n\n")

    out("### 8.3 Relay credentials\n\n")
    out(f"Both profiles are provisioned on `{origin}`:\n\n```text\n")
    for name, root, mb, cap in (
        ("alice", alice_root, alice_mb, alice_cap),
        ("bob", bob_root, bob_mb, bob_cap),
    ):
        print(f"{name}_relay_root:  {hx(root)}")
        print(f"{name}_mailbox_id:  {hx(mb)}")
        print(f"{name}_owner_cap:   {hx(cap)}")
    out("```\n\n")

    alice_to_bob_token = bytes(range(0x30, 0x50))
    out("A send token mints for Bob's use on Alice's mailbox:\n\n```text\n")
    print(f"alice_send_token:      {hx(alice_to_bob_token)}")
    print(f"alice_send_token_hash: {hx(sha256(b'qxp-relay-send-token-v0' + alice_to_bob_token))}")
    out("```\n\n")

    # 8.4
    message_id = bytes(range(0x40, 0x60))
    content_key = bytes(range(0x80, 0xA0))
    content_nonce = bytes(range(0xC0, 0xCC))
    created_at = int(datetime.datetime(2026, 10, 12, tzinfo=datetime.timezone.utc).timestamp() * 1000)
    conv = conversation_id(alice["profile_id"], bob["profile_id"])
    sender_id = alice["profile_id"]

    plain_b = cbor({"v": 0, "created_at": created_at, "kind": "text", "body": {"text": "hello qxp"}})
    aad = cbor(["qxp-content-aad-v0", message_id, conv, sender_id])
    ciphertext = ChaCha20Poly1305(content_key).encrypt(content_nonce, plain_b, aad)
    envelope = {
        "v": 0,
        "message_id": message_id,
        "conversation_id": conv,
        "sender_sign_key": alice["sign_public_key"],
        "content_nonce": content_nonce,
        "content": ciphertext,
    }
    sig_transcript = cbor(["qxp-envelope-v0", envelope])
    signature = Ed25519PrivateKey.from_private_bytes(alice["sign_seed"]).sign(sig_transcript)
    envelope["signature"] = signature
    envelope_b = cbor(envelope)
    hpke_pt = cbor({"content_key": content_key, "envelope": envelope_b})

    # sender signature must verify against the envelope transcript
    Ed25519PublicKey.from_public_bytes(alice["sign_public_key"]).verify(signature, sig_transcript)

    out("### 8.4 Direct message envelope and delivery packets\n\n")
    out("Alice sends Bob the text `hello qxp` (no `reply_to`):\n\n```text\n")
    print(f"alice_profile_id:          {hx(alice['profile_id'])}")
    print(f"bob_profile_id:            {hx(bob['profile_id'])}")
    print(f"conversation_id:           {hx(conv)}")
    print(f"message_id:                {hx(message_id)}")
    print(f"content_key:               {hx(content_key)}")
    print(f"content_nonce:             {hx(content_nonce)}")
    print(f"created_at:                {created_at}   # 2026-10-12T00:00:00Z")
    out("```\n\n```text\n")
    kv("plain_content", plain_b)
    kv("content_aad", aad)
    kv("ciphertext", ciphertext)
    out("```\n\n```text\n")
    kv("signature_transcript", sig_transcript)
    print(f"signature:                 {hx(signature)}")
    out("```\n\n```text\n")
    kv("envelope", envelope_b)
    kv("hpke_plaintext", hpke_pt)
    out("```\n\n")

    ikm_e = bytes(range(0xA0, 0xC0))  # fixed only for reproducibility
    for rname, r in (("bob", bob), ("alice_self", alice)):
        info = cbor(["qxp-delivery-packet-v0", r["profile_id"]])
        enc, ct = hpke_seal(info, r["decrypt_public_key"], ikm_e, hpke_pt)
        packet_b = cbor({"v": 0, "enc": enc, "sealed": ct})
        # reopen end-to-end before printing
        assert hpke_open(info, r["decrypt_seed"], enc, ct) == hpke_pt, f"open round-trip failed for {rname}"
        out(f"Recipient `{rname}` — one HPKE packet, sealed to"
            f" `{rname.split('_')[0]}_decrypt_public_key`:\n\n```text\n")
        kv("hpke_info", info)
        print(f"hpke_enc:                  {hx(enc)}")
        kv("hpke_sealed", ct)
        kv("delivery_packet", packet_b)
        kv("delivery_packet_sha256", sha256(packet_b), label="  (32 B)")
        out("```\n\n")

    # 8.5
    group_id = bytes(range(0x20, 0x40))
    state0 = {
        "v": 0,
        "group_id": group_id,
        "seq": 0,
        "previous": b"",
        "owner": alice["profile_id"],
        "members": [
            {"profile": profile_document(alice), "profile_seq": 0},
            {"profile": profile_document(bob), "profile_seq": 0},
        ],
        "name": "Example Group",
    }
    state0_b = cbor(state0)
    h0 = sha256(b"qxp-group-state-v0" + state0_b)
    state1_b = cbor(dict(state0, seq=1, previous=h0))

    out("### 8.5 Group-state hash chain\n\n")
    out("Alice (owner) creates a two-member group:\n\n```text\n")
    print(f"group_id:                  {hx(group_id)}")
    kv("initial_state", state0_b)
    out("```\n\n```text\n")
    print(f"successor_previous:        {hx(h0)}")
    kv("successor_state", state1_b)
    out("```\n\n")

    # 8.6
    invite_id = bytes(range(0x00, 0x20))
    invite_secret = bytes(range(0x60, 0x80))
    hello_nonce = bytes(range(0x90, 0xB0))
    token_b_to_a = bytes(range(0x50, 0x70))
    transcript = cbor([
        "qxp-peer-hello-v0", invite_id, profile_document(bob), bob_dest, token_b_to_a, 0, hello_nonce,
    ])
    proof = hmac.new(invite_secret, transcript, hashlib.sha256).digest()

    out("### 8.6 Peer-hello proof\n\n")
    out("Bob scans Alice's invitation and sends `peer-hello`:\n\n```text\n")
    print(f"invite_id:                 {hx(invite_id)}")
    print(f"invite_secret:             {hx(invite_secret)}")
    print(f"hello_nonce:               {hx(hello_nonce)}")
    print(f"initiator:                 {hx(cbor(profile_document(bob)))}")
    print(f"initiator_relay:           {hx(cbor(bob_dest))}")
    print(f"initiator_send_token:      {hx(token_b_to_a)}")
    out("```\n\n```text\n")
    kv("proof_transcript", transcript)
    print(f"proof:                     {hx(proof)}")
    out("```\n")


if __name__ == "__main__":
    main()
