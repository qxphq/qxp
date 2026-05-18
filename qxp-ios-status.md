# qxp-ios — Feature Implementation Status

Tracks **qxp-ios** implementation against [`SPEC.md`](./SPEC.md), the feature spec extracted
from the official Delta Chat clients. Companion to [`qxp-desktop-status.md`](./qxp-desktop-status.md).

- **Subject:** qxp-ios — native iOS app (SwiftUI + UIKit). App code `qxp-ios/qxp/`, share
  extension `qxp-ios/qxpShare/`, `Core/` bridges deltachat-core via `DcJsonRpc`. Version **0.1.0**.
- **Baseline:** `SPEC.md` — 414 feature IDs; this doc tracks **381** (WEBXDC + CALL excluded,
  out of qxp scope). The `iOS` column repeats the `SPEC.md` reference-iOS status (= official
  `deltachat-ios`) — the target qxp-ios is measured against.
- **Generated:** 2026-05-18, from an automated source scan of `qxp-ios/qxp` + `qxp-ios/qxpShare`.
- qxp-ios is **pre-1.0** (v0.1.0) — most gaps are "not built yet", not deliberate omissions.

## Legend

| Symbol | Meaning |
|--------|---------|
| ✅ | Implemented — feature is wired into qxp-ios's UI |
| 🚧 | Partial — partly built; the Note states the gap |
| ❌ | Missing — reference iOS (`SPEC.md` `iOS` = ✅/🧪/⚠️) has it, qxp-ios does not |
| ➖ | Not applicable — `SPEC.md` `iOS` is ➖ or ❌ (reference iOS lacks it too) |

A `iOS ❌ / qxp ✅` row = qxp-ios ahead of the reference.

> Status is a source-scan snapshot at qxp-ios v0.1.0. A feature that exists in `deltachat-core`
> but has no qxp-ios UI is recorded `❌` — this tracks client/UI implementation.

## Out of scope

**WEBXDC** (19 IDs) and **CALL** (14 IDs) are out of scope for qxp — not planned. Those two
domains are omitted from this document entirely; see `SPEC.md` for their feature definitions.
This doc tracks the remaining **381 of the spec's 414** IDs.

## Summary

| | Count | % of 381 |
|---|------:|---------:|
| ✅ Implemented | 213 | 56% |
| 🚧 Partial | 42 | 11% |
| ❌ Missing | 85 | 22% |
| ➖ Not applicable | 41 | 11% |

Excluding the 41 N/A rows, **340 features apply** to qxp-ios: **213 done (63%)**,
**255 done-or-partial (75%)**, **85 not started (25%)**.

> qxp-ios is materially further along than qxp-desktop (63% vs 45% of applicable features done).

### Coverage by domain

| Domain | ✅ | 🚧 | ❌ | ➖ | Done % (of applicable) |
|--------|---:|---:|---:|---:|-----------------------:|
| ACCT — Accounts & Profiles | 12 | 2 | 7 | 2 | 57% |
| ONB — Onboarding & Login | 28 | 0 | 0 | 0 | 100% |
| CONNECT — Connectivity | 10 | 1 | 3 | 0 | 71% |
| CHATLIST — Chat List | 16 | 2 | 3 | 1 | 76% |
| CHAT — Chat View & Actions | 19 | 3 | 12 | 1 | 56% |
| MSG — Message Types & Content | 15 | 7 | 12 | 0 | 44% |
| COMPOSE — Composer | 13 | 3 | 5 | 2 | 62% |
| GROUP — Groups & Channels | 13 | 1 | 4 | 1 | 72% |
| CONTACT — Contacts | 17 | 1 | 2 | 0 | 85% |
| ENCRYPT — Security & Encryption | 6 | 3 | 0 | 3 | 67% |
| QR — QR Codes & Secure Join | 11 | 1 | 3 | 0 | 73% |
| EPHEMERAL — Disappearing Messages | 5 | 0 | 0 | 0 | 100% |
| MEDIA — Media & Viewers | 10 | 2 | 4 | 2 | 63% |
| NOTIF — Notifications | 4 | 3 | 11 | 1 | 22% |
| SEARCH — Search | 4 | 0 | 3 | 1 | 57% |
| BACKUP — Backup & Multi-Device | 7 | 2 | 0 | 0 | 78% |
| SETTINGS — Settings & Appearance | 11 | 2 | 3 | 6 | 69% |
| INTEGRATION — OS Integrations | 8 | 3 | 4 | 11 | 53% |
| L10N — Localization & Accessibility | 2 | 3 | 3 | 2 | 25% |
| DEV — Developer & Debug | 2 | 3 | 6 | 8 | 18% |

### Largest gaps

- **NOTIF — 4/18.** Push is entirely unbuilt: no APNs registration, no Notification Service
  Extension. `qxp-ios/notifier/` is server-side deploy scaffolding only. Notifications are
  local-only (in-process while the app runs); no settings screen, no mention/reaction notifs.
- **L10N — 2/8.** English-only — `Localizable.xcstrings` ships just the `en` localization; no
  translations, no core stock-string wiring; RTL untested.
- **DEV — 2/11.** No experimental-features panel, no bundled help, no device-owner (Face ID)
  auth gate anywhere (`LocalAuthentication` unused).
- **MSG — 15/34.** No video messages, no HTML email, no saved-message indicator, no
  download-on-demand rendering, no phone/hashtag/bot-command/mention links, no override-
  sender-name, no channel view-count; GIF renders a static first frame.
- **Message actions.** Missing: message-info, resend, share-out, save/bookmark, copy-image,
  reply-privately, in-chat search, clear-chat, contact-request bar, contextual empty-chat.
- **No background sync / push wakeups** (CONNECT-009/010); **no universal links, widget,
  App Clip, iCloud KVS** (INTEGRATION).

### Where qxp-ios is ahead of the reference iOS client

- `SETTINGS-004` — full custom-theme engine (`AppearanceSettings.Theme` + `ThemeEditorView`); reference `iOS ❌`.
- `SETTINGS-003` — explicit light/dark/system theme picker; reference `iOS ⚠️` (system-follow only).
- `EPHEMERAL-003` — server-side auto-delete picker fully exposed; reference `iOS ⚠️` (device-side only).

---

