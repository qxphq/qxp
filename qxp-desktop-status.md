# qxp-desktop — Feature Implementation Status

Tracks **qxp-desktop** implementation against [`SPEC.md`](./SPEC.md), the feature spec
extracted from the official Delta Chat clients.

- **Subject:** qxp-desktop — Tauri 2 app, Svelte 5 frontend (`qxp/frontend/`), Rust daemon
  (`qxp/server/`) bridging `deltachat-jsonrpc`. Version **0.17.2**.
- **Baseline:** `SPEC.md` — 414 feature IDs; this doc tracks **381** SPEC IDs (WEBXDC + CALL
  excluded, out of qxp-desktop scope) **plus 1 qxp-only extension row** (`COMPOSE-018` — GIF
  picker) for a total of **382 rows**. The `DT` column there (reference = official
  `deltachat-desktop`) is the target qxp-desktop is measured against.
- **Generated:** 2026-05-18, from an automated source scan of `qxp/frontend`, `qxp/server`,
  `qxp/src-tauri`.
- qxp-desktop is **pre-1.0** — most gaps are "not built yet", not deliberate omissions.

## Legend

| Symbol | Meaning |
|--------|---------|
| ✅ | Implemented — feature is wired into qxp-desktop's UI |
| 🚧 | Partial — partly built; the Note states the gap |
| ❌ | Missing — reference desktop (`SPEC.md` `DT` = ✅/🧪/⚠️) has it, qxp-desktop does not |
| ➖ | Not applicable — `SPEC.md` `DT` is ➖ or ❌ (reference desktop lacks it too) |

The `DT` column below repeats the `SPEC.md` reference-desktop status, so each row shows the
target next to qxp-desktop's actual state. A `DT ❌ / qxp ✅` row = qxp-desktop ahead of the
reference.

> Status is a source-scan snapshot at qxp v0.17.2. A feature that exists in `deltachat-core`
> but has no qxp UI is recorded `❌` — this tracks client/UI implementation.

## Out of scope

**WEBXDC** (19 IDs) and **CALL** (14 IDs) are out of scope for qxp-desktop — not planned.
Those two domains are omitted from this document entirely; see `SPEC.md` for their feature
definitions. This doc tracks the remaining **381 of the spec's 414** IDs.

## Summary

| | Count | % of 382 |
|---|------:|---------:|
| ✅ Implemented | 156 | 41% |
| 🚧 Partial | 78 | 20% |
| ❌ Missing | 113 | 30% |
| ➖ Not applicable | 35 | 9% |

Excluding the 35 N/A rows, **347 features apply** to qxp-desktop:
**156 done (45%)**, **234 done-or-partial (67%)**, **113 not started (33%)**.

### Coverage by domain

| Domain | ✅ | 🚧 | ❌ | ➖ | Done % (of applicable) |
|--------|---:|---:|---:|---:|-----------------------:|
| ACCT — Accounts & Profiles | 11 | 4 | 5 | 3 | 55% |
| ONB — Onboarding & Login | 17 | 4 | 7 | 0 | 61% |
| CONNECT — Connectivity | 5 | 2 | 4 | 3 | 45% |
| CHATLIST — Chat List | 14 | 3 | 4 | 1 | 67% |
| CHAT — Chat View & Actions | 17 | 5 | 11 | 2 | 52% |
| MSG — Message Types & Content | 18 | 5 | 10 | 1 | 55% |
| COMPOSE — Composer | 14 | 4 | 5 | 1 | 61% |
| GROUP — Groups & Channels | 9 | 4 | 5 | 1 | 50% |
| CONTACT — Contacts | 8 | 6 | 6 | 0 | 40% |
| ENCRYPT — Security & Encryption | 2 | 4 | 3 | 3 | 22% |
| QR — QR Codes & Secure Join | 9 | 4 | 2 | 0 | 60% |
| EPHEMERAL — Disappearing Messages | 0 | 5 | 0 | 0 | 0% |
| MEDIA — Media & Viewers | 6 | 5 | 6 | 1 | 35% |
| NOTIF — Notifications | 3 | 4 | 7 | 5 | 21% |
| SEARCH — Search | 1 | 3 | 4 | 0 | 13% |
| BACKUP — Backup & Multi-Device | 7 | 1 | 1 | 0 | 78% |
| SETTINGS — Settings & Appearance | 8 | 2 | 12 | 0 | 36% |
| INTEGRATION — OS Integrations | 3 | 6 | 9 | 8 | 17% |
| L10N — Localization & Accessibility | 2 | 3 | 3 | 2 | 25% |
| DEV — Developer & Debug | 2 | 4 | 9 | 4 | 13% |

### Largest gaps (whole areas unbuilt)

> WEBXDC and CALL are out of scope for qxp-desktop (see Out of scope above).

- **QR-driven onboarding.** DCACCOUNT, DCLOGIN and invite-scan signup all missing
  (`ONB-006/007/008/016`); no proxy config during onboarding (`ONB-014`).
- **OS shell integration.** No system tray, native menu bar, autostart, single-instance,
  multi-window, window-bounds persistence, always-on-top.
- **Notifications.** No Notifications settings section: no global toggle, content-privacy
  toggle, or mention/reaction/webxdc notifications. Only per-chat mute works.
- **Settings breadth.** Missing: language picker, custom themes, chat wallpaper, system font,
  BCC-self toggle, classic-emails mode, Enter-sends toggle, HTML remote-content.
- **Contact profile.** No standalone contact-profile view — cascades into missing status,
  last-seen text, verified-by, bot indicator, encryption info.
- **Message actions.** No message-info, resend, copy-image, save/bookmark, clear-chat,
  download-on-demand, per-message padlock, stickers.
- **No bundled help** (→ `SEARCH-006`, `L10N-008`, `DEV-014`); **no RTL layout** (`L10N-002`).

### Where qxp-desktop is ahead of the reference desktop

- `CHAT-018` — per-message multi-select with batch forward/copy/delete bar (`DT ❌`).
- `CONNECT-005.4` — share proxy as a QR code, not just a copyable URL (`DT ⚠️`).
- `COMPOSE-018` — built-in Giphy GIF picker with per-account recents, inline auto-render of bare
  giphy URLs in received messages, and label-swap of giphy URLs in chat-list / quote / notification
  surfaces (`DT ❌` — reference renders the `Gif` viewtype but ships no picker).

---

