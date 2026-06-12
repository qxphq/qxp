# Plan: qxp-tui — first client, e2ee POC

Proves the dumb-client architecture and MLS e2ee using **only** the
`qxp-rpc-server` stdio JSON-RPC API (core plan §8). If the TUI needs an
RPC that doesn't exist, that's a core bug — file it in the API-gap
report, never work around it. Keep under ~2k lines.

**Depends on:** core Phases 0-2 (Phase 3 for demo steps 5-6; Phase 4
stretch), server S0-S1.

## 1. Crate & dependencies

```
tui/
  Cargo.toml             # binary `qxp-tui`
  src/
    main.rs              # arg parse (--data-dir, --server PATH), terminal setup
    rpc.rs               # child process + JSON-RPC client (see §2)
    app.rs               # AppState + update(msg) reducer
    views/
      onboarding.rs      # welcome / create / login screens
      chats.rs           # chat list pane
      chat.rs            # message list + composer
      invite.rs          # show own invite QR / paste invite
      devices.rs         # device list / link / revoke
      verify.rs          # fingerprint compare screen
    qr.rs                # QR → unicode half-block rendering
```

Dependencies: `ratatui`, `crossterm`, `serde_json`, `qrcode` (QR matrix
generation only; rendering is ours — hand-rolling QR encoding would be
absurd, dependency justified per methodology). No tokio: std threads.

## 2. RPC client (`rpc.rs`)

- Spawn `qxp-rpc-server --data-dir <dir>` as child; one writer thread
  (requests, LF-delimited JSON-RPC 2.0), one reader thread (responses +
  `"event"` notifications) feeding an `mpsc::channel<Incoming>`.
- `fn call(&self, method: &str, params: Value) -> Result<Value>` —
  blocking with 30s timeout, correlation by id.
- Notifications become `Incoming::Event(Value)` merged with key events in
  the main loop (`crossterm::event::poll` at 50ms tick).
- This module is deliberately reusable — it is the prototype for the
  desktop client's transport.

## 3. UI

Single-window, three layouts; global keys: `Ctrl-q` quit, `Tab` cycle
panes, `F1` help overlay.

| Screen | Trigger | Contents / keys |
|--------|---------|-----------------|
| Onboarding | no account | `[c]` create (paste invite URL) → shows recovery phrase once, requires typed "yes"; `[l]` login (server, address, phrase) |
| Main | default | left: chat list (`↑↓` select, `Enter` open, `p` pin, `a` archive, `m` mute menu 1h/8h/1d/7d/∞/off); right: chat view |
| Chat view | open chat | messages w/ sender, time, ✓ (acked) / ✓✓ (read), reactions inline, `[edited]`/`[deleted]` markers, reply preview; composer: `Enter` send, `r` reply to selected, `e` edit own, `x` delete own, `+`/`-` react 👍, `Esc` back. Typing line above composer when peer types |
| Invite | `i` from main | own invite QR (unicode) + URL; `v` paste/scan peer invite |
| Devices | `d` from main | list devices, `n` new-device QR payload (when run as second instance), `s` scan/paste payload to sign (existing device role), `k` revoke selected |
| Verify | `Enter` on contact | both fingerprints side-by-side, `y` mark verified |

Rendering rules: all state from `list_chats`/`get_messages`/notifications
— the TUI holds no derived protocol state beyond view models. Unknown
message types render as `[unsupported]`.

## 4. Demo script (= acceptance, two machines, one server)

Numbered steps map to RPC methods; the demo is automated as an
`expect`-style integration test (`tui/tests/demo.rs` drives two TUI
instances via pty) **and** performed manually for the recording.

1. **Onboard A and B** — `create_account(invite_url)` each; recovery
   phrase displayed once (ONB-002).
2. **Contact** — A shows invite (`create_invite` → QR), B redeems
   (`redeem_invite`) → DM appears both sides, B shows A verified-by-scan
   (QR-005).
3. **Chat** — text, reply, react, edit, delete-for-everyone, read ✓✓,
   typing indicator (CHAT-029, MSG-015/022/026, §3.2 debounce visible:
   scrolling fires ≤1 `read`/2s).
4. **Encryption info** — B's device list + fingerprint on A's verify
   screen (ENCRYPT-002/005).
5. **Link device** — A2 instance: `get_device_link_qr` → A1
   `start_device_link`; A2 converges (new messages only — FS line shown
   honestly); B sees A's 2 devices (ONB-007, Phase 3).
6. **Hygiene** — A1 revokes A2 (`revoke_device`); B's next message
   excludes A2 (ENCRYPT-013).
7. **Roles** — A creates group with B+C (`create_group`, `add_member`);
   A kicks C (`remove_member`) → C stops decrypting; C's roster attempt
   rejected `not_authorized`; zero-admin: A leaves → B auto-promoted
   (§3.3 rules, D14).
8. **Resilience** — kill network (`iptables`/airplane) mid-chat 60s;
   reconnect; no loss, no dupes (CONNECT-011); kill -9 the TUI,
   restart, history + cursor intact.
9. **Bot finale** — `examples/echo-bot.rs` (≤50 lines, same rpc.rs):
   registers with an invite, joins the group, answers `/echo …` (§4.7).

## 5. Exit criteria

- Demo test green in CI (steps 1-4, 7-9 automated; 5-6 manual until pty
  multi-instance is stable) and the manual run recorded.
- `grep -rE 'openmls|rusqlite|envelope|mls' tui/src/` → zero hits
  (protocol-blindness proof).
- **API-gap report** committed as `plans/tui-api-gap-report.md`:
  sections = Missing methods / Awkward shapes / Chatty sequences (N calls
  where 1 should do) / Event gaps (UI had to poll) / Verdict per gap
  (fix-in-core vs fine). This document is the primary input to
  `plans/desktop-migration.md`.

## After this POC

Write `plans/desktop-migration.md` (Svelte UI from `deltachat-jsonrpc` to
`qxp-jsonrpc`, reusing rpc.rs semantics) from the gap report; re-assess
iOS strategy (`qxp-ffi` Swift bridge vs rpc-server sidecar).
