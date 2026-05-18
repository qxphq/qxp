# qxp-desktop — Feature Implementation Status

Tracks **qxp-desktop** implementation against [`SPEC.md`](./SPEC.md), the feature spec
extracted from the official Delta Chat clients.

- **Subject:** qxp-desktop — Tauri 2 app, Svelte 5 frontend (`qxp/frontend/`), Rust daemon
  (`qxp/server/`) bridging `deltachat-jsonrpc`. Version **0.17.2**.
- **Baseline:** `SPEC.md` — 414 feature IDs. The `DT` column there (reference = official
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

## Summary

| | Count | % of 414 |
|---|------:|---------:|
| ✅ Implemented | 155 | 37% |
| 🚧 Partial | 79 | 19% |
| ❌ Missing | 136 | 33% |
| ➖ Not applicable | 44 | 11% |

Excluding the 44 N/A rows, **370 features apply** to qxp-desktop: **155 done (42%)**,
**234 done-or-partial (63%)**, **136 not started (37%)**.

### Coverage by domain

| Domain | ✅ | 🚧 | ❌ | ➖ | Done % (of applicable) |
|--------|---:|---:|---:|---:|-----------------------:|
| ACCT — Accounts & Profiles | 11 | 4 | 5 | 3 | 55% |
| ONB — Onboarding & Login | 17 | 4 | 7 | 0 | 61% |
| CONNECT — Connectivity | 5 | 2 | 4 | 3 | 45% |
| CHATLIST — Chat List | 14 | 3 | 4 | 1 | 67% |
| CHAT — Chat View & Actions | 17 | 5 | 11 | 2 | 52% |
| MSG — Message Types & Content | 18 | 5 | 10 | 1 | 55% |
| COMPOSE — Composer | 13 | 4 | 5 | 1 | 59% |
| GROUP — Groups & Channels | 9 | 4 | 5 | 1 | 50% |
| CONTACT — Contacts | 8 | 6 | 6 | 0 | 40% |
| ENCRYPT — Security & Encryption | 2 | 4 | 3 | 3 | 22% |
| QR — QR Codes & Secure Join | 9 | 4 | 2 | 0 | 60% |
| EPHEMERAL — Disappearing Messages | 0 | 5 | 0 | 0 | 0% |
| MEDIA — Media & Viewers | 6 | 5 | 6 | 1 | 35% |
| WEBXDC — Webxdc Apps | 0 | 0 | 13 | 6 | 0% |
| CALL — Calls | 0 | 1 | 10 | 3 | 0% |
| NOTIF — Notifications | 3 | 4 | 7 | 5 | 21% |
| SEARCH — Search | 1 | 3 | 4 | 0 | 13% |
| BACKUP — Backup & Multi-Device | 7 | 1 | 1 | 0 | 78% |
| SETTINGS — Settings & Appearance | 8 | 2 | 12 | 0 | 36% |
| INTEGRATION — OS Integrations | 3 | 6 | 9 | 8 | 17% |
| L10N — Localization & Accessibility | 2 | 3 | 3 | 2 | 25% |
| DEV — Developer & Debug | 2 | 4 | 9 | 4 | 13% |

### Largest gaps (whole areas unbuilt)

- **WEBXDC — 0/13.** No webxdc runtime, bubble, picker or store. Only an inert `'Webxdc'`
  viewtype string in `chat.svelte.ts`; such messages render as empty bubbles.
- **CALL — 0/14.** No audio/video calling, no WebRTC anywhere. (Reference desktop calls are
  Electron-only; qxp is Tauri.)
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

---

## ACCT — Accounts & Profiles

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| ACCT-001 | Multi-account support | ✅ | ✅ | `lib/state/accounts.svelte.ts` |
| ACCT-002 | Account list / switcher | ✅ | ✅ | avatar rail — `shell/NavTabs.svelte` |
| ACCT-002.1 | Per-account unread badge | ✅ | ✅ | `NavTabs.svelte` badge ← `profiles.svelte.ts` |
| ACCT-002.2 | Per-account muted indicator | ✅ | ❌ | no mute glyph on account tiles |
| ACCT-002.3 | Per-account connectivity state | ✅ | ❌ | `ConnectionIndicator` is global, not per-account |
| ACCT-002.4 | Background-sync-disabled indicator | ✅ | ➖ | qxp has no selective background-sync (see CONNECT-009) |
| ACCT-002.5 | Account hover info tooltip | ✅ | 🚧 | native `title=` tooltip only; no rich hover card |
| ACCT-002.6 | Manual account reordering | ✅ | ❌ | fixed order; no reorder action |
| ACCT-002.7 | Encrypted-database warning | ❌ | ➖ | DT=❌ |
| ACCT-003 | Add account | ✅ | ✅ | `App.svelte` `addAccount()` → onboarding |
| ACCT-004 | Switch active account | ✅ | ✅ | `App.svelte` `selectAccount()` |
| ACCT-004.1 | Switch account mid share/forward | ✅ | 🚧 | forward picker scoped to active account only |
| ACCT-005 | Delete account | ✅ | ✅ | `NavTabs` Remove / `Settings` logout → `remove_account` |
| ACCT-005.1 | Device-owner auth gate on delete | ❌ | ➖ | DT=❌; plain confirm dialog |
| ACCT-006 | Restore last-used account on startup | ✅ | ✅ | `accounts.svelte.ts` `refreshAccounts` |
| ACCT-007 | Private profile tag/label | ✅ | 🚧 | `privateTag` plumbed in state but no UI to view/edit |
| ACCT-008 | Per-account mute | ✅ | ❌ | no account-level mute action |
| ACCT-009 | Mark all account chats as read | ✅ | ❌ | no mark-all action |
| ACCT-010 | Edit own profile | ✅ | ✅ | `settings/Profile.svelte` |
| ACCT-010.1 | Display name | ✅ | ✅ | `Profile.svelte`; required in onboarding |
| ACCT-010.2 | Avatar set / crop / remove | ✅ | 🚧 | set/remove work; no crop step |
| ACCT-010.3 | Status / signature text | ✅ | ✅ | `Profile.svelte` `selfstatus` field |
| ACCT-011 | No-account / unconfigured state | ✅ | ✅ | `App.svelte` renders `Onboarding` |

## ONB — Onboarding & Login

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| ONB-001 | First-run welcome screen | ✅ | ✅ | `onboarding/Welcome.svelte` |
| ONB-002 | Instant onboarding (chatmail) | ✅ | ✅ | `onboarding/Instant.svelte`; default relay `qxp.chat` |
| ONB-002.1 | Set name + avatar during signup | ✅ | 🚧 | name only; avatar set later in Profile |
| ONB-002.2 | Choose alternative chatmail server | ✅ | 🚧 | opens relay list in browser; no in-app pick |
| ONB-002.3 | Custom chatmail server via QR | ✅ | ❌ | `createInstantAccount` accepts `qr` arg no UI supplies |
| ONB-002.4 | User agreement / privacy hint | ✅ | ✅ | `Instant.svelte` privacy-policy link |
| ONB-003 | Email + password login | ✅ | ✅ | `onboarding/ManualLogin.svelte` |
| ONB-004 | Provider database / hints | ✅ | ❌ | no provider auto-detect / before-login hint |
| ONB-005 | Advanced server configuration | ✅ | ✅ | `ManualLogin.svelte` Advanced disclosure |
| ONB-005.1 | IMAP settings | ✅ | ✅ | `ManualLogin.svelte` |
| ONB-005.2 | SMTP settings | ✅ | 🚧 | no separate SMTP password/login (reuses main pw) |
| ONB-005.3 | Certificate-check mode | ✅ | ✅ | `ManualLogin.svelte` Select |
| ONB-005.4 | Security mode | ✅ | ✅ | `ManualLogin.svelte` Select |
| ONB-006 | QR account creation (DCACCOUNT) | ✅ | ❌ | no DCACCOUNT entry in onboarding |
| ONB-007 | QR login (DCLOGIN) | ✅ | ❌ | login is email+password only |
| ONB-008 | QR invite → onboarding + secure-join | ✅ | ❌ | no invite-scan entry in onboarding |
| ONB-009 | Backup import from file | ✅ | ✅ | `onboarding/BackupImport.svelte` |
| ONB-010 | Add as second device | ✅ | ✅ | `onboarding/BackupReceive.svelte` |
| ONB-011 | "Backup too new" guard | ✅ | ✅ | `onboarding.svelte.ts` `receiveBackup` checks `backupTooNew` |
| ONB-012 | Configure-progress UI | ✅ | ✅ | `onboarding/ProgressOverlay.svelte` |
| ONB-013 | Transport management | ✅ | ✅ | `settings/Connectivity.svelte` Relays section |
| ONB-013.1 | Add transport via QR | ✅ | ✅ | "Paste Account Code" → `add_transport_from_qr` |
| ONB-013.2 | Edit transport credentials | ✅ | ✅ | `TransportForm.svelte` |
| ONB-013.3 | Set default sending transport | ✅ | ✅ | `Connectivity.svelte` `setDefault()` |
| ONB-013.4 | Hide transport from contacts | ✅ | ✅ | `set_transport_unpublished` |
| ONB-014 | Proxy config during onboarding | ✅ | ❌ | proxy UI reachable only post-login |
| ONB-015 | Cancel onboarding | ✅ | 🚧 | `cancelOnboarding` exists; cleanup deferred to next boot |
| ONB-016 | Scan invitation code in signup | ✅ | ❌ | no scan-invite entry in Welcome |

## CONNECT — Connectivity & Networking

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CONNECT-001 | Connectivity status indicator | ✅ | 🚧 | indicator reflects RPC socket, not core IMAP connectivity |
| CONNECT-002 | Connectivity detail report | ✅ | 🚧 | qxp-specific structured report, not core HTML; equivalent |
| CONNECT-003 | Network-change handling | ✅ | ❌ | no `online`/`offline` / `maybe_network` |
| CONNECT-004 | Reconnect on resume from sleep | ✅ | ❌ | no resume/foreground network check |
| CONNECT-005 | Proxy configuration | ✅ | ✅ | `settings/Proxy.svelte` |
| CONNECT-005.1 | Add proxy by URL | ✅ | ✅ | `Proxy.svelte` `submitAdd()` |
| CONNECT-005.2 | Add proxy via QR scan | ✅ | ❌ | add dialog is text/URL only; no camera |
| CONNECT-005.3 | Proxy from scanned `proxy:` QR | ✅ | ✅ | `QrDispatcher.svelte` proxy case |
| CONNECT-005.4 | Share proxy | ⚠️ | ✅ | `settings/ShareProxy.svelte` QR + link — beyond reference |
| CONNECT-006 | Reconnect / "Try now" action | ✅ | ❌ | no user-facing reconnect button |
| CONNECT-007 | Multiple transports per account | ✅ | ✅ | `Connectivity.svelte` (= ONB-013) |
| CONNECT-008 | IMAP folder handling | ✅ | ➖ | legacy non-chatmail options; no qxp surface |
| CONNECT-009 | Background message sync | 🧪 | ➖ | no "sync all accounts" toggle |
| CONNECT-010 | Background fetch / push wakeups | ➖ | ➖ | iOS-only |

## CHATLIST — Chat List

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CHATLIST-001 | Chat list rendering | ✅ | 🚧 | renders all rows — not virtualized |
| CHATLIST-002 | Archived chats + archive view | ✅ | ✅ | `ChatListPane.svelte` `openArchive()` |
| CHATLIST-002.1 | Archive empty-state hint | ✅ | 🚧 | reuses generic empty state |
| CHATLIST-003 | Pinned chats | ✅ | ✅ | `ChatRowMenu.svelte` → `set_chat_visibility` |
| CHATLIST-004 | Muted indicator | ✅ | ✅ | `ChatListRow.svelte` bell-off icon |
| CHATLIST-005 | Unread badges / counters | ✅ | ✅ | `ChatListRow.svelte` `.unread` |
| CHATLIST-006 | Delivery-status indicator on row | ✅ | ✅ | `ChatListRow.svelte` `stateGlyph` |
| CHATLIST-007 | Contact-request / archived row labels | ✅ | ❌ | no in-row pills |
| CHATLIST-008 | Location-streaming row indicator | ⚠️ | ✅ | `ChatListRow.svelte` map-pin icon |
| CHATLIST-008.1 | "Recently seen" avatar dot | ✅ | ✅ | `ChatListRow.svelte` `seenRecently` |
| CHATLIST-009 | Mark chat read / unread | ✅ | ✅ | `ChatRowMenu.svelte` |
| CHATLIST-010 | Multi-select / edit mode | ✅ | ❌ | no batch-select UI |
| CHATLIST-011 | Per-chat quick actions | ✅ | ✅ | right-click → `ChatRowMenu.svelte` |
| CHATLIST-012 | "Saved Messages" self-chat | ✅ | ✅ | `MainPane.svelte` `isSelfTalk` |
| CHATLIST-013 | Device / system chat | ✅ | 🚧 | recognized but no special row styling |
| CHATLIST-014 | New-chat entry point | ✅ | ✅ | compose button + Cmd/Ctrl+N |
| CHATLIST-015 | Chat-list search | ✅ | ✅ | `ChatListPane.svelte` `SearchField` |
| CHATLIST-016 | Add contact / join from search | ✅ | ❌ | no synthetic "new email"/invite-link items |
| CHATLIST-017 | Live re-sort on new activity | ✅ | ✅ | `chatlist.svelte.ts` event-driven reload |
| CHATLIST-018 | Keyboard chat navigation | ✅ | ❌ | no next/prev-chat shortcuts |
| CHATLIST-019 | Add/remove chat from widget | ❌ | ➖ | DT=❌ (iOS-only) |
| CHATLIST-020 | Aggregate unread on account button | ✅ | ✅ | `NavTabs.svelte` + dock badge |

## CHAT — Chat View & Messaging Actions

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CHAT-001 | Open chat / message list | ✅ | ✅ | `chat/ChatView.svelte` + `lib/state/chat.svelte.ts` |
| CHAT-002 | Day-marker date dividers | ✅ | ✅ | `ChatView.svelte` `dayMarker()` |
| CHAT-003 | Scroll-to-bottom button | ✅ | ✅ | `chat/ScrollToLatest.svelte` w/ unread count |
| CHAT-004 | Scroll to first unread on open | ✅ | 🚧 | opens at newest msg, not first-unread |
| CHAT-005 | Mark-as-read on view | ✅ | ✅ | `markNoticed()` on open / focus |
| CHAT-006 | In-chat unread divider | ❌ | ➖ | DT=❌; day markers only |
| CHAT-007 | Jump to message | ✅ | ✅ | `lib/state/jump.ts` `jumpToMessage` + flash |
| CHAT-007.1 | Jump to quoted message | ✅ | ✅ | `MessageBubble.svelte` `onJumpQuote` |
| CHAT-007.2 | Jump-target back-stack | ✅ | ❌ | no return stack |
| CHAT-007.3 | Go-to-original (saved/copied) | ✅ | ❌ | depends on missing CHAT-016 |
| CHAT-008 | Reply / quote a message | ✅ | ✅ | `setReplyTo` + `QuoteBar.svelte` |
| CHAT-008.1 | Reply privately | ✅ | ❌ | context menu has Reply only |
| CHAT-009 | Forward message(s) | ✅ | ✅ | `state/forward.svelte.ts` + `shell/ForwardFlow.svelte` |
| CHAT-009.1 | Swipe-to-reply | ❌ | ➖ | DT=❌ (touch gesture) |
| CHAT-010 | Message context menu | ✅ | ✅ | `chat/ContextMenu.svelte` |
| CHAT-011 | Delete message — for me | ✅ | ✅ | `DeleteMessageDialog.svelte` |
| CHAT-011.1 | Delete message — for everyone | ✅ | ✅ | `deleteMessagesForAll`, gated by `canRecallMessage` |
| CHAT-012 | Copy message text / link | ✅ | 🚧 | copies full text only; no selection/link/email copy |
| CHAT-012.1 | Copy image to clipboard | ✅ | ❌ | no `ClipboardItem`/`writeImage` |
| CHAT-013 | Message info / details | ✅ | ❌ | no message-info dialog / receipt UI |
| CHAT-014 | Resend failed message | ✅ | ❌ | failed bubble shows error only |
| CHAT-015 | Share message out of app | ⚠️ | 🚧 | FileCell download + lightbox; no OS share — ≈ reference |
| CHAT-016 | Save / unsave (bookmark) message | ✅ | ❌ | no `save_msgs` / bookmark action |
| CHAT-017 | Saved-message back-reference | ✅ | ❌ | depends on CHAT-016 |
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
| MSG-005 | GIF messages | ✅ | ✅ | `Gif` viewtype → `ImageCell` |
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
| MSG-027 | Saved-message indicator | ✅ | ❌ | depends on missing CHAT-016 |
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
| MEDIA-009 | Image cropper | ✅ | ❌ | avatars uploaded as-is, no crop |
| MEDIA-010 | Open / save / export attachment | ✅ | 🚧 | download links on list tabs; not from viewer |
| MEDIA-011 | Gallery date header on scroll | ✅ | ❌ | no date grouping in grid |
| MEDIA-012 | Gallery item context menu | ✅ | 🚧 | right-click fires Delete only |
| MEDIA-013 | Fullscreen avatar view | ✅ | ❌ | avatars not tappable to enlarge |
| MEDIA-014 | Drag image out of app | ✅ | 🚧 | drag-in works; no drag-out |
| MEDIA-015 | Gallery aspect-ratio option | ✅ | ➖ | fixed `object-fit: cover`; minor DT-only option |

## WEBXDC — Webxdc Apps

> Confirmed absent across `frontend/`, `server/`, `src-tauri/` — only an inert `'Webxdc'`
> viewtype string exists. Entire domain unimplemented.

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| WEBXDC-001 | Run webxdc apps | ✅ | ❌ | no webxdc runtime / webview host |
| WEBXDC-002 | Webxdc message bubble | ✅ | ❌ | no Webxdc render branch |
| WEBXDC-003 | Webxdc status updates | ✅ | ❌ | none |
| WEBXDC-004 | Webxdc realtime channels | 🧪 | ➖ | none |
| WEBXDC-005 | Send webxdc to a chat | ✅ | ❌ | `AttachMenu` has no webxdc entry |
| WEBXDC-006 | Webxdc app picker | ✅ | ❌ | none |
| WEBXDC-007 | Webxdc app store | ✅ | ❌ | none |
| WEBXDC-007.1 | Configurable store URL | ❌ | ➖ | DT=❌ |
| WEBXDC-008 | Recently-used webxdc apps | ✅ | ❌ | none |
| WEBXDC-009 | Webxdc info / metadata | ✅ | ❌ | none |
| WEBXDC-009.1 | Source-code link | ✅ | ❌ | none |
| WEBXDC-010 | Webxdc info messages | ✅ | ❌ | none |
| WEBXDC-011 | Webxdc `sendToChat` | ✅ | ❌ | none |
| WEBXDC-012 | Webxdc `importFiles` | ✅ | ❌ | none |
| WEBXDC-013 | Webxdc notifications | ✅ | ❌ | none |
| WEBXDC-014 | Webxdc instance lifecycle cleanup | ✅ | ➖ | core-side; no qxp UI to need it |
| WEBXDC-015 | Webxdc devtools | 🧪 | ➖ | none |
| WEBXDC-016 | Webxdc → home-screen widget | ❌ | ➖ | DT=❌ (iOS-only) |
| WEBXDC-017 | Maps webxdc / location map | 🧪 | ➖ | none |

## CALL — Calls

> Confirmed absent — no WebRTC anywhere. (Reference desktop calls are Electron-only; qxp is Tauri.)

| ID | Feature | DT | qxp | Note |
|----|---------|----|----|------|
| CALL-001 | Audio & video calls (1:1) | ✅ | ❌ | no WebRTC |
| CALL-002 | Outgoing call | ✅ | ❌ | none |
| CALL-003 | Incoming call handling | ✅ | ❌ | none |
| CALL-003.1 | Answer-elsewhere handling | ✅ | ❌ | none |
| CALL-004 | In-call controls | ✅ | ❌ | none |
| CALL-005 | CallKit / system call UI | ➖ | ➖ | iOS-only |
| CALL-006 | VoIP push | ➖ | ➖ | iOS-only |
| CALL-007 | Picture-in-Picture | ❌ | ➖ | DT=❌ |
| CALL-008 | Dedicated call window/UI | ✅ | ❌ | none |
| CALL-009 | ICE / TURN servers | ✅ | 🚧 | `webrtcInstance` QR config plumbing only; no call uses it |
| CALL-010 | Call state in message bubble | ✅ | ❌ | no Call render branch |
| CALL-011 | Calls enable/disable setting | ✅ | ❌ | none |
| CALL-012 | Ringtone | ✅ | ❌ | none |
| CALL-013 | Camera-on/off call start | ✅ | ❌ | none |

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

- Feature IDs and rows mirror `SPEC.md` exactly — keep them in lock-step. When `SPEC.md`
  gains a feature, add the matching row here.
- On a qxp-desktop change, update only the `qxp` cell and `Note`; re-tally the Summary.
- Regenerate from a fresh source scan when bumping past qxp v0.17.2.
- A companion `qxp-ios-status.md` can track the iOS build against `SPEC.md`'s `iOS` column.
