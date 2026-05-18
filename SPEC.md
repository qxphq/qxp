# Delta Chat Client — Feature Specification

A structured, ID'd feature inventory of the **official Delta Chat clients**, extracted from source.
Intended as a reference spec for tracking feature parity and implementation status across platforms.

## Sources

| Platform | Repo | Stack | Version scanned |
|----------|------|-------|-----------------|
| Desktop  | `deltachat-desktop` | React/TypeScript; Electron + Tauri 2 + Browser targets | 2.49.1 |
| iOS      | `deltachat-ios` | Swift/UIKit; native app + extensions | ~2.49 (CHANGELOG `Unreleased`) |

Both clients wrap the shared `deltachat-core-rust` library. This spec covers **client-observable
features** (UI, integrations, behavior) — not core protocol internals.

## How to read

- Features are grouped into 22 **domains**. Each feature has a stable ID `<DOMAIN>-<NNN>`;
  sub-features use `<DOMAIN>-<NNN>.<N>`. IDs do not change — append, never renumber.
- Two status columns: **DT** (desktop) and **iOS**.
- `Refs` links related feature IDs (including cross-domain).
- Screen layouts are intentionally omitted — they differ per platform; this tracks *capabilities*.

## Status legend

| Symbol | Meaning |
|--------|---------|
| ✅ | Implemented (found in source scan) |
| 🧪 | Implemented but experimental / behind a flag |
| ⚠️ | Partial, or materially more limited than the other platform |
| ❌ | Not found in scan / explicitly absent |
| ➖ | Not applicable to this platform (OS paradigm differs) |

> **Accuracy note:** status reflects an automated source scan. `❌` means "not surfaced by the
> scan", which is strong but not absolute evidence of absence — verify before treating as final.

## Platform notes

- **Desktop build targets:** `deltachat-desktop` ships three builds — **Electron**, **Tauri 2**,
  **Browser**. The DT column reflects the **Electron** build (the most complete). Features that
  are Electron-only are flagged in the Description.
- **Push model:** desktop holds a persistent IMAP connection + background sync; iOS uses APNs
  push + background fetch + a Notification Service Extension. Push-related capabilities therefore
  diverge by design.
- **Input model:** desktop is pointer + keyboard (context menus, shortcuts, hover); iOS is touch
  (swipe actions, long-press, multi-select bars). Equivalent capabilities may use different UX.

## Notable platform asymmetries

Desktop-only (or far ahead): keyboard shortcut system [KEYBIND/`DEV`], native menu bar & system
tray [INTEGRATION-010/011], multi-window [INTEGRATION-014], rich theme engine + custom themes
[SETTINGS-004], UI zoom [SETTINGS-007], global voice-message player [MEDIA-007], per-chat
right-click context menu [CHATLIST-011].

iOS-only (or far ahead): home-screen widget [INTEGRATION-020], App Clip [INTEGRATION-021], Siri
intents [INTEGRATION-024], CallKit + VoIP push + Picture-in-Picture [CALL-005/006/007], push
notifications & Notification Service Extension [NOTIF-010/011], per-message multi-select
[CHAT-018], in-chat unread divider [CHAT-006], swipe-to-reply [CHAT-009.1], device-owner
(Face ID) auth gate [ACCT-005.1], Dynamic Type font scaling [L10N-004].

## Domain index