## ACCT — Accounts & Profiles

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| ACCT-001 | Multi-account support | ✅ | ✅ | `lib/state/accounts.svelte.ts` |
| ACCT-002 | Account list / switcher | ✅ | ✅ | avatar rail — `shell/NavTabs.svelte` |
| ACCT-002.1 | Per-account unread badge | ✅ | ✅ | `NavTabs.svelte` badge ← `profiles.svelte.ts`; test `08-multi-account/inactive-profile-badge.spec.ts` |
| ACCT-002.2 | Per-account muted indicator | ✅ | ✅ | `NavTabs.svelte` mute glyph ← `prefs.mutedAccounts`; test `08-multi-account/account-mute.spec.ts` |
| ACCT-002.3 | Per-account connectivity state | ✅ | ✅ | `NavTabs.svelte` footer `globe` icon (above proxy) ← `profiles.connectivity` for selected account (green/yellow/red) (sourced from `get_connectivity`, patched on `ConnectivityChanged`); single-icon design diverges from reference's per-tile dots — same info, calmer rail; global `ConnectionIndicator` still tracks RPC socket separately (see CONNECT-001); test `08-multi-account/account-connectivity.spec.ts` |
| ACCT-002.4 | Background-sync-disabled indicator | ✅ | ➖ | qxp has no selective background-sync (see CONNECT-009) |
| ACCT-002.5 | Account hover info tooltip | ✅ | ✅ | `NavTabs.svelte` custom hover card (300 ms delay) ← `profiles.list` — shows display name, addr, private tag, connectivity label; test `08-multi-account/account-tag-and-tooltip.spec.ts` |
| ACCT-002.6 | Manual account reordering | ✅ | ✅ | HTML5 drag-and-drop on `NavTabs` tiles ← `prefs.accountOrder` (local pref); order applied in `profiles.svelte.ts → refreshProfiles` via `applyAccountOrder`; test `08-multi-account/account-reorder.spec.ts` |
| ACCT-002.7 | Encrypted-database warning | ❌ | ➖ | DT=❌ |
| ACCT-003 | Add account | ✅ | ✅ | `App.svelte` `addAccount()` → onboarding |
| ACCT-004 | Switch active account | ✅ | ✅ | `App.svelte` `selectAccount()` |
| ACCT-004.1 | Switch account mid share/forward | ✅ | 🚧 | forward picker scoped to active account only |
| ACCT-005 | Delete account | ✅ | ✅ | `NavTabs` Remove / `Settings` logout → `remove_account` |
| ACCT-005.1 | Device-owner auth gate on delete | ❌ | ➖ | DT=❌; plain confirm dialog |
| ACCT-006 | Restore last-used account on startup | ✅ | ✅ | `accounts.svelte.ts` `refreshAccounts`; test `08-multi-account/restore-last-account.spec.ts` |
| ACCT-007 | Private profile tag/label | ✅ | ✅ | edited inline in Settings → Profile (`settings/Profile.svelte`) → `set_config(.., 'private_tag', ..)`; read via NavTabs hover card (see ACCT-002.5); test `08-multi-account/account-tag-and-tooltip.spec.ts` |
| ACCT-008 | Per-account mute | ✅ | ✅ | qxp-local pref `mutedAccounts` (no dc-core surface); NavTabs right-click → Mute / Unmute; `notifications.ts` suppresses banners; test `08-multi-account/account-mute.spec.ts` |
| ACCT-009 | Mark all account chats as read | ✅ | ✅ | NavTabs right-click → "Mark all as read" → `marknoticed_all_chats(id)`; test `08-multi-account/mark-all-read.spec.ts` |
| ACCT-010 | Edit own profile | ✅ | ✅ | `settings/Profile.svelte` |
| ACCT-010.1 | Display name | ✅ | ✅ | `Profile.svelte`; required in onboarding |
| ACCT-010.2 | Avatar set / crop / remove | ✅ | ✅ | crop via `lib/ImageCropperDialog.svelte` (canvas pan + wheel zoom, 192×192 PNG output); wired in `settings/Profile.svelte` + `info/ChatInfo.svelte`; test `09-settings/avatar-cropper.spec.ts` |
| ACCT-010.3 | Status / signature text | ✅ | ✅ | `Profile.svelte` `selfstatus` field |
| ACCT-011 | No-account / unconfigured state | ✅ | ✅ | `App.svelte` renders `Onboarding` |

## ONB — Onboarding & Login

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| ONB-001 | First-run welcome screen | ✅ | ✅ | `onboarding/Welcome.svelte` |
| ONB-002 | Instant onboarding (chatmail) | ✅ | ✅ | `onboarding/Instant.svelte`; default relay `qxp.chat` |
| ONB-002.1 | Set name + avatar during signup | ✅ | ✅ | `onboarding/Instant.svelte` avatar picker → `ImageCropperDialog` → uploaded path threaded into `createInstantAccount(name, undefined, avatarPath)` → `set_config(.., 'selfavatar', ..)`; test `01-onboarding/instant-with-avatar.spec.ts` |
| ONB-002.2 | Choose alternative chatmail server | ✅ | ✅ | Sign Up → "Use Other Server" menu (browser link to chatmail.at list + manual login). Matches reference `UseOtherServerDialog.tsx` scope; the missing "scan invitation code" entry is tracked under ONB-016. |
| ONB-002.3 | Custom chatmail server via QR | ✅ | ✅ | scan from Welcome / Instant alt menu → `SignupScan.svelte` → `dcaccount:` routes back to Instant with `prefilledQr` → `createInstantAccount(name, qr, avatar)`; shared `lib/QrScanArea.svelte`; test `01-onboarding/signup-scan.spec.ts` |
| ONB-002.4 | User agreement / privacy hint | ✅ | ✅ | `Instant.svelte` privacy-policy link |
| ONB-003 | Email + password login | ✅ | ✅ | `onboarding/ManualLogin.svelte` |
| ONB-004 | Provider database / hints | ✅ | ✅ | `ManualLogin.svelte` debounced `get_provider_info(0, addr)` → renders `before_login_hint` + overview link, red for status=3; test `01-onboarding/provider-hint.spec.ts` (aol.com fixture) |
| ONB-005 | Advanced server configuration | ✅ | ✅ | `ManualLogin.svelte` Advanced disclosure |
| ONB-005.1 | IMAP settings | ✅ | ✅ | `ManualLogin.svelte` |
| ONB-005.2 | SMTP settings | ✅ | ✅ | `ManualLogin.svelte` Advanced → SMTP fieldset has distinct `send_user` + `send_pw` inputs (blank = fall back to main email/pw); test `01-onboarding/manual-smtp-creds.spec.ts` |
| ONB-005.3 | Certificate-check mode | ✅ | ✅ | `ManualLogin.svelte` Select |
| ONB-005.4 | Security mode | ✅ | ✅ | `ManualLogin.svelte` Select |
| ONB-006 | QR account creation (DCACCOUNT) | ✅ | ✅ | covered by ONB-002.3 — `SignupScan.svelte` dispatches `dcaccount:` → Instant w/ prefilled QR → `createInstantAccount(.., qr, ..)`; test `01-onboarding/signup-scan.spec.ts` |
| ONB-007 | QR login (DCLOGIN) | ✅ | ✅ | `loginFromQr(qr)` in `state/onboarding.svelte.ts` → `set_config_from_qr` + `configure`; dispatch from `SignupScan.svelte`; test `01-onboarding/signup-scan.spec.ts` |
| ONB-008 | QR invite → onboarding + secure-join | ✅ | ✅ | `signupAndSecureJoin(name, qr, avatar)` chains `createInstantAccount` + `secure_join`; `SignupScan.svelte` detects `openpgp4fpr:` invite params + https `i.delta.chat` invites → routes to Instant w/ `prefilledInvite`; "Sign Up & Join" CTA; test `01-onboarding/signup-scan.spec.ts` |
| ONB-009 | Backup import from file | ✅ | ✅ | `onboarding/BackupImport.svelte` |
| ONB-010 | Add as second device | ✅ | ✅ | `onboarding/BackupReceive.svelte` |
| ONB-011 | "Backup too new" guard | ✅ | ✅ | `onboarding.svelte.ts` `receiveBackup` checks `backupTooNew`; test `01-onboarding/backup-too-new.spec.ts` |
| ONB-012 | Configure-progress UI | ✅ | ✅ | `onboarding/ProgressOverlay.svelte`; test `01-onboarding/configure-progress.spec.ts` (covers success + failure transitions) |
| ONB-013 | Transport management | ✅ | ✅ | `settings/Connectivity.svelte` Relays section |
| ONB-013.1 | Add transport via QR | ✅ | ✅ | "Paste Account Code" → `add_transport_from_qr` |
| ONB-013.2 | Edit transport credentials | ✅ | ✅ | `TransportForm.svelte` |
| ONB-013.3 | Set default sending transport | ✅ | ✅ | `Connectivity.svelte` `setDefault()` |
| ONB-013.4 | Hide transport from contacts | ✅ | ✅ | `set_transport_unpublished` |
| ONB-014 | Proxy config during onboarding | ✅ | ✅ | `Welcome.svelte` "Connection settings" → `ProxyDialog.svelte` stashes URL in `pendingProxy`; `runOnboardingFlow` applies via `set_config_from_qr` + `proxy_enabled=1` before configure; test `01-onboarding/proxy-during-onboarding.spec.ts` |
| ONB-015 | Cancel onboarding | ✅ | ✅ | `cancelOnboarding` aborts `configure` via `stop_ongoing_process`; `runOnboardingFlow` catch removes the half-configured account inline (the boot-time `purgeUnconfigured` is just a safety net for hard quits); test `01-onboarding/cancel-onboarding.spec.ts` |
| ONB-016 | Scan invitation code in signup | ✅ | ✅ | "Scan Invitation Code" entry in Welcome + Instant alt menus → `SignupScan.svelte` (uses shared `lib/QrScanArea.svelte`); dispatch handles `dcaccount:` (T014); `dclogin:` + non-signup kinds surface guard message; test `01-onboarding/signup-scan.spec.ts` |

