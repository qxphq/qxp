# LLM ergonomics — repository

qxp review prompt — one concern: **an agent dropped into the repository finds
the right document, the right layer and the right command at once, and every
repository-level doc claim matches what exists.**

Read first: `AGENTS.md`, `ARCHITECTURE.md`, `IMPLEMENTATION_PLAN.md`,
`NATIVE_APP_PLAN.md`, `SPEC.md` "Overview" and "Normal implementation
order", every `README.md` (`crates/*/`, `web/`, `assets/`), `.gitignore`,
`Cargo.toml` (workspace), `rustfmt.toml`, every script in `scripts/` (their
header comments), `.agents/skills/*/SKILL.md`, and `reviews/` itself. This
review is about the docs-to-code contract and the repository's shape for a
reader, not runtime behavior.

## Per-component checks

The six component briefs (`llm-ergonomics-{protocol,relay,client-core,cli,wasm,web}.md`) apply
these checks to their own component, then add their own:

- README as the local contract: scope (in/out), layout, build and test
  commands, every limit and path it names. Each claim must match the code;
  a stale line is a finding, and the report says which side is wrong.
- Module headers: each file opens with a header naming its responsibility,
  the invariants it owns, its `SPEC.md` § where it implements one, and its
  collaborators. Flag a header that restates the filename, a file with no
  header, and a claim the code no longer makes.
- Comments at the point of enforcement: a subtle rule (a bound, an order, a
  transaction, a constant-time compare, a field order) has a one-clause
  "why" where it is enforced, citing the `§`. A comment that contradicts the
  code is a finding.
- One term per concept, matching the `SPEC.md` glossary: identifiers and
  user-visible strings use the spec's words (profile, peer, mailbox,
  capability, send token, relay, conversation, event, packet, blob). Flag a
  concept with two names and a name reused for two concepts, especially
  across the Rust/JS boundary.
- Navigability: entry points obvious from the README; a newcomer can answer
  "where does X enter, where is it decided, where is it stored" from docs
  alone; no doc link or path is dead.
- Size and cohesion for a reader: report a file only where mixing forces a
  reader to hold two invariants at once; propose a seam, not a line count.
- Hygiene: `TODO`/`FIXME`/`HACK`, comments naming removed functions,
  fixtures the docs do not explain, generated output (`target/`,
  `web/pkg/`) and vendored code (`web/vendor/`) that a search will walk.

## Repository checks

Verify with depth:

- `AGENTS.md`: every rule is true today — the vector workflow and its exact
  command, `scripts/test-web.sh`, the `.qxp` CLI commands (do the flags and
  subcommands exist in `crates/qxp-cli/src/main.rs`?), the §8 table rule,
  the `github-push.sh` rule, and the pointer to this review pipeline.
- Doc map: `SPEC.md` is normative, `ARCHITECTURE.md` non-normative, the
  plans non-normative. Check every doc says so, none contradicts the spec,
  and the plans are current: steps described as future that are done, steps
  that no longer apply, a layout that no longer matches the tree. A stale
  plan is a finding with a recommendation (update, trim to what remains, or
  delete).
- Scripts: each script's header states usage, prerequisites, and what it
  changes; the commands in READMEs match the scripts' real flags; a script
  nobody references is a finding.
- Skills and reviews: `next-review` describes commands that exist and a
  gate that runs; `reviews/progress.md` lists every brief in `reviews/` and
  no missing one; each brief's "Read first" names files and functions that
  exist; cross-brief "out of scope" pointers name real briefs.
- Ignore rules: `.gitignore` covers build output, secrets (`.env`,
  `.qxp/`), `web/config.json`, and test scratch; tools a contributor runs
  do not leave untracked files elsewhere.
- One home per fact: a bound, a path, a version, or a command stated in
  several docs. List each with its canonical home; a pointer is the
  preferred fix.

For each finding give the doc line and the code or tree line (`file:line`
on both sides), which side is wrong, and the concrete cost: an agent edits
the wrong layer, runs a command that fails, trusts a stale plan, or two
docs disagree and neither can be trusted.

Out of scope: the per-component docs (the six component briefs), the
spec's own coherence (see `spec-coherence.md`), and runtime correctness.