## ACCT — Accounts & Profiles

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| ACCT-001 | Multi-account support | ✅ | ✅ | `Core/DcAccounts.swift` + `State/AppState+Accounts.swift` |
| ACCT-002 | Account list / switcher | ✅ | ✅ | `Views/ProfilesView.swift`, tap-to-switch |
| ACCT-002.1 | Per-account unread badge | ✅ | ✅ | `AccountInfo.unreadCount` in `ProfileRow` |
| ACCT-002.2 | Per-account muted indicator | ✅ | ❌ | no muted flag/indicator on account rows |
| ACCT-002.3 | Per-account connectivity state | ✅ | ❌ | no per-account connectivity shown |
| ACCT-002.4 | Background-sync-disabled indicator | ➖ | ➖ | iOS=➖ |
| ACCT-002.5 | Account hover info tooltip | ➖ | ➖ | iOS=➖ |
| ACCT-002.6 | Manual account reordering | ✅ | ❌ | no reorder in `ProfilesView` |
| ACCT-002.7 | Encrypted-database warning | ✅ | ❌ | no encrypted-DB handling/marker |
| ACCT-003 | Add account | ✅ | ✅ | `AppState.addAccount()` → `WelcomeView` |
| ACCT-004 | Switch active account | ✅ | ✅ | `AppState.switchAccount(id:)` |
| ACCT-004.1 | Switch account mid share/forward | ✅ | ✅ | `qxpShare/ShareSendController.swift` + `ChatPickerSheet` |
| ACCT-005 | Delete account | ✅ | ✅ | `AppState.removeAccount(id:)`; swipe-delete in `ProfilesView` |
| ACCT-005.1 | Device-owner auth gate on delete | ✅ | ❌ | no `LocalAuthentication`; plain confirm only |
| ACCT-006 | Restore last-used account on startup | ✅ | ✅ | `AppState.initialize()` → `accounts.getSelected()` |
| ACCT-007 | Private profile tag/label | ✅ | ❌ | no `private_tag` config/UI |
| ACCT-008 | Per-account mute | ✅ | ❌ | only per-chat mute |
| ACCT-009 | Mark all account chats as read | ⚠️ | 🚧 | per-chat swipe markRead only; no account-level / multi-select |
| ACCT-010 | Edit own profile | ✅ | ✅ | `Views/ProfileDetailsView.swift` |
| ACCT-010.1 | Display name | ✅ | ✅ | `ProfileDetailsView` |
| ACCT-010.2 | Avatar set / crop / remove | ✅ | 🚧 | set/remove via `AvatarPickerDialog`; no crop step |
| ACCT-010.3 | Status / signature text | ✅ | ✅ | `ProfileDetailsView` `selfstatus` |
| ACCT-011 | No-account / unconfigured state | ✅ | ✅ | `WelcomeView` when no configured account |

## ONB — Onboarding & Login

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| ONB-001 | First-run welcome screen | ✅ | ✅ | `Views/WelcomeView.swift` |
| ONB-002 | Instant onboarding (chatmail) | ✅ | ✅ | `InstantOnboardingView` + `AppState.createInstantAccount` |
| ONB-002.1 | Set name + avatar during signup | ✅ | ✅ | `InstantOnboardingViewModel` |
| ONB-002.2 | Choose alternative chatmail server | ✅ | ✅ | "Use Other Server" → `chatmail.at/relays` |
| ONB-002.3 | Custom chatmail server via QR | ✅ | ✅ | "Scan Invitation Code" → `ScanQrView`, accepts `dcaccount`/`dclogin` |
| ONB-002.4 | User agreement / privacy hint | ✅ | ✅ | `InstantOnboardingView` privacy link |
| ONB-003 | Email + password login | ✅ | ✅ | `Views/ManualLoginView.swift` |
| ONB-004 | Provider database / hints | ✅ | ✅ | `TransportFormView` provider section via `DcProvider` |
| ONB-005 | Advanced server configuration | ✅ | ✅ | `TransportFormView` "More options" |
| ONB-005.1 | IMAP settings | ✅ | ✅ | `TransportFormView` |
| ONB-005.2 | SMTP settings | ✅ | ✅ | `TransportFormView` |
| ONB-005.3 | Certificate-check mode | ✅ | ✅ | `TransportFormView` cert-check picker |
| ONB-005.4 | Security mode | ✅ | ✅ | `TransportFormView` security picker |
| ONB-006 | QR account creation (DCACCOUNT) | ✅ | ✅ | `ScanQrView` + `QrDispatch` |
| ONB-007 | QR login (DCLOGIN) | ✅ | ✅ | `ScanQrView` `.login` QR |
| ONB-008 | QR invite → onboarding + secure-join | ✅ | ✅ | `QrDispatch` verify-contact/group; `ScanQrView` invite |
| ONB-009 | Backup import from file | ✅ | ✅ | `WelcomeView` `.fileImporter` → `AppState.importBackup` |
| ONB-010 | Add as second device | ✅ | ✅ | `WelcomeView` receive-backup → `ScanQrView` → `AppState.receiveBackup` |
| ONB-011 | "Backup too new" guard | ✅ | ✅ | `ScanQrView` `tooNewMessage` alert |
| ONB-012 | Configure-progress UI | ✅ | ✅ | `Views/OnboardingProgressOverlay.swift` |
| ONB-013 | Transport management | ✅ | ✅ | `ConnectivityView` lists transports |
| ONB-013.1 | Add transport via QR | ✅ | ✅ | `ConnectivityView` → `ScanQrView(.addTransport)` |
| ONB-013.2 | Edit transport credentials | ✅ | ✅ | `TransportFormView(.edit)`; email locked |
| ONB-013.3 | Set default sending transport | ✅ | ✅ | `ConnectivityView.setDefaultTransport` |
| ONB-013.4 | Hide transport from contacts | ✅ | ✅ | `ConnectivityView` → `setTransportUnpublished` |
| ONB-014 | Proxy config during onboarding | ✅ | ✅ | `WelcomeView` toolbar shield → `ProxySettingsView` |
| ONB-015 | Cancel onboarding | ✅ | ✅ | `AppState.cancelOnboarding`; `WelcomeView` Cancel |
| ONB-016 | Scan invitation code in signup | ✅ | ✅ | `InstantOnboardingView` "Scan Invitation Code" |

