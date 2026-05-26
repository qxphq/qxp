# qxp-ios — Implementation & Test Roadmap

Task list to bring **qxp-ios** to its ideal end state: every in-scope
`SPEC.md` feature **implemented** and covered by **at least one automated
test**. Derived from `qxp-ios-status.md` (v0.1.0 scan, 2026-05-18),
`SPEC.md`, `reference-map.md`, and `plans/e2e-tests-ios.md`.

The roadmap is split in two:

- **Section A — Demo essentials.** The minimum to release a public
  demo of qxp-ios v0.2. Two clusters: A1 closes the e2e-test gap for
  every feature qxp-ios has already shipped (currently three specs
  exist — Launch / InstantOnboarding / ManualLogin); A2 ships the
  loudest implementation gap inside an existing-feature scope —
  **animated GIF playback** (currently renders the static first frame).
- **Section B — Post-demo.** All remaining implementation and test
  work, organised by SPEC domain, in the same layout as
  [`DESKTOP_ROADMAP.md`](./DESKTOP_ROADMAP.md).

## How to use this roadmap — process rules

1. **One task at a time, in listed order (T001 → end).** Do not batch.
2. **Start without pre-approval.** Walk into the next task in order; no
   "approve T###?" gate before writing code.
3. **Get the user's sign-off after each task** before marking it done
   and moving to the next. Present the diff + QA hand-off note; wait
   for explicit "done" / "move on" before ticking the row and starting
   T###+1.
4. **Definition of Done** — every task:
   - 🔨/🧩 tasks: feature implemented/completed to `SPEC.md`.
   - **≥1 automated test** in `../ios/qxpUITests/` (XCUITest) asserting
     the feature's observable behavior — *unless* a test is genuinely
     infeasible (Simulator-only constraint, requires APNs / device, etc.),
     in which case state why and get the user to agree to waive it.
   - Test passes; the full suite stays green (`make test-e2e`).
   - **QA hand-off note** — before declaring the task done, post a short
     manual-QA checklist for the human reviewer: 3–6 numbered steps in
     plain language (where to tap, what to expect, how to reset state).
     Aim under ~10 lines. The XCUITest spec covers regression; this note
     covers the "does it actually feel right on a real device" pass
     that XCUITest can't make.
5. **🧪 test-only tasks**: feature already shipped — deliverable is the test.
6. **End state:** one passing test per in-scope SPEC feature.

## Before writing any code — read `../ios/AGENTS.md`

Every task **must** follow the iOS project conventions in
[`../ios/AGENTS.md`](../ios/AGENTS.md) — architecture (`Core/` Swift
wrappers, `State/` view models, `Views/` SwiftUI + UIKit chat surface),
zero-dependency rule (only `libdeltachat.a`), iOS 26+ / Liquid Glass
only, DRY / acyclic-deps / delete-by-default, strict concurrency,
warnings-as-errors. Read that file before starting a task; it is the
source of truth and is not restated here. On conflict,
`../ios/AGENTS.md` and direct user instruction win over this roadmap.

Tests follow the conventions in
[`plans/e2e-tests-ios.md`](./plans/e2e-tests-ios.md) — XCUITest, real
chatmail relay (`nine.testrun.org`), pool accounts (`pool.json`),
headless `DcContext` peer, `TID.*` identifiers from
`qxp/Support/AccessibilityID.swift`. Identifier sweep is per-phase —
add the slice your spec needs in the same task.

## Task types

| Type | Meaning | From `qxp` status |
|------|---------|-------------------|
| 🔨 Implement | Feature missing — build it, then test it. | ❌ |
| 🧩 Complete | Feature partial — close the gap, then test it. | 🚧 |
| 🧪 Test | Feature shipped but untested — add the test only. | ✅ (no test found) |

Features already ✅ **and** covered by an existing XCUITest spec get
**no task** — they are at the end state. Reference anchors point into
`../ios/references/deltachat-ios/` (paths from `reference-map.md`).

Already-green specs (not listed below):

- `qxpUITests/Smoke/LaunchTests.swift` (cold-launch / welcome screen)
- `qxpUITests/Onboarding/InstantOnboardingTests.swift`
- `qxpUITests/Onboarding/ManualLoginTests.swift`

## Scope

WEBXDC and CALL are out of scope. Five `❌` rows that exist only to
render webxdc/call content are **excluded** from this roadmap:
`MSG-013`, `MSG-014`, `COMPOSE-004.4`, `NOTIF-007`, `SEARCH-005`. `➖`
(not-applicable) rows are excluded throughout.

---

# A — Demo essentials

Ship this section before tagging v0.2 "demo". Two clusters:

- **A1** — XCUITest coverage for every already-shipped feature.
  One task per spec file; each task lists every SPEC ID it
  asserts on. Order mirrors `plans/e2e-tests-ios.md` Phases 1–14.
- **A2** — the single user-visible gap inside an existing-feature
  surface that's loud enough to block a demo: GIF playback.

## A1 — E2E test coverage