## CONNECT — Connectivity & Networking

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CONNECT-001 | Connectivity status indicator | ✅ | ✅ | `NavTabs.svelte` radio-tower icon coloured by selected account's `get_connectivity` (covered by ACCT-002.3 / T003); RPC-socket pill kept as separate `ConnectionIndicator.svelte`; test `08-multi-account/account-connectivity.spec.ts` |
| CONNECT-002 | Connectivity detail report | ✅ | ✅ | `settings/Connectivity.svelte` consumes `get_connectivity_report` and renders per-relay rows; test `09-settings/connectivity-report.spec.ts` |
| CONNECT-003 | Network-change handling | ✅ | ✅ | `App.svelte` `online`/`offline` window listeners call `maybe_network` (140 ms debounce); test via `08-multi-account/account-connectivity.spec.ts` |
| CONNECT-004 | Reconnect on resume from sleep | ✅ | ✅ | `App.svelte` `focus` window listener + native `src-tauri/src/resume_from_sleep.rs` SystemTime-jump probe (emits `qxp:resume-from-sleep` → debounced `maybe_network`); bundled with CONNECT-003 |
| CONNECT-005 | Proxy configuration | ✅ | ✅ | `settings/Proxy.svelte` |
| CONNECT-005.1 | Add proxy by URL | ✅ | ✅ | `Proxy.svelte` `submitAdd()` |
| CONNECT-005.2 | Add proxy via QR scan | ✅ | ✅ | Settings → Proxy add dialog has "Scan QR" toggle → `lib/QrScanArea.svelte` → feeds `submitAdd`; test `09-settings/proxy-scan-add.spec.ts` |
| CONNECT-005.3 | Proxy from scanned `proxy:` QR | ✅ | ✅ | `QrDispatcher.svelte` proxy case; test `09-settings/proxy-qr-dispatch.spec.ts` |
| CONNECT-005.4 | Share proxy | ⚠️ | ✅ | `settings/ShareProxy.svelte` QR + link — beyond reference; test `09-settings/share-proxy.spec.ts` |
| CONNECT-006 | Reconnect / "Try now" action | ✅ | ✅ | `settings/Connectivity.svelte` "Try now" button → `maybe_network`; test `09-settings/connectivity-try-now.spec.ts` |
| CONNECT-007 | Multiple transports per account | ✅ | ✅ | `Connectivity.svelte` (= ONB-013) |
| CONNECT-008 | IMAP folder handling | ✅ | ➖ | legacy non-chatmail options; no qxp surface |
| CONNECT-009 | Background message sync | 🧪 | ➖ | no "sync all accounts" toggle |
| CONNECT-010 | Background fetch / push wakeups | ➖ | ➖ | iOS-only |

## CHATLIST — Chat List

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CHATLIST-001 | Chat list rendering | ✅ | 🚧 | renders all rows — not virtualized |
| CHATLIST-002 | Archived chats + archive view | ✅ | ✅ | `ChatListPane.svelte` `openArchive()` |
| CHATLIST-002.1 | Archive empty-state hint | ✅ | ✅ | `ChatListPane.svelte` branches archive vs inbox; test `02-chatlist/archive-empty-hint.spec.ts` |
| CHATLIST-003 | Pinned chats | ✅ | ✅ | `ChatRowMenu.svelte` → `set_chat_visibility` |
| CHATLIST-004 | Muted indicator | ✅ | ✅ | `ChatListRow.svelte` bell-off icon |
| CHATLIST-005 | Unread badges / counters | ✅ | ✅ | `ChatListRow.svelte` `.unread` |
| CHATLIST-006 | Delivery-status indicator on row | ✅ | ✅ | `ChatListRow.svelte` `stateGlyph`; `tests/specs/02-chatlist/delivery-status.spec.ts` |
| CHATLIST-007 | Contact-request / archived row labels | ✅ | ✅ | `ChatListRow.svelte` Request/Archived pills; `tests/specs/02-chatlist/row-labels.spec.ts` |
| CHATLIST-008 | Location-streaming row indicator | ⚠️ | ✅ | `ChatListRow.svelte` map-pin icon; `tests/specs/02-chatlist/location-indicator.spec.ts` |
| CHATLIST-008.1 | "Recently seen" avatar dot | ✅ | ✅ | `ChatListRow.svelte` `seenRecently`; `tests/specs/02-chatlist/recently-seen.spec.ts` |
| CHATLIST-009 | Mark chat read / unread | ✅ | ✅ | `ChatRowMenu.svelte` |
| CHATLIST-010 | Multi-select / edit mode | ✅ | ✅ | Ctrl/Shift+click multiselect + batch context menu (`ChatListPane.svelte`); `tests/specs/02-chatlist/multi-select.spec.ts` |
| CHATLIST-011 | Per-chat quick actions | ✅ | ✅ | right-click → `ChatRowMenu.svelte`; covered by `tests/specs/02-chatlist/{pin,mute,archive,delete,mark-unread}.spec.ts` |
| CHATLIST-012 | "Saved Messages" self-chat | ✅ | ✅ | `MainPane.svelte` `isSelfTalk`; `tests/specs/02-chatlist/saved-messages.spec.ts` |
| CHATLIST-013 | Device / system chat | ✅ | ✅ | `ChatListRow.svelte` `data-chat-kind` + device info glyph; `tests/specs/02-chatlist/device-chat.spec.ts` |
| CHATLIST-014 | New-chat entry point | ✅ | ✅ | compose button + Cmd/Ctrl+N |
| CHATLIST-015 | Chat-list search | ✅ | ✅ | `ChatListPane.svelte` `SearchField` |
| CHATLIST-016 | Add contact / join from search | ✅ | ✅ | `ChatListPane.svelte` synthetic email/invite search items; `tests/specs/02-chatlist/search-add-contact.spec.ts` |
| CHATLIST-017 | Live re-sort on new activity | ✅ | ✅ | `chatlist.svelte.ts` event-driven reload |
| CHATLIST-018 | Keyboard chat navigation | ✅ | ✅ | `lib/shortcuts.ts` SHORTCUTS table (next/prev chat, gallery, composer, settings) + About cheat sheet; `tests/specs/02-chatlist/keyboard-nav.spec.ts`, `tests/specs/03-messaging/chat-shortcuts.spec.ts`, `tests/specs/09-settings/shortcuts-cheatsheet.spec.ts` |
| CHATLIST-019 | Add/remove chat from widget | ❌ | ➖ | DT=❌ (iOS-only) |
| CHATLIST-020 | Aggregate unread on account button | ✅ | ✅ | `NavTabs.svelte` + dock badge; `tests/specs/08-multi-account/aggregate-unread.spec.ts` |