## CONNECT — Connectivity & Networking

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| CONNECT-001 | Connectivity status indicator | ✅ | ✅ | `ChatListTableViewController` title; `ConnectivityView` |
| CONNECT-002 | Connectivity detail report | ✅ | ✅ | `ConnectivityView` parses `getConnectivityHtml()` |
| CONNECT-003 | Network-change handling | ✅ | ✅ | `AppState.handleScenePhase` → `maybeNetwork()` |
| CONNECT-004 | Reconnect on resume | ✅ | ✅ | `qxpApp` `scenePhase` `.active` → `maybeNetwork()` |
| CONNECT-005 | Proxy configuration | ✅ | ✅ | `Views/ProxySettingsView.swift` |
| CONNECT-005.1 | Add proxy by URL | ✅ | ✅ | `ProxySettingsView.addProxy` validates via `checkQr` |
| CONNECT-005.2 | Add proxy via QR scan | ✅ | ✅ | `QrDispatch.confirmUseProxy` from `ScanQrView` |
| CONNECT-005.3 | Proxy from scanned `proxy:` QR | ✅ | ✅ | `QrDispatch.analyze` → `confirmUseProxy` |
| CONNECT-005.4 | Share proxy | ✅ | ✅ | `Views/ShareProxyView.swift` (QR + ShareLink) |
| CONNECT-006 | Reconnect / "Try now" action | ✅ | ❌ | no user-triggered reconnect; `maybeNetwork` only on scene-phase |
| CONNECT-007 | Multiple transports per account | ✅ | ✅ | `ConnectivityView` list/edit/set-default/hide/remove |
| CONNECT-008 | IMAP folder handling | ⚠️ | 🚧 | core-handled; no qxp UI for folder options |
| CONNECT-009 | Background message sync | ✅ | ❌ | no `BGTaskScheduler`/background-refresh; `backgroundFetch` wrapper unused |
| CONNECT-010 | Background fetch / push wakeups | ✅ | ❌ | no `registerForRemoteNotifications`, no NSE |

## CHATLIST — Chat List

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| CHATLIST-001 | Chat list rendering | ✅ | ✅ | `Navigation/ChatListTableViewController.swift` + `Views/ChatListRow.swift` |
| CHATLIST-002 | Archived chats + archive view | ✅ | ✅ | `archivedOnly` mode + `router.pushArchived()` |
| CHATLIST-002.1 | Archive empty-state hint | ✅ | ✅ | "No Archived Chats" placeholder |
| CHATLIST-003 | Pinned chats | ✅ | ✅ | `ChatListViewModel.togglePin`; pin swipe + glyph |
| CHATLIST-004 | Muted indicator | ✅ | ✅ | `ChatListRow` `speaker.slash.fill` |
| CHATLIST-005 | Unread badges / counters | ✅ | ✅ | `ChatListRow` unread capsule |
| CHATLIST-006 | Delivery-status indicator on row | ✅ | ✅ | `ChatListRow.stateGlyph` |
| CHATLIST-007 | Contact-request / archived row labels | ✅ | ❌ | no in-row Request/Archived pills |
| CHATLIST-008 | Location-streaming row indicator | ✅ | ✅ | `ChatListRow` location icon |
| CHATLIST-008.1 | "Recently seen" avatar dot | ✅ | ✅ | `AvatarView(showRecentlySeen:)` |
| CHATLIST-009 | Mark chat read / unread | ✅ | 🚧 | mark-read swipe only; no mark-unread |
| CHATLIST-010 | Multi-select / edit mode | ✅ | ❌ | no batch-select / edit mode |
| CHATLIST-011 | Per-chat quick actions | ✅ | ✅ | swipe lanes + long-press context menu |
| CHATLIST-012 | "Saved Messages" self-chat | ✅ | ✅ | `isSelfTalk` handling |
| CHATLIST-013 | Device / system chat | ✅ | ✅ | `isDeviceTalk` handling |
| CHATLIST-014 | New-chat entry point | ✅ | ✅ | compose toolbar button → `ComposeView` |
| CHATLIST-015 | Chat-list search | ✅ | ✅ | `UISearchController` + `ChatListViewModel.updateSearch` |
| CHATLIST-016 | Add contact / join from search | ⚠️ | 🚧 | surfaces contacts; no hidden-contact-for-email handling |
| CHATLIST-017 | Live re-sort on new activity | ✅ | ✅ | `ChatListViewModel.onEvent` → `scheduleRefresh` |
| CHATLIST-018 | Keyboard chat navigation | ➖ | ➖ | iOS=➖ |
| CHATLIST-019 | Add/remove chat from widget | ✅ | ❌ | no home-screen widget |
| CHATLIST-020 | Aggregate unread on account button | ✅ | ✅ | `DcAccounts.getFreshMessagesCount()` |

## CHAT — Chat View & Messaging Actions

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| CHAT-001 | Open chat / message list | ✅ | ✅ | `Navigation/ChatViewController.swift` + `State/ChatViewModel.swift` |
| CHAT-002 | Day-marker date dividers | ✅ | ✅ | `DateHeaderCell` rows |
| CHAT-003 | Scroll-to-bottom button | ✅ | ✅ | `Chat/Views/ScrollDownButton.swift` |
| CHAT-004 | Scroll to first unread on open | ✅ | ✅ | `scrollToMessage(id: firstUnreadMessageId)` |
| CHAT-005 | Mark-as-read on view | ✅ | ✅ | `markSeenMessages` on viewport entry |
| CHAT-006 | In-chat unread divider | ✅ | ✅ | `NewMessagesCell` divider row |
| CHAT-007 | Jump to message | ✅ | ✅ | `scrollToMessage(animated:flash:)` |
| CHAT-007.1 | Jump to quoted message | ✅ | ✅ | `didTapQuote` → `scrollToMessage(flash:true)` |
| CHAT-007.2 | Jump-target back-stack | ⚠️ | ❌ | no jump-target back-stack |
| CHAT-007.3 | Go-to-original (saved/copied) | ✅ | 🚧 | quote-jump works; no save feature → no go-to-original button |
| CHAT-008 | Reply / quote a message | ✅ | ✅ | `viewModel.replyTo` from menu/swipe |
| CHAT-008.1 | Reply privately | ✅ | ❌ | no "Reply Privately" action |
| CHAT-009 | Forward message(s) | ✅ | ✅ | `beginForward` + `ChatPickerSheet`; single-account |
| CHAT-009.1 | Swipe-to-reply | ✅ | ✅ | leading swipe → `handleSwipeReplyGesture` |
| CHAT-010 | Message context menu | ✅ | ✅ | `makeMessageMenu` / `UIContextMenuConfiguration` |
| CHAT-011 | Delete message — for me | ✅ | ✅ | `presentDeleteConfirm` → `deleteMessages` |
| CHAT-011.1 | Delete message — for everyone | ✅ | ✅ | `canDeleteForEveryone` → `sendDeleteRequest` |
| CHAT-012 | Copy message text / link | ✅ | 🚧 | plain-text Copy only; no selection/link/email copy |
| CHAT-012.1 | Copy image to clipboard | ✅ | ❌ | no copy-image-to-clipboard |
| CHAT-013 | Message info / details | ✅ | ❌ | no message-info screen |
| CHAT-014 | Resend failed message | ✅ | ❌ | no resend action |
| CHAT-015 | Share message out of app | ✅ | ❌ | no OS share-sheet for a message |
| CHAT-016 | Save / unsave (bookmark) message | ✅ | ❌ | no save/bookmark |
| CHAT-017 | Saved-message back-reference | ✅ | ❌ | depends on missing CHAT-016 |
| CHAT-018 | Multi-select messages | ✅ | ✅ | selection mode + `ChatSelectionBar` batch ops |
| CHAT-019 | Contact-request accept/block/delete bar | ✅ | ❌ | no contact-request bar in chat |
| CHAT-020 | Chat header / title | ✅ | 🚧 | `ChatTitleView` avatar/name/icons; no adaptive subtitle |
| CHAT-021 | Contextual empty-chat message | ✅ | ❌ | no contextual empty-chat text |
| CHAT-022 | Search within current chat | ✅ | ❌ | no in-chat search UI |
| CHAT-023 | Clear chat (delete all messages) | ✅ | ❌ | only delete-chat exists |
| CHAT-024 | Delete chat | ✅ | ✅ | `ContactView`/`GroupInfoView` → `deleteChat` |
| CHAT-025 | Per-chat background / wallpaper | ✅ | ✅ | `WallpaperBackground` + `refreshWallpaper` |
| CHAT-026 | Tap avatar → contact profile | ✅ | ✅ | `didTapSender`/`didTapContact` → `router.pushContact` |
| CHAT-027 | Apps & media entry from chat | ✅ | ✅ | `router.pushChatMedia` → `ChatMediaView` |
| CHAT-028 | Responsive single-pane mode | ➖ | ➖ | iOS=➖ |

