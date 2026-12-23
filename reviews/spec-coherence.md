# Spec coherence

qxp review prompt — one concern: **`SPEC.md` is complete, consistent with
itself, and readable by an implementer who is not a cryptographer: every term
is defined before use, every rule is stated once, and every MUST can be
tested.**

Read first: `AGENTS.md` "Design principle" and "Writing style"; then
`SPEC.md` in full, and `ARCHITECTURE.md` (non-normative; it must not
contradict the spec). This
review reads the documents against each other; code is consulted only to
decide which side of a contradiction is right.

Verify with depth — walk the spec in order, do not skim:

- Definitions: every term in the glossary ("Small glossary", "Crypto words
  used here") is used as defined, and every term used is defined before its
  first use (forward references point with `§n.n`). List a term used before
  it is defined, a term with two names (mailbox ID versus `mailbox_id`,
  capability versus token, profile versus identity), and a defined term that
  is never used.
- Cross-references: every `§n.n` points at the section that holds the rule
  it cites. Check the §8 table against `test-vectors.json`'s top-level keys
  and the sections they claim to cover.
- One home per rule: a bound, a status code, a field list, or an ordering
  rule stated in two places is a finding when the copies differ, and a
  candidate for a pointer when they agree. The §0.2 bounds table against
  every per-section limit; the §5.4 kind table against §5.1–§5.3 and §4.
- Testability: every MUST and MUST NOT names an observable outcome (a status
  code, a rejected input, a stored value). A MUST nobody could test, or a
  SHOULD that interop actually depends on, is a finding.
- Completeness for an implementer: for each request in §2 and each event in
  §5.4, could a second implementation be written from the text alone — body
  shape, field optionality, error statuses, idempotency, what to do with an
  unknown field or kind? Name each gap and the choice two implementers could
  make differently.
- Overview against detail: "Life of a profile", "Where state lives",
  "Security in brief" and "What qxp does not do" must match the detailed
  sections and §7. A promise in the overview that no section delivers is a
  finding.
- Design principle: a rule that engineers away a transient, self-healing
  difference (an ordering guarantee, an extra ack, a sync step for state
  that could be derived) is a finding against the spec; cite the principle.
- Style: plain words, short sentences, rationale as one short clause. Flag a
  paragraph an implementer must read twice, a rationale that runs a
  paragraph, and jargon a non-cryptographer cannot look up in the glossary.
- Non-normative docs: `ARCHITECTURE.md` and `CLIENT-CONVENTIONS.md` must
  not restate a normative rule differently, name a removed field or
  section, or describe as future work what already exists; `SPEC.md` must
  stay protocol only (client behavior, UX, and outside services belong in
  `CLIENT-CONVENTIONS.md`).

Per finding, also: the rule or term involved, and what an implementer would
get wrong.

Out of scope: whether the code follows the spec (see `spec-conformance.md`),
byte encoding and vectors (see `encoding-and-vectors.md`), and the soundness
of the cryptography (see `keys-and-crypto.md`).
