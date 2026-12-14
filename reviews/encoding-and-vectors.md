# Encoding and test vectors

qxp review prompt — one concern: **every byte on the wire has exactly one
valid encoding, every implementation rejects everything else, and
`test-vectors.json` pins each rule so a second implementation cannot drift.**

Read first: `AGENTS.md` "Files" (vectors are generated, never hand-edited)
and "cheap interop pins"; `SPEC.md` §0 (Conventions: §0.1 encoding, §0.2
bounds, §0.3 keys, §0.5 vectors), §8, and the body definitions in §2–§6.
Then `scripts/gen-test-vectors.py`, `crates/qxp-protocol/src/{cbor,b64,
origin,types}.rs`, `crates/qxp-protocol/tests/vectors.rs`, and the
`body`/`auth`/`mailbox`/`read_params` helpers in
`crates/qxp-relay/src/lib.rs`.

Verify with depth — enumerate, then probe:

- Deterministic CBOR: shortest heads, definite lengths, key order (shorter
  keys first, then bytewise), no duplicate keys, absent optionals omitted
  (never `null`), no floats, no tags, no indefinite lengths. Check
  `cbor::is_deterministic` and `from_slice` reject each violation, and that
  every struct in `types.rs` declares its fields in that order. A struct
  out of order is a critical finding (it signs and hashes different bytes).
- Unknown fields and kinds: what each object does with an unknown map key
  and with an unknown `kind`, versus what §0.1 and §5.4 say. Two
  implementations must agree on accept-or-reject.
- base64url: unpadded, strict (no padding, no whitespace, zero trailing
  bits) in `b64.rs`, and the same rules in the web client wherever it
  decodes (`engine.js` `fromB64url`) and the generator.
- Origins: `origin.rs` against §2.1 — exact spelling, port rules, label
  rules, length bound. Probe uppercase hosts, trailing dots, default ports,
  IDNs, IP literals, `localhost`, userinfo, paths and queries.
- Bounds: each §0.2 limit is enforced before parsing, decrypting or
  allocating, at the right layer (relay `body`, `DefaultBodyLimit`, core
  receive path, web upload). List every limit with its enforcement site; a
  limit enforced after the allocation it guards is a finding. Count limits
  (128 members, 256 items, 3 requests, 256 records) too.
- Status codes: every status the relay can return per endpoint against §2;
  every status the core's `Outcome::from_status` interprets. A status the
  spec names that the code never sends, or the reverse, is a finding.
- Vector coverage: for every encoding rule, bound, and `must_reject` class
  in the spec, name the vector that pins it, or report it missing. Each
  §5.4 kind and each §2 request body needs at least one positive vector.
  Check `vectors.rs` consumes every top-level key and every `must_reject`
  entry, and that the web client is tested against the same vectors where
  it encodes anything itself.
- Generator integrity: the generator's self-checks (RFC 9180 §A.2.1,
  conversion check, reopen/verify, reject checks) run on every invocation
  and fail loudly. Check the regeneration is byte-identical:
  `!python3 -I scripts/gen-test-vectors.py | diff - test-vectors.json`.

For each finding give the rule (`SPEC.md` §, line), the code site, the
input that two implementations would treat differently, and whether a vector
would have caught it.

Out of scope: key derivation and AEAD/HPKE soundness (see
`keys-and-crypto.md`), whether request handlers follow the spec beyond
encoding (see `relay.md`, `spec-conformance.md`).