## MSG — Message Types & Content

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| MSG-001 | Text messages | ✅ | ✅ | `Chat/Cells/TextMessageCell.swift` |
| MSG-002 | Enlarged emoji-only messages | ⚠️ | ✅ | `isEmojiOnly` jumbomoji (≤5 clusters) |
| MSG-003 | Link detection & open | ✅ | 🚧 | `NSDataDetector(.link)`; no suspicious/punycode warning |
| MSG-003.1 | Email-address links | ✅ | ✅ | `mailto` taps → start/open chat |
| MSG-003.2 | Phone-number links | ✅ | ❌ | no phone-number detection |
| MSG-003.3 | Hashtag links | ✅ | ❌ | no `#hashtag` detection |
| MSG-003.4 | Bot-command links | ✅ | ❌ | no `/command` detection |
| MSG-003.5 | Mention detection | ✅ | ❌ | no `@mention` detection |
| MSG-004 | Image messages | ✅ | ✅ | `Chat/Cells/ImageMessageCell.swift` |
| MSG-005 | GIF messages | ✅ | 🚧 | routed to `ImageMessageCell` — static first frame, not animated |
| MSG-006 | Video messages | ✅ | ❌ | `.video` viewType falls through to text; no video cell/playback |
| MSG-007 | Audio-file messages | ✅ | ✅ | renders in `VoiceMessageCell` |
| MSG-008 | Voice messages | ✅ | ✅ | `Chat/Cells/VoiceMessageCell.swift` waveform + duration |
| MSG-009 | File / document attachments | ✅ | ✅ | `Chat/Cells/FileMessageCell.swift` |
| MSG-010 | vCard / contact-card messages | ✅ | ✅ | `ContactMessageCell`; `didTapContact` imports vCard |
| MSG-011 | Sticker messages | ✅ | 🚧 | routed to `ImageMessageCell` with a bubble (spec: no bubble) |
| MSG-012 | Location / POI messages | 🧪 | 🚧 | `LocationMessageCell`; live-location experimental |
| MSG-013 | Webxdc message bubble | ✅ | ❌ | no webxdc message cell |
| MSG-014 | Call messages | ✅ | ❌ | `.call` viewType falls to text; no call UI |
| MSG-015 | Reactions on messages | ✅ | ✅ | `ReactionsBarView` chips |
| MSG-016 | Reaction detail (who reacted) | ✅ | ✅ | `ReactionDetailSheet` |
| MSG-017 | System / info messages | ✅ | 🚧 | `InfoMessageCell`; non-interactive |
| MSG-018 | Forwarded-message indicator | ✅ | ✅ | `forwardedLabel` |
| MSG-019 | HTML email rendering | ✅ | ❌ | no `dc_get_msg_html`, no "Show full message" |
| MSG-020 | Quoted-reply rendering | ✅ | 🚧 | quote bar (author/text/image); no webxdc-quote preview |
| MSG-021 | Override-sender-name (`~name`) | ✅ | ❌ | `MessageItem` has no override field |
| MSG-022 | Delivery status icons | ✅ | ✅ | `MessageFooterView.stateIcon` |
| MSG-023 | Read-receipt view count (channels) | ✅ | ❌ | no channel view-count UI |
| MSG-024 | Download-on-demand state | ✅ | ❌ | `downloadState` read but never rendered |
| MSG-025 | Per-message encryption indicator | ⚠️ | 🚧 | conveyed via system messages + envelope icon; no per-bubble padlock |
| MSG-026 | Edited-message indicator | ✅ | ✅ | "edited" footer label |
| MSG-027 | Saved-message indicator | ✅ | ❌ | no `isSaved` field (saved messages absent) |
| MSG-028 | Message timestamps | ✅ | ✅ | `MessageFooterView` |
| MSG-029 | Author avatar + name in groups | ✅ | ✅ | colored sender name + avatar; tap → profile |