## CHAT — Chat View & Messaging Actions

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CHAT-001 | Open chat / message list | ✅ | ✅ | `chat/ChatView.svelte` + `lib/state/chat.svelte.ts` |
| CHAT-002 | Day-marker date dividers | ✅ | ✅ | `ChatView.svelte` `dayMarker()`; `tests/specs/03-messaging/day-marker.spec.ts` |
| CHAT-003 | Scroll-to-bottom button | ✅ | ✅ | `chat/ScrollToLatest.svelte` w/ unread count; `tests/specs/03-messaging/scroll-to-latest.spec.ts` |
| CHAT-004 | Scroll to first unread on open | ✅ | ✅ | `chat.svelte` `firstUnreadId` + `ChatView` scroll-to-unread; `tests/specs/03-messaging/open-at-first-unread.spec.ts` |
| CHAT-005 | Mark-as-read on view | ✅ | ✅ | `markNoticed()` on open / focus; covered by `tests/specs/02-chatlist/fresh-message-counter.spec.ts` |
| CHAT-006 | In-chat unread divider | ❌ | ➖ | DT=❌; day markers only |
| CHAT-007 | Jump to message | ✅ | ✅ | `lib/state/jump.ts` `jumpToMessage` + flash |
| CHAT-007.1 | Jump to quoted message | ✅ | ✅ | `MessageBubble.svelte` `onJumpQuote` |
| CHAT-007.2 | Jump-target back-stack | ✅ | ✅ | `chat.jumpStack` + ScrollToLatest back mode; `tests/specs/13-cross-cutting/jump-back-stack.spec.ts` |
| CHAT-007.3 | Go-to-original (saved/copied) | ✅ | ✅ | `jump.ts` jumpToOriginalMessage; `tests/specs/04-message-actions/save-message.spec.ts` |
| CHAT-008 | Reply / quote a message | ✅ | ✅ | `setReplyTo` + `QuoteBar.svelte` |
| CHAT-008.1 | Reply privately | ✅ | ✅ | `chatActions.replyPrivately` + cross-chat reply quote; `tests/specs/06-group-management/reply-privately.spec.ts` |
| CHAT-009 | Forward message(s) | ✅ | ✅ | `state/forward.svelte.ts` + `shell/ForwardFlow.svelte` |
| CHAT-009.1 | Swipe-to-reply | ❌ | ➖ | DT=❌ (touch gesture) |
| CHAT-010 | Message context menu | ✅ | ✅ | `chat/ContextMenu.svelte`; covered by `tests/specs/04-message-actions/reactions.spec.ts` (+reply/forward/save/…) |
| CHAT-011 | Delete message — for me | ✅ | ✅ | `DeleteMessageDialog.svelte` |
| CHAT-011.1 | Delete message — for everyone | ✅ | ✅ | `deleteMessagesForAll`, gated by `canRecallMessage` |
| CHAT-012 | Copy message text / link | ✅ | ✅ | `MessageBubble` hit-capture → targeted copy (selection/link/email/text); `tests/specs/04-message-actions/copy-link.spec.ts` |
| CHAT-012.1 | Copy image to clipboard | ✅ | ❌ | no `ClipboardItem`/`writeImage` |
| CHAT-013 | Message info / details | ✅ | ❌ | no message-info dialog / receipt UI |
| CHAT-014 | Resend failed message | ✅ | ❌ | failed bubble shows error only |
| CHAT-015 | Share message out of app | ⚠️ | 🚧 | FileCell download + lightbox; no OS share — ≈ reference |
| CHAT-016 | Save / unsave (bookmark) message | ✅ | ✅ | `chat.svelte` setMessageSaved (save_msgs / delete copy); `tests/specs/04-message-actions/save-message.spec.ts` |
| CHAT-017 | Saved-message back-reference | ✅ | ✅ | `originalMsgId` → go-to-original; `tests/specs/04-message-actions/save-message.spec.ts` |
| CHAT-018 | Multi-select messages | ❌ | ✅ | `ChatView.svelte` selection bar — beyond reference |
| CHAT-019 | Contact-request accept/block/delete bar | ✅ | ✅ | `chat/ContactRequestBar.svelte` |
| CHAT-020 | Chat header / title | ✅ | ✅ | `shell/MainPane.svelte` topbar |
| CHAT-021 | Contextual empty-chat message | ✅ | 🚧 | single generic empty state, not per chat-type |
| CHAT-022 | Search within current chat | ✅ | ✅ | `chat/InChatSearch.svelte` (Cmd/Ctrl+F) |
| CHAT-023 | Clear chat (delete all messages) | ✅ | ❌ | only delete-chat exists |
| CHAT-024 | Delete chat | ✅ | ✅ | `ChatInfo.svelte` / `DeleteChatDialog.svelte` |
| CHAT-025 | Per-chat background / wallpaper | ✅ | ❌ | no wallpaper feature |
| CHAT-026 | Tap avatar → contact profile | ✅ | 🚧 | header avatar → chat info; no per-message author avatar |
| CHAT-027 | Apps & media entry from chat | ✅ | ✅ | `ChatInfo.svelte` → `info/MediaBrowser.svelte` |
| CHAT-028 | Responsive single-pane mode | ✅ | ❌ | no 720px breakpoint |

