# Plan: desktop migration — chatmail → QXP

Rewire the Tauri/Svelte desktop from `deltachat-jsonrpc` to `qxp-core`.
**No backwards compat, no DC traces left** (`grep -ri deltachat` ≈ 0).

Confirmed decisions (this supersedes the earlier draft):
- **Keep the UI; tailor it to qxp.** The rendering/compose/picker layer is
  protocol-agnostic in *purpose* — it shows messages, picks emoji, crops
  avatars. Edit those components in place to consume qxp shapes
  (`group_id: string`, `seq`, `sender_key`, `account_key`). **No id-bijection
  adapter** — components speak qxp natively. Delete a component only if it
  serves a DC-specific *feature* (below), never because it "looks unused."
- **Single profile** (DECISIONS D16): no account rail / switcher / add-second
  / per-account prefs. One account, derived from the daemon's single account.
- **No proxy** (CONNECT-005 retired).
- qxp-core as git submodule; onboarding prefills `https://api.qxp.chat`.
- Playwright suite **adapted, not gutted**: swap the chatmail-pool fixture for
  a local `qxp-server`; keep the specs and rewrite their assertions to qxp.

## 0. What survives unchanged

- **Tauri shell** (`src-tauri/`): spawns the daemon, window/tray. Drop only
  the DC URL-scheme deep links (`openpgp4fpr:`/`dcaccount:`/`dclogin:`).
- **`lib/rpc.ts`**: generic JSON-RPC-2.0/WS client — keep; add notification
  routing (`onNotification`) since qxp *pushes* events (DC polled them).
- **Design system** (`lib/*.svelte`): Button, Modal, Popover, Avatar,
  TextInput, SearchField, Settings rows, ConfirmDialog, Toast, Icon, …
- **Rendering/compose/picker UI** (the bulk): ChatView, MessageBubble + all
  cells, galleries, ImageLightbox, ReactionsRow, EmojiPicker, GifPicker,
  QuoteBar, Composer, AttachMenu, ChoosePeers/ContactPicker, ContactProfile,
  ChatInfo, locales/i18n, notifications. **All kept, rewired to qxp.**
- **Daemon HTTP sidecars**: `/file` + `/upload` (path-under-data-dir check).

## 1. Architecture after

```
src-tauri ─spawns─▶ qxp-web daemon ─owns─▶ qxp-core (single account)
frontend  ─ws /ws──▶  qxp_jsonrpc::dispatch + pushed event notifications
          ─http────▶  /file  /upload
libs/qxp-core = git submodule ssh://git@example.com/data/code/qxp-core
```

Events: core emitter → daemon → every WS client as
`{"method":"event","params": <CoreEvent>}`. CoreEvent is tagged
`{"type":"snake_case", …}` (see `qxp-core/src/events.rs`).

## 2. Phase D0 — foundation (daemon + submodule)  ✅ done

- [x] submodule swap `deltachat-core-rust` → `qxp-core`; `.gitmodules`, flake.
- [x] `server/`: `qxp-core` + `qxp-jsonrpc` deps; `ws.rs` hand-rolled
      dispatch loop + `accounts.emitter.subscribe()` → notification frames;
      `lib.rs` `AppState{accounts}`, `start_sync()` on boot; `file.rs`/`upload.rs`.
- DoD: `cargo build` clean; `/ws` answers `get_system_info`. ✅

## 3. Phase D1 — frontend boundary + state layer

- [x] `lib/rpc.ts`: add `onNotification(handler)`; route id-less frames
      with a `method` to it.
- [x] `lib/events.ts`: replace the DC `get_next_event_batch` poll loop with
      a qxp notification subscriber. Expose `onCoreEvent(type, handler)` over
      the CoreEvent union (`message_added`, `message_updated`, `chat_added`,
      `chat_updated`, `chatlist_changed`, `contacts_changed`, `typing`,
      `connectivity_changed`, `notice_prompt`, `commit_failed`).
- [x] Rewire state modules to qxp methods + shapes, **single-account**:
  - `accounts` → `list_accounts` (0/1), `create_account`, `login_account`,
    device link, `delete_account`. No `ids/configuredIds/selectedId` —
    one `account | null`. Delete the multi-account machinery.
  - `connectivity` ← `connectivity_changed`.
  - `chatlist` → `list_chats` (`group_id` string, `name`, `last_seq`,
    `unread`, `pinned`, `archived`); reload/patch on chat events.
  - `chat` → `get_messages{before_seq,limit}`, `send_text/media/reaction`,
    `edit_message`, `delete_message`, `mark_read`, `set_draft`, typing
    in/out. Message id is `(group_id, seq)`.
  - `contacts` → `list_contacts` (`account_key`, `address`, `name`,
    `local_name`, `verified`, `bot`); fold profiles/contactProfile/
    contactSearch in; verify + fingerprint via `get_encryption_info`/
    `get_fingerprint`.
  - `onboarding` → invite-create / phrase-login / device-link; `probe_server`
    for `name` → `name@domain` derivation (TUI UX).
  - `invites` (new) → `create_invite` / `redeem_invite`.
  - `search` → client-side over the loaded window (core FTS later).
