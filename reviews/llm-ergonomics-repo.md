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

Out of scope: the per-component docs (the six component briefs), the
spec's own coherence (see `spec-coherence.md`), and runtime correctness.