## MSG — Message Types & Content

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| MSG-001 | Text messages | ✅ | ✅ | `MessageBubble.svelte` |
| MSG-002 | Enlarged emoji-only messages | ✅ | ✅ | `MessageBubble.svelte` `jumboCount` |
| MSG-003 | Link detection & open | ✅ | 🚧 | `format/linkify.ts`; no suspicious/punycode warning |
| MSG-003.1 | Email-address links | ✅ | ✅ | → `chatActions.openChatByEmail` |
| MSG-003.2 | Phone-number links | ✅ | ❌ | `tel:` rendered as plain link, not handled |
| MSG-003.3 | Hashtag links | ✅ | ❌ | no `#tag` detection |
| MSG-003.4 | Bot-command links | ✅ | ❌ | no `/command` detection |
| MSG-003.5 | Mention detection | ⚠️ | ➖ | DT=⚠️; qxp has no `@mention` detection |
| MSG-004 | Image messages | ✅ | ✅ | `chat/cells/ImageCell.svelte` |
| MSG-005 | GIF messages | ✅ | ✅ | `Gif` viewtype → `ImageCell` for attachment-shaped GIFs; bare giphy URLs sent as `Text` are auto-rendered inline by `MessageBubble.svelte` (gif detector `lib/gifs/giphy.ts:isGiphyUrl`) — `cacheGif()` (`lib/gifs/cache.ts`) downloads the asset through `/upload`, the resolved daemon path memoised in-memory + persisted in per-account `gifRecents` (`lib/gifs/recents.svelte.ts`); per-message dedup via `markGifMessageSeen` keeps the recents counter from re-inflating on history re-render; downstream surfaces (chat-list `summaryText2`, quote preview, notification body) route through `gifLabelOr()` so the raw cdn URL never leaks; test `03-messaging/gif.spec.ts` |
| MSG-006 | Video messages | ✅ | ✅ | `chat/cells/VideoCell.svelte` |
| MSG-007 | Audio-file messages | ✅ | ✅ | `chat/cells/AudioCell.svelte` |
| MSG-008 | Voice messages | ✅ | ✅ | `chat/cells/VoiceCell.svelte` (waveform + speed) |
| MSG-009 | File / document attachments | ✅ | ✅ | `chat/cells/FileCell.svelte` |
| MSG-010 | vCard / contact-card messages | ✅ | ✅ | `chat/cells/VcardCell.svelte` |
| MSG-011 | Sticker messages | ✅ | ❌ | no Sticker render branch — falls through to text |
| MSG-012 | Location / POI messages | 🧪 | 🚧 | `chat/cells/LocationCell.svelte` (OSM embed) |
| MSG-013 | Webxdc message bubble | ✅ | ❌ | no Webxdc branch — renders empty bubble |
| MSG-014 | Call messages | ✅ | ❌ | no Call branch |
| MSG-015 | Reactions on messages | ✅ | ✅ | `chat/ReactionsRow.svelte` |
| MSG-016 | Reaction detail (who reacted) | ✅ | ✅ | `chat/ReactionDetailSheet.svelte` |
| MSG-017 | System / info messages | ✅ | 🚧 | `chat/InfoMessage.svelte`; none interactive |
| MSG-018 | Forwarded-message indicator | ✅ | ✅ | `MessageBubble.svelte` `.forwarded` |
| MSG-019 | HTML email rendering | ✅ | ✅ | `chat/FullMessageOverlay.svelte` sandboxed iframe |
| MSG-020 | Quoted-reply rendering | ✅ | ✅ | `MessageBubble.svelte` `.quote` (no image preview) |
| MSG-021 | Override-sender-name | ✅ | ✅ | `message.overrideSenderName` used |
| MSG-022 | Delivery status icons | ✅ | ✅ | `messageStateGlyph` in `chat.svelte.ts` |
| MSG-023 | Read-receipt view count (channels) | ✅ | ❌ | no view-count UI |
| MSG-024 | Download-on-demand state | ✅ | ❌ | no partial-download bubble / Download button |
| MSG-025 | Per-message encryption indicator | ✅ | ❌ | `showPadlock` field exists, never rendered |
| MSG-026 | Edited-message indicator | ✅ | ✅ | `MessageBubble.svelte` `.edited-tag` |
| MSG-027 | Saved-message indicator | ✅ | ✅ | `MessageBubble` bookmark glyph (`savedMessageId`); `tests/specs/04-message-actions/save-message.spec.ts` |
| MSG-028 | Message timestamps | ✅ | 🚧 | shown but static, not live-updating |
| MSG-029 | Author avatar + name in groups | ✅ | 🚧 | colored name only; no per-message avatar, no tap→profile |

## COMPOSE — Composer

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| COMPOSE-001 | Multi-line text input | ✅ | ✅ | `chat/Composer.svelte` `autosize()` |
| COMPOSE-002 | Send button | ✅ | ✅ | `Composer.svelte` `canSend` |
| COMPOSE-002.1 | Configurable Enter-to-send | ✅ | ❌ | Enter-sends hardcoded; no toggle |
| COMPOSE-003 | Emoji picker | ✅ | ✅ | `chat/EmojiPicker.svelte` |
| COMPOSE-004 | Attachment menu | ✅ | 🚧 | `AttachMenu.svelte` has File + Contact only |
| COMPOSE-004.1 | Send image(s) | ✅ | 🚧 | via generic file picker; no confirm dialog |
| COMPOSE-004.2 | Send file/document | ✅ | ✅ | `stageAttachment` / `viewtypeForFile` |
| COMPOSE-004.3 | Send contact (vCard) | ✅ | ✅ | `ContactPickerModal` → `make_vcard` |
| COMPOSE-004.4 | Send webxdc app | ✅ | ❌ | no app picker / store |
| COMPOSE-004.5 | Camera capture | ⚠️ | ➖ | DT=⚠️; qxp uses file picker — matches |
| COMPOSE-005 | Sticker sending | ✅ | ❌ | no sticker picker |
| COMPOSE-006 | Voice-message recording | ✅ | ✅ | `Composer.svelte` + `lib/audio/recorder.ts` |
| COMPOSE-007 | Draft saving / restoring | ✅ | 🚧 | text persisted (localStorage); attachment/quote not |
| COMPOSE-008 | Paste image into composer | ✅ | ✅ | `Composer.onPaste` |
| COMPOSE-009 | Drag-and-drop attach | ✅ | ✅ | `lib/dragdrop.svelte.ts` |
| COMPOSE-010 | Attachment draft preview | ✅ | ✅ | `chat/AttachmentBar.svelte` |
| COMPOSE-011 | Reply / quote bar | ✅ | ✅ | `chat/QuoteBar.svelte` |
| COMPOSE-012 | Select reply-to via keyboard | ✅ | 🚧 | ArrowUp recalls last own msg into edit; no ↑/↓ cycling |
| COMPOSE-013 | Edit a sent message | ✅ | ✅ | `setEditing` → `send_edit_request` |
| COMPOSE-014 | Bot-command pre-fill | ✅ | ❌ | depends on missing MSG-003.4 |
| COMPOSE-015 | Send quick reaction | ✅ | ✅ | `ContextMenu.svelte` quick row + emoji picker |
| COMPOSE-016 | Read-only chat handling | ✅ | ✅ | `ChatView.svelte` `canSend` |
| COMPOSE-017 | Location streaming toggle in menu | 🧪 | ❌ | view-only; no own-location share toggle |
| COMPOSE-018 | GIF picker (Giphy search + recents) | ❌ | ✅ | qxp-only extension (no SPEC.md row — reference DT ships no picker). `chat/GifPicker.svelte` modal opens from composer footer (GIF chip icon, `lib/Icon.svelte` `gif` glyph); empty query → per-account recents grid sorted by use-count then last-used; non-empty → 300 ms-debounced Giphy `search` endpoint (`lib/gifs/giphy.ts`, `VITE_GIPHY_API_KEY` w/ public beta-key fallback, `fixed_height` rendition, `pg-13` rating, stale-response guard via `searchSeq`); right-click on a recent → Popover with Delete (also fires `forgetCachedGif` + `deleteDaemonFile`). On pick: `Composer.svelte:onPickGif` calls `cacheGif()` to stash bytes in the accounts dir and stages a `GifPendingPill` (`chat/GifPendingPill.svelte`) showing the thumb + search term; send fans out as a text-viewtype message whose body is the giphy URL (caption rides a second message so the gif detector sees a single-URL body). Recents persisted in localStorage (`qxp.web.gifRecents`, capped 200/account); per-message-seen set capped 1000/account (`qxp.web.gifRecentsSeen`); test `03-messaging/gif.spec.ts` covers the `Gif` viewtype round-trip (picker UX not yet covered) |

