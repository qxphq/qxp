QXP Protocol
============

Home of the **QXP protocol** — qxp's own minimal federated IM protocol,
designed from first principles after evaluating and rejecting chatmail
(blind server, no server-assisted features), XMPP (legacy sprawl, OMEMO
fragmentation — evaluation absorbed into this folder, `spec/xmpp/` deleted),
and a chain backend (metadata leakage).

Shape: `user@domain` identity (account key = identity, address = mutable
locator), HTTPS + one WebSocket, MLS (RFC 9420) e2ee, groups homed on one
server, servers as transient encrypted mailboxes with
routing/ordering/push-filtering metadata only. Admin/member roles govern
membership only (no posting policies, no channels — all members post
equally). Bots are ordinary accounts (`bot` flag + headless
registration + `/command` convention — no parallel bot API). Consent
before contact (invite-gated, no open inbox). **Single-server in MVP;
federation designed-for but deferred** (`FEDERATION.md`).
Everything pinned: one ciphersuite, one transport, one serialization.

## Files

- `SPEC.md`: the protocol spec, v0 draft. Wire-level: identity & discovery,
  MLS integration, event model (durable/ephemeral), roles & moderation,
  c2s API, bots, federation invariants, server state, non-goals, future
  work (web client).
- `FEDERATION.md`: normative federation draft, deferred from MVP —
  s2s transport/auth, delivery union, consent rule, flows, activation
  checklist. Exists so single-server assumptions don't accrete.
- `DECISIONS.md`: decision log — every settled debate with its rationale,
  kept out of SPEC.md by design. Read before reopening any architecture
  question.
- `FEATURES.md`: the product feature catalog (IDs inherited from
  `../SPEC.md`, stable/append-only) re-pointed at QXP mechanisms.
  Dispositions: ✅ unchanged / 🔁 QXP mechanism / 🧪 needs a SPEC.md
  addition / ➕ new. 42 IDs retired total (33 chatmail→pivot, 5 XMPP→QXP,
  4 refinement), 8 new. The 🧪 set is the protocol backlog.
- `plans/core-library.md`: `qxp-core` engine — workspace, OpenMLS, 8 phases
  with exit criteria keyed to FEATURES IDs.
- `plans/server.md`: `qxp-server` reference implementation (one binary,
  push direct to APNs/FCM); milestones slaved to core phases; conformance
  suite as deliverable.
- `plans/tui-client.md`: first client and e2ee POC — ratatui over stdio
  JSON-RPC, 9-step demo script (moderation, device hygiene, echo-bot),
  exits with an API-gap report feeding the desktop-migration plan.

## Sequencing

1. Protocol SPEC + feature catalog (done)
2. core Phase 0 walking skeleton + server S0
3. Phases 1-3 / S1-S2 → TUI POC
4. Media, groups, push (4-6 / S3-S4)
5. Desktop migration plan from API-gap report, then iOS strategy

## Design rules (bind all future changes)

1. One way to do each thing — no negotiation, pin and version.
2. Server = mailbox, not archive.
3. Clients dumb; protocol logic in qxp-core.
4. Consent before contact.
5. Small enough that a second implementation is realistic.

## Methodology

- **Minimalistic, dependency-free implementations of everything.** Stdlib
  + hand-rolled first; a small amount of own code beats a transitive
  dependency tree. Adding a dependency is **always the last resort** —
  justify why hand-rolling loses, pick widely used + well maintained,
  check the license (D2 shows why), and treat the dep as owned: read
  enough of it to debug it.
- **Adding complexity must be thoroughly evaluated.** New concept, new
  table, new endpoint, new field = present the case against it first
  (design rules 1 and 5 are the bar). Complexity that survives goes in
  the spec; complexity that doesn't gets a DECISIONS.md entry saying why
  not.
- Robustness and reliability come from less surface, not more handling:
  prefer deleting the failure mode over handling it.

## Control

- Never run mutable Git commands: user needs review all changes.
- **Never** run mutable system commands without user explicit confirmation
  unless they asked.

## Efficiency

- Think ahead, optimize steps to cut token expense.
- If consume really big input, get user confirmation.

## Code

- **Spec anchors.** Every file implementing a `FEATURES.md` ID carries a
  `// spec: <ID>` comment near the top (per-function when a file spans
  unrelated features). Adding it is part of a task's DoD. Find code by
  feature: `grep -rn 'spec:.*<ID>'`.
- For every bug, first add a failing test (conformance suite for server,
  unit/integration for core), then write the fix.
- **Priority order:** (1) **DRY** — same logic / predicate / mapping in ≥2
  places must factor into single source of truth; soft duplication counts
  (same shape, different names; parallel switches). (2) **Acyclic deps** —
  modules importing each other fine if boundaries clear (exports = intent,
  not implementation) + graph acyclic; flag cycles + boundary smears.
  (3) **Delete-by-default** — among survivors of (1)+(2), shortest correct
  program wins; for every line ask "what observable behaviour changes if I
  remove this?" If "nothing", remove.
- **Steel-man the inverse before applying any change.** Build strongest
  case *against* doing it; if steel-man wins, skip. Don't ship findings
  that are speculation, stylistic preference, or imagined future reuse —
  those are observations, not findings.
- **Bar for new abstraction: ≥2 real existing call sites.** Imagined
  future reuse no count. Three similar lines beat premature helper.
- **Validate at system boundaries (user input, wire, federation). Trust
  internal code.** Impossible-state defensive checks = noise.
- **No backwards-compat shims.** qxp pre-1.0; `_unused` renames,
  re-exports for old paths, deprecation aliases — delete them.

## History

Direction evolved chatmail → XMPP pivot (folder deleted; its catalog
dispositions live on in `FEATURES.md`, its plan architecture in `plans/`)
→ chain backend (rejected: metadata) → QXP. Old chatmail infra (`relay/`,
`ios/notifier/`) stays untouched until QXP ships.
