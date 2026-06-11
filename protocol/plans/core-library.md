# Plan: qxp-core — Rust QXP engine

**Goal:** the Rust core library playing `deltachat-core-rust`'s role: owns
protocol, storage, e2ee, sync, chat semantics; emits events; exposes
JSON-RPC. Clients (TUI, desktop, iOS) are dumb renderers.

**Specs:** `../SPEC.md` (protocol), `../FEATURES.md` (feature IDs).
**Sibling:** `server.md` — qxp-server co-evolves phase-by-phase.

## Architecture

```
core/                      # top-level workspace
  qxp-core/                # the engine (lib)
  qxp-jsonrpc/             # typed API layer over the engine
  qxp-rpc-server/          # stdio JSON-RPC daemon (TUI/desktop entry)
  qxp-ffi/                 # cdylib + Swift bridge (iOS) — later
```

- `Accounts` manager → N account contexts, each its own SQLite DB
  (rusqlite; SQLCipher behind a feature, DEV-009). Event emitter per
  manager — same consumption shape clients already know.
- **DB is the source of truth for UI.** Clients see chats/messages/contacts
  from the DB, updated by events; sync reconciles into the DB; reads are
  offline-first. Clients never see envelopes or MLS.
- Blobs in per-account blobdir.

## Dependencies

| Concern | Choice | Notes |
|---------|--------|-------|
| E2EE | **OpenMLS** | Mature Rust MLS (RFC 9420), MIT/Apache. The XMPP plan's whole OMEMO-backend risk evaporates. Pinned suite per §2. |
| HTTP/WS | `reqwest` + `tokio-tungstenite` | |
| Storage | `rusqlite` + migrations module | |
| Crypto misc | `ed25519-dalek` (device/account keys), `aes-gcm` (blobs), `bip39` (recovery) | |

No protocol library to evaluate — the protocol is ours; qxp-core *is* the
reference client implementation.

## Phases

There is no plaintext phase: QXP has no unencrypted path, so MLS is in the
walking skeleton from the start. Each phase's exit criterion runs against
qxp-server (see `server.md` milestones).

### Phase 0 — Walking skeleton (vertical slice)
- Workspace + `qxp-core` + SQLite + event emitter + `qxp-rpc-server` stub.
- OpenMLS spike folded in: create account keys, register on dev server,
  create group-of-1, post + sync own `text` event, decrypt, store, emit.
- Exit: one account messages itself through a real server via RPC. Every
  layer exists end-to-end, however thin.

### Phase 1 — Accounts & devices
- Account create (invite, recovery phrase), login, delete (ACCT-001..006,
  ACCT-011, ONB-002/003/015). Device certs, device-add via account-key QR
  (ONB-007/010). Multi-account manager + events.
- Exit: two accounts, one with two devices, all authenticated; RPC surface
  for the account screens.

### Phase 2 — Sync & 1:1 messaging
- `/v1/sync` WebSocket client: cursor, at-least-once, dedup, reconnect
  (CONNECT-001..004, 009..011). Invites + contact establishment (§4.8,
  CONTACT-002/019, QR-005).
- 1:1 groups: KeyPackage publish/claim, welcome, MLS send/receive; chat
  list model (CHATLIST domain), drafts (COMPOSE-007).
- Content types: text, re/fwd, react, edit, delete, read, typing, profile,
  info (CHAT-005/008/009/011.1/029, MSG-001/015..018/020/022/026/028,
  COMPOSE-013/015, ACCT-010).
- Exit: two accounts on one server chat with receipts, typing, edit,
  react, reply surviving reconnects and restarts; second device converges
  from its own mailbox. (Federation deferred — `../FEDERATION.md`.)
- **TUI POC checkpoint** — see `tui-client.md`.

### Phase 3 — Verification & device hygiene
- Fingerprint verify flow (ENCRYPT-002..006), TOFU + strict mode
  (ENCRYPT-014), own-device list/revoke + eviction handling (ENCRYPT-013),
  cannot-encrypt info events (ENCRYPT-009).
- Exit: TUI demo script steps 4-6 (verify, multi-device, stale-device
  removal) pass.

### Phase 4 — Media
- Blob encrypt/upload/fetch with size gating (MSG-004..009, MSG-024,
  SETTINGS-009/010, §3.4); voice metadata; media tables for gallery
  (MEDIA domain is then pure client work).
- Exit: encrypted image + voice both directions, lazy fetch.

### Phase 5 — Groups & moderation
- Multi-member groups: roster commits, admin/member, policy enforcement
  client-side, kick/leave (GROUP-001/003/006..008/011/015, §3.3).
- Exit: 3-account encrypted group; moderated group read-only for members;
  offline member converges; epoch-conflict rebase exercised.

### Phase 6 — Push & mobile
- Push registration/deregistration, mute sync (NOTIF-003/010/018,
  ACCT-005 hook). NSE-shaped fetch path: resolve exactly `(group, seq)`.
- Exit: muted group zero push, unmuted push wakes a fetch that decrypts —
  against the real gateway (see `server.md` Phase G).

### Phase 7 — Parity sweep
- Backup export/import (BACKUP-001/002), device-transfer transport
  decision (BACKUP-003 🧪), self-group personal sync (CHATLIST-012,
  CONTACT-003), system chat, stock strings (L10N-003), search tables.
- First 🧪 content-type additions as needed (stickers, group profile) —
  each lands in `../SPEC.md` first, then here.
- Exit: `qxp-core-status.md` scan green on all phase-referenced IDs.

## Risks

1. **MLS operational edge cases** (welcome races, epoch conflicts under
   concurrency, KeyPackage exhaustion) — mitigated: server sequencing is
   designed for it (§2.1); Phase 5 exit exercises it deliberately.
2. **Two artifacts at once** (core + server) — mitigated: walking-skeleton
   first; server.md milestones are slaved to these phases.
3. **Scope gravity** — the catalog is large; Phases 0-3 are thin-sliced to
   reach the TUI POC before parity work starts.

## Non-goals
- Desktop/iOS migration (planned after TUI POC API-gap report).
- 🧪 catalog backlog beyond what Phase 7 pulls in.
- Calls, webxdc.