## COMPOSE — Composer

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| COMPOSE-001 | Multi-line text input | ✅ | ✅ | `Chat/Input/ChatInputTextView.swift` |
| COMPOSE-002 | Send button | ✅ | ✅ | `trailingButton`; `canSend` |
| COMPOSE-002.1 | Configurable Enter-to-send | ➖ | ➖ | iOS=➖ |
| COMPOSE-003 | Emoji picker | ⚠️ | 🚧 | system emoji keyboard; no in-app composer emoji picker |
| COMPOSE-004 | Attachment menu | ✅ | 🚧 | `ChatAttachmentPaneView`: photo/file/contact/location + camera/mic; no webxdc |
| COMPOSE-004.1 | Send image(s) | ✅ | ✅ | multi-select photos + confirm |
| COMPOSE-004.2 | Send file/document | ✅ | ✅ | file picker → `.file` |
| COMPOSE-004.3 | Send contact (vCard) | ✅ | ✅ | `ContactPicker` → `.vcard` |
| COMPOSE-004.4 | Send webxdc app | ✅ | ❌ | no webxdc send / app picker |
| COMPOSE-004.5 | Camera capture | ✅ | ✅ | `Views/CameraPicker.swift` |
| COMPOSE-005 | Sticker sending | ✅ | ❌ | images always sent as `.image`; no sticker send |
| COMPOSE-006 | Voice-message recording | ✅ | ✅ | `ChatViewModel+Voice.swift` + `Core/VoiceRecorder.swift` |
| COMPOSE-007 | Draft saving / restoring | ✅ | ✅ | `ChatViewModel+Drafts.swift` per-chat |
| COMPOSE-008 | Paste image into composer | ✅ | ❌ | no paste-image path |
| COMPOSE-009 | Drag-and-drop attach | ✅ | ❌ | no `UIDropInteraction` |
| COMPOSE-010 | Attachment draft preview | ✅ | ✅ | `draftRow`/`multiPhotoRow` preview + caption |
| COMPOSE-011 | Reply / quote bar | ✅ | ✅ | `replyRow` quote with cancel |
| COMPOSE-012 | Select reply-to via keyboard | ➖ | ➖ | iOS=➖ |
| COMPOSE-013 | Edit a sent message | ✅ | ✅ | `ChatViewModel+Edit.swift` inline edit |
| COMPOSE-014 | Bot-command pre-fill | ✅ | ❌ | no `/command` detection (see MSG-003.4) |
| COMPOSE-015 | Send quick reaction | ✅ | ✅ | quick-reaction set + `EmojiPickerSheet` |
| COMPOSE-016 | Read-only chat handling | ✅ | 🚧 | composer disabled, not hidden, when not sendable |
| COMPOSE-017 | Location streaming toggle in menu | 🧪 | ✅ | attachment-pane Location + `ChatViewModel+LiveLocation.swift` |

## GROUP — Groups, Channels, Broadcast, Mailing Lists

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| GROUP-001 | Create encrypted group | ✅ | ✅ | `Views/NewGroupView.swift` |
| GROUP-001.1 | Auto-verified group on creation | ✅ | ✅ | verified toggle → `createGroupChat(verified:)` |
| GROUP-002 | Create unencrypted "email" group | ✅ | ❌ | no unencrypted-group path |
| GROUP-003 | Create channel / broadcast | ✅ | ✅ | `Views/NewChannelView.swift` via `createBroadcast` |
| GROUP-004 | Clone group/channel | ✅ | ❌ | no clone / template-prefill |
| GROUP-005 | Edit group/channel profile | ✅ | ✅ | `Views/EditGroupView.swift` |
| GROUP-006 | Add members | ✅ | ✅ | `GroupInfoView` → `GroupMemberPicker`; no inline create-contact |
| GROUP-006.1 | Remove members | ✅ | ✅ | `GroupInfoView` swipe + confirm |
| GROUP-007 | Member list | ✅ | ✅ | `GroupInfoView`, tap → `pushContact` |
| GROUP-007.1 | Past-members section | ⚠️ | ❌ | no past-members section |
| GROUP-008 | Leave group / channel | ✅ | ✅ | `GroupInfoView` leave / leave-and-delete |
| GROUP-009 | Group/channel QR invite | ✅ | ✅ | `Views/GroupQrInviteView.swift` |
| GROUP-010 | Verified / protected groups | ✅ | ✅ | verified groups; `hasEncryption` gating |
| GROUP-011 | Channels (receiver side) | ✅ | ✅ | `inBroadcast` chat type handled |
| GROUP-011.1 | Channel view count for owner | ✅ | ❌ | no per-message channel view-count |
| GROUP-011.2 | Add channel members by QR | ✅ | ✅ | `GroupQrInviteView` for encrypted broadcast |
| GROUP-012 | Mailing-list chats | ✅ | 🚧 | `mailingList` type recognized; no list-specific UI |
| GROUP-013 | Group description | ✅ | ✅ | set on create + edit; system message |
| GROUP-014 | Broadcast subscriber sync | ✅ | ➖ | core/backup-side; no client UI |

## CONTACT — Contacts

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| CONTACT-001 | Contact list | ✅ | 🚧 | no dedicated screen; contacts folded into `Views/ComposeView.swift` |
| CONTACT-002 | Create new contact (classic email) | ✅ | ✅ | `Views/NewContactView.swift` |
| CONTACT-002.1 | Create contact via QR scan | ✅ | ✅ | "New Contact" → QR scanner → `QrDispatch` |
| CONTACT-003 | Edit contact name | ✅ | ✅ | `Views/EditContactView.swift` |
| CONTACT-004 | View contact profile | ✅ | ✅ | `Views/ContactView.swift` + `ContactSnapshot` |
| CONTACT-005 | Contact profile actions | ✅ | ✅ | edit name, encryption info, block; no share |
| CONTACT-006 | Block / unblock contact | ✅ | ✅ | `ContactView` block/unblock + confirm |
| CONTACT-007 | Blocked-contacts list | ✅ | ✅ | `Views/BlockedContactsView.swift` |
| CONTACT-008 | Verified-contact indicator | ✅ | ✅ | `ContactView` "Introduced by X", verifier tappable |
| CONTACT-009 | Contact search | ✅ | ✅ | search in pickers; no match highlighting |
| CONTACT-010 | Shared chats with a contact | ✅ | ✅ | `ContactView` "Shared Chats" |
| CONTACT-011 | Apps & media with a contact | ✅ | ✅ | `ContactView` "Media, Audio & Files" → `pushChatMedia` |
| CONTACT-012 | Delete contact | ✅ | ❌ | no delete-contact action (only delete-chat) |
| CONTACT-013 | Start chat from contact | ✅ | ✅ | `ContactView` "Send Message" → `createChatByContactId` |
| CONTACT-014 | Share a contact | ✅ | ✅ | vCard via `ContactPicker` → `makeVcard` |
| CONTACT-015 | Last-seen display | ✅ | ✅ | `ContactSnapshot` lastSeenText |
| CONTACT-016 | Contact status / bio | ✅ | ✅ | `ContactView` description section |
| CONTACT-017 | Bot indicator | ✅ | ❌ | no bot indicator; `DcContact` has no `isBot` |
| CONTACT-018 | Encryption info per contact | ✅ | ✅ | `ContactView` → `getContactEncrinfo` |
| CONTACT-019 | Invite friends (share invite link) | ✅ | ✅ | `Views/QrShowView.swift` invite QR + ShareLink |