## GROUP — Groups, Channels, Broadcast, Mailing Lists

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| GROUP-001 | Create encrypted group | ✅ | ✅ | `ComposePane` → `ChooseMembers` → `GroupMetadata` |
| GROUP-001.1 | Auto-verified group on creation | ✅ | ✅ | `GroupMetadata.svelte` "Verified group" toggle |
| GROUP-002 | Create unencrypted "email" group | ✅ | ❌ | no unencrypted-group path |
| GROUP-003 | Create channel / broadcast | ✅ | 🚧 | `create_broadcast`; no recipient-privacy hint |
| GROUP-004 | Clone group/channel | ✅ | ❌ | no template prefill |
| GROUP-005 | Edit group/channel profile | ✅ | 🚧 | name + avatar editable; description not |
| GROUP-006 | Add members | ✅ | ✅ | `ChatInfo.svelte` add-member dialog |
| GROUP-006.1 | Remove members | ✅ | ✅ | `ChatInfo.svelte` `removeMember` |
| GROUP-007 | Member list | ✅ | ✅ | `ChatInfo.svelte`; members not tap→profile |
| GROUP-007.1 | Past-members section | ✅ | ❌ | `pastContactIds` fetched but no UI section |
| GROUP-008 | Leave group / channel | ✅ | ✅ | `ChatInfo.svelte` / `ChatRowMenu.svelte` |
| GROUP-009 | Group/channel QR invite | ✅ | ✅ | `ChatInfo.svelte` "Invite QR" → `QrShow.svelte` |
| GROUP-010 | Verified / protected groups | ✅ | 🚧 | creatable; no verified/protected badge shown |
| GROUP-011 | Channels (receiver side) | ✅ | ✅ | `InBroadcast` handled; join via QR |
| GROUP-011.1 | Channel view count for owner | ⚠️ | ❌ | no view-count rendering |
| GROUP-011.2 | Add channel members by QR | ✅ | ✅ | `QrShow.svelte` invite QR for `OutBroadcast` |
| GROUP-012 | Mailing-list chats | ✅ | 🚧 | `Mailinglist` type handled; no list-specific UI |
| GROUP-013 | Group description | ✅ | ❌ | input exists but discarded — "no JSON-RPC in core" |
| GROUP-014 | Broadcast subscriber sync | ✅ | ➖ | core/protocol-level; no DT-specific UI |

## CONTACT — Contacts

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CONTACT-001 | Contact list | ✅ | ✅ | `compose/ComposePane.svelte`; not virtualized |
| CONTACT-002 | Create new contact (classic email) | ✅ | ❌ | "New Contact" goes straight to QR scan |
| CONTACT-002.1 | Create contact via QR scan | ✅ | ✅ | `ComposePane` → `QrDispatcher.svelte` |
| CONTACT-003 | Edit contact name | ✅ | ❌ | no rename UI |
| CONTACT-004 | View contact profile | ✅ | 🚧 | no dedicated profile route; 1:1 `ChatInfo` is partial |
| CONTACT-005 | Contact profile actions | ✅ | 🚧 | only block + delete; no share/rename/encryption-info |
| CONTACT-006 | Block / unblock contact | ✅ | ✅ | `ChatInfo.svelte` + `BlockedContacts.svelte` |
| CONTACT-007 | Blocked-contacts list | ✅ | ✅ | `settings/BlockedContacts.svelte` |
| CONTACT-008 | Verified-contact indicator | ✅ | 🚧 | ✓ glyph in `ContactRow`; no "verified by" line |
| CONTACT-009 | Contact search | ✅ | ✅ | server-side `get_contacts` query |
| CONTACT-010 | Shared chats with a contact | ✅ | ✅ | `ChatInfo.svelte` "Shared Chats" |
| CONTACT-011 | Apps & media with a contact | ✅ | 🚧 | chat-scoped MediaBrowser, not contact-profile entry |
| CONTACT-012 | Delete contact | ✅ | ✅ | `ContactRowMenu.svelte` → `delete_contact` |
| CONTACT-013 | Start chat from contact | ✅ | ✅ | `create_chat_by_contact_id` |
| CONTACT-014 | Share a contact | ✅ | 🚧 | vCard share from composer; not from a profile |
| CONTACT-015 | Last-seen display | ✅ | ❌ | `lastSeen` on type; no "last seen" text |
| CONTACT-016 | Contact status / bio | ✅ | ❌ | `status` field never rendered |
| CONTACT-017 | Bot indicator | ✅ | ❌ | `isBot` field never rendered |
| CONTACT-018 | Encryption info per contact | ✅ | ❌ | no encryption-info dialog |
| CONTACT-019 | Invite friends (share invite link) | ✅ | 🚧 | own QR exists; no dedicated "Invite friends" action |

## ENCRYPT — Security & Encryption

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| ENCRYPT-001 | End-to-end encryption (default) | ✅ | ✅ | core-default, always-on |
| ENCRYPT-002 | Encryption-info dialog | ✅ | ❌ | no per-chat/contact encryption-info |
| ENCRYPT-003 | Verified keys / chat protection | ✅ | 🚧 | verified-group creation; no verified-by attribution |
| ENCRYPT-004 | Protection-status info | ✅ | ❌ | no protection-status surface |
| ENCRYPT-005 | Verified badge / icon | ✅ | 🚧 | ✓ glyph only in `compose/ContactRow.svelte` |
| ENCRYPT-006 | Fingerprint display & mismatch warning | ✅ | ❌ | generic error only; no fingerprint shown |
| ENCRYPT-007 | Read receipts (MDN) toggle | ✅ | ✅ | `settings/ChatsAndMedia.svelte` `mdns_enabled` |
| ENCRYPT-008 | Classic / unencrypted email handling | ✅ | 🚧 | "show classic emails" mode only; no email-group create |
| ENCRYPT-009 | Invalid-unencrypted-mail warning | ✅ | 🚧 | relies on generic core system message |
| ENCRYPT-010 | Secondary verified key handling | ✅ | ➖ | core-internal; no client UI |
| ENCRYPT-011 | Autocrypt setup message / key export | ❌ | ➖ | DT=❌ |
| ENCRYPT-012 | AEAP (address change) | 🧪 | ➖ | core-handled; no qxp UI |

## QR — QR Codes, Invites & Secure Join

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| QR-001 | Scan QR via camera | ✅ | ✅ | `qr/Scanner.svelte` (BarcodeDetector + jsQR) |
| QR-002 | Scan QR from image file | ✅ | ❌ | scanner is camera-only |
| QR-003 | Scan QR from clipboard | ✅ | 🚧 | pastes clipboard text only, not image |
| QR-004 | Show own QR code | ✅ | ✅ | `qr/QrShow.svelte` |
| QR-004.1 | Copy invite link | ✅ | ✅ | `QrShow.svelte` `copy()` |
| QR-004.2 | Share invite link | ✅ | 🚧 | copyable link; no OS share-sheet |
| QR-004.3 | Copy QR image to clipboard | ✅ | ❌ | only the link is copyable |
| QR-005 | Secure-join protocol | ✅ | ✅ | `QrDispatcher.svelte` → `secure_join` |
| QR-006 | Group / channel join QR | ✅ | ✅ | `QrDispatcher.svelte` |
| QR-007 | Withdraw QR invite | ✅ | ✅ | `QrShow.svelte` "Withdraw" |
| QR-008 | Revive QR invite | ✅ | ✅ | `QrDispatcher.svelte` revive kinds |
| QR-009 | QR URI-scheme processing | ✅ | ✅ | `QrDispatcher.svelte` `check_qr` |
| QR-010 | Fingerprint-mismatch warning | ✅ | 🚧 | generic error; no mismatch detail |
| QR-011 | Unknown-content fallback | ✅ | ✅ | `QrDispatcher.svelte` text/url copy/open |
| QR-012 | Tabbed scan/show QR UI | ✅ | 🚧 | show & scan are separate routes, not tabbed |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| EPHEMERAL-001 | Per-chat disappearing-message timer | ✅ | 🚧 | option set differs — has 30s/4w, missing 5w/1y |
| EPHEMERAL-001.1 | Timer-change system messages | ✅ | 🚧 | core-emitted, rendered generically |
| EPHEMERAL-002 | Auto-delete messages from device | ✅ | 🚧 | raw-seconds input, not named-duration picker |
| EPHEMERAL-003 | Auto-delete messages from server | ✅ | 🚧 | raw-seconds input |
| EPHEMERAL-004 | Deletion-count confirmation | ✅ | 🚧 | preview count shown; no explicit confirm-dialog gate |

