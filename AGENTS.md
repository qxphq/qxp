qxp
===

The shared brain for all qxp work: what qxp is, the protocol, how to
behave, how to write code. Component `AGENTS.md` files (`../server`,
`../core`, `../tui`, `../desktop`, `../ios`) contain component specifics
only and assume you've read this file.

User instructions **always** override this file.

## What qxp is

qxp is a minimalist, e2e-encrypted IM app for small circles (friends &
families), built on its own **QXP protocol**. The protocol was designed
from first principles after evaluating and rejecting chatmail (blind
server, no server-assisted features), XMPP (legacy sprawl, OMEMO
fragmentation), and a chain backend (metadata leakage). The pivot from
the old chatmail/deltachat-core base is **decided** — clients are being
migrated onto qxp-core.

Shape: `user@domain` identity (account key = identity, address = mutable
locator), HTTPS + one WebSocket, MLS (RFC 9420) e2ee, groups homed on one
server, servers as transient encrypted mailboxes (routing/ordering/push
metadata only — never content). Admin/member roles govern membership only
(no posting policies, no channels). Bots are ordinary accounts (`bot`
flag + headless registration + `/command` convention). Consent before
contact (invite-gated, no open inbox). **Single profile per install**
(DECISIONS D16). **Single-server in MVP; federation designed-for but
deferred** (`FEDERATION.md`). Everything pinned: one ciphersuite, one
transport, one serialization.

Repo map (each top-level dir is its own git repo):

| Dir | What | Status |
|-----|------|--------|
| `spec/` | this folder: the protocol spec, catalog, decisions, plans | current |
| `../server/` | `qxp-server` — reference server (Rust, axum + SQLite); S0-S3 done, conformance suite | current |
| `../core/` | `qxp-core` workspace — client engine (OpenMLS) + jsonrpc + stdio rpc-server | current |
| `../tui/` | `qxp-tui` — first client + e2ee POC (ratatui over stdio JSON-RPC) + echo-bot | current |
| `../desktop/` | Tauri 2 + Svelte client — migrating onto qxp-core | migrating |
| `../ios/` | SwiftUI client — migrates after desktop | migrating |
| `../relay/` | chatmail relay deploy (cmdeploy) | legacy, untouched until QXP ships |
| `../chatmail-core/` | deltachat-core-rust checkout | legacy reference |
| `../chain/` | rejected MegaETH prototype (DECISIONS D3) | archive |

## Spec folder contents

- `SPEC.md` — the QXP protocol, v0 draft. Wire-level: identity & discovery,
  MLS integration, event model, roles & moderation, c2s API, bots,
  federation invariants, server state, non-goals, future work (web client).
- `FEATURES.md` — the product feature catalog (stable, append-only IDs;
  dispositions ✅ unchanged / 🔁 QXP mechanism / 🧪 needs a SPEC addition /
  ➕ new). Backs the `// spec: <ID>` code anchors. The 🧪 set is the backlog.
- `FEDERATION.md` — normative federation draft, deferred from MVP. Exists
  so single-server assumptions don't accrete.
- `DECISIONS.md` — decision log: every settled debate + rationale, kept out
  of SPEC.md by design. Read before reopening an architecture question.
- `plans/` — implementation plans: `core-library.md`, `server.md`,
  `tui-client.md`, `desktop-migration.md`.
- `scripts/spec-coverage.py` — verifies every `// spec: <ID>` anchor in code
  resolves to a `FEATURES.md` row (run after touching anchors or the catalog).
  `--matrix` prints the per-platform implementation matrix (anchor = ✓
  implemented) — the living progress view that replaced the per-platform
  status/roadmap docs.
- `assets/` — the canonical qxp logomark (`qxp.svg`) and the single icon
  generator (`scripts/generate.mjs`) that produces every platform's icons
  from it. See `assets/README.md`.

## Protocol design rules (bind all future changes)

1. One way to do each thing — no negotiation, pin and version.
2. Server = mailbox, not archive.
3. Clients dumb; protocol logic in qxp-core.
4. Consent before contact.
5. Small enough that a second implementation is realistic.

Complexity that survives evaluation goes in the spec; complexity that
doesn't gets a `DECISIONS.md` entry saying why not.

## Approach

- Concise output, thorough reasoning.
- Think before acting; make sure you understand the problem before
  solving it. Ask on doubt — never guess. Check reference apps.
- Challenge the user if their inputs are inconsistent with your reasoning.
- **Minimalistic, dependency-free implementations of everything.** Stdlib
  + hand-rolled first. Adding a dependency is always the last resort —
  justify why hand-rolling loses, pick widely used + well maintained,
  check the license (DECISIONS D2 shows why), and treat the dep as owned.
- **Adding complexity must be thoroughly evaluated.** New concept, table,
  endpoint, field: present the case against it first. Robustness comes
  from less surface — prefer deleting a failure mode over handling it.
- Don't re-read files already read unless they may have changed.
- Keep solutions simple and direct. No over-engineering; do everything
  idiomatically.

## Control

- Never run mutable Git commands: the user reviews all changes.
- **Never** run mutable system commands without explicit confirmation
  unless the user asked.

## Efficiency

- Think ahead; optimize steps to cut token expense.
- Before consuming a really big input, get user confirmation.

## Code

- **Spec anchors.** Every file implementing a spec'd feature carries a
  spec comment near the top (per-function when a file spans unrelated
  features): `// spec: <ID>` in `.rs`/`.ts`/`.swift`,
  `<!-- spec: <ID> -->` in markup. IDs come from `FEATURES.md`. Adding the
  anchor is part of a task's DoD; `scripts/spec-coverage.py` enforces that
  anchors resolve. Find code by feature: `grep -rn 'spec:.*<ID>'`.
- For every bug, first add a failing test (e2e where possible;
  conformance/integration for server/core), then write the fix.
- **Priority order:** (1) **DRY** — same logic / predicate / mapping /
  style shape in ≥2 places must factor into a single source of truth;
  soft duplication counts (same shape, different names; parallel
  switches). (2) **Acyclic deps** — mutual imports fine if boundaries
  are clear (exports = intent, not implementation) and the graph is
  acyclic; flag cycles and boundary smears. (3) **Delete-by-default** —
  among survivors of (1)+(2), the shortest correct program wins; for
  every line ask "what observable behaviour changes if I remove this?"
  If "nothing", remove it.
- **Steel-man the inverse before applying any change.** Build the
  strongest case against; if it wins, skip. Don't ship speculation,
  stylistic preference, or imagined future reuse as findings.
- **Bar for a new abstraction: ≥2 real existing call sites.** Imagined
  future reuse doesn't count. Three similar lines beat a premature helper.
- **Validate at system boundaries (user input, wire, federation). Trust
  internal code.** Impossible-state defensive checks are noise.
- **No backwards-compat shims.** qxp is pre-1.0; `_unused` renames,
  re-exports for old paths, deprecation aliases — delete them.

## History

chatmail → XMPP pivot (folder deleted; its catalog dispositions live on in
`FEATURES.md`) → chain backend (rejected: metadata) → QXP. The protocol
spec, catalog, federation draft and decision log used to live in a nested
`protocol/` folder; flattened into `spec/` once the pivot was decided.