## ENCRYPT — Security & Encryption

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| ENCRYPT-001 | End-to-end encryption (default) | ✅ | ✅ | core-default, always-on |
| ENCRYPT-002 | Encryption-info dialog | ✅ | ✅ | `ContactView` `getContactEncrinfo` |
| ENCRYPT-003 | Verified keys / chat protection | ✅ | ✅ | verified group creation + "Introduced by" attribution |
| ENCRYPT-004 | Protection-status info | ✅ | 🚧 | via system messages; no interactive learn-more |
| ENCRYPT-005 | Verified badge / icon | ✅ | 🚧 | badge in `ContactView`/`GroupInfoView` only; absent from chat list/title |
| ENCRYPT-006 | Fingerprint display & mismatch warning | ✅ | ✅ | match/mismatch via `QrDispatch` |
| ENCRYPT-007 | Read receipts (MDN) toggle | ✅ | ✅ | `Views/ChatsSettingsView.swift` `mdns_enabled` |
| ENCRYPT-008 | Classic / unencrypted email handling | ✅ | 🚧 | classic-email receive + `isChatmail` gating; no unencrypted email group |
| ENCRYPT-009 | Invalid-unencrypted-mail warning | ✅ | ✅ | core system message via `InfoMessageCell` |
| ENCRYPT-010 | Secondary verified key handling | ✅ | ➖ | core-internal; no client UI |
| ENCRYPT-011 | Autocrypt setup message / key export | ❌ | ➖ | iOS=❌ |
| ENCRYPT-012 | AEAP (address change) | 🧪 | ➖ | core-automatic; no qxp UI |

## QR — QR Codes, Invites & Secure Join

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| QR-001 | Scan QR via camera | ✅ | ✅ | `Views/ScanQrView.swift` (`DataScannerViewController`) |
| QR-002 | Scan QR from image file | ⚠️ | ❌ | no scan-from-image path |
| QR-003 | Scan QR from clipboard | ✅ | 🚧 | `PasteButton` reads text only, not image |
| QR-004 | Show own QR code | ✅ | ✅ | `Views/QrShowView.swift` + `QrCodeImage` |
| QR-004.1 | Copy invite link | ✅ | ✅ | `QrShowView.copy()` + confirmation |
| QR-004.2 | Share invite link | ✅ | ✅ | `ShareLink` on invite URL |
| QR-004.3 | Copy QR image to clipboard | ⚠️ | ❌ | only the code string is copied |
| QR-005 | Secure-join protocol | ✅ | ✅ | `QrDispatch` `joinSecurejoin` |
| QR-006 | Group / channel join QR | ✅ | ✅ | `Views/GroupQrInviteView.swift` |
| QR-007 | Withdraw QR invite | ✅ | ✅ | withdraw via `setConfigFromQr` |
| QR-008 | Revive QR invite | ✅ | ✅ | `QrDispatch` revive |
| QR-009 | QR URI-scheme processing | ✅ | ✅ | `checkQr` / `QrDispatch.analyze` |
| QR-010 | Fingerprint-mismatch warning | ✅ | ✅ | `QrDispatch` `.fprMismatch` |
| QR-011 | Unknown-content fallback | ✅ | ✅ | `QrDispatch` text/url copy/open |
| QR-012 | Tabbed scan/show QR UI | ✅ | ❌ | `QrShowView` + `ScanQrView` are separate screens |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| EPHEMERAL-001 | Per-chat disappearing-message timer | ✅ | ✅ | `EphemeralOption` menu in `GroupInfoView`/`ContactView` |
| EPHEMERAL-001.1 | Timer-change system messages | ✅ | ✅ | core-emitted, via `InfoMessageCell` |
| EPHEMERAL-002 | Auto-delete messages from device | ✅ | ✅ | `Views/AutoDeletePickerView.swift` |
| EPHEMERAL-003 | Auto-delete messages from server | ⚠️ | ✅ | `AutoDeletePickerView(fromServer:true)` — exceeds reference |
| EPHEMERAL-004 | Deletion-count confirmation | ✅ | ✅ | `estimateDeletionCount` confirmation alert |

## MEDIA — Media, Gallery & Viewers

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| MEDIA-001 | Per-chat gallery | ✅ | ✅ | `Views/ChatMediaView.swift` GalleryGrid |
| MEDIA-002 | All-media browser | ✅ | 🚧 | Gallery/Audio/Files tabs (no webxdc tab — out of scope) |
| MEDIA-002.1 | Global (all-chats) media view | ⚠️ | ❌ | `ChatMediaView` always chat-scoped |
| MEDIA-003 | Files / documents browser | ✅ | 🚧 | Files tab; no filename search |
| MEDIA-004 | Fullscreen media viewer | ✅ | ✅ | `ImagePreview` + `QLPreviewController` |
| MEDIA-004.1 | Image zoom / pan | ✅ | ✅ | `ZoomScrollView` pinch/pan |
| MEDIA-004.2 | Prev/next media navigation | ✅ | ✅ | photo carousel by index |
| MEDIA-005 | Audio / video playback | ✅ | ✅ | QuickLook playback |
| MEDIA-006 | Voice-message playback | ✅ | ✅ | `VoiceMessageCell` + `WaveformUIView` |
| MEDIA-007 | Global voice-message player | ❌ | ➖ | iOS=❌ |
| MEDIA-008 | Voice-message recorder | ✅ | ✅ | `Core/VoiceRecorder.swift` |
| MEDIA-009 | Image cropper | ✅ | ❌ | `AvatarPickerDialog` hands raw `UIImage`; no crop |
| MEDIA-010 | Open / save / export attachment | ✅ | ✅ | `ShareLink` + QuickLook |
| MEDIA-011 | Gallery date header on scroll | ✅ | ✅ | `ChatMediaView.updateFloatingDate` |
| MEDIA-012 | Gallery item context menu | ✅ | ✅ | Show in Chat / Share / Delete |
| MEDIA-013 | Fullscreen avatar view | ✅ | ❌ | profile avatars not tappable to fullscreen |
| MEDIA-014 | Drag image out of app | ✅ | ❌ | no `onDrag`/`UIDragInteraction` on image cells |
| MEDIA-015 | Gallery aspect-ratio option | ➖ | ➖ | iOS=➖ |