## MEDIA — Media, Gallery & Viewers

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| MEDIA-001 | Per-chat gallery | ✅ | ✅ | `info/MediaBrowser.svelte` Gallery tab |
| MEDIA-002 | All-media browser | ✅ | 🚧 | Gallery/Audio/Files tabs; no webxdc tab |
| MEDIA-002.1 | Global (all-chats) media view | ✅ | ❌ | MediaBrowser is always chat-scoped |
| MEDIA-003 | Files / documents browser | ✅ | 🚧 | Files tab present; no filename search |
| MEDIA-004 | Fullscreen media viewer | ✅ | ✅ | `chat/ImageLightbox.svelte` |
| MEDIA-004.1 | Image zoom / pan | ✅ | ❌ | lightbox has no zoom/pan |
| MEDIA-004.2 | Prev/next media navigation | ✅ | ✅ | `ImageLightbox.svelte` chevrons + arrows |
| MEDIA-005 | Audio / video playback | ✅ | ✅ | lightbox + Audio/Video cells |
| MEDIA-006 | Voice-message playback | ✅ | ✅ | `chat/cells/VoiceCell.svelte` |
| MEDIA-007 | Global voice-message player | ✅ | ❌ | no persistent player below chat list |
| MEDIA-008 | Voice-message recorder | ✅ | ✅ | `lib/audio/recorder.ts` |
| MEDIA-009 | Image cropper | ✅ | ✅ | `lib/ImageCropperDialog.svelte`; consumed by self-avatar + group/channel avatar; test `09-settings/avatar-cropper.spec.ts` |
| MEDIA-010 | Open / save / export attachment | ✅ | 🚧 | download links on list tabs; not from viewer |
| MEDIA-011 | Gallery date header on scroll | ✅ | ❌ | no date grouping in grid |
| MEDIA-012 | Gallery item context menu | ✅ | 🚧 | right-click fires Delete only |
| MEDIA-013 | Fullscreen avatar view | ✅ | ❌ | avatars not tappable to enlarge |
| MEDIA-014 | Drag image out of app | ✅ | 🚧 | drag-in works; no drag-out |
| MEDIA-015 | Gallery aspect-ratio option | ✅ | ➖ | fixed `object-fit: cover`; minor DT-only option |

## NOTIF — Notifications

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| NOTIF-001 | Global notifications toggle | ✅ | ❌ | no Notifications settings section |
| NOTIF-002 | System (OS) notifications | ✅ | ✅ | `lib/notifications/notifications.ts` via plugin |
| NOTIF-003 | Per-chat mute with durations | ✅ | ✅ | `ChatRowMenu.svelte` `MUTE_OPTIONS` |
| NOTIF-004 | Mention notifications | ✅ | ❌ | subscribes to `IncomingMsg` only |
| NOTIF-005 | Call notifications toggle | ✅ | ➖ | calls absent in qxp |
| NOTIF-006 | Reaction notifications | ✅ | ❌ | no `IncomingReaction` subscription |
| NOTIF-007 | Webxdc notifications | ✅ | ❌ | none |
| NOTIF-008 | Notification grouping / threading | ✅ | 🚧 | OS-level per-chat tag only; no summary logic |
| NOTIF-009 | App badge / unread counter | ✅ | ✅ | dock badge via `src-tauri/main.rs` `set_badge` |
| NOTIF-010 | Push notifications | ❌ | ➖ | DT=❌ (desktop uses persistent IMAP) |
| NOTIF-011 | Notification Service Extension | ➖ | ➖ | iOS-only |
| NOTIF-011.1 | Silent badge-only notification | ➖ | ➖ | iOS-only |
| NOTIF-011.2 | Remote notification clearing | ✅ | 🚧 | suppresses only if chat active+focused; no cross-device clear |
| NOTIF-012 | Notification content privacy | ✅ | ❌ | body text always included |
| NOTIF-013 | Connectivity toast / banner | ✅ | 🚧 | footer pill = WebSocket state only; no reconnect |
| NOTIF-014 | In-app sound for open chat | ✅ | ❌ | no in-chat sound |
| NOTIF-015 | Notification-click navigation | ✅ | 🚧 | focus-drain queue; doesn't target the message |
| NOTIF-016 | Notification health diagnostics | ⚠️ | ❌ | none |
| NOTIF-017 | Notify-token in debug log | ➖ | ➖ | iOS-only |

## SEARCH — Search

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| SEARCH-001 | Global search | ✅ | 🚧 | chats + messages; no contacts section in global results |
| SEARCH-001.1 | Search-term highlighting | ✅ | ❌ | results render plain text, no `<mark>` |
| SEARCH-002 | In-chat message search | ✅ | ✅ | `chat/InChatSearch.svelte` |
| SEARCH-003 | Contact / member search | ✅ | 🚧 | works in pickers; matches not highlighted |
| SEARCH-004 | Gallery file search | ✅ | ❌ | Files tab has no search field |
| SEARCH-005 | App-store search | ✅ | ❌ | no webxdc store |
| SEARCH-006 | Help-page search | ✅ | ❌ | no bundled help |
| SEARCH-007 | Empty / no-result states | ✅ | 🚧 | chat-list + in-chat have them; global msg-search doesn't |

## BACKUP — Backup & Multi-Device

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| BACKUP-001 | Backup export to file | ✅ | ✅ | `settings/Backup.svelte` → `export_backup` |
| BACKUP-002 | Backup import from file | ✅ | ✅ | `onboarding/BackupImport.svelte` |
| BACKUP-003 | Backup transfer over local network | ✅ | ✅ | `AddSecondDevice.svelte` ↔ `BackupReceive.svelte` |
| BACKUP-003.1 | Transfer sender (provide backup) | ✅ | ✅ | `AddSecondDevice.svelte` staged progress |
| BACKUP-003.2 | Transfer receiver (scan QR) | ✅ | ✅ | `BackupReceive.svelte` camera + paste |
| BACKUP-003.3 | Copy transfer QR to clipboard | ✅ | ✅ | `AddSecondDevice.svelte` `copyCode` |
| BACKUP-003.4 | Transfer troubleshooting guidance | ✅ | ✅ | 3-step guidance list; no help link |
| BACKUP-004 | Multi-device message sync | ✅ | 🚧 | works via core `bcc_self`; no UI toggle |
| BACKUP-005 | "Backup too new" guard | ✅ | ❌ | import surfaces generic error only |

## SETTINGS — Settings & Appearance

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| SETTINGS-001 | Settings screen with sections | ✅ | ✅ | `settings/Settings.svelte` sidebar |
| SETTINGS-002 | Profile settings | ✅ | ✅ | `settings/Profile.svelte` |
| SETTINGS-003 | Light / dark / system theme | ✅ | ✅ | `settings/Appearance.svelte` |
| SETTINGS-004 | Custom themes | ✅ | ❌ | no theme-file loading |
| SETTINGS-005 | Chat background / wallpaper | ✅ | ❌ | no wallpaper feature |
| SETTINGS-006 | System-UI font option | ✅ | ❌ | none |
| SETTINGS-007 | UI zoom | ✅ | 🚧 | 4-step text-size scale; not UI zoom |
| SETTINGS-008 | Language selection | ✅ | ❌ | `prefs.language` exists; no Settings picker |
| SETTINGS-009 | Outgoing media quality | ✅ | ✅ | `ChatsAndMedia.svelte` `media_quality` |
| SETTINGS-010 | Download-on-demand size limit | ✅ | 🚧 | free-form bytes input, not named picker |
| SETTINGS-011 | Read receipts toggle | ✅ | ✅ | `ChatsAndMedia.svelte` `mdns_enabled` |
| SETTINGS-012 | Blocked-contacts management | ✅ | ✅ | `settings/BlockedContacts.svelte` |
| SETTINGS-013 | Auto-delete settings | ✅ | ✅ | `ChatsAndMedia.svelte` `delete_*_after` |
| SETTINGS-014 | Multi-device ("BCC self") toggle | ✅ | ❌ | no toggle in settings |
| SETTINGS-015 | "Show classic emails" mode | ✅ | ❌ | no setting |
| SETTINGS-016 | Enter-key-sends toggle | ✅ | ❌ | no toggle |
| SETTINGS-017 | HTML-email remote-content settings | ✅ | ❌ | none |
| SETTINGS-018 | Tray-icon toggle | ✅ | ❌ | no tray |
| SETTINGS-019 | Autostart / launch-on-login | ✅ | ❌ | no autostart |
| SETTINGS-020 | App version display | ✅ | ✅ | `settings/About.svelte` |
| SETTINGS-021 | Donate link | ⚠️ | ❌ | none |
| SETTINGS-022 | Window-bounds persistence | ✅ | ❌ | fixed window size; no save/restore |

