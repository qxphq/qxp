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
metadata only — never content). Groups are egalitarian in v0 (no admins,
posting policies, or channels). Bots are ordinary accounts (`bot` flag +
headless registration + `/command` convention). Consent before contact
(invite-gated, no open inbox). **Single profile per install.**
**Single-server in MVP.** Everything pinned: one ciphersuite, one
transport, one serialization.

Repo map (each top-level dir is its own git repo):

| Dir | What | Status |
|-----|------|--------|
| `spec/` | this folder: the protocol spec, feature catalog, assets | current |
| `../server/` | `qxp-server` — reference server (Rust, axum + SQLite); conformance suite | current |
| `../core/` | `qxp-core` workspace — client engine (OpenMLS) + jsonrpc + stdio rpc-server | current |
| `../tui/` | `qxp-tui` — first client + e2ee POC (ratatui over stdio JSON-RPC) + echo-bot | current |
| `../desktop/` | Tauri 2 + Svelte client — migrating onto qxp-core | migrating |
| `../ios/` | SwiftUI client — migrates after desktop | migrating |
| `../relay/` | chatmail relay deploy (cmdeploy) | legacy, untouched until QXP ships |
| `../chatmail-core/` | deltachat-core-rust checkout | legacy reference |
| `../chain/` | rejected MegaETH prototype | archive |

## Spec folder contents

- `SPEC.md` — the QXP protocol, v0 draft. Wire-level: identity & discovery,
  MLS integration, event model, membership, c2s API, bots, server state,
  non-goals.
- `FEATURES.md` — the product feature catalog (stable, append-only IDs;
  dispositions ✅ unchanged / 🔁 QXP mechanism / ➕ new). Backs the
  `// spec: <ID>` code anchors.
- `scripts/spec-coverage.py` — verifies every `// spec: <ID>` anchor in code
  resolves to a `FEATURES.md` row (run after touching anchors or the catalog).
  `--matrix` prints the per-platform implementation matrix (anchor = ✓
  implemented) — the living progress view that replaced the per-platform
  status/roadmap docs.
- `assets/` — the canonical qxp logomark (`qxp.svg`) and the single icon
  generator (`scripts/generate.mjs`) that produces every platform's icons
  from it. See `assets/README.md`.

## Protocol design rules (bind all future changes)

1. One way to do each thing — no negotiation; pin the protocol surface.
2. Server = mailbox, not archive.
3. Clients dumb; protocol logic in qxp-core.
4. Consent before contact.
5. Small enough that a second implementation is realistic.

Complexity that survives evaluation goes in the spec; complexity that does
not survive is deleted.

## Control

- Never run mutable Git commands: the user reviews all changes.
- **Never** run mutable system commands without explicit confirmation
  unless the user asked.

## Behavioral guidelines to reduce common LLM coding mistakes.

### 1. Think Before Coding

Don't assume. Surface tradeoffs. If uncertain → ask.
- State assumptions explicitly
- Multiple interpretations → present them, don't pick silently
- Simpler approach exists → say so, push back
- Unclear → stop, name confusion, ask

### 2. Simplicity First

Minimum code solving problem. Nothing speculative.
- No features beyond asked
- No abstractions for single-use code
- No speculative "flexibility"
- No error handling for impossible scenarios
- 200 lines could be 50 → rewrite

### 3. Surgical Changes

Touch only what must. Clean only own mess.
- Don't "improve" adjacent code/comments/formatting
- Don't refactor unbroken things
- Match existing style
- Unrelated dead code → mention, don't delete
- Remove imports/vars/fns YOUR changes made unused
- Every changed line traces to user's request

### 4. Goal-Driven Execution

Define success criteria. Loop until verified.
- "Add validation" → write tests for invalid inputs, make pass
- "Fix bug" → write reproducing test, make pass
- "Refactor X" → tests pass before and after

Multi-step plan:
```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

### Problem Solving

1. **Spec First**: Read specs/docs before analyzing impl
2. **Verify Against Spec**: Trace logic step-by-step with concrete values
3. **No Premature Conclusions**: STOP → CHECK → TRACE → CONFIRM
4. **When Stuck**: Re-read spec, add trace logging, question assumptions
5. **CRITICAL**: Inconsistencies/unsoundness between code+spec → surface immediately, don't proceed