## NOTIF — Notifications

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| NOTIF-001 | Global notifications toggle | ✅ | ❌ | no notifications settings screen |
| NOTIF-002 | System (OS) notifications | ✅ | 🚧 | `State/LocalNotificationCenter.swift` — in-process only, no background/push |
| NOTIF-003 | Per-chat mute with durations | ✅ | ✅ | `ChatListTableViewController` `muteDurations` |
| NOTIF-004 | Mention notifications | ✅ | ❌ | no mention/reply detection; muted chats skipped |
| NOTIF-005 | Call notifications toggle | ✅ | ➖ | calls out of scope |
| NOTIF-006 | Reaction notifications | ✅ | ❌ | only `.incomingMsg` handled |
| NOTIF-007 | Webxdc notifications | ✅ | ❌ | none |
| NOTIF-008 | Notification grouping / threading | ✅ | ✅ | `threadIdentifier` per chat |
| NOTIF-009 | App badge / unread counter | ✅ | ✅ | `State/BadgeCoordinator.swift` |
| NOTIF-010 | Push notifications | ✅ | ❌ | no APNs pipeline; `notifier/` is server scaffolding only |
| NOTIF-011 | Notification Service Extension | ✅ | ❌ | no NSE target |
| NOTIF-011.1 | Silent badge-only notification | ✅ | ❌ | no silent push |
| NOTIF-011.2 | Remote notification clearing | ✅ | 🚧 | `clearForChat` same-device only; no cross-device clear |
| NOTIF-012 | Notification content privacy | ⚠️ | ❌ | no content-privacy toggle |
| NOTIF-013 | Connectivity toast / banner | ⚠️ | 🚧 | connectivity status surfaced; no toast/banner |
| NOTIF-014 | In-app sound for open chat | ⚠️ | ❌ | no in-chat sound |
| NOTIF-015 | Notification-click navigation | ✅ | ✅ | `qxpAppDelegate` → `handleNotificationTap` switches account + opens chat |
| NOTIF-016 | Notification health diagnostics | ✅ | ❌ | no diagnostics UI |
| NOTIF-017 | Notify-token in debug log | ✅ | ❌ | no push registration → no token |

## SEARCH — Search

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| SEARCH-001 | Global search | ✅ | ✅ | `State/ChatListViewModel.swift` chats + contacts + messages |
| SEARCH-001.1 | Search-term highlighting | ✅ | ✅ | match highlighting in result rows |
| SEARCH-002 | In-chat message search | ✅ | ❌ | no in-chat search; `ChatViewController` has none |
| SEARCH-003 | Contact / member search | ✅ | ✅ | `ContactPicker` / `GroupMemberPicker` |
| SEARCH-004 | Gallery file search | ➖ | ➖ | iOS=➖ |
| SEARCH-005 | App-store search | ✅ | ❌ | no webxdc app store (webxdc out of scope) |
| SEARCH-006 | Help-page search | ✅ | ❌ | no bundled help |
| SEARCH-007 | Empty / no-result states | ✅ | ✅ | empty search sections omitted |

## BACKUP — Backup & Multi-Device

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| BACKUP-001 | Backup export to file | ✅ | 🚧 | `Views/BackupExportView.swift`; no device-owner auth gate (see DEV-018) |
| BACKUP-002 | Backup import from file | ✅ | ✅ | onboarding import path (`AppState+Onboarding.swift`) |
| BACKUP-003 | Backup transfer over local network | ✅ | ✅ | `BackupTransferView` + `BackupTransferViewModel` + `Core/DcBackupProvider.swift` |
| BACKUP-003.1 | Transfer sender (provide backup) | ✅ | ✅ | `BackupTransferView` QR + staged progress |
| BACKUP-003.2 | Transfer receiver (scan QR) | ✅ | ✅ | via QR-scan onboarding |
| BACKUP-003.3 | Copy transfer QR to clipboard | ✅ | ✅ | `BackupTransferView.copyRow` |
| BACKUP-003.4 | Transfer troubleshooting guidance | ✅ | ✅ | 3-step instructions; no help link |
| BACKUP-004 | Multi-device message sync | ✅ | ✅ | `bcc_self` (see SETTINGS-014) |
| BACKUP-005 | "Backup too new" guard | ✅ | 🚧 | import flows exist; no explicit version-guard message found |

## SETTINGS — Settings & Appearance

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| SETTINGS-001 | Settings screen with sections | ✅ | ✅ | sectioned settings under the Profiles tab |
| SETTINGS-002 | Profile settings | ✅ | ✅ | `Views/ProfileDetailsView.swift` |
| SETTINGS-003 | Light / dark / system theme | ⚠️ | ✅ | `AppearanceView` `ThemeModePicker` — exceeds reference |
| SETTINGS-004 | Custom themes | ❌ | ✅ | full theme engine — `AppearanceSettings.Theme` + `ThemeEditorView` (beyond reference) |
| SETTINGS-005 | Chat background / wallpaper | ✅ | ✅ | per-theme wallpaper presets + custom photo |
| SETTINGS-006 | System-UI font option | ➖ | ➖ | iOS=➖ |
| SETTINGS-007 | UI zoom | ❌ | ➖ | iOS=❌ |
| SETTINGS-008 | Language selection | ✅ | 🚧 | no in-app language picker; English-only strings (see L10N-001) |
| SETTINGS-009 | Outgoing media quality | ✅ | ✅ | `Views/MediaQualityPickerView.swift` |
| SETTINGS-010 | Download-on-demand size limit | ✅ | ✅ | `Views/AutoDownloadPickerView.swift` |
| SETTINGS-011 | Read receipts toggle | ✅ | ✅ | `ChatsSettingsView` `mdnsEnabled` |
| SETTINGS-012 | Blocked-contacts management | ✅ | ✅ | `Views/BlockedContactsView.swift` |
| SETTINGS-013 | Auto-delete settings | ✅ | ✅ | `Views/AutoDeletePickerView.swift` |
| SETTINGS-014 | Multi-device ("BCC self") toggle | ✅ | 🚧 | `bcc_self` via core config; no dedicated toggle row / disable-warning |
| SETTINGS-015 | "Show classic emails" mode | ✅ | ❌ | no `show_emails` mode picker |
| SETTINGS-016 | Enter-key-sends toggle | ➖ | ➖ | iOS=➖ |
| SETTINGS-017 | HTML-email remote-content settings | ⚠️ | ❌ | no remote-content settings UI |
| SETTINGS-018 | Tray-icon toggle | ➖ | ➖ | iOS=➖ |
| SETTINGS-019 | Autostart / launch-on-login | ➖ | ➖ | iOS=➖ |
| SETTINGS-020 | App version display | ✅ | ✅ | `ProfilesView` footer + `AboutView` |
| SETTINGS-021 | Donate link | ⚠️ | ❌ | no donate link |
| SETTINGS-022 | Window-bounds persistence | ➖ | ➖ | iOS=➖ |

