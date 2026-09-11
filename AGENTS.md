qxp
===

The shared brain for all qxp work: what qxp is, the protocol, how to
behave, how to write code. Component `AGENTS.md` files (`../server`,
`../core`, `../tui`, `../desktop`, `../ios`) contain component specifics
only and assume you've read this file.

User instructions **always** override this file.

## What qxp is

qxp is a minimalist, e2e-encrypted IM app for small circles (friends &
families), built on its own **QXP protocol**.

Shape: one recovery seed derives a profile signing key and decryption key;
the same profile keys live on every device. Peer trust is established by an
independent QR/link handshake. HTTPS relays are identity-blind,
capability-based mailboxes for opaque per-recipient delivery packets and
encrypted objects. Relays know no profiles, contacts, conversations, groups,
or message kinds and may be replaced without migrating identity or history.
Groups are client-side and have one owner for sequential membership state.
The protocol deliberately omits forward secrecy, per-device keys,
exactly-once delivery, server-side history, and metadata privacy.

Repo map (each top-level dir is its own git repo):

| Dir | What | Status |
|-----|------|--------|
| `spec/` | this folder: the protocol spec, feature catalog, assets | current |
| `../server/` | Existing pre-v0 server implementation | requires replacement |
| `../core/` | Existing pre-v0 client engine + JSON-RPC | requires replacement |
| `../tui/` | Protocol proof-of-concept client | requires replacement |
| `../desktop/` | Tauri 2 + Svelte client | blocked on new core |
| `../ios/` | SwiftUI client | blocked on new core |
| `../relay/` | chatmail relay deploy (cmdeploy) | legacy, untouched until QXP ships |
| `../chatmail-core/` | deltachat-core-rust checkout | legacy reference |
| `../chain/` | rejected MegaETH prototype | archive |

## Spec folder contents

- `SPEC.md` — the QXP protocol, v0 draft. Wire-level: profile derivation,
  peer handshakes, capability relays, encrypted event envelopes, group state,
  opaque objects, device transfer, security limits, and non-goals.
- `FEATURES.md` — the product feature catalog (stable, append-only IDs;
  dispositions ✅ client-only / 🔁 QXP mechanism / ➕ new / ❌ retired). Backs the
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
2. Relay = disposable opaque mailbox, never identity or chat state.
3. Peer trust and relay membership are independent.
4. Chat semantics and history live on clients.
5. Complexity is accepted only for a demonstrated required behavior.
6. Small enough that a second implementation is realistic.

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
