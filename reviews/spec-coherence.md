# Docs coherence

qxp review prompt — one concern: **every document agrees with every other,
says only what it owns, and is readable by an implementer who is not a
cryptographer: every term is defined before use, every rule is stated once,
and every reference points at something that exists.**

Read first: `AGENTS.md` "Design principle", "Files" and "Writing style";
then the documents in full — `SPEC.md`, `CLIENT-CONVENTIONS.md`,
`ARCHITECTURE.md`, `NATIVE_APP_PLAN.md`, each crate's, `web/`, `assets/` and
`deploy/`'s `README.md`, `.agents/skills/*/SKILL.md`, `reviews/progress.md`
and the other review briefs. This review reads the documents against each
other and against the tree; code is consulted only to decide which side of a
contradiction is right.

Verify with depth — walk each document, do not skim:

- The layering rule (`AGENTS.md`): `SPEC.md` is normative and protocol only
  — bytes, derivation, authorization, status codes. Client behavior, UX,
  schedules, third-party services, picture formats, and implementation hints
  belong in `CLIENT-CONVENTIONS.md` or `ARCHITECTURE.md`, and `SPEC.md` must
  not restate them. Name each paragraph on the wrong side of the line, and
  each rule that lives in two documents.
- Definitions: every term in the SPEC glossary ("Small glossary", "Crypto
  words used here") is used as defined, and every term used is defined before
  its first use (forward references point with `§n.n`). List a term used
  before it is defined, a term with two names (mailbox ID versus `mailbox_id`,
  capability versus token, profile versus identity), and a defined term that
  is never used. The same for terms the other docs use without a home.
- Cross-references: every `§n.n` in every document, code comment and review
  brief points at the section that holds the rule it cites; every file path
  named in a doc or skill exists; every field, kind and endpoint named exists
  in the spec or conventions. Check the SPEC §8 table against
  `test-vectors.json`'s top-level keys and the sections they claim to cover.
- One home per rule: a bound, a status code, a field list, or an ordering
  rule stated in two places is a finding when the copies differ, and a
  candidate for a pointer when they agree. The SPEC §0.2 bounds table against
  every per-section limit; the §5.4 kind table against §5.1–§5.3 and §4; the
  conventions' optional keys and bounds against every client doc.
- Normative vs non-normative: `CLIENT-CONVENTIONS.md`, `ARCHITECTURE.md`,
  `NATIVE_APP_PLAN.md` and the READMEs must not restate a normative rule
  differently, claim a protocol requirement the SPEC does not state, name a
  removed field or section, or describe as future work what already exists.
- Completeness for an implementer: for each request in §2 and each event in
  §5.4, could a second implementation be written from the SPEC alone — body
  shape, field optionality, error statuses, idempotency, what to do with an
  unknown field or kind? Name each gap and the choice two implementers could
  make differently.
- Overview against detail: "Life of a profile", "Where state lives",
  "Security in brief" and "What qxp does not do" must match the SPEC's
  detailed sections and §7. A promise in the overview that no section
  delivers is a finding.
- Testability: every MUST and MUST NOT names an observable outcome (a status
  code, a rejected input, a stored value). A MUST nobody could test, or a
  SHOULD that interop actually depends on, is a finding.
- Design principle: a rule that engineers away a transient, self-healing
  difference (an ordering guarantee, an extra ack, a sync step for state
  that could be derived) is a finding against the docs; cite the principle.
- Skills and review briefs: `next-review`'s contract matches `progress.md`
  and the briefs' shape; a brief's "Read first" names existing files and
  sections, its scope matches the code it names, and a rule that moved from
  the SPEC to the conventions is referenced where it now lives.
- Style: plain words, short sentences, rationale as one short clause. Flag a
  paragraph an implementer must read twice, a rationale that runs a
  paragraph, and jargon a non-cryptographer cannot look up in the glossary.

Per finding, also: the document and line, the rule or term involved, and
what an implementer would get wrong.

Out of scope: whether the code follows the SPEC (see `spec-conformance.md`),
byte encoding and vectors (see `encoding-and-vectors.md`), and the soundness
of the cryptography (see `keys-and-crypto.md`).