## INTEGRATION — OS Integrations

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| INTEGRATION-001 | Receive shared content from OS | ✅ | ✅ | full share extension — `qxpShare/` |
| INTEGRATION-001.1 | Direct-share target | ✅ | ✅ | `INSendMessageIntent` donations — `Core/IntentDonation.swift` |
| INTEGRATION-002 | URI-scheme handling | ✅ | ✅ | schemes in `Info.plist`; `qxpApp` `handleDeepLink` → `QrDispatch` |
| INTEGRATION-003 | Universal / deep links | ✅ | ❌ | no associated-domains / `applinks:` |
| INTEGRATION-004 | mailto handling | ✅ | 🚧 | `mailto` not a registered URL scheme; `QrDispatch` handles if reached |
| INTEGRATION-005 | External-link safety | ✅ | ✅ | `QrDispatch.analyze` + unknown-content fallback |
| INTEGRATION-006 | Single-instance / instance reuse | ➖ | ➖ | iOS=➖ |
| INTEGRATION-007 | Notification-click handling | ✅ | ✅ | `qxpAppDelegate` + `AppState+Notifications.swift` |
| INTEGRATION-008 | Drag-and-drop | ✅ | 🚧 | composer drag partly present; image drag-out not confirmed |
| INTEGRATION-009 | Spellcheck | ➖ | ➖ | iOS=➖ |
| INTEGRATION-010 | Native menu bar | ➖ | ➖ | iOS=➖ |
| INTEGRATION-011 | System tray | ➖ | ➖ | iOS=➖ |
| INTEGRATION-012 | Minimize to tray | ➖ | ➖ | iOS=➖ |
| INTEGRATION-013 | Autostart / launch-on-login | ➖ | ➖ | iOS=➖ |
| INTEGRATION-014 | Multi-window | ➖ | ➖ | iOS=➖ |
| INTEGRATION-015 | Content protection / screenshot block | ❌ | ➖ | iOS=❌ |
| INTEGRATION-016 | Media-access permissions | ✅ | ✅ | camera/mic; `Core/LocalNetworkPrompt.swift` |
| INTEGRATION-017 | Cross-platform desktop targets | ➖ | ➖ | iOS=➖ |
| INTEGRATION-018 | macOS frameless title-bar handling | ➖ | ➖ | iOS=➖ |
| INTEGRATION-019 | Always-on-top window | ➖ | ➖ | iOS=➖ |
| INTEGRATION-020 | Home-screen widget | ✅ | ❌ | no WidgetKit target |
| INTEGRATION-021 | App Clip | ✅ | ❌ | no App Clip target |
| INTEGRATION-022 | Files-app integration | ✅ | 🚧 | backup export shares via `UIActivityViewController`; no open-in-place declared |
| INTEGRATION-023 | iCloud key-value store | ✅ | ❌ | no `NSUbiquitousKeyValueStore` / entitlement |
| INTEGRATION-024 | Siri / Intents donation | ✅ | ✅ | `INSendMessageIntent` donated/deleted — `Core/IntentDonation.swift` |
| INTEGRATION-025 | App Group + shared keychain | ✅ | ✅ | App Group `group.chat.qxp`; keychain-sharing portion unconfirmed |

## L10N — Localization & Accessibility

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| L10N-001 | Multi-language localization | ✅ | ❌ | English-only — `Localizable.xcstrings` ships only `en` |
| L10N-002 | RTL layout support | ✅ | 🚧 | SwiftUI/UIKit RTL mirroring free but untested (English-only) |
| L10N-003 | Core stock-string localization | ✅ | ❌ | no `dc_set_stock_translation` wiring |
| L10N-004 | Dynamic font scaling | ✅ | ✅ | Dynamic Type used pervasively |
| L10N-005 | Screen-reader / accessibility | ✅ | 🚧 | some accessibility labels; no systematic VoiceOver coverage |
| L10N-006 | Accessibility-aware behaviors | ✅ | 🚧 | partial VoiceOver-aware behaviors |
| L10N-007 | Keyboard-layout / IME-aware shortcuts | ➖ | ➖ | iOS=➖ |
| L10N-008 | Localized bundled help | ✅ | ❌ | no bundled help |
| L10N-009 | High-contrast mode | ❌ | ➖ | iOS=❌ |
| L10N-010 | Orientation support | ✅ | ✅ | portrait + landscape (no orientation lock) |

## DEV — Developer, Experimental & Debug

| ID | Feature | iOS | qxp | Note |
|----|---------|----|----|------|
| DEV-001 | Log viewer | ✅ | ✅ | `Views/LogView.swift` |
| DEV-002 | Log file / folder access | ⚠️ | 🚧 | in-app log + share + Console.app hint; no file/folder |
| DEV-003 | Experimental-features panel | ✅ | ❌ | no experimental section |
| DEV-004 | About dialog | ✅ | ✅ | `Views/AboutView.swift` |
| DEV-005 | Storage-usage report | ✅ | 🚧 | `LogView` embeds `dc_get_info()`; no dedicated report UI |
| DEV-006 | On-demand location streaming | 🧪 | 🚧 | `State/LocationStreamingService.swift` (experimental) |
| DEV-007 | Content protection toggle | ❌ | ➖ | iOS=❌ |
| DEV-008 | Webxdc developer options | 🧪 | ❌ | none |
| DEV-009 | Encrypted-accounts experiment | 🧪 | ❌ | no encrypted-account experiment |
| DEV-010 | Dev mode | ➖ | ➖ | iOS=➖ |
| DEV-011 | Experimental JS/RPC console | ➖ | ➖ | iOS=➖ |
| DEV-012 | JSON-RPC call counter / profiling | ➖ | ➖ | iOS=➖ |
| DEV-013 | CLI flags | ➖ | ➖ | iOS=➖ |
| DEV-014 | Bundled offline help | ✅ | ❌ | no bundled help |
| DEV-015 | NSE debug ring buffer | ✅ | ❌ | no NSE |
| DEV-016 | Keyboard-shortcut system | ❌ | ➖ | iOS=❌ |
| DEV-016.1 | Keyboard-shortcut cheat sheet | ❌ | ➖ | iOS=❌ |
| DEV-017 | Browser build target | ➖ | ➖ | iOS=➖ |
| DEV-018 | Device-owner auth gate | ✅ | ❌ | no `LocalAuthentication`; backup export + account delete unguarded |

---

## Maintenance

- Feature IDs and rows mirror `SPEC.md`, except the out-of-scope WEBXDC and CALL domains.
  When `SPEC.md` gains an in-scope feature, add the matching row here.
- On a qxp-ios change, update only the `qxp` cell and `Note`; re-tally the Summary.
- Regenerate from a fresh source scan when bumping past qxp-ios v0.1.0.
- To bring WEBXDC or CALL back into scope, re-scan and re-add their sections from `SPEC.md`.
