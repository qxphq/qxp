---
name: next-review
description: Use when the user asks to run the next unchecked review in qxp's review pipeline. Triggered by "next review", "run the next review", "continue reviews", "continue with the next step in reviews", or "next review in the pipeline".
---

# Run the next review in the pipeline

Paths below are relative to the repository root, not to this skill's
directory.

`reviews/` holds one concern-scoped brief per review plus `progress.md`, the
queue; each review's report is written to `reviews/result/<brief>.md`. The common review contract lives here; briefs define only their scope
and checks, so do not reintroduce it into a brief. The review is read-only;
fixes happen only after the user triages the report.

## 0. The bar

`AGENTS.md` sets it: qxp only prevents loss of data integrity on a big scale —
permanent divergence, lost contacts or groups, broken interop, security
failures. Transient, self-healing differences (message order for near-
simultaneous sends, brief disagreement after concurrent edits) are not
findings, and a fix must never add machinery to remove them. A mechanism that
exists only to polish such a case is itself a finding, against the code.

Severity follows the bar:

- **critical** — security failure, broken interop, or lasting loss or
  corruption that a normal user can hit.
- **major** — the same reachable only in a rare but realistic case, a broken
  documented promise, or a user-visible defect with no workaround.
- **minor** — anything else worth a change: a doc/code mismatch, a missing
  test or vector, a confusing name, a measured slowness.

## 1. Pick the review

Read `reviews/progress.md`. The next review is the first entry with `[ ]`,
top to bottom.

If every entry is checked, say the round is complete and stop; start a new
round only when the user asks.

Read the linked brief in full. It defines the scope and required checks for
that review.

## 2. Review

Follow the brief exactly. A brief may add per-finding fields, a required
table, or an ordering within a severity, but the report structure below —
severity sections, checks, Summary, verdict line — is fixed and wins over any
brief. Defaults for every review:

- You have the whole repo. `SPEC.md` (and `test-vectors.json`) is the
  normative contract, `ARCHITECTURE.md` the layer contract,
  `CLIENT-CONVENTIONS.md` what clients share on top of the protocol,
  `AGENTS.md` the working rules, and each crate's or the web client's
  `README.md` its local map. Treat them as the map, but verify the code; a doc/code mismatch is
  itself a finding, so say which side is wrong.
- Do not modify any file. Read, and run only commands that change nothing in
  the tree; a run that writes only under the system temp dir may run (a
  scratch relay database, a `cdp.mjs` session). Anything else — `cargo
  build`/`test` (both write `target/`), `scripts/build-wasm.sh` or
  `scripts/test-web.sh` (write `web/pkg/`), a deploy, a message from the
  `.qxp` test profile — is named as the exact `!cmd` for the user's shell.
- A brief that measures or drives the app runs the existing
  `target/debug/qxp-relay` and `web/pkg/`. Before the first run, ask the
  user to run `!scripts/test-web.sh` so the build matches the source; never
  measure a build of unknown age.
- Never read or print `.env` or anything under `.qxp/`.
- Every finding needs `file:line` (both sides where applicable, including the
  `SPEC.md` § and line), the invariant or contract it violates, and a concrete
  failure scenario (inputs → wrong outcome, or what breaks or degrades). No
  style nits and no speculation; drop a concern that is demonstrably handled
  elsewhere. A brief's "Per finding, also:" line adds fields to these; it
  never replaces them.
- For every required check, state whether it holds everywhere or where it
  breaks.
- Report findings by severity (critical / major / minor), most severe first,
  then the checks verified clean.
- End with a **Summary** that splits the findings by what the review can and
  cannot decide alone — never a mixed list:
  - *Confident fixes* — one line per finding: what changes, where, in a
    sentence or two.
  - *Needs your input* — one block per finding, in this order:
    1. The problem in plain language, two or three sentences, for a reader who
       is not deep in the code: what goes wrong for the user if nothing changes,
       and why it costs.
    2. Two or three concrete options, numbered, the recommended one first and
       marked `(recommended)`, each with a line on what it costs or buys.
  A change to `SPEC.md`'s wire format or normative rules is always
  needs-input.
