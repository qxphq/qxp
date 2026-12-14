# Layer boundaries

qxp review prompt — one concern: **each layer does only its job: the
protocol crate has no I/O, the core is a deterministic state machine, the
bindings are thin, and the adapters never re-decide a protocol question.**

Read first: `ARCHITECTURE.md` in full, `IMPLEMENTATION_PLAN.md` "Layout",
each crate's `README.md` and `Cargo.toml`, and `web/README.md`. Then the
public surface of every layer: `crates/qxp-protocol/src/lib.rs`,
`crates/qxp-client-core/src/lib.rs` (`Env`, `Effect`, `Core`),
`crates/qxp-wasm/src/lib.rs` (`Client`, the `*View` structs),
`crates/qxp-cli/src/main.rs` (`App`, `command`), and
`web/src/engine.js`, `web/src/model.js`, `web/sw.js`.

Verify with depth — follow each dependency edge:

- Purity: `qxp-protocol` and `qxp-client-core` read no clock, no RNG, no
  file, no network, no env, no global mutable state. Grep for
  `SystemTime`, `Instant`, `rand`, `getrandom`, `std::fs`, `std::env`,
  `thread_local`, `static mut`, `OnceLock` with data. Check `Cargo.toml`
  dependencies and features cannot pull I/O in (e.g. `getrandom` with `js`).
- Determinism: the same inputs (`Env` time and random bytes, responses)
  give the same state and effects. Check iteration over `HashMap`/`HashSet`
  where order reaches the output (a request order, a saved byte layout, a
  sync record order).
- Core surface: everything an adapter needs is a call or an effect; nothing
  requires an adapter to inspect core internals. List each adapter call
  into `Core::state()` or raw records and whether it decides something the
  core should.
- Bindings: `qxp-wasm` exposes a narrow, byte- and string-oriented API
  (`ARCHITECTURE.md`); check each `*View`/`EffectView` is a plain mapping,
  not a second copy of core logic (filtering, merging, ordering, validation).
- Adapter duplication: protocol or core rules re-implemented in JS —
  conversation IDs, newer-wins merges, membership checks, bounds, blob
  sealing, base64url, status-code meanings — in `engine.js`, `model.js`,
  `store.js`, `sw.js`, screens, or the CLI. Each copy is a finding unless it
  is purely presentational; say which side must own it.
- Blobs: sealing and fetching live in the adapter by design (blobs stay out
  of core state); check the core still decides what is sent and that the
  adapter cannot send a `file` the core did not see.
- Persistence contract: every adapter saves `save()` and the drained effects
  together; check no adapter saves one without the other or reorders them.
- Dependency direction: no crate depends on a higher layer; the relay uses
  `qxp-protocol` only; the CLI and wasm depend on core, not the reverse.

For each finding give both `file:line` sides (the rule's owner and the
copy), the boundary crossed, and the concrete cost: two clients that
disagree, a core path that a test cannot reach, a change that must be made
twice.

Out of scope: web module structure within the adapter (see
`web-architecture.md`), whether a rule itself is right (the domain briefs),
and docs freshness (see the `llm-ergonomics-*` briefs).
