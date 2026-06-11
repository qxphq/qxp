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

Behaviour, methodology (dependency-last-resort, complexity evaluation)
and code rules live in `../AGENTS.md` — they bind all protocol work.
Protocol-specific addition: complexity that survives evaluation goes in
the spec; complexity that doesn't gets a `DECISIONS.md` entry saying why
not.

## History

Direction evolved chatmail → XMPP pivot (folder deleted; its catalog
dispositions live on in `FEATURES.md`, its plan architecture in `plans/`)
→ chain backend (rejected: metadata) → QXP. Old chatmail infra (`relay/`,
`ios/notifier/`) stays untouched until QXP ships.