## INTEGRATION — OS Integrations

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| INTEGRATION-001 | Receive shared content from OS | ✅ | ❌ | no argv file-open handling |
| INTEGRATION-001.1 | Direct-share target | ➖ | ➖ | iOS-only |
| INTEGRATION-002 | URI-scheme handling | ✅ | 🚧 | `plugin-deep-link`; fewer schemes than reference |
| INTEGRATION-003 | Universal / deep links | ✅ | 🚧 | custom schemes only; no https applink |
| INTEGRATION-004 | mailto handling | ✅ | ✅ | `lib/state/deepLink.svelte.ts` |
| INTEGRATION-005 | External-link safety | ✅ | 🚧 | scheme allowlist; no copy-link confirm / punycode warn |
| INTEGRATION-006 | Single-instance / instance reuse | ✅ | ❌ | no single-instance plugin |
| INTEGRATION-007 | Notification-click handling | ✅ | 🚧 | best-effort focus-drain; no real OS callback |
| INTEGRATION-008 | Drag-and-drop | ✅ | ✅ | `tauri.conf.json` `dragDropEnabled` + `dragdrop.svelte.ts` |
| INTEGRATION-009 | Spellcheck | ✅ | ➖ | webview-native; no qxp code |
| INTEGRATION-010 | Native menu bar | ✅ | ❌ | `src-tauri/main.rs` builds no menu |
| INTEGRATION-011 | System tray | ✅ | ❌ | no `TrayIcon` |
| INTEGRATION-012 | Minimize to tray | ✅ | ❌ | no tray |
| INTEGRATION-013 | Autostart / launch-on-login | ✅ | ❌ | no autostart plugin |
| INTEGRATION-014 | Multi-window | ✅ | ❌ | single `main` window; overlays only |
| INTEGRATION-015 | Content protection / screenshot block | 🧪 | ❌ | none |
| INTEGRATION-016 | Media-access permissions | ✅ | 🚧 | webview handles OS prompt; no management UI |
| INTEGRATION-017 | Cross-platform desktop targets | ✅ | 🚧 | single Tauri 2 build + headless mode |
| INTEGRATION-018 | macOS frameless title-bar handling | ✅ | ✅ | `titleBarStyle: Overlay` + drag regions |
| INTEGRATION-019 | Always-on-top window | ✅ | ❌ | no option |
| INTEGRATION-020 | Home-screen widget | ❌ | ➖ | DT=❌ (iOS-only) |
| INTEGRATION-021 | App Clip | ➖ | ➖ | iOS-only |
| INTEGRATION-022 | Files-app integration | ➖ | ➖ | iOS-only |
| INTEGRATION-023 | iCloud key-value store | ➖ | ➖ | iOS-only |
| INTEGRATION-024 | Siri / Intents donation | ➖ | ➖ | iOS-only |
| INTEGRATION-025 | App Group + shared keychain | ➖ | ➖ | iOS-only |

## L10N — Localization & Accessibility

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| L10N-001 | Multi-language localization | ✅ | ✅ | `lib/i18n/`; 22 locale files (reference ~47) |
| L10N-002 | RTL layout support | ✅ | ❌ | no `dir` / RTL handling |
| L10N-003 | Core stock-string localization | ✅ | 🚧 | never feeds app translations to core via `set_stock_translation` |
| L10N-004 | Dynamic font scaling | ⚠️ | 🚧 | 4-step text-scale picker — ≈ reference |
| L10N-005 | Screen-reader / accessibility | ✅ | ✅ | broad ARIA usage |
| L10N-006 | Accessibility-aware behaviors | ✅ | ❌ | no in-chat sound (see NOTIF-014) |
| L10N-007 | Keyboard-layout / IME-aware shortcuts | ✅ | 🚧 | `e.key` (browser default); no explicit non-Latin logic |
| L10N-008 | Localized bundled help | ✅ | ❌ | no bundled help |
| L10N-009 | High-contrast mode | ❌ | ➖ | DT=❌ |
| L10N-010 | Orientation support | ➖ | ➖ | iOS-only |

## DEV — Developer, Experimental & Debug

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| DEV-001 | Log viewer | ✅ | ✅ | `settings/Logs.svelte` — in-memory ring buffer |
| DEV-002 | Log file / folder access | ✅ | 🚧 | in-app copy only; no log file/folder |
| DEV-003 | Experimental-features panel | ✅ | ❌ | no experimental section |
| DEV-004 | About dialog | ✅ | ✅ | `settings/About.svelte` |
| DEV-005 | Storage-usage report | ⚠️ | ❌ | none |
| DEV-006 | On-demand location streaming | 🧪 | 🚧 | renders received locations; no own-location share |
| DEV-007 | Content protection toggle | 🧪 | ❌ | none |
| DEV-008 | Webxdc developer options | 🧪 | ❌ | none |
| DEV-009 | Encrypted-accounts experiment | ❌ | ➖ | DT=❌ (iOS-only) |
| DEV-010 | Dev mode | ✅ | ❌ | no `--devmode` equivalent |
| DEV-011 | Experimental JS/RPC console | ✅ | ❌ | no `window.exp` |
| DEV-012 | JSON-RPC call counter / profiling | ✅ | ❌ | none |
| DEV-013 | CLI flags | ✅ | 🚧 | only `RUST_LOG`; no theme/devmode/watch flags |
| DEV-014 | Bundled offline help | ✅ | ❌ | no bundled help |
| DEV-015 | NSE debug ring buffer | ➖ | ➖ | iOS-only |
| DEV-016 | Keyboard-shortcut system | ✅ | 🚧 | `lib/shortcuts.ts` — only 4 shortcuts |
| DEV-016.1 | Keyboard-shortcut cheat sheet | ✅ | ❌ | no help dialog |
| DEV-017 | Browser build target | 🧪 | ➖ | qxp ships no browser build |
| DEV-018 | Device-owner auth gate | ❌ | ➖ | DT=❌ (iOS-only) |

---

## Maintenance

- Feature IDs and rows mirror `SPEC.md`, except the out-of-scope WEBXDC and CALL domains.
  When `SPEC.md` gains an in-scope feature, add the matching row here.
- On a qxp-desktop change, update only the `qxp` cell and `Note`; re-tally the Summary.
- Regenerate from a fresh source scan when bumping past qxp v0.17.2.
- To bring WEBXDC or CALL back into scope, re-scan and re-add their sections from `SPEC.md`.
- A companion `qxp-ios-status.md` can track the iOS build against `SPEC.md`'s `iOS` column.