| # | IDs covered | Type | Spec file | Definition of done |
|---|-------------|------|-----------|--------------------|
| T001 | ONB-002.2, ONB-002.3, ONB-006, ONB-007, ONB-008, ONB-016 | 🧪 Test | `Onboarding/SignupScan.spec.swift` | Lease pool account; exercise Welcome → "I already have a profile" → Scan Invitation Code path with `dcaccount:` / `dclogin:` / `openpgp4fpr:` (invite) payloads injected via test-mode QR-paste; assert each routes to the right next screen (Instant prefilled / progress overlay / verified-contact banner). |
| T002 | ONB-009 | 🧪 Test | `Onboarding/BackupImport.spec.swift` | Welcome → Backup Import via `.fileImporter`; seed a small `.tar` backup as a UITest target resource; assert `AppState.importBackup` succeeds and chat list renders the imported account. |
| T003 | ONB-010, ONB-011 | 🧪 Test | `Onboarding/AddSecondDevice.spec.swift` | Welcome → Add as Second Device → ScanQrView; inject a synthetic `DCBACKUP99:` (above `DCBACKUP_VERSION`) and assert the `tooNewMessage` alert surfaces. (Real-relay backup-receive round-trip waived if pool slots can't be paired headlessly — note it.) |
| T004 | ONB-012, ONB-015 | 🧪 Test | `Onboarding/ProgressAndCancel.spec.swift` | Drive Manual Login against `.invalid` host → assert `OnboardingProgressOverlay` shows configuring → flips to error; Drive Instant onboarding → hit Cancel mid-`configure` → assert `getAllAccountIds == []`. |
| T005 | ONB-005, ONB-005.1, ONB-005.2, ONB-005.3, ONB-005.4, ONB-013, ONB-013.1, ONB-013.2, ONB-013.3, ONB-013.4, ONB-014 | 🧪 Test | `Onboarding/AdvancedAndTransports.spec.swift` | Manual Login → "More options" exposes IMAP / SMTP / cert-check / security pickers (assert form fields present + binding distinct). Post-login: open ConnectivityView → assert one transport row → add a transport via QR → set-default → hide-from-contacts → edit credentials. Proxy: Welcome shield → `ProxySettingsView` accepts `socks5://` URL and stashes it on the pending onboarding. |
| T006 | CHATLIST-001, CHATLIST-005, CHATLIST-006, CHATLIST-008, CHATLIST-008.1, CHATLIST-017 | 🧪 Test | `ChatList/RenderAndLiveResort.spec.swift` | Seed pool main with three chats via headless peer (one with image attachment, one location, one recently-seen contact). Assert `ChatListRow` renders avatar / name / preview / timestamp / state glyph / unread badge / location pin / recently-seen dot. Peer sends new msg to chat C → assert chat C jumps to top within 5 s (`ChatListViewModel.scheduleRefresh`). |
| T007 | CHATLIST-002, CHATLIST-002.1 | 🧪 Test | `ChatList/Archive.spec.swift` | Long-press chat → Archive; assert chat disappears from inbox, archive entry appears at top; tap archive → archive view loads with the chat; archive empty → "No Archived Chats" placeholder. |
| T008 | CHATLIST-003 | 🧪 Test | `ChatList/Pin.spec.swift` | Swipe leading → Pin glyph on row; pinned chat orders before unpinned in `ChatListViewModel`. |
| T009 | CHATLIST-004, CHATLIST-009 | 🧪 Test | `ChatList/MuteAndMarkRead.spec.swift` | Long-press → Mute (1 h) → row shows `speaker.slash.fill`; peer sends → fresh count increments but no banner; swipe-trailing → Mark Read → unread badge clears. (Mark-unread is gap CHATLIST-009 — covered in B.) |
| T010 | CHATLIST-011 | 🧪 Test | `ChatList/QuickActions.spec.swift` | Long-press → context menu fires Pin / Mute / Archive / Delete in order; assert each side-effect. |
| T011 | CHATLIST-012, CHATLIST-013 | 🧪 Test | `ChatList/SavedAndDeviceTalk.spec.swift` | Saved Messages self-chat openable; Device chat openable; both flagged via `isSelfTalk` / `isDeviceTalk`. |
| T012 | CHATLIST-015 | 🧪 Test | `ChatList/Search.spec.swift` | `UISearchController` filters chats; clear restores full list. |
| T013 | CHATLIST-020, ACCT-002.1 | 🧪 Test | `MultiAccount/UnreadBadges.spec.swift` | Add second account; peer hits inactive account → inactive `ProfileRow` shows unread capsule with exact count; profile tab badge sums across accounts via `DcAccounts.getFreshMessagesCount`. |
| T014 | CHAT-001, CHAT-005, MSG-001, MSG-002, MSG-022, MSG-028 | 🧪 Test | `Messaging/SendReceiveText.spec.swift` | Round-trip text via headless peer: peer→main appears in chat with `MessageFooterView` timestamp; main→peer state glyph progresses sending → delivered → read (markSeen via peer.markSeenFresh). Emoji-only ≤5 clusters renders jumbo. |
| T015 | MSG-004, MEDIA-004, MEDIA-004.1, MEDIA-004.2 | 🧪 Test | `Messaging/ImageRoundTrip.spec.swift` | Send image via attachment pane → image bubble renders → tap → `ImagePreview` opens → pinch-zoom + swipe-paginate. |
| T016 | MSG-009 | 🧪 Test | `Messaging/FileMessage.spec.swift` | Send a PDF via file picker → `FileMessageCell` renders filename + size + icon; tap → QuickLook opens. |
| T017 | MSG-007, MSG-008, MEDIA-006, MEDIA-008, COMPOSE-006 | 🧪 Test | `Messaging/Voice.spec.swift` | Record 2 s voice via attachment pane mic; bubble plays via `VoiceMessageCell` with waveform + duration; audio-file attachment routes to the same cell. |
| T018 | MSG-010, COMPOSE-004.3, CONTACT-014 | 🧪 Test | `Messaging/Vcard.spec.swift` | Attach Contact picker → vCard message lands; tap → `didTapContact` imports vCard / opens contact. |
| T019 | MSG-003, MSG-003.1, MSG-012 | 🧪 Test | `Messaging/LinksAndLocation.spec.swift` | URL → `NSDataDetector` opens Safari; `mailto:` → openChatByEmail; `LocationMessageCell` renders POI on a map cell. |
| T020 | CHAT-002, CHAT-003, CHAT-004, CHAT-006 | 🧪 Test | `Messaging/DividersAndScroll.spec.swift` | `DateHeaderCell` appears between two days; `NewMessagesCell` divider on open with fresh; `ScrollDownButton` appears when scrolled up and jumps to latest; chat opens at `firstUnreadMessageId`. |
| T021 | COMPOSE-013, MSG-026 | 🧪 Test | `Messaging/EditMessage.spec.swift` | Long-press own msg → Edit → composer pre-fills → save → bubble shows "edited" footer. |
| T022 | MSG-015, MSG-016, COMPOSE-015 | 🧪 Test | `Messaging/Reactions.spec.swift` | Long-press peer msg → quick reaction; `ReactionsBarView` chip on bubble; tap chip → `ReactionDetailSheet` lists reactors. |
| T023 | CHAT-008, CHAT-009.1, MSG-020 | 🧪 Test | `Actions/ReplyAndQuote.spec.swift` | Leading swipe on msg → reply bar with quoted text; send → bubble carries quote; tap quote → scroll to original (CHAT-007.1). |
| T024 | CHAT-011, CHAT-011.1 | 🧪 Test | `Actions/Delete.spec.swift` | Delete own msg → for-me removes locally; delete-for-everyone within window → peer receives delete request, bubble disappears on both sides. |
| T025 | CHAT-009 | 🧪 Test | `Actions/Forward.spec.swift` | Long-press → Forward → `ChatPickerSheet` → pick chat → msg arrives at target with forward indicator (MSG-018). |
| T026 | CHAT-012 | 🧪 Test | `Actions/Copy.spec.swift` | Long-press → Copy → assert `UIPasteboard.general.string` equals the message text. (Gaps in selection/link/email copy → CHAT-012 in B.) |
| T027 | CHAT-018 | 🧪 Test | `Actions/MultiSelect.spec.swift` | Long-press → Select → multi-tap → `ChatSelectionBar` count updates; batch Delete / Forward / Copy fire. |
| T028 | CHAT-010 | 🧪 Test | `Actions/ContextMenu.spec.swift` | `UIContextMenuConfiguration` exposes Reply / Forward / Delete / Edit / Copy / Reaction / Info entries — assert presence per message kind (own vs peer, sendable vs not). |
| T029 | COMPOSE-007, COMPOSE-010, COMPOSE-011 | 🧪 Test | `Compose/Drafts.spec.swift` | Type text + attach image + set reply quote → leave chat → return → all three rehydrate; send clears draft. |
| T030 | CHATLIST-014, COMPOSE-001, COMPOSE-002 | 🧪 Test | `Compose/NewChat.spec.swift` | Tab compose → `ComposeView` → search contact → create 1:1 → multi-line input → send. |
| T031 | GROUP-001, GROUP-001.1, GROUP-013 | 🧪 Test | `Compose/NewGroup.spec.swift` | `NewGroupView`: pick verified peer + self → toggle "Verified" → set name + description → create → `dc_create_group_chat(verified:true)` → group opens. |
| T032 | GROUP-003 | 🧪 Test | `Compose/NewChannel.spec.swift` | `NewChannelView` → name → create → `dc_create_broadcast` chat opens. |
| T033 | COMPOSE-004, COMPOSE-004.1, COMPOSE-004.2, COMPOSE-004.5, COMPOSE-017 | 🧪 Test | `Compose/AttachmentPane.spec.swift` | Tap "+" → `ChatAttachmentPaneView` shows Photo / File / Contact / Camera / Mic / Location. Multi-select photos → confirm send. (Webxdc tab out of scope.) |
| T034 | GROUP-005, GROUP-006, GROUP-006.1, GROUP-007 | 🧪 Test | `Group/EditAndMembers.spec.swift` | `GroupInfoView` → edit name / image → save → system message in chat. Add member via `GroupMemberPicker` → roster grows. Swipe-delete a member → confirm → roster shrinks. |
| T035 | GROUP-008 | 🧪 Test | `Group/Leave.spec.swift` | `GroupInfoView` → Leave Group → confirm → group disappears (or marked "you left" — assert observable). Leave-and-delete removes chat entry. |
| T036 | GROUP-009, GROUP-011, GROUP-011.2 | 🧪 Test | `Group/QrInvite.spec.swift` | `GroupQrInviteView` renders QR + invite URL + ShareLink for both group and encrypted channel; peer joins via `joinSecurejoin` and appears in roster. |
| T037 | GROUP-010, ENCRYPT-003 | 🧪 Test | `Group/VerifiedGroup.spec.swift` | Verified group: every member verified → group joinable; introducing an unverified contact triggers core warning system message. |
| T038 | QR-001, QR-004, QR-004.1, QR-004.2, QR-009 | 🧪 Test | `Qr/ShowAndCopy.spec.swift` | `QrShowView` renders invite QR + invite URL; copy button copies link with confirmation; ShareLink presents share sheet. |
| T039 | QR-005, QR-010, QR-011 | 🧪 Test | `Qr/SecureJoinAndDispatch.spec.swift` | Peer generates invite QR (in-process); inject payload via test-mode QR-paste → `QrDispatch.analyze` → confirm-join card → `joinSecurejoin` → contact verified. Unknown text payload → copy/open fallback. |
| T040 | QR-007, QR-008 | 🧪 Test | `Qr/WithdrawRevive.spec.swift` | Withdraw and re-revive an own QR via `setConfigFromQr`; peer scan after withdraw fails. |
| T041 | CONTACT-002, CONTACT-002.1, CONTACT-013 | 🧪 Test | `Contact/CreateAndStart.spec.swift` | `NewContactView` from email → contact created → "Send Message" → 1:1 chat opens. QR-scan path covered in T039. |
| T042 | CONTACT-003 | 🧪 Test | `Contact/EditName.spec.swift` | `EditContactView` renames a contact → display propagates to chat row and bubble sender label. |
| T043 | CONTACT-004, CONTACT-005, CONTACT-008, CONTACT-010, CONTACT-011, CONTACT-014, CONTACT-015, CONTACT-016, CONTACT-018 | 🧪 Test | `Contact/ProfileSheet.spec.swift` | `ContactView` shows last-seen text, description, shared chats, Media/Audio/Files, "Introduced by X" for verified, vCard share button, encryption-info row. |
| T044 | CONTACT-006, CONTACT-007, SETTINGS-012 | 🧪 Test | `Contact/BlockAndUnblock.spec.swift` | `ContactView` → Block → confirm → contact appears in `BlockedContactsView`; unblock removes it. |
| T045 | ACCT-001, ACCT-002, ACCT-002.1, ACCT-003, ACCT-004, ACCT-006, ACCT-011 | 🧪 Test | `MultiAccount/AddSwitchRestore.spec.swift` | `ProfilesView` Add account → onboarding flow lands on second profile row; tap to switch active; relaunch app → last selected account restored. No configured accounts → `WelcomeView`. |
| T046 | ACCT-004.1 | 🧪 Test | `MultiAccount/MidShareSwitch.spec.swift` | Open share extension from another app → `ChatPickerSheet` shows account switcher; pick chat on account B while account A active. |
| T047 | ACCT-005 | 🧪 Test | `MultiAccount/DeleteAccount.spec.swift` | Swipe-delete profile row → confirm → account removed; if last → routed back to `WelcomeView`. |
| T048 | ACCT-010, ACCT-010.1, ACCT-010.3, SETTINGS-002, SETTINGS-020 | 🧪 Test | `Settings/Profile.spec.swift` | `ProfileDetailsView` edits display name + status + avatar (set/remove); persists across relaunch; footer shows app version. |
| T049 | SETTINGS-003, SETTINGS-004 | 🧪 Test | `Settings/AppearanceTheme.spec.swift` | `AppearanceView` light / dark / system picker flips UIKit + SwiftUI surfaces; `ThemeEditorView` creates custom theme; accent flows to send button + chat bubbles. |
| T050 | SETTINGS-005, CHAT-025 | 🧪 Test | `Settings/Wallpaper.spec.swift` | `AppearanceView` selects preset + custom photo wallpaper; `WallpaperBackground` renders behind chat surface; `refreshWallpaper` updates without re-entering chat. |
| T051 | SETTINGS-009, SETTINGS-010, SETTINGS-011, ENCRYPT-007 | 🧪 Test | `Settings/ChatsAndMedia.spec.swift` | `ChatsSettingsView`: media-quality picker writes core config; auto-download size picker writes config; MDN toggle (`mdns_enabled`) toggles. |
| T052 | EPHEMERAL-001, EPHEMERAL-001.1, EPHEMERAL-002, EPHEMERAL-003, EPHEMERAL-004 | 🧪 Test | `Settings/Ephemeral.spec.swift` | Per-chat: `EphemeralOption` menu sets timer → core emits system message → `InfoMessageCell` renders. Settings: `AutoDeletePickerView` both device-side and server-side; selection over threshold prompts `estimateDeletionCount` confirmation alert. |
| T053 | BACKUP-001, BACKUP-003, BACKUP-003.1, BACKUP-003.3, BACKUP-003.4 | 🧪 Test | `Settings/BackupExport.spec.swift` | `BackupExportView` produces a `.tar` via `ShareLink`; `BackupTransferView` shows QR + 3-step guide; "Copy QR" copies the code. (Receiver leg covered by T003.) |
| T054 | CONNECT-001, CONNECT-002, CONNECT-007 | 🧪 Test | `Settings/Connectivity.spec.swift` | `ConnectivityView` shows status pill (Connected / Not connected); body parses `getConnectivityHtml`; transports list / set-default / hide / remove covered here (overlaps T005). |
| T055 | CONNECT-005, CONNECT-005.1, CONNECT-005.2, CONNECT-005.3, CONNECT-005.4 | 🧪 Test | `Settings/Proxy.spec.swift` | `ProxySettingsView`: add via URL; add via QR-paste (test-mode); `proxy:` payload → `QrDispatch.confirmUseProxy`; `ShareProxyView` renders QR + ShareLink. |
| T056 | DEV-001, DEV-004 | 🧪 Test | `Settings/LogsAndAbout.spec.swift` | `LogView` renders ring buffer + `dc_get_info()`; `AboutView` lists licenses + version. |
| T057 | SEARCH-001, SEARCH-001.1, SEARCH-007 | 🧪 Test | `Search/Global.spec.swift` | Chat-list search: chats + contacts + messages sections render; matches highlighted; no-result section omitted. |
| T058 | SEARCH-003 | 🧪 Test | `Search/ContactPicker.spec.swift` | `ContactPicker` + `GroupMemberPicker` filter as you type. |
| T059 | MEDIA-001, MEDIA-002, MEDIA-003, MEDIA-005 | 🧪 Test | `Media/ChatGallery.spec.swift` | `ChatMediaView` from `ContactView` → Gallery / Audio / Files tabs each load; QuickLook plays video and audio. |
| T060 | MEDIA-011 | 🧪 Test | `Media/FloatingDate.spec.swift` | Gallery scroll → `updateFloatingDate` overlays current-month label that updates while scrolling. |
| T061 | MEDIA-010, MEDIA-012 | 🧪 Test | `Media/ContextAndExport.spec.swift` | Gallery item long-press → Show in Chat / Share / Delete; ShareLink + QuickLook reachable from viewer. |
| T062 | CHAT-007, CHAT-007.1 | 🧪 Test | `CrossCutting/JumpFromQuote.spec.swift` | Tap quote → `scrollToMessage(flash:true)` jumps + flashes. (Back-stack is gap CHAT-007.2 → B.) |
| T063 | INTEGRATION-001, INTEGRATION-001.1 | 🧪 Test | `CrossCutting/ShareExtension.spec.swift` | From Photos: Share → qxp → `qxpShare/ShareSendController` opens → `ChatPickerSheet` → confirm → message arrives in chat. INSendMessageIntent donation tested via direct-share row (waive if Sim doesn't surface). |
| T064 | INTEGRATION-002, INTEGRATION-005 | 🧪 Test | `CrossCutting/UriScheme.spec.swift` | Launch via `openpgp4fpr:` deep link → `handleDeepLink` → `QrDispatch.analyze` → confirm card surfaces. Unknown URL → copy/open fallback. |
| T065 | NOTIF-008, NOTIF-009, NOTIF-015, INTEGRATION-007, INTEGRATION-024 | 🧪 Test | `CrossCutting/NotificationTap.spec.swift` | Peer sends → `LocalNotificationCenter` posts (foreground / background per scenePhase); badge increments via `BadgeCoordinator`; tapping the banner routes to the right account + chat through `handleNotificationTap`; threadIdentifier groups per-chat. |
| T066 | NOTIF-003 | 🧪 Test | `CrossCutting/PerChatMute.spec.swift` | Mute-duration picker (1 h / 8 h / 1 d / forever); muted chat suppresses local notification. |
| T067 | L10N-004, L10N-010 | 🧪 Test | `CrossCutting/DynamicTypeAndOrientation.spec.swift` | Bump `UIContentSizeCategory` → chat row / bubble / settings scale; rotate Simulator portrait ↔ landscape — no broken layout, no clipping. |

## A2 — Implementation must-fix for demo

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T068 | MSG-005 | 🧩 Complete | Animated GIF playback — `.gif` attachments route through `ImageMessageCell` and render the static first frame only. | `qxp/Chat/Cells/ImageMessageCell.swift`; reference: `deltachat-ios/Cells` uses `SDWebImage` `SDAnimatedImageView` | Detect `.gif` MIME / extension at decode → drive playback via `UIImage.animatedImage(with:duration:)` on `CGImageSourceCreateWithURL` frames (zero-dep — `ImageIO` ships in iOS) or a small `CADisplayLink`-driven view. Same path drives lightbox playback. Test `Messaging/AnimatedGifTests.swift` sends a 3-frame GIF via headless peer → asserts `accessibilityValue` reports >1 frame and the bubble's image identifier flips through frames over time (poll for ≥2 distinct snapshots via `XCTAttachment`). Update `MSG-005` row in `qxp-ios-status.md` to ✅. |
| T069 | NOTIF-002 (assist) | 🔨 Implement | Notification body uses `dc_msg_get_summarytext` instead of raw `msg.text`. Today media messages (image / file / voice / video without caption) post empty-body banners — user sees "Alice:" with nothing after. Desktop reference uses core's `summaryText` which substitutes "Image" / "Voice message" / "GIF" / etc. for empty-body media. | `qxp/Core/NotificationContent.swift`; `qxp/Core/DcMsg.swift`; reference: `desktop/frontend/src/lib/notifications/notifications.ts → NotificationInfo.summaryText` | Bind `dc_msg_get_summarytext(msg, 250)` as `DcMsg.summaryText(approxChars:)`. In `NotificationContent.swift`, swap `msg.text` → `msg.summaryText(approxChars: bodyCharLimit)` for the message banner; same swap for reaction-preview. Test `Notif/NotificationBodyTests.swift` sends an image-only msg via headless peer → asserts the posted `UNNotification` body is non-empty and ≠ raw `msg.text`. |
| T070 | (new) | 🔨 Implement | Lightweight inline-markdown rendering — `**bold**`, `_italic_`, `` `code` `` — in message text bubbles and chat-list row preview. Today text bubbles render `msg.text` verbatim. Desktop runs the same 3-style formatter via `InlineMarkdown.svelte`. | reference: `desktop/frontend/src/lib/format/markdown.ts`; reference: `desktop/frontend/src/lib/InlineMarkdown.svelte`; targets: `qxp/Chat/Cells/TextMessageCell.swift`, `qxp/Views/ChatListRow.swift` | New `qxp/Support/InlineMarkdown.swift`: port `parseInlineMarkdown` (one regex pass, no nesting, word-boundary guards on `_`, code spans atomic) producing `[Run]` of `(text, style)`. Render via `NSAttributedString` (UIKit cell) and `AttributedString` (SwiftUI row): `bold → font.bold`, `italic → italic`, `code → monospaced + translucent background`. Wire into `TextMessageCell` and `ChatListRow` preview. Test `Messaging/InlineMarkdownTests.swift` sends `**bold** _italic_ \`code\` snake_case mid_word` → asserts the bubble's `accessibilityValue` reports the source text with markers stripped and `snake_case` / `mid_word` preserved as plain runs. |
| T071 | (new) | 🔨 Implement | Giphy GIF picker in composer (send side) + session cache + per-account Recents/MRU. Today iOS can only attach a `.gif` already on disk; desktop has a full Giphy search-and-send flow with cached blobs and a Recents tab. Closing this is the demo-polish counterpart to T068 (receive side). | reference: `desktop/frontend/src/lib/gifs/giphy.ts` (search API, URL detect, label swap), `desktop/frontend/src/lib/gifs/cache.ts` (download + session cache), `desktop/frontend/src/lib/gifs/recents.svelte.ts` (per-account MRU); targets: new `qxp/Composer/GifPickerSheet.swift`, new `qxp/Core/GiphyClient.swift`, new `qxp/Core/GifCache.swift`, new `qxp/Support/GifRecents.swift`; touch `ChatAttachmentPaneView.swift` + `ChatViewModel+Attach.swift` + `ChatListRow.swift` (label swap). | (a) `GiphyClient` — `URLSession` data tasks against `api.giphy.com/v1/gifs/{search,trending}`; `Codable` response → `[GifAsset]` (id, url, preview, dims). API key in `Info.plist` / `Secrets.xcconfig` — gate empty-key with a feature-off (`Section A2` ship-blocker if key isn't provisioned). (b) `GifCache` — `NSCache<NSURL, NSURL>` over a `URLSession`-downloaded temp file (mirrors `cache.ts`); cache files in `NSTemporaryDirectory()/qxp-gif-cache`, 50 MB cap via `totalCostLimit`, evicted on app suspend. (c) `GifRecents` — `Codable [RecentEntry]` per-account in `UserDefaults` (keyed `qxp.gifRecents.\(accountId)`), capped at 24 entries, in MRU order. (d) `GifPickerSheet` — `LazyVGrid` of preview thumbnails, search field, "Recents" segment when query empty; tap downloads via `GifCache` → `ChatViewModel.send(viewType: .gif, file: cachedPath)` → push entry to `GifRecents`. (e) Entry: new `attach__gif` button in `ChatAttachmentPaneView` between Photo and File. (f) Chat-list preview: swap Giphy CDN URLs for `🎬 GIF` label via `gifLabelOr` analogue (matches desktop). Test `Compose/GifPickerTests.swift` opens the sheet, picks the first cached fixture (network calls stubbed via `URLProtocol` in the UITest), asserts the chat receives a `.gif` message bubble and `chatListRow.preview` contains the GIF label. |

---

# B — Post-demo (organized by domain)

Per-domain implementation + completion + remaining test work. Strict
subset of `qxp-ios-status.md`'s `🚧` and `❌` rows, minus the
webxdc/call-dependent rows excluded under Scope and minus rows already
shipped in Section A.

## ACCT — Accounts & Profiles

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T072 | ACCT-002.2 | 🔨 Implement | Per-account muted indicator — no mute glyph on account rows. | `AccountCell.swift → accountMutedIcon` | Mute is per-account in qxp-desktop (T002/T009 pattern). Add `mutedAccounts` to a local-pref store, overlay `bell.slash` on `ProfileRow` when set; test `Acct/AccountMute.spec.swift`. |
| T073 | ACCT-002.3 | 🔨 Implement | Per-account connectivity state — connectivity is global only. | `AccountCell.swift → Connectivity` | Per-account `dc_get_connectivity` polled on `ConnectivityChanged`; render small status dot on `ProfileRow`; test `Acct/AccountConnectivity.spec.swift`. |
| T074 | ACCT-002.6 | 🔨 Implement | Manual account reordering — fixed order in `ProfilesView`. | `ProfilesViewController.swift` | Reorder via `EditMode` long-press / `.onMove`; persist order under `UserDefaults`; apply on `accounts` refresh; test `Acct/AccountReorder.spec.swift`. |
| T075 | ACCT-002.7 | 🔨 Implement | Encrypted-database warning — no marker / handling. | `AccountCell.swift → encryptedDb` | If account's db is encrypted, flag on `ProfileRow` + nudge to unlock; test `Acct/EncryptedDb.spec.swift`. |
| T076 | ACCT-005.1 | 🔨 Implement | Device-owner auth gate on delete — plain confirm only. | reference: `LocalAuthentication` flow in ios client | Wrap delete with `LAContext.evaluatePolicy(.deviceOwnerAuthentication)`; fall through to passcode if no biometrics; deny removes account only on success. Test `Acct/DeleteAuthGate.spec.swift` (Simulator biometric enroll via `simctl ui` + Features menu — gate via test-mode bypass with explicit env var). |
| T077 | ACCT-007 | 🔨 Implement | Private profile tag/label — no `private_tag` config/UI. | `EditPrivateTagDialog.swift` | Tag field in `ProfileDetailsView`; persists via `set_config(id, 'private_tag', value or null)`; render on `ProfileRow`; test `Acct/PrivateTag.spec.swift`. |
| T078 | ACCT-008 | 🔨 Implement | Per-account mute — only per-chat mute exists. | `Notifications.swift` | Combine with T072 — toggle action lives in profile-row context menu; suppresses local notifications for that account; test bundled with T072. |
| T079 | ACCT-009 | 🧩 Complete | Mark all account chats as read — per-chat swipe only. | `ProfilesViewController.swift` | "Mark all as read" action in profile-row long-press / context menu; calls `marknoticed_all_chats(accountId)`; test `Acct/MarkAllRead.spec.swift`. |
| T080 | ACCT-010.2 | 🧩 Complete | Avatar set / crop / remove — no crop step. | reference: `dc-ios` avatar crop view | Drop-in cropper from raw `UIImage` (UIKit `UIScrollView`-based; no third-party crop lib). Wire from `AvatarPickerDialog`; reuse in instant onboarding + group/channel avatar; test `Acct/AvatarCrop.spec.swift`. |

## ONB — Onboarding & Login

No gaps — all 28 in-scope IDs ✅ in `qxp-ios-status.md`. Test coverage in
T001–T005 above.

## CONNECT — Connectivity & Networking

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T081 | CONNECT-006 | 🔨 Implement | "Try now" action — no user-triggered reconnect. | `ConnectivityView.swift` | Button in `ConnectivityView` invokes `maybeNetwork` + brief "Reconnecting…" state; test `Connect/TryNow.spec.swift` (stop IO → status drops → tap → recovers). |
| T082 | CONNECT-008 | 🧩 Complete | IMAP folder handling UI — core handles, no qxp surface. | reference: `dc-ios` folder settings | Expose Inbox / Sent / Mvbox watch toggles in advanced settings; test `Connect/ImapFolders.spec.swift`. |
| T083 | CONNECT-009 | 🔨 Implement | Background message sync — no `BGTaskScheduler` registration. | `qxpApp.swift`; reference: `dc-ios` `BackgroundManager` | Register `BGAppRefreshTaskRequest` + `BGProcessingTaskRequest`; wire to `accounts.startIo` + short `maybeNetwork`. Info.plist `BGTaskSchedulerPermittedIdentifiers`. Test waived on Sim (background tasks aren't fire-able) — assert registration via UITest launch arg. |
| T084 | CONNECT-010 | 🔨 Implement | Background fetch / push wakeups — no APNs registration, no NSE. | `qxpApp.swift`; `qxp/qxpNSE/` (target missing) | Pairs with NOTIF-010/011 — see T163–T165. |

## CHATLIST — Chat List

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T085 | CHATLIST-007 | 🔨 Implement | Contact-request / archived row labels — no in-row pills. | `ChatListRow.swift` | Render small Request / Archived pill on row; test `ChatList/RowLabels.spec.swift`. |
| T086 | CHATLIST-009 | 🧩 Complete | Mark chat read / unread — no mark-unread. | `ChatListTableViewController.swift` | Add mark-unread to trailing swipe; calls `dc_marknoticed_chat` inverse via `dc_set_chat_visibility` or a per-chat `unread` flag (core API: confirm); test `ChatList/MarkUnread.spec.swift`. |
| T087 | CHATLIST-010 | 🔨 Implement | Multi-select / edit mode — no batch UI. | `ChatListTableViewController.swift` | Top-bar Edit → `setEditing(true)` → multi-row select → bottom action bar (Archive / Pin / Mute / Delete / Read); test `ChatList/EditMode.spec.swift`. |
| T088 | CHATLIST-016 | 🧩 Complete | Add contact / join from search — no hidden-contact-for-email handling. | `ChatListViewModel.swift → updateSearch` | If query parses as email and no contact matches, synthesise "New Contact" row → tap creates contact + opens chat; test `ChatList/SearchAddContact.spec.swift`. |
| T089 | CHATLIST-019 | 🔨 Implement | Add/remove chat from widget — no widget. | `qxp/WidgetExtension/` (missing target) | Pairs with INTEGRATION-020 — see T189. |

## CHAT — Chat View & Messaging Actions

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T090 | CHAT-007.2 | 🔨 Implement | Jump-target back-stack — no return after following a quote. | `ChatViewController.swift` | Stack of `{chatId, msgId, scrollOffset}`; show "Back" pill when jump-target ≠ chronological position; test `Chat/QuoteBackstack.spec.swift`. |
| T091 | CHAT-007.3 | 🧩 Complete | Go-to-original (saved/copied) — depends on CHAT-016. | `MessageCell.swift` | After T100 ships, add "Show in original chat" entry on saved-msg context menu; jumps back via T090's back-stack; test bundled with T100. |
| T092 | CHAT-008.1 | 🔨 Implement | Reply privately — context menu has Reply only. | `MessageMenu.swift` | "Reply Privately" entry on group bubble → opens 1:1 with author, prefilled quote; test `Chat/ReplyPrivately.spec.swift`. |
| T093 | CHAT-012 | 🧩 Complete | Copy message text / link — plain text only. | `MessageMenu.swift` | Add Copy Link / Copy Email actions when bubble contains a single URL / mail; honour selection if `UITextView` selection exposed; test `Chat/CopyVariants.spec.swift`. |
| T094 | CHAT-012.1 | 🔨 Implement | Copy image to clipboard — no copy-image action. | `MessageMenu.swift` | "Copy Image" entry on image / GIF bubble → `UIPasteboard.general.image`; test `Chat/CopyImage.spec.swift`. |
| T095 | CHAT-013 | 🔨 Implement | Message info / details — no info screen. | reference: `dc-ios` `MessageInfoViewController` | New `MessageInfoView` (read receipts, send timestamp, recipients, fingerprint, raw header link); test `Chat/MessageInfo.spec.swift`. |
| T096 | CHAT-014 | 🔨 Implement | Resend failed message — failed bubble shows error only. | `MessageMenu.swift`; core `dc_resend_msgs` | "Try again" action on failed bubble → `resendMessages`; test `Chat/Resend.spec.swift` (force failure via offline + peer block → resend after restoring). |
| T097 | CHAT-015 | 🔨 Implement | Share message out of app — only attachment download. | `MessageMenu.swift` | "Share…" → `UIActivityViewController` on text + attachment; test `Chat/ShareMessage.spec.swift`. |
| T098 | CHAT-016 | 🔨 Implement | Save / unsave (bookmark) message — no `save_msgs` action. | `MessageMenu.swift`; core `dc_save_msgs` | "Save" / "Unsave" on context menu; saved messages land in Saved Messages chat; back-reference is T091; indicator is T121; test `Chat/SaveMessage.spec.swift`. |
| T099 | CHAT-017 | 🔨 Implement | Saved-message back-reference — depends on CHAT-016. | `MessageCell.swift` | Bundled with T091. |
| T100 | CHAT-019 | 🔨 Implement | Contact-request bar — no in-chat accept/block/delete bar. | `ChatViewController.swift`; reference: `dc-ios` `ContactRequestBar` | Top bar in chat view when chat is `isContactRequest` — Accept / Block / Delete actions; test `Chat/ContactRequestBar.spec.swift`. |
| T101 | CHAT-020 | 🧩 Complete | Chat header / title — no adaptive subtitle. | `ChatTitleView.swift` | Subtitle shows member count / "online" / typing / connectivity; test `Chat/HeaderSubtitle.spec.swift`. |
| T102 | CHAT-021 | 🔨 Implement | Contextual empty-chat message — no per-chat-type text. | reference: `dc-ios` `EmptyChatMessage` | Distinct copy for 1:1 / group / channel / Saved Messages / device; test `Chat/EmptyChatTypes.spec.swift`. |
| T103 | CHAT-022 | 🔨 Implement | Search within current chat — no in-chat search. | `ChatViewController.swift` | Toolbar search action → in-chat search bar with prev/next + match highlight; test `Chat/InChatSearch.spec.swift`. |
| T104 | CHAT-023 | 🔨 Implement | Clear chat — only delete-chat exists. | `GroupInfoView.swift` / `ContactView.swift` | "Clear messages" action → `dc_delete_chat_msgs` (or per-msg loop) without removing the chat; confirmation; test `Chat/ClearChat.spec.swift`. |

## MSG — Message Types & Content

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T105 | MSG-003 | 🧩 Complete | Link detection — no punycode / suspicious-URL warning. | `TextMessageCell.swift → URL handler` | Detect punycode (`xn--`) / mixed-script hosts → warning sheet before opening Safari; test `Msg/PunycodeWarning.spec.swift`. |
| T106 | MSG-003.2 | 🔨 Implement | Phone-number links — no `tel:` detection. | `TextMessageCell.swift` | `NSDataDetector(.phoneNumber)` → tap opens phone-action sheet; test `Msg/PhoneLinks.spec.swift`. |
| T107 | MSG-003.3 | 🔨 Implement | Hashtag links — no `#tag` detection. | `TextMessageCell.swift` | Custom `NSAttributedString` link attrs for `#tag` → tap opens search filtered to tag; test `Msg/Hashtag.spec.swift`. |
| T108 | MSG-003.4 | 🔨 Implement | Bot-command links — no `/command` detection. | `TextMessageCell.swift` | Link attrs for `/command` → tap inserts into composer (COMPOSE-014); test `Msg/BotCommand.spec.swift`. |
| T109 | MSG-003.5 | 🔨 Implement | Mention detection — no `@mention` detection. | `TextMessageCell.swift` | Highlight + tappable mentions → open profile; mention triggers notification (NOTIF-004); test `Msg/Mention.spec.swift`. |
| T110 | MSG-006 | 🔨 Implement | Video messages — `.video` viewType falls through to text. | new `Chat/Cells/VideoMessageCell.swift` | Inline poster + duration overlay + tap → `AVPlayerViewController`; thumbnail via `AVAssetImageGenerator`; test `Msg/VideoRoundTrip.spec.swift`. |
| T111 | MSG-011 | 🧩 Complete | Sticker messages — routed to `ImageMessageCell` with bubble. | `MessageCell.swift` | New `StickerMessageCell` without bubble background; size capped per spec; test `Msg/Sticker.spec.swift`. |
| T112 | MSG-012 | 🧩 Complete | Location / POI messages — live-location experimental. | `LocationMessageCell.swift`; `LocationStreamingService.swift` | Stabilise live-location stream (start/stop, expiry, map updates); test `Msg/LiveLocation.spec.swift`. |
| T113 | MSG-017 | 🧩 Complete | System / info messages — non-interactive. | `InfoMessageCell.swift` | Make protection-status and ephemeral-timer changes tappable → opens explainer (pairs with ENCRYPT-004); test `Msg/InfoActionable.spec.swift`. |
| T114 | MSG-019 | 🔨 Implement | HTML email rendering — no `dc_get_msg_html`, no "Show full message". | new `HtmlMessageView.swift` (WKWebView, sandboxed) | "Show full message" pill on emails with HTML → opens sandboxed WKWebView with no JS / no remote content by default (gated by SETTINGS-017); test `Msg/HtmlEmail.spec.swift`. |
| T115 | MSG-020 | 🧩 Complete | Quoted-reply rendering — no webxdc-quote preview. | `MessageCellSubviews.swift → QuoteView` | Webxdc out of scope; assert only non-webxdc quote variants render — call closed once T023 ships; reclassify as 🧪 if Section A covers. |
| T116 | MSG-021 | 🔨 Implement | Override-sender-name (`~name`) — `MessageItem` has no override field. | `MessageItem.swift` | Parse `dc_msg_get_override_sender_name`; render on bubble; test `Msg/OverrideSender.spec.swift`. |
| T117 | MSG-023 | 🔨 Implement | Read-receipt view count (channels) — no view-count UI. | `MessageFooterView.swift`; core `dc_msg_get_read_count` | Owner-only view count on channel messages; test `Msg/ChannelViewCount.spec.swift` (peer reads → count increments). |
| T118 | MSG-024 | 🔨 Implement | Download-on-demand state — `downloadState` read but unrendered. | `MessageCell.swift` | Partial-download bubble + Download button + progress; test `Msg/DownloadOnDemand.spec.swift` (large attachment under auto-download threshold). |
| T119 | MSG-025 | 🧩 Complete | Per-message encryption indicator — no per-bubble padlock. | `MessageFooterView.swift` | Padlock / envelope glyph per bubble; tap → encryption-info; test `Msg/PerMsgEncryption.spec.swift`. |
| T120 | MSG-027 | 🔨 Implement | Saved-message indicator — no `isSaved` field. | `MessageItem.swift`; `MessageFooterView.swift` | Bundled with T098 — bookmark icon on saved bubble. |

## COMPOSE — Composer

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T121 | COMPOSE-003 | 🧩 Complete | Emoji picker — system keyboard only. | `ChatInputTextView.swift` | In-app emoji-only sheet for quick reactions + composer insertion (already exists for reactions; reuse); test `Compose/EmojiPicker.spec.swift`. |
| T122 | COMPOSE-005 | 🔨 Implement | Sticker sending — no sticker picker. | new `StickerPickerSheet.swift` | Sticker pack picker; sends without bubble (pairs with MSG-011); test `Compose/StickerSend.spec.swift`. |
| T123 | COMPOSE-008 | 🔨 Implement | Paste image into composer — no paste path. | `ChatInputTextView.swift → paste:` | Override `paste(_:)` to accept `UIImage` from `UIPasteboard`; show in attachment-draft preview; test `Compose/PasteImage.spec.swift`. |
| T124 | COMPOSE-009 | 🔨 Implement | Drag-and-drop attach — no `UIDropInteraction`. | `ChatInputTextView.swift` | `UIDropInteraction` accepts `UIImage` / file URLs; test waived on Sim (drag from off-app surface is awkward — verify in QA). |
| T125 | COMPOSE-014 | 🔨 Implement | Bot-command pre-fill — depends on MSG-003.4. | `ChatViewController.swift` | Bundled with T108. |
| T126 | COMPOSE-016 | 🧩 Complete | Read-only chat handling — composer disabled, not hidden. | `ChatViewController.swift` | Hide composer when `!chat.canSend`; replace with read-only banner (mailing list, channel viewer); test `Compose/ReadOnlyHidden.spec.swift`. |

## GROUP — Groups, Channels, Broadcast, Mailing Lists

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T127 | GROUP-002 | 🔨 Implement | Create unencrypted "email" group — no email-group path. | `NewGroupView.swift`; core `dc_create_group_chat(0, ...)` | Toggle for "Email group" (encrypted off) in create flow; test `Group/EmailGroup.spec.swift`. |
| T128 | GROUP-004 | 🔨 Implement | Clone group/channel — no template prefill. | `NewGroupView.swift`; core `dc_clone_chat` | Long-press existing group → "Clone" → `NewGroupView` prefilled with name (clone-suffixed) + members; test `Group/Clone.spec.swift`. |
| T129 | GROUP-007.1 | 🔨 Implement | Past-members section — no UI. | `GroupInfoView.swift`; `dc_get_chat_contacts(DC_GCL_ADD_SELF | DC_GCL_VERIFIED_ONLY?…)` past-only flag | Past-members section below current roster; test `Group/PastMembers.spec.swift`. |
| T130 | GROUP-011.1 | 🔨 Implement | Channel view count for owner — no per-msg count. | `MessageFooterView.swift` | Bundled with T117. |
| T131 | GROUP-012 | 🧩 Complete | Mailing-list chats — no list-specific UI. | `MailingListProfile.swift` | Read-only header + member list (no add/remove); composer suppressed (T126); test `Group/MailingList.spec.swift`. |

## CONTACT — Contacts

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T132 | CONTACT-001 | 🧩 Complete | Contact list — no dedicated screen. | `ComposeView.swift` | Dedicated `ContactListView` reachable from Profiles tab → settings (mirrors `dc-ios`); reuse `ContactPicker` cell; test `Contact/ContactList.spec.swift`. |
| T133 | CONTACT-012 | 🔨 Implement | Delete contact — only delete-chat exists. | `ContactView.swift`; core `dc_delete_contact` | "Delete contact" action in `ContactView` menu; confirmation; test `Contact/DeleteContact.spec.swift`. |
| T134 | CONTACT-017 | 🔨 Implement | Bot indicator — no UI. | `ContactView.swift`; `DcContact.isBot` | Expose `dc_contact_is_bot` on `DcContact`; render "Bot" label in `ContactView` + chat row prefix; test `Contact/BotIndicator.spec.swift`. |

## ENCRYPT — Security & Encryption

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T135 | ENCRYPT-004 | 🧩 Complete | Protection-status info — no interactive learn-more. | `InfoMessageCell.swift` | Tap protection-status system message → explainer sheet; test `Encrypt/ProtectionStatus.spec.swift` (bundled with T113). |
| T136 | ENCRYPT-005 | 🧩 Complete | Verified badge / icon — absent from chat list / chat title. | `ChatListRow.swift`; `ChatTitleView.swift` | Render `checkmark.seal` next to name in chat-list row + title bar for verified chats; test `Encrypt/VerifiedBadge.spec.swift`. |
| T137 | ENCRYPT-008 | 🧩 Complete | Classic/unencrypted email handling — receive only. | `NewGroupView.swift` | Email-group create path is GROUP-002 (T127); receive + display already work — close ENCRYPT-008 once T127 ships. |

## QR — QR Codes, Invites & Secure Join

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T138 | QR-002 | 🔨 Implement | Scan QR from image file — scanner is camera-only. | `ScanQrView.swift` | "Choose from Photos" action → `PHPickerViewController` → `CIDetector(ofType: CIDetectorTypeQRCode)` → feed payload through `QrDispatch`; test `Qr/ScanFromImage.spec.swift`. |
| T139 | QR-003 | 🧩 Complete | Scan QR from clipboard — text only, not image. | `ScanQrView.swift` | If `UIPasteboard.general.image != nil` → CIDetector → dispatch; test `Qr/ScanFromClipboardImage.spec.swift`. |
| T140 | QR-004.3 | 🔨 Implement | Copy QR image to clipboard — only the code string. | `QrShowView.swift` | "Copy QR image" copies the rendered `UIImage` to `UIPasteboard.general.image`; test `Qr/CopyQrImage.spec.swift`. |
| T141 | QR-012 | 🔨 Implement | Tabbed scan/show QR UI — separate screens. | `QrShowView.swift` + `ScanQrView.swift` | Combine under one screen with Picker / segmented control switching show / scan tabs; test `Qr/TabbedUi.spec.swift`. |

## EPHEMERAL — Disappearing Messages & Auto-Delete

No gaps — all 5 IDs ✅ in `qxp-ios-status.md`. Test coverage in T052.

## MEDIA — Media, Gallery & Viewers

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T142 | MEDIA-002.1 | 🔨 Implement | Global (all-chats) media view — always chat-scoped. | `ChatMediaView.swift` | Entry from Profiles → Settings → "All Media" → cross-chat `dc_get_chat_media(0, …)`; test `Media/GlobalGallery.spec.swift`. |
| T143 | MEDIA-003 | 🧩 Complete | Files browser — no filename search. | `ChatMediaView.swift` | Search bar on Files tab; filter by `dc_msg_get_filename`; test `Media/FilesSearch.spec.swift`. |
| T144 | MEDIA-009 | 🔨 Implement | Image cropper — raw `UIImage` hand-off. | bundled with T080 | See T080. |
| T145 | MEDIA-013 | 🔨 Implement | Fullscreen avatar view — not tappable. | `ContactView.swift`; `GroupInfoView.swift` | Tap avatar → `ImagePreview` fullscreen; test `Media/FullscreenAvatar.spec.swift`. |
| T146 | MEDIA-014 | 🔨 Implement | Drag image out of app — no `UIDragInteraction`. | `ImageMessageCell.swift` | `UIDragInteraction` provides `NSItemProvider` for image; test waived on Sim — verify by dragging into Files / Photos in QA. |

## NOTIF — Notifications

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T147 | NOTIF-001 | 🔨 Implement | Global notifications toggle — no settings screen. | new `NotificationsSettingsView.swift` | Notifications section under Profiles → Settings; master toggle, mention/reaction subtoggles, content-privacy (T155); test `Notif/SettingsScreen.spec.swift`. |
| T148 | NOTIF-002 | 🧩 Complete | System (OS) notifications — in-process only. | depends on NOTIF-010/011 | Local notifications already work foreground; background delivery requires push (T163–T165). Close NOTIF-002 once push lands. |
| T149 | NOTIF-004 | 🔨 Implement | Mention notifications — `IncomingMsg` only. | `LocalNotificationCenter.swift` | Detect mention via core helper (`dc_msg_has_html` is wrong — use `dc_msg_get_text` + member list, or `Reactions`/`Mentions` event when core ships it); raise even when chat muted; test `Notif/Mention.spec.swift`. |
| T150 | NOTIF-006 | 🔨 Implement | Reaction notifications — no `IncomingReaction` subscription. | `LocalNotificationCenter.swift`; `DcEventHandler.swift` | Subscribe to `DC_EVENT_INCOMING_REACTION`; raise notification; test `Notif/Reaction.spec.swift`. |
| T151 | NOTIF-010 | 🔨 Implement | Push notifications — no APNs pipeline. | new APNs registration in `qxpAppDelegate`; `notifier/` deploy | Register for remote notifications; pipe device token to `notifier/`; pairs with T152 (NSE) and the `notifier/` README runbook. Test waived on Sim — verify on TestFlight + real device. |
| T152 | NOTIF-011 | 🔨 Implement | Notification Service Extension — no NSE target. | new `qxpNSE/` target (already a directory shell) | NSE pulls encrypted payload metadata; decrypts via shared core lib; updates content + badge before delivery; test waived on Sim. |
| T153 | NOTIF-011.1 | 🔨 Implement | Silent badge-only notification — depends on T152. | `qxpNSE/` | Honour `content-available` silent push to bump badge without banner; test waived. |
| T154 | NOTIF-011.2 | 🧩 Complete | Remote notification clearing — same-device only. | `LocalNotificationCenter.swift` | On `MsgsNoticed` for chat C, clear delivered notifications matching `threadIdentifier == "chat-\(C)"` and propagate via silent push (depends on T152/T153); test `Notif/ClearOnRead.spec.swift` (same-device leg only on Sim). |
| T155 | NOTIF-012 | 🔨 Implement | Notification content privacy — body always shown. | bundled in T147 | Toggle in T147's screen; hides body text when off, replaces with "New message"; test bundled with T147. |
| T156 | NOTIF-013 | 🧩 Complete | Connectivity toast / banner — status only. | `ChatListTableViewController.swift` | Toast in chat-list header on disconnect with "Try now" CTA (pairs with T081); test `Notif/ConnectivityToast.spec.swift`. |
| T157 | NOTIF-014 | 🔨 Implement | In-app sound for open chat — no in-chat sound. | new `MessageSoundService.swift` | `AVAudioServicesPlaySystemSound`; opt-out toggle in T147; test `Notif/InChatSound.spec.swift` (assert toggle persists; audio playback waived on Sim). |
| T158 | NOTIF-016 | 🔨 Implement | Notification health diagnostics — none. | `NotificationsSettingsView.swift` | Diagnostics row: authorization status, registration status, last token, last delivered timestamp; test `Notif/Diagnostics.spec.swift`. |
| T159 | NOTIF-017 | 🔨 Implement | Notify-token in debug log — depends on T151. | `qxpAppDelegate.swift` | Once registration ships, log token to ring buffer + expose via `LogView`; test bundled with T151. |

## SEARCH — Search

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T160 | SEARCH-002 | 🔨 Implement | In-chat message search — no UI. | bundled with T103 | See T103. |
| T161 | SEARCH-006 | 🔨 Implement | Help-page search — no bundled help. | pairs with DEV-014/L10N-008 | See T178. |

## BACKUP — Backup & Multi-Device

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T162 | BACKUP-001 | 🧩 Complete | Backup export — no device-owner auth gate. | bundled with T076 | See T076 — `LAContext.evaluatePolicy` before `BackupExportView` shows the file. |
| T163 | BACKUP-005 | 🧩 Complete | "Backup too new" guard — no explicit message. | `ScanQrView.swift` | Already covered by T003 — guard string lives in `tooNewMessage`. Close on T003 sign-off. |

## SETTINGS — Settings & Appearance

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T164 | SETTINGS-008 | 🧩 Complete | Language selection — English-only. | `Localizable.xcstrings`; `AppearanceView.swift` | Pairs with L10N-001/003. See T180. |
| T165 | SETTINGS-014 | 🧩 Complete | Multi-device ("BCC self") toggle — no dedicated row. | `ChatsSettingsView.swift` | Row + disable-warning sheet; test `Settings/BccSelf.spec.swift`. |
| T166 | SETTINGS-015 | 🔨 Implement | "Show classic emails" mode — no picker. | `ChatsSettingsView.swift`; core `show_emails` | Off / accepted / all picker; test `Settings/ShowClassicEmails.spec.swift`. |
| T167 | SETTINGS-017 | 🔨 Implement | HTML-email remote-content settings — none. | `ChatsSettingsView.swift`; new gate in `HtmlMessageView` | Ask / never / always-load picker; gates `WKWebView` content loading from T114; test `Settings/RemoteContent.spec.swift`. |
| T168 | SETTINGS-021 | 🔨 Implement | Donate link — none. | `AboutView.swift` | Link to delta.chat donate page; test `Settings/DonateLink.spec.swift`. |

## INTEGRATION — OS Integrations

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T169 | INTEGRATION-003 | 🔨 Implement | Universal / deep links — no `applinks:`. | `qxp.entitlements`; `qxpApp.swift` | `applinks:i.delta.chat`; route `https://i.delta.chat/#…` through `handleDeepLink`; test waived on Sim (universal links require a registered AASA host) — verify on TestFlight. |
| T170 | INTEGRATION-004 | 🧩 Complete | mailto handling — not registered scheme. | `Info.plist`; `qxpApp.swift` | Add `mailto` to `LSApplicationQueriesSchemes` + `CFBundleURLTypes`; route through `QrDispatch` / open-chat-by-email; test `Integration/Mailto.spec.swift`. |
| T171 | INTEGRATION-008 | 🧩 Complete | Drag-and-drop — composer drag partly; image drag-out not confirmed. | bundled with T124 / T146 | See T124 / T146. |
| T172 | INTEGRATION-020 | 🔨 Implement | Home-screen widget — no WidgetKit target. | new `qxpWidget/` target | Small widget: latest 3 chats + unread counts; tap deep-links into chat (depends on T169); test waived on Sim. |
| T173 | INTEGRATION-021 | 🔨 Implement | App Clip — no App Clip target. | new `qxpAppClip/` target | Stretch — invite-link App Clip lets first-time recipients onboard without full install; test waived. |
| T174 | INTEGRATION-022 | 🧩 Complete | Files-app integration — no open-in-place. | `Info.plist` `LSSupportsOpeningDocumentsInPlace`; `UIDocumentBrowserViewController` for backups | Declare document types (`.tar`, `.xdc` excluded); backups accessible via Files; test `Integration/FilesApp.spec.swift`. |
| T175 | INTEGRATION-023 | 🔨 Implement | iCloud key-value store — no `NSUbiquitousKeyValueStore`. | `qxp.entitlements`; `AppState+Settings.swift` | Sync per-account display order + theme + accent across devices via KVS; test waived on Sim. |

## L10N — Localization & Accessibility

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T176 | L10N-001 | 🔨 Implement | Multi-language localization — English-only. | `Localizable.xcstrings` | Import dc-ios translation set into `.xcstrings`; pull via existing tooling; test `L10n/SwitchLanguage.spec.swift` (set device locale via launch arg → assert UI re-renders strings). |
| T177 | L10N-002 | 🧩 Complete | RTL layout support — untested. | systemic | Force RTL via launch arg `-AppleLanguages "(ar)"` → smoke run + key screens; close once T176 ships RTL strings; test `L10n/Rtl.spec.swift`. |
| T178 | L10N-003 | 🔨 Implement | Core stock-string localization — no `dc_set_stock_translation`. | `AppState.initialize` | Push localized core stock strings on locale change; bundled with T176 — gates assertions on system messages in localized form. |
| T179 | L10N-005 | 🧩 Complete | Screen-reader / VoiceOver — partial coverage. | systemic | Sweep: every interactive view has an `accessibilityLabel`; group avatars/messages have hint + value; test `L10n/VoiceOverCoverage.spec.swift` (snapshot of `accessibilityElements`). |
| T180 | L10N-006 | 🧩 Complete | Accessibility-aware behaviours — partial. | systemic | Reduce-motion respects scroll-to-bottom animation; in-chat sound (T157) honours mute-switch / silent-mode; bundled with T179. |
| T181 | L10N-008 | 🔨 Implement | Localized bundled help — none. | new `qxp/Help/` bundle | Pairs with T182. |

## DEV — Developer, Experimental & Debug

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T182 | DEV-002 | 🧩 Complete | Log file / folder access — in-app + share only. | `LogView.swift` | "Open in Files" action; depends on T174. |
| T183 | DEV-003 | 🔨 Implement | Experimental-features panel — none. | new `ExperimentalFeaturesView.swift` | Settings → Advanced → Experimental; gates `LocationStreamingService`, encrypted-accounts (T185), webxdc-when-it-arrives; test `Dev/ExperimentalPanel.spec.swift`. |
| T184 | DEV-005 | 🧩 Complete | Storage-usage report — embedded in log. | `LogView.swift` | Dedicated report screen: per-account DB size, blobs size, cache; test `Dev/StorageReport.spec.swift`. |
| T185 | DEV-006 | 🧩 Complete | On-demand location streaming — experimental. | `LocationStreamingService.swift` | Gate behind T183; bundled. |
| T186 | DEV-009 | 🔨 Implement | Encrypted-accounts experiment — no toggle. | `ExperimentalFeaturesView.swift`; core `dc_accounts_*encrypted*` | Surface in T183's panel; reuse pattern from dc-ios; test `Dev/EncryptedAccounts.spec.swift`. |
| T187 | DEV-014 | 🔨 Implement | Bundled offline help — none. | new `qxp/Help/` bundle | Help bundle per locale; reachable from Profiles → Settings → Help; in-page search (SEARCH-006); test `Dev/Help.spec.swift`. |
| T188 | DEV-015 | 🔨 Implement | NSE debug ring buffer — depends on NSE. | `qxpNSE/` | Once NSE ships (T152), shared App-Group ring buffer; surface in `LogView`; test waived. |
| T189 | DEV-018 | 🔨 Implement | Device-owner auth gate — `LocalAuthentication` unused. | `AppState+Settings.swift` | Master toggle "Require Face ID/Touch ID on launch" + per-feature gates (T076, T162); test `Dev/DeviceOwnerAuth.spec.swift` (Sim biometric enroll via Features menu, gate via test-mode bypass). |

---

## Summary

| Type | Count |
|------|------:|
| 🧪 Test-only (qxp ✅, untested) | 67 (T001–T067) |
| 🧩 Complete (qxp 🚧) | 32 |
| 🔨 Implement (qxp ❌) | 90 |
| **Total tasks** | **189** |

Section A (demo essentials): **T001–T071** — 67 e2e specs + 4 implementation
fixes (T068 GIF receive, T069 notification-body summarytext, T070 inline
markdown, T071 Giphy picker + send).

Section B (post-demo): **T072–T189**, 118 tasks across 18 domains.

Not listed (already at end state): the 3 specs currently green
(`Smoke/LaunchTests`, `Onboarding/InstantOnboardingTests`,
`Onboarding/ManualLoginTests`) and every ➖ row.

Excluded as out of scope: WEBXDC (19) + CALL (14) domains, plus 5
webxdc/call-dependent `❌` rows (`MSG-013`, `MSG-014`, `COMPOSE-004.4`,
`NOTIF-007`, `SEARCH-005`), plus all `➖` not-applicable rows.

## Maintenance

After every task lands, **both** files must be updated in the same change:

1. **This file (`IOS_ROADMAP.md`)**:
   - Prefix the `#` cell with `✅` (e.g. `T003` → `✅ T003`).
   - Rewrite the *Definition of done* cell to start with `Done — …` and
     point at the concrete artifacts (state-module path, key view
     paths, and the spec under `qxpUITests/`). If the task was bundled
     with another (e.g. T080 + T144), say so explicitly so the bundle
     is auditable from either row.

2. **`qxp-ios-status.md`** (the per-feature scan):
   - Flip the `qxp` column to `✅` (or `🚧` if the change closed only
     part of the gap).
   - Append the test path to the `Note` cell — exact form
     `qxpUITests/<Phase>/<File>.spec.swift` — so future scans can
     resolve "shipped + tested" without re-grepping.
   - If the task moved a tally (e.g. `❌` → `✅`), re-run the Summary
     section's percentages on the next bulk update — not required per
     task, but flag it so it doesn't drift indefinitely.

Other notes:

- The 🧪/🧩/🔨 split is a point-in-time snapshot of qxp-ios v0.1.0. If
  the code moves ahead independently, re-derive from a fresh scan
  before resuming.
- Test→feature mapping was inferred from spec scope; if a 🧪 task finds
  the feature is in fact already covered by another spec, close it as
  a no-op and note it (still tick + update status row — the deliverable
  is the cross-reference).
- Doc-only closes (no behavior shipped) skip the version bump per
  `../ios/AGENTS.md`. Feature/bugfix tasks always bump (minor/patch).