- Close with one verdict line: `No findings.`, `All findings objectively
  fixable — no input needed.`, or `Input needed — N finding(s); questions
  above.` Describe fixes, no patch code.
- When a brief says measure or drive the app, run it where the rules above
  allow; otherwise give the exact `!` command. Label every number that was
  not measured as an estimate; never guess one.

### LLM ergonomics briefs

For every `llm-ergonomics-*` brief, apply all of these checks to the brief's
component (for `-repo`: the repository-level docs, scripts and skills), then
the brief's own:

- README as the local contract: scope (in/out), layout, build and test
  commands, every limit and path it names. Each claim must match the code.
- Module headers: each source module (not tests) opens with a header
  naming its responsibility, the invariants it owns, its `SPEC.md` § where
  it implements one, and its collaborators. Flag a header that restates the
  filename, a module with no header, and a claim the code no longer makes.
- Comments at the point of enforcement: a subtle rule (a bound, an order, a
  transaction, a constant-time compare, a field order) has a one-clause
  "why" where it is enforced, citing the `§`. A comment that contradicts the
  code is a finding.
- One term per concept, matching `SPEC.md`'s terms (its glossary and the
  sections that define them): identifiers and user-visible strings use the
  spec's words (profile, profile key, peer, mailbox, destination, request
  inbox, capability, send token, relay, conversation, event, delivery
  packet, blob, device sync). Flag a concept with two names and a name
  reused for two concepts, especially across the Rust/JS boundary.
- Navigability: entry points obvious from the README; a newcomer can answer
  "where does X enter, where is it decided, where is it stored" from docs
  alone; no doc link or path is dead.
- Size and cohesion for a reader: report a file only where mixing forces a
  reader to hold two invariants at once; propose a seam, not a line count.
- Hygiene: `TODO`/`FIXME`/`HACK`, comments naming removed functions,
  fixtures the docs do not explain, generated output (`target/`,
  `web/pkg/`) and vendored code (`web/vendor/`) that a search will walk.

The failure scenario of an ergonomics finding is its cost to the next
reader: an agent edits the wrong place, runs a command that fails, trusts a
stale doc or header, duplicates a rule, or two docs disagree and neither can
be trusted.

## 3. Stop for triage

Present the report and wait. Triage by its Summary: confident fixes can be
applied as described; a needs-input block names its open question, so it waits
for the user's answer. Do not fix findings, tick the checklist, or commit until
the user asks.

## 4. Close out after confirmation

Only after the user asks.

1. Implement the confirmed findings only; do not invent speculative changes.
2. Add a regression test for every behavioral fix, at the layer that owns it:
   a unit test or a `test-vectors.json` entry (through
   `scripts/gen-test-vectors.py`) for protocol logic, `crates/qxp-client-core/
   tests/sim.rs` for client state, `crates/qxp-relay/tests/relay.rs` for the
   relay, `web/test/` for the web client.
3. Run the gate the change needs:
   - Rust: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
     `cargo test --locked`.
   - Vectors: `python3 -I scripts/gen-test-vectors.py | diff - test-vectors.json`.
   - Web: `scripts/test-web.sh`.
4. Keep `SPEC.md` §8, `ARCHITECTURE.md`, `CLIENT-CONVENTIONS.md`, and the
   touched READMEs in step with the change, and every `§n.n` cross-reference
   correct.
5. Tick the review's `[x]` entry in `reviews/progress.md` only after the fixes
   and checks pass.
6. Commit with the subject `Close <title> review findings`, `<title>` being
   the brief's entry in `reviews/progress.md`. Commit only: deploy
   (`scripts/deploy-relay.sh <host> <user>`) only when the user asks.
   Never push to GitHub unasked.
7. If any question is still unanswered, do not tick, do not commit; report
   what remains and wait.

When the review had no findings, or the user declines every finding, there is
nothing to fix: once the user confirms, tick the entry and commit
`reviews/progress.md` alone as `Close <title> review, no findings to fix`.
Otherwise the entry stays unchecked and the next run repeats this review.
