# Spec conformance

qxp review prompt — one concern: **every normative rule in `SPEC.md` is
implemented where `ARCHITECTURE.md` says it belongs, and the implementation
does nothing the spec forbids or leaves out.**

Read first: `SPEC.md` in full and `ARCHITECTURE.md`. Then the crates in the
order the rules flow: `crates/qxp-protocol/src/`, `crates/qxp-relay/src/lib.rs`,
`crates/qxp-client-core/src/{lib,recv,net,state}.rs`, and the web adapter
where it touches the wire (`web/src/engine.js`, `web/sw.js`).

Method — trace, do not sample. Extract every MUST, MUST NOT, SHOULD and
required behavior from the spec into a table, then find its implementation.

Required table (in the report, after the checks): one row per rule with
`SPEC.md` § and line, the owning layer, the `file:line` that enforces it (or
"missing"), the test or vector that pins it (or "none"), and a verdict
(holds / breaks / untested).

Verify with depth:

- Relay rules (§2): each endpoint's authorization, idempotency, ordering,
  cursor semantics, TTL, inactivity, request inbox, blob storage and
  retrieval, and push (§6). Check status codes for every failure path.
- Peer rules (§3): invitation, handshake retries, profile update, relay
  loss, contact requests — each step's checks happen before any state
  change.
- Receive rules (§4): the order of steps (size check, open, verify,
  authorize, apply) in `recv.rs`; a step done late or skipped is a finding.
- Conversation rules (§5): direct, device sync, groups, every §5.4 kind and
  its "sent to" column — check the core sends each kind to exactly those
  recipients, including self where listed.
- SHOULDs: each is either implemented or deliberately skipped; a skip with
  no reason recorded anywhere is a minor finding.
- Beyond the spec: behavior the code has that the spec does not describe
  (an extra endpoint, an extra field, a status code, a retry that changes
  observable state). Either the spec misses it or the code must drop it —
  say which.
- Adapters: the CLI and the web client must not reimplement a protocol rule
  the core owns; where they do, check they agree with the core.

For each finding give the rule's `SPEC.md:line`, the code `file:line`, which
side is wrong, and the interop or integrity failure it causes (a peer that
rejects our packet, a state two devices disagree on forever, a lost message).

Out of scope: byte encoding and vectors (see `encoding-and-vectors.md`),
the spec's internal consistency (see `spec-coherence.md`), and the deep
semantics of each area, which their own briefs own (`peer-trust.md`,
`device-sync.md`, `groups.md`, `events-and-receive.md`, `relay.md`).
