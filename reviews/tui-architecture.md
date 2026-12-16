# Terminal client architecture

qxp review prompt — one concern: **the TUI is a thin adapter over the core:
one thread owns the core and the database, every format another device
reads comes from `qxp-client-core`, it keeps pace with the other clients,
and nothing in it exists only because it was cheap to write.**

Read first: `crates/qxp-tui/README.md` (layout, dependencies),
`Cargo.toml`, `ARCHITECTURE.md` "Clients" (the rule and the feature
table), `AGENTS.md` (parity rule, dependencies), the `qxp-cli` library
(`App`, `step`, `Http`), then every file under `crates/qxp-tui/src/`.
`git log --oneline -40 -- crates/qxp-tui` sets direction.

Verify with depth:

- Ownership: only the UI thread calls the core or SQLite; `net.rs`
  threads only do HTTP and hand back a `Done`; every core call goes
  through `App::step` and its effects are applied before the next key.
  Find any path that mutates state off that thread, applies an outcome
  twice, or loses one (a `Done` dropped on error, `jobs` left above 0).
- Shared formats: settings lists, history packing, backups, views — the
  TUI must call the core, not re-encode. Any format another device reads
  that is built in the TUI is a finding against the parity rule.
- Parity: each row of the feature table in `ARCHITECTURE.md` against the
  code; a feature the table claims the TUI has and it lacks, or the reverse.
  Behaviour that differs from `web/src/engine.js` and `model.js` for the
  same rule (receipts, presence §5.4, transcription, retention, unread).
- Dependencies: each crate in `Cargo.toml` against what uses it (`cargo
  tree -p qxp-tui -e normal`); one used for a few lines std or an
  existing dependency covers is a finding. Check the README's reasons
  still hold.
- Defensive code: guards, `ok_or`, fallbacks and `let … else return` for
  states the invariants rule out (no profile past setup, no open chat in a
  chat tab, a tab without its chat). Each should be an `expect` with the
  invariant, or nothing. A fallback that hides a real failure (a swallowed
  SQLite error, `unwrap_or_default` on a path) is worse: flag it.
- Slop: comments that restate the code or are out of date, duplicated
  helpers (paths, bodies, file lists), stringly-typed state (matching on
  labels or hint text), dead fields and variants, constants defined twice.
- Timers and loops: the 150 ms run loop, heartbeats, cleanup, typing; that
  nothing busy-loops, spawns per frame, or grows without bound (images,
  `typing`, `stt_failed`, `notes`).

Per finding, also: the file and function, the invariant or rule it breaks,
and the cheapest change.

Out of scope: look and keys (see `tui-ux.md`), secrets and peer input (see
`tui-trust.md`), module layout and docs (see `llm-ergonomics-tui.md`).
