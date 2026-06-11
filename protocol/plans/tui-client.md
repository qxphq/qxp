# Plan: qxp-tui — first client, e2ee POC

**Goal:** prove the dumb-client architecture and MLS e2ee end-to-end using
only the `qxp-core` public API, against real qxp-servers. A real (small)
client, not a test harness — if the TUI needs an API the RPC layer lacks,
that's a core bug, not something to work around.

**Depends on:** core-library.md Phases 0-3 (Phase 4 stretch), server.md S0-S1.

## Architecture rule

TUI talks to `qxp-rpc-server` over **stdio JSON-RPC** — the exact transport
desktop will use. No direct linking of `qxp-core`, even though it would be
easy. The POC validates the API surface desktop migration depends on.

```
qxp-tui (ratatui) ── spawns ──> qxp-rpc-server ── owns ──> qxp-core
                    stdio jsonrpc + event stream
```

Stack: `ratatui` + `crossterm`; thin jsonrpc client module (request/response
+ event subscription) — itself a reusable artifact for desktop migration.

## Demo script (= POC scope)

Two machines, two accounts, one server (single-server MVP — federation
deferred, `../FEDERATION.md`).

1. **Onboard:** create account via invite link (ONB-002), recovery phrase
   shown; set name (`profile`).
2. **Contact:** show own invite QR (ASCII); peer scans → contact
   established + key verified in one step (QR-005, CONTACT-002.1).
3. **Chat:** 1:1 MLS messages with receipts (`read`), typing, reply (`re`),
   edit, react, delete-for-everyone (CHAT/MSG cores, CHAT-029).
4. **Verify state:** encryption info shows peer devices + verified badge
   (ENCRYPT-002/005).
5. **Multi-device:** link second device — it shows a QR, first device
   signs its cert (ONB-007, account key never moves) — new leaf appears
   for peer, both devices converge; pre-join history absent, displayed
   honestly (MLS forward secrecy documented).
6. **Device hygiene:** revoke the second device (ENCRYPT-013); peer's
   next message excludes it.
7. **Moderated group:** create 3-member group, set `policy: admins`,
   member's post rejected, admin's delivered (GROUP-015, §3.3).
8. **Resilience:** kill network mid-chat; cursor resume; no lost or
   duplicated messages (CONNECT-011).
9. **Bot finale:** 30-line echo-bot script registers headlessly with an
   invite and answers `/echo` in the group (§4.7) — proves the easy-bots
   promise.

Stretch (Phase 4): encrypted image, rendered as halfblocks or saved.

## Non-goals
Media gallery, search, settings beyond basics, themes, polish. Keep under
~2k lines.

## Exit criteria

- Demo script passes on two machines against one server.
- Zero protocol logic in TUI (grep test: no envelope/MLS types in
  `qxp-tui`).
- **API-gap report** written: every awkward or missing RPC — direct input
  to the desktop-migration plan.

## After this POC
Write `plans/desktop-migration.md` (Svelte UI: `deltachat-jsonrpc` →
`qxp-jsonrpc`) from the API-gap report; re-assess iOS strategy
(`qxp-ffi` Swift bridge vs rpc-server sidecar).
