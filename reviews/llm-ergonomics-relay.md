# LLM ergonomics — qxp-relay

qxp review prompt — one concern: **an agent can find each relay endpoint,
its rule in `SPEC.md` §2, its storage and its test in one hop each, and the
operator docs match the binary.**

Read first: `reviews/llm-ergonomics-repo.md` "Per-component checks" (apply
all of them here), `crates/qxp-relay/README.md`, `Cargo.toml`,
`src/lib.rs` (`router`, the handlers, `Relay`, `Fail`, push), `src/main.rs`
(subcommands and flags), `tests/relay.rs`, and the relay parts of
`web/README.md` "Run locally"/"Deploy" and `scripts/deploy-relay.sh`.

Verify with depth, beyond the per-component checks:

- Route map: each route in `router` names (in a comment or the README) its
  `SPEC.md` §, its capability, and its handler; a reader can go from a
  `/v0/...` path to the SQL it runs without searching.
- Errors: `Fail` variants map one-to-one to the status codes §2 names;
  each mapping is in one place.
- Schema: the SQLite schema is in one place, each table and column has a
  one-clause purpose, and migrations (if any) are documented with the
  promise that deploys never touch the database.
- Operator surface: every subcommand and flag in `main.rs` (`serve`,
  `provision`, `mailboxes`, `ban`) appears in the README with its
  real spelling and defaults, and every README command runs as written.
- `lib.rs` size (about 900 lines): handlers, storage, long-poll bookkeeping
  and push in one file. Report a split only where it would let a reader
  hold one invariant at a time (e.g. push, read-wait), with the seam.
- Tests: `tests/relay.rs` is organized so a reader finds the test for a
  route; a route with no findable test is reported (coverage itself is in
  `test-coverage.md`).

For each finding give the doc line and the code line, which side is wrong,
and the cost (an operator runs a command that fails, an agent changes a
status code in one place but not the other).

Out of scope: relay correctness (see `relay.md`), host deploy (see
`deploy-hardening.md`), and repository-level docs (see
`llm-ergonomics-repo.md`).
