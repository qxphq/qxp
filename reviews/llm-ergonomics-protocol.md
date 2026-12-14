# LLM ergonomics — qxp-protocol

qxp review prompt — one concern: **an agent can find where each `SPEC.md`
rule lives in `qxp-protocol`, trust that the code says what it does, and
change one primitive without breaking another.**

Read first: `crates/qxp-protocol/README.md`, `Cargo.toml`, every file
in `crates/qxp-protocol/src/` (`lib`, `b64`, `blob`, `cbor`, `event`, `keys`,
`origin`, `packet`, `relay`, `types`), `tests/vectors.rs`, `ARCHITECTURE.md`
"Crate boundaries", and `scripts/gen-test-vectors.py`.

Verify with depth:

- Spec map: every module header cites the `§` it implements, and every
  primitive the `ARCHITECTURE.md` list assigns to this crate (deterministic
  CBOR, duplicate-key rejection, bounds, key derivation and conversion, key
  and origin validation, relay identifiers, send tokens, capability hashes,
  signing, HPKE, blob encryption) has an obvious home. Name a rule an agent
  would look for in the wrong file.
- Field order: `types.rs` and `cbor.rs` warn that struct field order is
  the encoding; check every struct that is encoded carries that warning or
  sits under it, and that a test or vector would catch a reorder.
- Bounds: the §0.2 limits live as named constants in one place (`bounds`?),
  each cited by `§`, and no literal copy exists elsewhere in the crate.
- Errors: the `Error` enum's variants map to spec outcomes; a variant name
  that hides which check failed, or one used for two meanings, is a finding.
- Public API: every `pub` item is used by another crate or a test, has a
  doc comment where its contract is not obvious from the name, and names
  match the spec glossary (`ProfileKey`, `Capability`, `Destination`,
  `SignedEvent`, `BlobId`).
- Generator parity: the generator and the crate use the same names for the
  same values, so a reader can match a vector to the function that makes
  it.

Out of scope: protocol correctness (see `encoding-and-vectors.md`,
`keys-and-crypto.md`) and repository-level docs (see
`llm-ergonomics-repo.md`).
