# Simplicity

qxp review prompt — one concern: **every mechanism in the protocol and the
code prevents lasting loss or corruption; anything that only polishes a
transient, self-healing case is removed, and state that can be derived is
derived instead of synced.**

Read first: `AGENTS.md` "Design principle: dead simple, small groups" — the
two questions it asks ("does it prevent lasting loss or corruption, or does
it only polish an edge case?" and "prefer removing state over syncing it"),
and its example (send tokens are derived from the seed). Then `SPEC.md`
"What qxp does not do" and the whole spec with that lens; `ARCHITECTURE.md`;
`crates/qxp-client-core/src/{lib,recv,net,state}.rs`; `crates/qxp-relay/src/
lib.rs`; `web/src/engine.js` and `web/src/model.js`. Use `git log` to see
why mechanisms were added (`git log -S<name>`).

Method — list every mechanism, then put each through the two questions.
A mechanism is anything with state or protocol cost: a stored field, a
record type, an event kind, a request, a retry, a timer, a cache, a flag,
a status code, a sync step, an ordering rule.

Required table (in the report, after the checks): one row per mechanism
with its home (`SPEC.md` § and/or `file:line`), the lasting loss or
corruption it prevents (or "none — transient only"), the state it keeps or
syncs, and a verdict (keep / derive / remove / simplify).

Verify with depth:

- Spec mechanisms: each event kind, record type, relay endpoint, status
  code, bound and ordering rule. Optional kinds (`typing`, `presence`) are
  fine as optional; check nothing required depends on them.
- State that could be derived: anything stored in core state, sync records,
  relay rows or web storage that can be recomputed from the seed, the
  conversation, or other stored data (as send tokens already are). Each is
  a finding with the derivation.
- Synced state that could stay local: a value synced across devices that no
  device needs to agree on for integrity.
- Transient polish: retries, acks, ordering fixes, dedupe caches and timers
  whose only effect is a briefly different view; check whether the
  next update would heal it anyway.
- Client mechanisms: web caches, coalescing, timers, per-conversation meta,
  `localStorage` flags; each must earn its place by a measured or user-
  visible need.
- Relay mechanisms: rows, indexes, background jobs, and limits; the project
  rule is no rate limits or quotas beyond the relay's two (§2.1, §2.3;
  abuse is handled by removing people).
- Counter-check: a removal must not reintroduce a lasting loss. For every
  "remove" verdict, name the scenario that would still be safe.

Per finding, also: the mechanism's homes, what removing or deriving it
changes for interop (a spec change is needs-input), the net lines and state
removed, and the transient effect users would see (and why nobody cares).

Out of scope: code-level slop with no protocol or state cost (see
`deslopification.md`), and correctness of mechanisms that must stay (the
domain briefs).
