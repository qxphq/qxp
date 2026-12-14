# LLM ergonomics — qxp-cli

qxp review prompt — one concern: **the reference client reads as the model
adapter its README says it is, and every command an agent or a user is told
to run exists with that spelling and does what the docs say.**

Read first: `reviews/llm-ergonomics-repo.md` "Per-component checks" (apply
all of them here), `crates/qxp-cli/README.md`, `Cargo.toml`, `src/main.rs`
(`App`, `run`, `command`, the sync loop, storage), `tests/gate.rs`, and the
CLI commands quoted in `AGENTS.md` "Manual testing".

Verify with depth, beyond the per-component checks:

- Command table: every command and flag in `command` appears in the README
  and in `--help` (or the usage text), with arguments in the same order and
  the same names; every command the README or `AGENTS.md` quotes
  (`--dir`, `peers`, `send`, `messages`, …) parses today, and its output
  format matches what `AGENTS.md`'s shell snippets parse (`cut -d' ' -f1`).
- Model adapter: the README says this is the model for other adapters;
  check the header and comments point out the parts another adapter must
  copy (persist state and effects in one transaction, the sync loop, lane
  handling, blob upload before send) and that those parts are easy to find.
- Errors: what a user sees for a bad argument, a missing profile, a relay
  error; one error style throughout.
- `main.rs` size (about 570 lines): report a split only where it hides the
  adapter pattern.
- Gate test: `tests/gate.rs` header says what it proves and what it needs.

For each finding give the doc line and the code line, which side is wrong,
and the cost (a quoted command fails, an adapter author copies the wrong
pattern).

Out of scope: core and protocol behavior (their briefs), and
repository-level docs (see `llm-ergonomics-repo.md`).