- [x] Delete DC-feature-only state modules: `liveLocations` (location
      dropped), `logs` (DC event log), `profiles` (multi-account),
      `sharedChats`/`headerSubtitle`/`fullMessage`/`forward` → fold useful
      bits into `chat`/`contacts` or drop if DC-specific.

**Shape mapping (applies wherever a component reads daemon data):**

| DC | QXP |
|---|---|
| `chatId: number` | `group_id: string` (b64) |
| `msgId: number` | `seq: number` (per group) |
| contact id | `account_key: string` (b64) |
| `Message{text,file,quote,fromId,viewType…}` | `{seq, sender_key, type, body, has_blob, re_seq, fwd, edited, deleted, ts_ms, reactions}` |
| DC event enum | CoreEvent (tagged `type`) |

## 4. Phase D2 — screens

**Kept, rewired to qxp shapes** (edit components in place — selection,
routing, cells switch `chatId:number`→`group_id:string`, `msgId`→`seq`):
shell (App, panes, ChatListPane, ChatListRow, ConnectionIndicator —
**minus NavTabs/RailToggle**, single profile), chat (ChatView,
MessageBubble + media/file/voice cells, QuoteBar, ReactionsRow,
EmojiPicker, GifPicker, ImageLightbox, ScrollToLatest, InfoMessage,
DeleteMessageDialog, MessageGallery), compose (ChoosePeers/ContactPicker —
1:1 now, group when core grows the RPC), info (ContactProfile: fingerprint
+ verify + rename; ChatInfo), QrShow (render invite QR).

**Deleted — DC-specific *features* only:**
- multi-profile: NavTabs, RailToggle, ShareProxy, AddSecondDevice extras.
- account/transport: onboarding `Instant`/`ManualLogin`/`SignupScan`/
  `Backup{Import,Receive}` → replaced by invite/phrase/device-link;
  settings `TransportForm`, `Backup`, `Connectivity` report, `Logs`,
  `BlockedContacts` (QXP consent = invites), `Proxy`/`ShareProxy`.
- DC QR scan: `Scanner`/`QrDispatcher` (scan `dcaccount:`/`openpgp4fpr:`)
  → QXP invite scan/redeem. `QrShow` stays.
- location: live-location UI.

## 5. Core gaps this migration needs

Blocking (done in core):
- [x] `set_profile {name,bio}`, `set_chat_flags`, `delete_chat` (local),
      `set_verified` + `get_encryption_info`.
- [x] `get_avatar`-ish blob→cache path (deferred — avatars post-v1).

Deferrable (UI hides until core grows them): group create/add/remove RPCs
(core Phase 5), FTS search, backup export/import.

## 6. Phase D3 — cleanup

- [x] delete only the DC-feature screens/state above; **keep** pickers,
      galleries, emoji/gif, locales, notifications.
- [x] `rm -rf references/` (deltachat-desktop checkout).
- [x] `grep -ri "deltachat\|dclogin\|dcaccount\|openpgp4fpr"` → 0.
- [x] AGENTS.md / README rewritten for the QXP world; version bump **major**.

## 7. Phase D4 — tests

- [x] swap the chatmail-pool fixture for a local `qxp-server` (temp config
      like core's `tests/common`); mint registration invites via the CLI;
      onboard through the real UI; peers driven headlessly over RPC.
- [x] **keep the spec set**; rewrite assertions to qxp (group_id/seq, invite
      consent instead of contact-requests). Delete only specs for deleted
      DC features (transports, backup, blocked, live-location, DC QR).
- DoD: suite green headless.

## 8. Order & verification

D0 ✅ → D1 (boundary+state) → D2 (screens, vertical slices so svelte-check
stays green per slice) → D3 → D4. Each slice: `npm run check` + `make ui`
smoke. Final DoD: two desktop instances exchange messages against
api.qxp.chat, zero DC grep hits, Playwright green.

## Risks

1. **MessageBubble/ChatView + cells** thread the DC message object deeply —
   the bulk of the rewire. Convert by vertical slice (state + its components
   together) to keep the build green.
2. Resist group management before core Phase 5 — ship 1:1-first like the TUI.
3. Submodule: CI/dev must `git submodule update --init` — README.