| ID | Domain |
|----|--------|
| [ACCT](#acct--accounts--profiles) | Accounts & Profiles |
| [ONB](#onb--onboarding--login) | Onboarding & Login |
| [CONNECT](#connect--connectivity--networking) | Connectivity & Networking |
| [CHATLIST](#chatlist--chat-list) | Chat List |
| [CHAT](#chat--chat-view--messaging-actions) | Chat View & Messaging Actions |
| [MSG](#msg--message-types--content) | Message Types & Content |
| [COMPOSE](#compose--composer) | Composer |
| [GROUP](#group--groups-channels-broadcast-mailing-lists) | Groups, Channels, Broadcast, Mailing Lists |
| [CONTACT](#contact--contacts) | Contacts |
| [ENCRYPT](#encrypt--security--encryption) | Security & Encryption |
| [QR](#qr--qr-codes-invites--secure-join) | QR Codes, Invites & Secure Join |
| [EPHEMERAL](#ephemeral--disappearing-messages--auto-delete) | Disappearing Messages & Auto-Delete |
| [MEDIA](#media--media-gallery--viewers) | Media, Gallery & Viewers |
| [WEBXDC](#webxdc--webxdc-apps) | Webxdc Apps |
| [CALL](#call--calls) | Calls |
| [NOTIF](#notif--notifications) | Notifications |
| [SEARCH](#search--search) | Search |
| [BACKUP](#backup--backup--multi-device) | Backup & Multi-Device |
| [SETTINGS](#settings--settings--appearance) | Settings & Appearance |
| [INTEGRATION](#integration--os-integrations) | OS Integrations |
| [L10N](#l10n--localization--accessibility) | Localization & Accessibility |
| [DEV](#dev--developer-experimental--debug) | Developer, Experimental & Debug |

---

## ACCT — Accounts & Profiles

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| ACCT-001 | Multi-account support | ✅ | ✅ | Multiple independent accounts/profiles, each with its own database. | |
| ACCT-002 | Account list / switcher | ✅ | ✅ | DT: always-visible avatar sidebar. iOS: modal switcher opened from chat list. | |
| ACCT-002.1 | Per-account unread badge | ✅ | ✅ | Fresh-message count shown per account. | NOTIF-009 |
| ACCT-002.2 | Per-account muted indicator | ✅ | ✅ | | ACCT-008 |
| ACCT-002.3 | Per-account connectivity state | ✅ | ✅ | Connected / connecting / updating shown per account. | CONNECT-001 |
| ACCT-002.4 | Background-sync-disabled indicator | ✅ | ➖ | DT marks accounts excluded from background sync. | CONNECT-009 |
| ACCT-002.5 | Account hover info tooltip | ✅ | ➖ | Hover-only; N/A on touch. | |
| ACCT-002.6 | Manual account reordering | ✅ | ✅ | DT: drag-and-drop. iOS: "move to top". | |
| ACCT-002.7 | Encrypted-database warning | ❌ | ✅ | iOS prefixes ⚠️ on accounts with an encrypted DB. | DEV-009 |
| ACCT-003 | Add account | ✅ | ✅ | Creates a new unconfigured account and routes to onboarding. | ONB-001 |
| ACCT-004 | Switch active account | ✅ | ✅ | | |
| ACCT-004.1 | Switch account mid share/forward | ✅ | ✅ | Pick a target in another account when sharing/forwarding. | CHAT-015 |
| ACCT-005 | Delete account | ✅ | ✅ | Removes account, DB and (iOS) keychain secret/Siri interactions. | |
| ACCT-005.1 | Device-owner auth gate on delete | ❌ | ✅ | iOS requires passcode / Touch ID / Face ID. | |
| ACCT-006 | Restore last-used account on startup | ✅ | ✅ | | |
| ACCT-007 | Private profile tag/label | ✅ | ✅ | Local-only label; not sent to contacts. | |
| ACCT-008 | Per-account mute | ✅ | ✅ | Mutes all notifications for an account. | NOTIF-001 |
| ACCT-009 | Mark all account chats as read | ✅ | ⚠️ | DT: single account-menu action. iOS: via archive / multi-select only. | CHATLIST-009 |
| ACCT-010 | Edit own profile | ✅ | ✅ | Self-profile editor. | |
| ACCT-010.1 | Display name | ✅ | ✅ | Required before account is usable. | |
| ACCT-010.2 | Avatar set / crop / remove | ✅ | ✅ | | MEDIA-009 |
| ACCT-010.3 | Status / signature text | ✅ | ✅ | Default message footer (`selfstatus`). | |
| ACCT-011 | No-account / unconfigured states | ✅ | ✅ | Dedicated screens when no configured account exists. | ONB-001 |

## ONB — Onboarding & Login

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| ONB-001 | First-run welcome screen | ✅ | ✅ | Shown on first launch / when no account is configured. | |
| ONB-002 | Instant onboarding (chatmail) | ✅ | ✅ | One-tap account creation on the bundled default chatmail server. | |
| ONB-002.1 | Set name + avatar during signup | ✅ | ✅ | | ACCT-010 |
| ONB-002.2 | Choose alternative chatmail server | ✅ | ✅ | Opens a public list of chatmail relays. | |
| ONB-002.3 | Custom chatmail server via QR | ✅ | ✅ | Scanned DCACCOUNT/DCLOGIN QR overrides the relay host. | ONB-006 |
| ONB-002.4 | User agreement / privacy hint | ✅ | ✅ | Terms / privacy-policy text before account creation. | |
| ONB-003 | Email + password login (classic) | ✅ | ✅ | Manual setup with an existing email account. | |
| ONB-004 | Provider database / hints | ✅ | ✅ | Auto-detects provider; shows before-login hint + broken-provider warning. | |
| ONB-005 | Advanced server configuration | ✅ | ✅ | Manual server config section. | |
| ONB-005.1 | IMAP settings | ✅ | ✅ | Server, port, login, security. | |
| ONB-005.2 | SMTP settings | ✅ | ✅ | Server, port, login, password, security. | |
| ONB-005.3 | Certificate-check mode | ✅ | ✅ | Automatic / strict / accept-invalid. | |
| ONB-005.4 | Security mode | ✅ | ✅ | Automatic / SSL-TLS / STARTTLS / plain. | |
| ONB-006 | QR account creation (DCACCOUNT) | ✅ | ✅ | Creates an account on a relay referenced by a scanned QR. | QR-009 |
| ONB-007 | QR login (DCLOGIN) | ✅ | ✅ | Configures an account from full credentials in a QR. | QR-009 |
| ONB-008 | QR invite → onboarding + secure-join | ✅ | ✅ | Scanning a contact/group invite on a fresh device chains signup + join. | QR-005 |
| ONB-009 | Backup import during setup (from file) | ✅ | ✅ | Imports a backup archive as a new account. | BACKUP-002 |
| ONB-010 | Add as second device | ✅ | ✅ | Receives an account from another device over the local network. | BACKUP-003 |
| ONB-011 | "Backup too new" guard | ✅ | ✅ | Warns when a backup needs a newer app version. | |
| ONB-012 | Configure-progress UI | ✅ | ✅ | Progress + success/failure feedback during configuration. | |
| ONB-013 | Transport management | ✅ | ✅ | Multiple email transports per account. | CONNECT-007 |
| ONB-013.1 | Add transport via QR | ✅ | ✅ | Scan DCACCOUNT/DCLOGIN on a configured account. | |
| ONB-013.2 | Edit transport credentials | ✅ | ✅ | Email address locked; server settings editable. | |
| ONB-013.3 | Set default sending transport | ✅ | ✅ | | |
| ONB-013.4 | Hide transport from contacts | ✅ | ✅ | Marks a transport unpublished. | |
| ONB-014 | Proxy configuration during onboarding | ✅ | ✅ | Set up / scan a proxy before logging in. | CONNECT-005 |
| ONB-015 | Cancel onboarding | ✅ | ✅ | Removes the unconfigured account and returns to prior state. | |
| ONB-016 | Scan invitation code during onboarding | ✅ | ✅ | QR-scan entry point inside the signup flow. | QR-001 |

## CONNECT — Connectivity & Networking

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| CONNECT-001 | Connectivity status indicator | ✅ | ✅ | Connected / connecting / updating / offline. DT: Settings button. iOS: chat-list title. | |
| CONNECT-002 | Connectivity detail report | ✅ | ✅ | Core-rendered HTML per-relay/folder connectivity report. | |
| CONNECT-003 | Network-change handling | ✅ | ✅ | Reacts to online/offline; triggers `maybeNetwork`. | |
| CONNECT-004 | Reconnect on resume from sleep/foreground | ✅ | ✅ | Forces a network check when the app/device resumes. | |
| CONNECT-005 | Proxy configuration | ✅ | ✅ | Add/list/select/delete proxies (SOCKS5/HTTP/SS); master enable toggle. | |
| CONNECT-005.1 | Add proxy by URL | ✅ | ✅ | Pasted URL validated via core QR-check. | |
| CONNECT-005.2 | Add proxy via QR scan | ✅ | ✅ | | QR-009 |
| CONNECT-005.3 | Proxy from scanned `proxy:` QR | ✅ | ✅ | Scanning a proxy QR anywhere offers to configure it. | QR-009 |
| CONNECT-005.4 | Share proxy | ⚠️ | ✅ | DT: copy proxy URL. iOS: dedicated share sheet. | |
| CONNECT-006 | Connectivity reconnect action | ✅ | ✅ | "Try now" / force network refresh. | NOTIF-013 |
| CONNECT-007 | Multiple transports per account | ✅ | ✅ | List, edit, set-default, hide, remove transports. | ONB-013 |
| CONNECT-008 | IMAP folder handling | ✅ | ⚠️ | DT: watch-sentbox, auto-move to DeltaChat folder, fetch-only options (legacy/non-chatmail). iOS: handled via core config. | |
| CONNECT-009 | Background message sync | 🧪 | ✅ | DT: "sync all accounts" experimental toggle keeps IO for non-active accounts. iOS: OS background fetch + push. | NOTIF-010 |
| CONNECT-010 | Background fetch / push wakeups | ➖ | ✅ | iOS performs core `backgroundFetch` on push / background-app-refresh. | NOTIF-010 |

## CHATLIST — Chat List

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| CHATLIST-001 | Chat list rendering | ✅ | ✅ | Virtualized list: avatar, name, last-message summary, time, status, counters. | |
| CHATLIST-002 | Archived chats + archive view | ✅ | ✅ | Separate archive view; archive-link entry in main list. | |
| CHATLIST-002.1 | Archive empty-state hint | ✅ | ✅ | | |
| CHATLIST-003 | Pinned chats | ✅ | ✅ | Pin/unpin; pinned sort to top. | |
| CHATLIST-004 | Muted indicator | ✅ | ✅ | | ACCT-008 |
| CHATLIST-005 | Unread badges / counters | ✅ | ✅ | Per-chat fresh-message count. | |
| CHATLIST-006 | Delivery-status indicator on row | ✅ | ✅ | Pending / delivered / read / failed of latest outgoing msg. | MSG-022 |
| CHATLIST-007 | Contact-request & archived row labels | ✅ | ✅ | In-row "Request" / "Archived" pills. | CHAT-019 |
| CHATLIST-008 | Location-streaming row indicator | ⚠️ | ✅ | Marks chats currently sharing live location. | DEV-006 |
| CHATLIST-008.1 | "Recently seen" avatar dot | ✅ | ✅ | | |
| CHATLIST-009 | Mark chat read / unread | ✅ | ✅ | DT: context menu. iOS: swipe (incl. mark-unread). | |
| CHATLIST-010 | Multi-select / edit mode | ✅ | ✅ | Batch archive, pin, mute, delete, mark-read. | |
| CHATLIST-011 | Per-chat quick actions | ✅ | ✅ | DT: right-click context menu. iOS: swipe actions. (No per-row context menu on iOS.) | |
| CHATLIST-012 | "Saved Messages" self-chat | ✅ | ✅ | | CHAT-021 |
| CHATLIST-013 | Device / system chat | ✅ | ✅ | App messages, changelog, update info. | |
| CHATLIST-014 | New-chat entry point | ✅ | ✅ | DT: floating "+" button (Ctrl+N). iOS: "+" → new-chat screen. | CONTACT-001 |
| CHATLIST-015 | Chat-list search | ✅ | ✅ | | SEARCH-001 |
| CHATLIST-016 | Add contact / join from search input | ✅ | ⚠️ | DT: pseudo-items for new email & invite links. iOS: surfaces hidden contacts for email queries. | |
| CHATLIST-017 | Live re-sort on new activity | ✅ | ✅ | | |
| CHATLIST-018 | Keyboard chat navigation | ✅ | ➖ | Next/prev chat, focus list via shortcuts. | DEV-016 |
| CHATLIST-019 | Add/remove chat from home-screen widget | ❌ | ✅ | iOS 17+ context action. | INTEGRATION-020 |
| CHATLIST-020 | Aggregate unread on account button | ✅ | ✅ | | ACCT-002.1 |

## CHAT — Chat View & Messaging Actions

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| CHAT-001 | Open chat / message list | ✅ | ✅ | Virtualized message list with incremental fetch. | |
| CHAT-002 | Day-marker date dividers | ✅ | ✅ | | |
| CHAT-003 | Scroll-to-bottom button | ✅ | ✅ | Floating jump-down button with unread counter. | |
| CHAT-004 | Scroll to first unread on open | ✅ | ✅ | | |
| CHAT-005 | Mark-as-read on view | ✅ | ✅ | Messages marked seen as they enter the viewport. | |
| CHAT-006 | In-chat unread divider | ❌ | ✅ | iOS inserts an "unread messages" marker row. DT shows day markers only. | |
| CHAT-007 | Jump to message | ✅ | ✅ | Scroll + highlight a target message. | |
| CHAT-007.1 | Jump to quoted message | ✅ | ✅ | Tapping a quote scrolls to the original (or its chat). | MSG-020 |
| CHAT-007.2 | Jump-target back-stack | ✅ | ⚠️ | DT keeps a stack to return after following a quote. | |
| CHAT-007.3 | Go-to-original (saved/copied msg) | ✅ | ✅ | Button jumps from a saved copy to its source. | CHAT-017 |
| CHAT-008 | Reply / quote a message | ✅ | ✅ | Adds the message as a quote in the draft. | COMPOSE-011 |
| CHAT-008.1 | Reply privately | ✅ | ✅ | In groups, reply to a member in a 1:1 chat. | |
| CHAT-009 | Forward message(s) | ✅ | ✅ | Forward to chat(s), with confirmation; cross-account supported. | ACCT-004.1 |
| CHAT-009.1 | Swipe-to-reply | ❌ | ✅ | iOS leading-swipe gesture triggers reply. DT uses keyboard select-reply. | COMPOSE-012 |
| CHAT-010 | Message context menu | ✅ | ✅ | Long-press / right-click action menu. | |
| CHAT-011 | Delete message — for me | ✅ | ✅ | | |
| CHAT-011.1 | Delete message — for everyone | ✅ | ✅ | Own messages only, in encrypted sendable non-self chats. | ENCRYPT-001 |
| CHAT-012 | Copy message text / link | ✅ | ✅ | Context-aware copy of text, selection, link or email. | |
| CHAT-012.1 | Copy image to clipboard | ✅ | ✅ | | |
| CHAT-013 | Message info / details | ✅ | ✅ | Metadata + per-recipient delivery/read receipts. | MSG-022 |
| CHAT-014 | Resend failed message | ✅ | ✅ | | |
| CHAT-015 | Share message out of app | ⚠️ | ✅ | iOS: OS share sheet. DT: export attachment / save. | INTEGRATION-001 |
| CHAT-016 | Save / unsave (bookmark) message | ✅ | ✅ | Bookmarks into Saved Messages; re-save moves to bottom. | CHATLIST-012 |
| CHAT-017 | Saved-message back-reference | ✅ | ✅ | | CHAT-007.3 |
| CHAT-018 | Multi-select messages | ❌ | ✅ | iOS: selection mode with batch forward/copy/delete bar. DT has no per-message multi-select. | |
| CHAT-019 | Contact-request accept/block/delete bar | ✅ | ✅ | Replaces composer for unaccepted chats. | CONTACT-006 |
| CHAT-020 | Chat header / title | ✅ | ✅ | Avatar, name, adaptive subtitle, status icons; tap → profile. | |
| CHAT-021 | Contextual empty-chat message | ✅ | ✅ | Per chat-type explanatory text. | |
| CHAT-022 | Search within current chat | ✅ | ✅ | | SEARCH-002 |
| CHAT-023 | Clear chat (delete all messages) | ✅ | ✅ | | |
| CHAT-024 | Delete chat | ✅ | ✅ | | |
| CHAT-025 | Per-chat background / wallpaper | ✅ | ✅ | | SETTINGS-005 |
| CHAT-026 | Tap avatar → contact profile | ✅ | ✅ | | CONTACT-004 |
| CHAT-027 | Apps & media entry from chat | ✅ | ✅ | Opens gallery / all-media for the chat. | MEDIA-001 |
| CHAT-028 | Responsive single-pane mode | ✅ | ➖ | DT swaps to a mobile-like layout below 720px. | |

## MSG — Message Types & Content

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| MSG-001 | Text messages | ✅ | ✅ | | |
| MSG-002 | Enlarged emoji-only messages | ✅ | ⚠️ | DT renders emoji-only messages "jumbo". iOS not confirmed. | |
| MSG-003 | Link detection & open | ✅ | ✅ | Auto-linkified URLs; suspicious/punycode-URL warning. | |
| MSG-003.1 | Email-address links | ✅ | ✅ | Tap → create/open chat. | |
| MSG-003.2 | Phone-number links | ✅ | ✅ | Tap → `tel:`. | |
| MSG-003.3 | Hashtag links | ✅ | ✅ | `#tag` clickable → chat-list search. | SEARCH-001 |
| MSG-003.4 | Bot-command links | ✅ | ✅ | `/command` tap inserts it into the composer. | COMPOSE-014 |
| MSG-003.5 | Mention detection | ⚠️ | ✅ | iOS detects `@mention`. DT has no mention rendering/autocomplete. | |
| MSG-004 | Image messages | ✅ | ✅ | | MEDIA-004 |
| MSG-005 | GIF messages | ✅ | ✅ | Animated. | |
| MSG-006 | Video messages | ✅ | ✅ | | |
| MSG-007 | Audio-file messages | ✅ | ✅ | | |
| MSG-008 | Voice messages | ✅ | ✅ | Player with waveform/progress. (No playback-speed control either platform.) | MEDIA-006 |
| MSG-009 | File / document attachments | ✅ | ✅ | | |
| MSG-010 | vCard / contact-card messages | ✅ | ✅ | Tap imports the contact / offers to start a chat. | CONTACT-002 |
| MSG-011 | Sticker messages | ✅ | ✅ | Rendered without a bubble. | COMPOSE-005 |
| MSG-012 | Location / POI messages | 🧪 | 🧪 | Tied to experimental location streaming. | DEV-006 |
| MSG-013 | Webxdc message bubble | ✅ | ✅ | App icon, name, document, summary, start button. | WEBXDC-002 |
| MSG-014 | Call messages | ✅ | ✅ | Call bubble with state-aware action button. | CALL-001 |
| MSG-015 | Reactions on messages | ✅ | ✅ | Emoji reactions shown under a message. | MSG-016 |
| MSG-016 | Reaction detail (who reacted) | ✅ | ✅ | Lists reactions per contact. | |
| MSG-017 | System / info messages | ✅ | ✅ | Centered info bubbles; some are interactive. | |
| MSG-018 | Forwarded-message indicator | ✅ | ✅ | "Forwarded message / by X" label. | CHAT-009 |
| MSG-019 | HTML email rendering | ✅ | ✅ | "Show full message" opens a sandboxed HTML view. | |
| MSG-020 | Quoted-reply rendering | ✅ | ✅ | Author, color bar, text, image/webxdc preview; tappable. | CHAT-007.1 |
| MSG-021 | Override-sender-name (`~name`) | ✅ | ✅ | For mailing lists / overridden names. | |
| MSG-022 | Delivery status icons | ✅ | ✅ | Sending / delivered / read (MDN) / failed. | CHAT-013 |
| MSG-023 | Read-receipt view count (channels) | ✅ | ✅ | View count on outgoing channel messages. | GROUP-009 |
| MSG-024 | Download-on-demand state | ✅ | ✅ | Partial-download bubble with a Download button. | SETTINGS-010 |
| MSG-025 | Per-message encryption indicator | ✅ | ⚠️ | DT: padlock / email icon per bubble. iOS: conveyed via system messages, not a per-bubble padlock. | ENCRYPT-001 |
| MSG-026 | Edited-message indicator | ✅ | ✅ | "edited" label. | COMPOSE-013 |
| MSG-027 | Saved-message indicator | ✅ | ✅ | Bookmark icon. | CHAT-016 |
| MSG-028 | Message timestamps | ✅ | ✅ | Live-updating relative/absolute times. | |
| MSG-029 | Author avatar + name in groups | ✅ | ✅ | Colored sender name; tap → profile. | |

## COMPOSE — Composer

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| COMPOSE-001 | Multi-line text input | ✅ | ✅ | Auto-growing input field. | |
| COMPOSE-002 | Send button | ✅ | ✅ | Enabled when text or attachment present. | |
| COMPOSE-002.1 | Configurable Enter-to-send | ✅ | ➖ | DT: Enter vs Ctrl/Cmd+Enter. iOS uses on-screen keyboard return. | DEV-016 |
| COMPOSE-003 | Emoji picker | ✅ | ⚠️ | DT: in-app emoji picker. iOS uses the system emoji keyboard. | |
| COMPOSE-004 | Attachment menu | ✅ | ✅ | Image, file, contact, webxdc, (iOS also) camera, voice, location. | |
| COMPOSE-004.1 | Send image(s) | ✅ | ✅ | Multi-select with confirm-sending dialog. | MSG-004 |
| COMPOSE-004.2 | Send file/document | ✅ | ✅ | Auto view-type detection. | MSG-009 |
| COMPOSE-004.3 | Send contact (vCard) | ✅ | ✅ | | MSG-010 |
| COMPOSE-004.4 | Send webxdc app | ✅ | ✅ | Via app picker / store. | WEBXDC-005 |
| COMPOSE-004.5 | Camera capture | ⚠️ | ✅ | iOS: explicit camera attachment. DT: file picker. | |
| COMPOSE-005 | Sticker sending | ✅ | ✅ | DT: sticker picker. iOS: sticker-like images auto-sent as stickers. | MSG-011 |
| COMPOSE-006 | Voice-message recording | ✅ | ✅ | In-composer / modal recorder. | MSG-008 |
| COMPOSE-007 | Draft saving / restoring | ✅ | ✅ | Per-chat draft (text, attachment, quote). | |
| COMPOSE-008 | Paste image into composer | ✅ | ✅ | | |
| COMPOSE-009 | Drag-and-drop attach | ✅ | ✅ | DT: drop files into conversation. iOS: drop into input field. | INTEGRATION-008 |
| COMPOSE-010 | Attachment draft preview | ✅ | ✅ | Preview with caption + remove. | |
| COMPOSE-011 | Reply / quote bar | ✅ | ✅ | Quote shown above input with cancel. | CHAT-008 |
| COMPOSE-012 | Select reply-to via keyboard | ✅ | ➖ | DT: Ctrl/Cmd+↑/↓ cycles the quoted message. | CHAT-009.1 |
| COMPOSE-013 | Edit a sent message | ✅ | ✅ | Inline edit of own text messages (no HTML). | MSG-026 |
| COMPOSE-014 | Bot-command pre-fill | ✅ | ✅ | Tapping a `/command` inserts it. | MSG-003.4 |
| COMPOSE-015 | Send quick reaction | ✅ | ✅ | Default reaction set + arbitrary-emoji picker. | MSG-015 |
| COMPOSE-016 | Read-only chat handling | ✅ | ✅ | Composer hidden when chat is not sendable. | |
| COMPOSE-017 | Location streaming toggle in menu | 🧪 | 🧪 | Start/stop sharing live location. | DEV-006 |

## GROUP — Groups, Channels, Broadcast, Mailing Lists

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| GROUP-001 | Create encrypted group | ✅ | ✅ | Name, avatar, description, members. | |
| GROUP-001.1 | Auto-verified group on creation | ✅ | ✅ | Created verified if all members are verified. | ENCRYPT-003 |
| GROUP-002 | Create unencrypted "email" group | ✅ | ✅ | Subject + recipients; not editable afterward. | ENCRYPT-007 |
| GROUP-003 | Create channel / broadcast | ✅ | ✅ | One-to-many channel with recipient-privacy hint. | |
| GROUP-004 | Clone group/channel | ✅ | ✅ | New group prefilled from a template chat. | |
| GROUP-005 | Edit group/channel profile | ✅ | ✅ | Name, avatar, description. | |
| GROUP-006 | Add members | ✅ | ✅ | Searchable contact picker; create contact inline. | CONTACT-002 |
| GROUP-006.1 | Remove members | ✅ | ✅ | With confirmation. | |
| GROUP-007 | Member list | ✅ | ✅ | Tap a member → profile. | |
| GROUP-007.1 | Past-members section | ✅ | ⚠️ | DT lists former members separately. | |
| GROUP-008 | Leave group / channel | ✅ | ✅ | Leave (and optionally delete). | |
| GROUP-009 | Group/channel QR invite | ✅ | ✅ | Secure-join QR for others to scan. | QR-006 |
| GROUP-010 | Verified / protected groups | ✅ | ✅ | Guaranteed-e2ee group status. | ENCRYPT-003 |
| GROUP-011 | Channels (incoming/receiver side) | ✅ | ✅ | Join + read channels. Formerly experimental, now default. | |
| GROUP-011.1 | Channel view count for owner | ⚠️ | ✅ | Owner sees per-message views. | MSG-023 |
| GROUP-011.2 | Add channel members by QR | ✅ | ✅ | | QR-006 |
| GROUP-012 | Mailing-list chats | ✅ | ✅ | Read-only mailing-list chat type. | |
| GROUP-013 | Group description | ✅ | ✅ | Editable; shown via system message. | |
| GROUP-014 | Broadcast subscriber sync | ✅ | ✅ | Subscriber list synced across devices. | BACKUP-004 |

## CONTACT — Contacts

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| CONTACT-001 | Contact list | ✅ | ✅ | Searchable, virtualized; includes self. | |
| CONTACT-002 | Create new contact (classic email) | ✅ | ✅ | From a valid email address; explains it is not guaranteed-encrypted. | |
| CONTACT-002.1 | Create contact via QR scan | ✅ | ✅ | | QR-001 |
| CONTACT-003 | Edit contact name | ✅ | ✅ | Local display name; shows original authname/address. | |
| CONTACT-004 | View contact profile | ✅ | ✅ | Avatar, name, status, last-seen, verified, blocked. | |
| CONTACT-005 | Contact profile actions | ✅ | ✅ | Edit name, share, encryption info, block/unblock. | |
| CONTACT-006 | Block / unblock contact | ✅ | ✅ | | CHAT-019 |
| CONTACT-007 | Blocked-contacts list | ✅ | ✅ | Manage blocked contacts. | SETTINGS-012 |
| CONTACT-008 | Verified-contact indicator | ✅ | ✅ | "verified by / introduced by" line; verifier tappable. | ENCRYPT-003 |
| CONTACT-009 | Contact search | ✅ | ✅ | Highlighted matches. | SEARCH-003 |
| CONTACT-010 | Shared chats with a contact | ✅ | ✅ | "Chats in common" list. | |
| CONTACT-011 | Apps & media with a contact | ✅ | ✅ | Opens the contact's media. | MEDIA-001 |
| CONTACT-012 | Delete contact | ✅ | ✅ | With confirmation. | |
| CONTACT-013 | Start chat from contact | ✅ | ✅ | | |
| CONTACT-014 | Share a contact | ✅ | ✅ | As vCard / email into another chat. | MSG-010 |
| CONTACT-015 | Last-seen display | ✅ | ✅ | Relative + absolute "last seen". | |
| CONTACT-016 | Contact status / bio | ✅ | ✅ | Rendered with link parsing. | |
| CONTACT-017 | Bot indicator | ✅ | ✅ | Marks bot contacts. | |
| CONTACT-018 | Encryption info per contact | ✅ | ✅ | | ENCRYPT-002 |
| CONTACT-019 | Invite friends (share invite link) | ✅ | ✅ | | QR-004 |

## ENCRYPT — Security & Encryption

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| ENCRYPT-001 | End-to-end encryption (default) | ✅ | ✅ | Always-on e2ee from core; no enable/disable toggle. | |
| ENCRYPT-002 | Encryption-info dialog | ✅ | ✅ | Per-chat / per-contact encryption status; copyable. | CONTACT-018 |
| ENCRYPT-003 | Verified keys / chat protection | ✅ | ✅ | "Guaranteed e2ee"; verified-by / introduced-by attribution. | CONTACT-008, GROUP-010 |
| ENCRYPT-004 | Protection-status info | ✅ | ✅ | Explains chat protection; "learn more". | |
| ENCRYPT-005 | Verified badge / icon | ✅ | ✅ | | |
| ENCRYPT-006 | Fingerprint display & mismatch warning | ✅ | ✅ | | QR-010 |
| ENCRYPT-007 | Read receipts (MDN) toggle | ✅ | ✅ | | SETTINGS-011 |
| ENCRYPT-008 | Classic / unencrypted email handling | ✅ | ✅ | Receive plain email; unencrypted "email" groups. | GROUP-002 |
| ENCRYPT-009 | Invalid-unencrypted-mail warning | ✅ | ✅ | System message explaining a message could not be encrypted. | MSG-017 |
| ENCRYPT-010 | Secondary verified key handling | ✅ | ✅ | Recovers from partly-broken encryption states. | |
| ENCRYPT-011 | Autocrypt setup message / self-key export | ❌ | ❌ | Neither client exposes setup-message key transfer; multi-device uses backup transfer instead. | BACKUP-003 |
| ENCRYPT-012 | AEAP (address change, keep key) | 🧪 | 🧪 | Automatic Email Address Porting preserves verification. | |

## QR — QR Codes, Invites & Secure Join

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| QR-001 | Scan QR via camera | ✅ | ✅ | Live camera QR scanner with permission handling. | |
| QR-002 | Scan QR from image file | ✅ | ⚠️ | DT: load QR from an image. | |
| QR-003 | Scan QR from clipboard | ✅ | ✅ | Reads clipboard image/text as a QR. | |
| QR-004 | Show own QR code | ✅ | ✅ | Account / contact-invite QR rendered as SVG. | CONTACT-019 |
| QR-004.1 | Copy invite link | ✅ | ✅ | With copy-confirmation. | |
| QR-004.2 | Share invite link | ✅ | ✅ | | |
| QR-004.3 | Copy QR image to clipboard | ✅ | ⚠️ | DT renders QR to PNG and copies it. | |
| QR-005 | Secure-join protocol | ✅ | ✅ | Verify-contact / join-group / join-channel flows with confirmation. | ENCRYPT-003 |
| QR-006 | Group / channel join QR | ✅ | ✅ | | GROUP-009 |
| QR-007 | Withdraw QR invite | ✅ | ✅ | Disable a contact/group/channel invite. | |
| QR-008 | Revive QR invite | ✅ | ✅ | Re-enable a withdrawn invite. | |
| QR-009 | QR URI-scheme processing | ✅ | ✅ | Parses DCACCOUNT, DCLOGIN, verify-contact/group/broadcast, DCBACKUP, fingerprint, proxy, text, url. | ONB-006 |
| QR-010 | Fingerprint-mismatch warning | ✅ | ✅ | | ENCRYPT-006 |
| QR-011 | Unknown-content fallback | ✅ | ✅ | Shows scanned text/URL in a copy/open dialog. | |
| QR-012 | Tabbed scan/show QR UI | ✅ | ✅ | Single screen with "show" + "scan". | |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| EPHEMERAL-001 | Per-chat disappearing-message timer | ✅ | ✅ | Off / 5m / 1h / 1d / 1w / 5w / 1y. | |
| EPHEMERAL-001.1 | Timer-change system messages | ✅ | ✅ | Info message on every timer change. | MSG-017 |
| EPHEMERAL-002 | Auto-delete messages from device | ✅ | ✅ | Never / 1h / 1d / 1w / 5w / 1y. | SETTINGS-013 |
| EPHEMERAL-003 | Auto-delete messages from server | ✅ | ⚠️ | DT has a full server-side picker. iOS exposes device-side only in UI (server side via core/sync). | |
| EPHEMERAL-004 | Deletion-count confirmation | ✅ | ✅ | Estimates affected messages; explicit confirm. | |

## MEDIA — Media, Gallery & Viewers

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| MEDIA-001 | Per-chat gallery | ✅ | ✅ | Grid of images / video / GIFs. | CHAT-027 |
| MEDIA-002 | All-media browser | ✅ | ✅ | Tabs: images, video, audio, files, webxdc apps. | |
| MEDIA-002.1 | Global (all-chats) media view | ✅ | ⚠️ | DT scopes the gallery to all chats. | |
| MEDIA-003 | Files / documents browser | ✅ | ✅ | With filename search (DT). | SEARCH-004 |
| MEDIA-004 | Fullscreen media viewer | ✅ | ✅ | DT: custom viewer + prev/next. iOS: QuickLook-based. | |
| MEDIA-004.1 | Image zoom / pan | ✅ | ✅ | | |
| MEDIA-004.2 | Prev/next media navigation | ✅ | ✅ | Swipe / arrow keys across media. | |
| MEDIA-005 | Audio / video playback | ✅ | ✅ | In gallery & fullscreen. | MSG-006 |
| MEDIA-006 | Voice-message playback | ✅ | ✅ | Waveform / progress. | MSG-008 |
| MEDIA-007 | Global voice-message player | ✅ | ❌ | DT: persistent player below the chat list, auto-advances. iOS plays per-chat only. | |
| MEDIA-008 | Voice-message recorder | ✅ | ✅ | | COMPOSE-006 |
| MEDIA-009 | Image cropper | ✅ | ✅ | For avatars / group / profile images. | ACCT-010.2 |
| MEDIA-010 | Open / save / export attachment | ✅ | ✅ | | |
| MEDIA-011 | Gallery date header on scroll | ✅ | ✅ | Floating date label. | |
| MEDIA-012 | Gallery item context menu | ✅ | ✅ | "Show in chat", share, delete. | |
| MEDIA-013 | Fullscreen avatar view | ✅ | ✅ | | |
| MEDIA-014 | Drag image out of app | ✅ | ✅ | DT: drag files out. iOS: drag image messages. | INTEGRATION-008 |
| MEDIA-015 | Gallery aspect-ratio option | ✅ | ➖ | DT: keep-aspect vs cover. | |

## WEBXDC — Webxdc Apps

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| WEBXDC-001 | Run webxdc apps | ✅ | ✅ | Apps run in an isolated window/webview with the `webxdc` JS bridge. | |
| WEBXDC-002 | Webxdc message bubble | ✅ | ✅ | Icon, name, document, summary, start button. | MSG-013 |
| WEBXDC-003 | Webxdc status updates | ✅ | ✅ | App state synced via status updates; live bubble refresh. | |
| WEBXDC-004 | Webxdc realtime channels | 🧪 | 🧪 | Direct device-to-device realtime data channel. | |
| WEBXDC-005 | Send webxdc to a chat | ✅ | ✅ | Via attachment menu / app picker. | COMPOSE-004.4 |
| WEBXDC-006 | Webxdc app picker | ✅ | ✅ | Browse store + recently used. | |
| WEBXDC-007 | Webxdc app store | ✅ | ✅ | Browse/search/download apps; DT uses `apps.testrun.org`. | |
| WEBXDC-007.1 | Configurable store URL | ❌ | 🧪 | iOS lets you override the store URL (experimental). | DEV-008 |
| WEBXDC-008 | Recently-used webxdc apps | ✅ | ✅ | Quick re-launch list / navbar icons. | |
| WEBXDC-009 | Webxdc info / metadata | ✅ | ✅ | Name, document, source-code URL, sizes. | |
| WEBXDC-009.1 | Source-code link | ✅ | ✅ | | |
| WEBXDC-010 | Webxdc info messages | ✅ | ✅ | System messages deep-link into an app section. | MSG-017 |
| WEBXDC-011 | Webxdc `sendToChat` | ✅ | ✅ | App sends a file/text to a chosen chat. | |
| WEBXDC-012 | Webxdc `importFiles` | ✅ | ✅ | App requests a file from the user. | |
| WEBXDC-013 | Webxdc notifications | ✅ | ✅ | App-triggered OS notifications. | NOTIF-007 |
| WEBXDC-014 | Webxdc instance lifecycle cleanup | ✅ | ✅ | App data removed on message/chat deletion. | |
| WEBXDC-015 | Webxdc devtools | 🧪 | ❌ | DT: open devtools for webxdc apps (experimental, security-warned). | DEV-008 |
| WEBXDC-016 | Webxdc → home-screen widget | ❌ | ✅ | iOS 17+ adds a webxdc app to the widget. | INTEGRATION-020 |
| WEBXDC-017 | Maps webxdc / location map | 🧪 | 🧪 | Bundled map app for shared locations. | DEV-006 |

## CALL — Calls

> Desktop calls exist **only in the Electron build** (not Tauri / Browser). 1:1 encrypted chats only.
> iOS calls were experimental and are now enabled by default.

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| CALL-001 | Audio & video calls (1:1) | ✅ | ✅ | WebRTC calls in encrypted 1:1 chats. DT: Electron build only. | MSG-014 |
| CALL-002 | Outgoing call | ✅ | ✅ | | |
| CALL-003 | Incoming call handling | ✅ | ✅ | Ring, accept/decline. | |
| CALL-003.1 | Answer-elsewhere handling | ✅ | ✅ | Stops ringing if accepted on another device. | |
| CALL-004 | In-call controls | ✅ | ✅ | Hang up, mute mic, toggle video, flip camera. | |
| CALL-005 | CallKit / system call UI | ➖ | ✅ | iOS integrates native call UI; falls back to local notifications. | |
| CALL-006 | VoIP push | ➖ | ✅ | PushKit registration; immediate incoming-call report. | NOTIF-010 |
| CALL-007 | Picture-in-Picture | ❌ | ✅ | iOS PiP video with custom frame rendering. | |
| CALL-008 | Dedicated call window/UI | ✅ | ✅ | DT: separate hardened window. iOS: call window above keyboard. | |
| CALL-009 | ICE / TURN servers | ✅ | ✅ | Fetched from core; fallback TURN server. | |
| CALL-010 | Call state in message bubble | ✅ | ✅ | Alerting / active / completed / missed / declined / canceled. | MSG-014 |
| CALL-011 | Calls enable/disable setting | ✅ | ✅ | `who_can_call_me`: contacts / nobody. | NOTIF-005 |
| CALL-012 | Ringtone | ✅ | ✅ | | |
| CALL-013 | Camera-on/off call start | ✅ | ✅ | Audio-only or video. | |

## NOTIF — Notifications

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| NOTIF-001 | Global notifications toggle | ✅ | ✅ | Master on/off. | ACCT-008 |
| NOTIF-002 | System (OS) notifications | ✅ | ✅ | Incoming-message notifications. | |
| NOTIF-003 | Per-chat mute with durations | ✅ | ✅ | 1h / 8h / 1d / 7d / forever. | CHATLIST-004 |
| NOTIF-004 | Mention notifications | ✅ | ✅ | Notify on @mentions / replies even in muted chats. | MSG-003.5 |
| NOTIF-005 | Call notifications toggle | ✅ | ✅ | | CALL-011 |
| NOTIF-006 | Reaction notifications | ✅ | ✅ | "X reacted … to your message". | MSG-015 |
| NOTIF-007 | Webxdc notifications | ✅ | ✅ | | WEBXDC-013 |
| NOTIF-008 | Notification grouping / threading | ✅ | ✅ | DT: groups into one summary. iOS: threads per chat. | |
| NOTIF-009 | App badge / unread counter | ✅ | ✅ | Combined unread count. | ACCT-002.1 |
| NOTIF-010 | Push notifications | ❌ | ✅ | iOS uses APNs. DT relies on persistent IMAP + background sync. | CONNECT-009 |
| NOTIF-011 | Notification Service Extension | ➖ | ✅ | Fetches messages on push; builds per-message/reaction/webxdc notifications. | |
| NOTIF-011.1 | Silent badge-only notification | ➖ | ✅ | Updates badge without showing content. | |
| NOTIF-011.2 | Remote notification clearing | ✅ | ✅ | Clears notifications when read on another device. | |
| NOTIF-012 | Notification content privacy | ✅ | ⚠️ | DT: "show notification content" toggle. iOS: silent-notification path; no explicit content toggle surfaced. | |
| NOTIF-013 | Connectivity toast / banner | ✅ | ⚠️ | DT: in-app toast with reconnect. iOS: status in chat-list title. | CONNECT-006 |
| NOTIF-014 | In-app sound for open chat | ✅ | ⚠️ | DT: in-chat sound + volume control. | L10N-006 |
| NOTIF-015 | Notification-click navigation | ✅ | ✅ | Opens the right account + chat + message. | |
| NOTIF-016 | Notification health diagnostics | ⚠️ | ✅ | iOS: detailed warning (background-refresh off, low-power, delivery-delay stats). | |
| NOTIF-017 | Notify-token in debug log | ➖ | ✅ | | DEV-001 |

## SEARCH — Search

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| SEARCH-001 | Global search | ✅ | ✅ | Searches chats + contacts + messages, in separate sections. | CHATLIST-015 |
| SEARCH-001.1 | Search-term highlighting | ✅ | ✅ | | |
| SEARCH-002 | In-chat message search | ✅ | ✅ | Prev/next navigation, result count, scroll+highlight. | CHAT-022 |
| SEARCH-003 | Contact / member search | ✅ | ✅ | Within new-chat / add-member screens. | CONTACT-009 |
| SEARCH-004 | Gallery file search | ✅ | ➖ | DT: filename search on the Files tab. | MEDIA-003 |
| SEARCH-005 | App-store search | ✅ | ✅ | Search the webxdc app store. | WEBXDC-007 |
| SEARCH-006 | Help-page search | ✅ | ✅ | In-page search of bundled help. | DEV-014 |
| SEARCH-007 | Empty / no-result states | ✅ | ✅ | | |

## BACKUP — Backup & Multi-Device

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| BACKUP-001 | Backup export to file | ✅ | ✅ | Encrypted backup archive. iOS: requires device-owner auth; saved to Files app. | |
| BACKUP-002 | Backup import from file | ✅ | ✅ | Restore a backup as a new account. | ONB-009 |
| BACKUP-003 | Backup transfer over local network | ✅ | ✅ | Transfer an account to a second device on the same network via QR. | ONB-010 |
| BACKUP-003.1 | Transfer sender (provide backup) | ✅ | ✅ | Generates a QR; staged progress. | |
| BACKUP-003.2 | Transfer receiver (scan QR) | ✅ | ✅ | | QR-009 |
| BACKUP-003.3 | Copy transfer QR to clipboard | ✅ | ✅ | | |
| BACKUP-003.4 | Transfer troubleshooting guidance | ✅ | ✅ | Step list + help link. | |
| BACKUP-004 | Multi-device message sync | ✅ | ✅ | `bcc_self` syncs messages/state across devices. | SETTINGS-014 |
| BACKUP-005 | "Backup too new" guard | ✅ | ✅ | | ONB-011 |

## SETTINGS — Settings & Appearance

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| SETTINGS-001 | Settings screen with sections | ✅ | ✅ | Profile, chats & media, notifications, advanced, etc. | |
| SETTINGS-002 | Profile settings | ✅ | ✅ | | ACCT-010 |
| SETTINGS-003 | Light / dark / system theme | ✅ | ⚠️ | DT: explicit picker. iOS: follows system only. | |
| SETTINGS-004 | Custom themes | ✅ | ❌ | DT loads custom theme files. | |
| SETTINGS-005 | Chat background / wallpaper | ✅ | ✅ | DT: presets + custom image/color. iOS: custom image or default. | CHAT-025 |
| SETTINGS-006 | System-UI font option | ✅ | ➖ | DT: "use system font". | |
| SETTINGS-007 | UI zoom | ✅ | ❌ | DT: zoom in/out/reset. iOS scales via Dynamic Type instead. | L10N-004 |
| SETTINGS-008 | Language selection | ✅ | ✅ | DT: in-app picker. iOS: via system + bundled localizations. | L10N-001 |
| SETTINGS-009 | Outgoing media quality | ✅ | ✅ | Balanced vs smaller/worse. | |
| SETTINGS-010 | Download-on-demand size limit | ✅ | ✅ | Off / 160 KiB / 640 KiB / 5 MiB / 25 MiB. | MSG-024 |
| SETTINGS-011 | Read receipts toggle | ✅ | ✅ | | ENCRYPT-007 |
| SETTINGS-012 | Blocked-contacts management | ✅ | ✅ | | CONTACT-007 |
| SETTINGS-013 | Auto-delete settings | ✅ | ✅ | | EPHEMERAL-002 |
| SETTINGS-014 | Multi-device ("BCC self") toggle | ✅ | ✅ | With disable-warning. | BACKUP-004 |
| SETTINGS-015 | "Show classic emails" mode | ✅ | ✅ | Off / accepted contacts / all. | ENCRYPT-008 |
| SETTINGS-016 | Enter-key-sends toggle | ✅ | ➖ | | COMPOSE-002.1 |
| SETTINGS-017 | HTML-email remote-content settings | ✅ | ⚠️ | DT: ask/always-load remote content. | MSG-019 |
| SETTINGS-018 | Tray-icon toggle | ✅ | ➖ | | INTEGRATION-011 |
| SETTINGS-019 | Autostart / launch-on-login | ✅ | ➖ | | INTEGRATION-013 |
| SETTINGS-020 | App version display | ✅ | ✅ | | |
| SETTINGS-021 | Donate link | ✅ | ⚠️ | DT (hidden on macOS). | |
| SETTINGS-022 | Window-bounds persistence | ✅ | ➖ | | |

## INTEGRATION — OS Integrations

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| INTEGRATION-001 | Receive shared content from OS | ✅ | ✅ | DT: open `.xdc`/files via argv. iOS: full share extension (image/audio/video/text/URL). | CHAT-015 |
| INTEGRATION-001.1 | Direct-share target | ➖ | ✅ | iOS pre-targets account+chat via `INSendMessageIntent`. | |
| INTEGRATION-002 | URI-scheme handling | ✅ | ✅ | `dcaccount`, `dclogin`, `openpgp4fpr`, `mailto`, etc. | QR-009 |
| INTEGRATION-003 | Universal / deep links | ✅ | ✅ | DT: protocol handler. iOS: `applinks:i.delta.chat`. | |
| INTEGRATION-004 | mailto handling | ✅ | ✅ | Opens compose / starts a chat. | |
| INTEGRATION-005 | External-link safety | ✅ | ✅ | Scheme whitelist; copy-link confirmation for others. | |
| INTEGRATION-006 | Single-instance / instance reuse | ✅ | ➖ | DT forwards argv to the running instance. | |
| INTEGRATION-007 | Notification-click handling | ✅ | ✅ | | NOTIF-015 |
| INTEGRATION-008 | Drag-and-drop | ✅ | ✅ | | COMPOSE-009, MEDIA-014 |
| INTEGRATION-009 | Spellcheck | ✅ | ➖ | DT: native spellcheck. iOS via system keyboard. | |
| INTEGRATION-010 | Native menu bar | ✅ | ➖ | App / File / Edit / View / Window / Help menus. | DEV-016 |
| INTEGRATION-011 | System tray | ✅ | ➖ | Tray icon, menu, unread indicator. | SETTINGS-018 |
| INTEGRATION-012 | Minimize to tray | ✅ | ➖ | | |
| INTEGRATION-013 | Autostart / launch-on-login | ✅ | ➖ | | SETTINGS-019 |
| INTEGRATION-014 | Multi-window | ✅ | ➖ | Separate windows for help, HTML email, calls, webxdc. | |
| INTEGRATION-015 | Content protection / screenshot block | 🧪 | ❌ | DT (macOS/Windows): block screenshots & recording. | DEV-007 |
| INTEGRATION-016 | Media-access permissions | ✅ | ✅ | Microphone / camera. | CALL-001 |
| INTEGRATION-017 | Cross-platform desktop targets | ✅ | ➖ | Electron, Tauri 2, Browser builds. | |
| INTEGRATION-018 | macOS frameless title-bar handling | ✅ | ➖ | Drag regions on a frameless window. | |
| INTEGRATION-019 | Always-on-top window | ✅ | ➖ | | |
| INTEGRATION-020 | Home-screen widget | ❌ | ✅ | iOS 17+ WidgetKit widget: recent webxdc apps + chat shortcuts. | CHATLIST-019, WEBXDC-016 |
| INTEGRATION-021 | App Clip | ➖ | ✅ | Lightweight clip from `i.delta.chat` invite links. | |
| INTEGRATION-022 | Files-app integration | ➖ | ✅ | Open-in-place; backups visible in the Files app. | BACKUP-001 |
| INTEGRATION-023 | iCloud key-value store | ➖ | ✅ | | |
| INTEGRATION-024 | Siri / Intents donation | ➖ | ✅ | `INSendMessageIntent` registered. | |
| INTEGRATION-025 | App Group + shared keychain | ➖ | ✅ | Shared across app + extensions. | |

## L10N — Localization & Accessibility

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| L10N-001 | Multi-language localization | ✅ | ✅ | ~47 translations shipped on each platform. | SETTINGS-008 |
| L10N-002 | RTL layout support | ✅ | ✅ | Right-to-left languages. | |
| L10N-003 | Core stock-string localization | ✅ | ✅ | Core messages localized from app strings. | |
| L10N-004 | Dynamic font scaling | ⚠️ | ✅ | iOS: full Dynamic Type. DT: UI zoom + system font only. | SETTINGS-007 |
| L10N-005 | Screen-reader / accessibility | ✅ | ✅ | DT: ARIA roles + roving-tabindex. iOS: VoiceOver labels/hints. | |
| L10N-006 | Accessibility-aware behaviors | ✅ | ✅ | DT: in-chat sound for new messages. iOS: VoiceOver-aware scroll / voice playback. | NOTIF-014 |
| L10N-007 | Keyboard-layout / IME-aware shortcuts | ✅ | ➖ | DT shortcuts adapt to non-Latin layouts. | DEV-016 |
| L10N-008 | Localized bundled help | ✅ | ✅ | Per-language help content with fallback. | DEV-014 |
| L10N-009 | High-contrast mode | ❌ | ❌ | No dedicated high-contrast theme found on either platform. | |
| L10N-010 | Orientation support | ➖ | ✅ | iOS portrait + landscape (+ iPad upside-down). | |

## DEV — Developer, Experimental & Debug

| ID | Feature | DT | iOS | Description | Refs |
|----|---------|----|----|-------------|------|
| DEV-001 | Log viewer | ✅ | ✅ | View current log + version/runtime/core info; share. | NOTIF-017 |
| DEV-002 | Log file / folder access | ✅ | ⚠️ | DT: open log file/folder. iOS: in-app log + Console.app hint. | |
| DEV-003 | Experimental-features panel | ✅ | ✅ | Section grouping experimental toggles. | |
| DEV-004 | About dialog | ✅ | ✅ | Version / build info. | |
| DEV-005 | Storage-usage report | ⚠️ | ✅ | iOS shows a storage-usage report in the log. | |
| DEV-006 | On-demand location streaming | 🧪 | 🧪 | DT: view others' shared locations only (own-location share is mobile-only). iOS: share + view. | MSG-012, CHATLIST-008 |
| DEV-007 | Content protection toggle | 🧪 | ❌ | DT experimental screenshot/recording block. | INTEGRATION-015 |
| DEV-008 | Webxdc developer options | 🧪 | 🧪 | DT: webxdc devtools. iOS: configurable webxdc store URL. | WEBXDC-015, WEBXDC-007.1 |
| DEV-009 | Encrypted-accounts experiment | ❌ | 🧪 | iOS: encrypted account DB (marks notifications unreliable). | ACCT-002.7 |
| DEV-010 | Dev mode | ✅ | ➖ | DT `--devmode`: full RPC/runtime access, prototype themes. | |
| DEV-011 | Experimental JS/RPC console | ✅ | ➖ | DT `window.exp`: bulk import, RPC, profiling, debug overlays. | |
| DEV-012 | JSON-RPC call counter / profiling | ✅ | ➖ | | |
| DEV-013 | CLI flags | ✅ | ➖ | Logging, theme, devmode, translation-watch, etc. | |
| DEV-014 | Bundled offline help | ✅ | ✅ | | L10N-008, SEARCH-006 |
| DEV-015 | NSE debug ring buffer | ➖ | ✅ | iOS records Notification Service Extension outcomes. | NOTIF-011 |
| DEV-016 | Keyboard-shortcut system | ✅ | ❌ | DT: full shortcut engine (new chat, search, switch chat, compose, message actions, zoom). | CHATLIST-018 |
| DEV-016.1 | Keyboard-shortcut cheat sheet | ✅ | ❌ | DT: shortcuts help dialog (Ctrl/Cmd+/). | |
| DEV-017 | Browser build target | 🧪 | ➖ | DT experimental browser build for developers. | INTEGRATION-017 |
| DEV-018 | Device-owner auth gate | ❌ | ✅ | iOS gates sensitive actions behind passcode/Face ID. | ACCT-005.1, BACKUP-001 |

---

## Maintenance

- IDs are **stable**. Add new features with the next free number in a domain; never renumber.
- When a feature changes status, update only the `DT` / `iOS` cell.
- New domains get a new uppercase prefix and an entry in the Domain index.
- This spec was generated from a source scan of `deltachat-desktop` 2.49.1 and `deltachat-ios`
  (~2.49). Re-scan and diff when bumping the referenced client versions.
