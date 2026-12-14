# LLM ergonomics — qxp-client-core

qxp review prompt — one concern: **an agent can tell, from the docs and the
code's shape, which call handles a user action, which handles a relay
response, where each piece of durable state lives, and which `SPEC.md` rule
each decision implements.**

Read first: `reviews/llm-ergonomics-repo.md` "Per-component checks" (apply
all of them here), `crates/qxp-client-core/README.md`, `Cargo.toml`,
`ARCHITECTURE.md` "Client-core boundary", every file in `src/` (`lib`,
`recv`, `net`, `state`), and `tests/sim.rs`.

Verify with depth, beyond the per-component checks:

- The contract an adapter needs: `Env`, `Core` construction (`create`,
  `recover`, `load`, `save`), the call/effect cycle (`take_effects`,
  `pending`, `on_response`, `read_request`, `on_read`, `peek`), and the
  "save state and effects in one transaction" rule — stated once, at the
  crate root or README, in words an adapter author can follow without
  reading `lib.rs`.
- Action map: each public action (`send_text`, `create_invite`,
  `set_group_members`, …) has a doc comment where its effects, requests and
  errors are not obvious, and names the `§`. `ActionError` variants say what
  the UI should tell the user.
- Effects: each `Effect` variant documents when it is emitted and what the
  adapter must do with it (store, show, notify); a variant the adapters
  handle differently because the doc is unclear is a finding.
- State: each field of `State`, `Peer`, `Group`, `Invite`,
  `PendingRequest`, `RelayState` has a one-clause purpose; fields that are
  part of the saved format carry a warning about compatibility.
- Receive path: `recv.rs` reads in the §4 step order with each step
  labeled; `is_content`/`is_bootstrap` and the per-kind handlers are
  findable from the §5.4 table.
- `lib.rs` size (about 1.2k lines): actions, sync, relay moves and groups
  in one file. Report a split only where it lets a reader hold one
  invariant at a time (e.g. groups, device sync), with the seam.
- Simulator: `sim.rs` header explains how to add a scenario (profiles,
  devices, clock, order); a reader can write a regression test without
  reverse-engineering the harness.

For each finding give the doc line and the code line, which side is wrong,
and the cost (an adapter persists effects wrongly, an agent adds a rule in
`lib.rs` that `recv.rs` already enforces).

Out of scope: core correctness (the protocol-state briefs), the layer
contract itself (see `layer-boundaries.md`), and repository-level docs
(see `llm-ergonomics-repo.md`).
