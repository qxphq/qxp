# Keys and crypto

qxp review prompt — one concern: **every key is derived, used and checked
exactly as `SPEC.md` says, with one purpose per derivation, no reused nonce,
and no input that can make a check pass by accident.**

Read first: `SPEC.md` "Security in brief", "Crypto words used here", "What
qxp does not do", §0.3, §1.1, §2.1–§2.2, §2.4, §3.1, §4, and §7. Then
`crates/qxp-protocol/src/{keys,relay,packet,blob,event,lib}.rs`, the key
paths in `scripts/gen-test-vectors.py`, and where the core and the adapters
take randomness (`crates/qxp-wasm/src/lib.rs` `random`,
`crates/qxp-cli/src/main.rs` `random_seed`, every `Env` construction).

Verify with depth — follow every key from seed to use:

- Derivation map: list each key and secret derived from the seed or a
  shared secret (profile key, encryption key, relay credentials, send
  tokens, invitation capability, self token, group token, blob key). For
  each, the KDF, its salt/info/label, and its single use. Two derivations
  that can produce the same bytes for different purposes, or a label that
  is a prefix of another, are findings.
- One key for signing and encryption (§7): the Ed25519-to-X25519 conversion
  in `keys.rs` (`encrypt_key`, `ProfileKeys::from_seed`); check small-order
  and non-canonical points are rejected by `validate_profile_key` before any
  conversion, and that signing and HPKE transcripts are domain-separated
  (`signature_transcript`, `packet::info`).
- Signatures: `event::sign`/`verify` and `keys::verify` — strict
  verification (no malleable `s`, no small-order `R` or `A`), the transcript
  covers every field the receiver relies on, and the verified sender is the
  one authorization uses afterwards.
- HPKE (§4): base mode, suite, `info` binding the recipient, the `OneShot`
  ephemeral-key RNG used once; a packet sealed for one recipient must fail
  for another (`must_reject` has the wrong-info case — check it reaches the
  code path production uses).
- Blobs (§2.4): `blob::seal`/`open` — key and nonce handling for a blob up
  to 64 MiB, `blob_id` binding the ciphertext, the declared `size` checked
  before trusting the plaintext, truncation and tampering rejected.
- Capabilities: `cap_hash`, `ct_eq` used for every secret comparison
  (relay included), and no capability kept in plain text where a hash would
  do. Leaks through logs, URLs and the UI are `trust-and-secrets.md`.
- Randomness: every random input the protocol needs comes from the
  platform CSPRNG via the adapter; none is reused across calls; none is
  derived from time. Check the web `crypto.getRandomValues` path and the
  service worker if it decrypts.
- Recovery phrase: `recovery_phrase`/`parse_recovery_phrase` round-trip,
  checksum or typo handling, and that a mistyped phrase cannot recover a
  different valid profile silently.
- Dependencies: the crypto crates, versions, and features in `Cargo.toml`;
  a crate doing crypto by hand where a reviewed one exists is a finding.

Per finding, also: the key or primitive, the property it breaks
(confidentiality, authenticity, domain separation, nonce uniqueness), and a
concrete attack: who can do what with which input.

Out of scope: the properties §7 and "What qxp does not do" deliberately give
up (forward secrecy, post-compromise security, deniability); byte encoding
(see `encoding-and-vectors.md`); secret storage on the device (see
`trust-and-secrets.md`).
