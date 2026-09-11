# qxp Feature Catalog

The product feature catalog for QXP. Section references (§) point into
`SPEC.md`. The protocol boundary is intentionally narrow: profiles, peer
trust, encrypted events, disposable capability relays, opaque objects, and
device transfer. Most application behavior is local client state.

## ID rules

- **IDs are stable and append-only.** Never renumber.
- Retired features remain as rows marked ❌ and their IDs are never reused.
- New features get appended IDs, marked ➕.
- `CALL` and `WEBXDC` domains are not catalogued here.
- Implementation status tracked in separate scan-generated docs
  (`qxp-core-status.md`, per-client docs), not columns here.

## Disposition legend

| Symbol | Meaning |
|--------|---------|
| ✅ | Client/platform feature; no QXP wire mechanism required |
| 🔁 | Backed by a QXP protocol mechanism |
| ➕ | QXP-specific product feature |
| ❌ | Retired; ID remains reserved |

---

## ACCT — Accounts & Profiles

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| ACCT-005 | Delete account | 🔁 | Delete the local profile and configured relay mailboxes (§3.9). Peers retain the old identity and history. |
| ACCT-005.1 | Device-owner auth gate on delete | ✅ | Local OS authentication before destructive profile deletion. |
| ACCT-009 | Mark all chats as read | ✅ | |
| ACCT-010 | Edit own profile | 🔁 | Signed encrypted `profile-update` sent to peers (§2.3). |
| ACCT-010.1 | Display name | 🔁 | `profile-update.name`. |
| ACCT-010.2 | Avatar set / crop / remove | 🔁 | `profile-update.avatar` object reference. |
| ACCT-010.3 | Status / bio text | 🔁 | `profile-update.bio`. |
| ACCT-011 | No-account / unconfigured states | ✅ | |

## ONB — Onboarding & Login

There are no usernames or passwords. A profile is a recovery phrase; relay
membership is configured separately with a relay invite.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| ONB-001 | First-run welcome screen | ✅ | |
| ONB-002 | Instant onboarding | 🔁 | Generate the profile seed, 24-word recovery phrase, and profile keys locally (§1). |
| ONB-002.1 | Set name + avatar during signup | 🔁 | Name may appear in peer invites; all profile values are advertised through `profile-update`. |
| ONB-002.2 | Choose alternative server | 🔁 | Join any compatible relay using a relay invite (§3.3). |
| ONB-002.3 | Custom server via QR | 🔁 | Relay invite QR carries the relay origin and one-time invite capability. |
| ONB-002.4 | User agreement / privacy hint | ✅ | |
| ONB-003 | Log into existing account | 🔁 | Restore the recovery phrase; a known relay origin restores mailbox control but not social state or history (§8.3). |
| ONB-005 | Manual server URL override | 🔁 | Enter a canonical relay origin directly (§3.2). |
| ONB-006 | QR account creation | 🔁 | Scan a relay invite and create a local profile if none exists; relay and peer invites remain separate. |
| ONB-007 | QR device add | 🔁 | One-time authenticated encrypted transfer of the complete client backup (§8.2). |
| ONB-008 | QR invite → onboarding + contact | 🔁 | A peer invite may create a local profile first, then completes the independent peer handshake (§2.2). |
| ONB-009 | Backup import during setup | ✅ | |
| ONB-010 | Add as second device | 🔁 | Transfer profile, contacts, groups, history, objects, and relay origins; create fresh relay subscriptions and push registrations (§8). |
| ONB-011 | "Backup too new" guard | ✅ | |
| ONB-012 | Configure-progress UI | ✅ | |
| ONB-015 | Cancel onboarding | ✅ | |
| ONB-016 | Scan invitation code during onboarding | ✅ | |

## CONNECT — Connectivity & Networking

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CONNECT-001 | Connectivity status indicator | ✅ | |
| CONNECT-002 | Connectivity detail report | 🔁 | Core-generated per-relay long-poll, subscription, pending-send, and push state. |
| CONNECT-003 | Network-change handling | ✅ | |
| CONNECT-004 | Reconnect on resume | 🔁 | Resume receive long-polls and fetch all unacknowledged relay items (§3.7). |
| CONNECT-006 | Connectivity reconnect action | ✅ | |
| CONNECT-009 | Background message sync | 🔁 | Long-poll each configured relay subscription; acknowledge only after durable local storage (§3.7). |
| CONNECT-010 | Background fetch / push wakeups | 🔁 | Content-free push wakes the app, which then fetches the subscription (§3.8). |
| CONNECT-011 ➕ | Resumable sync | ➕ | Independent per-device subscriptions with at-least-once redelivery and idempotent acknowledgements (§3.5, §3.7). |
| CONNECT-013 ➕ | Rate-limit backoff | ➕ | `429 rate_limited` with `retry_after_ms` (§11). |

## CHATLIST — Chat List

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CHATLIST-001 | Chat list rendering | ✅ | |
| CHATLIST-002 | Archived chats + archive view | ✅ | |
| CHATLIST-002.1 | Archive empty-state hint | ✅ | |
| CHATLIST-003 | Pinned chats | ✅ | |
| CHATLIST-004 | Muted indicator | ✅ | |
| CHATLIST-005 | Unread badges / counters | ✅ | |
| CHATLIST-006 | Delivery-status indicator on row | 🔁 | Sent from local relay receipts; read from authenticated encrypted receipts (§5, §6.3). |
| CHATLIST-007 | Contact-request & archived row labels | 🔁 | Request = pending `peer-hello` from a locally created peer invite (§2.2). |
| CHATLIST-008.1 | "Recently seen" avatar dot | ❌ | Relays expose no presence or last-seen service. |
| CHATLIST-009 | Mark chat read / unread | ✅ | |
| CHATLIST-010 | Multi-select / edit mode | ✅ | |
| CHATLIST-011 | Per-chat quick actions | ✅ | |
| CHATLIST-012 | "Saved Messages" self-chat | 🔁 | One-to-one conversation with the same profile as both endpoints; relay subscriptions fan out to all devices. |
| CHATLIST-013 | Device / system chat | ✅ | Core-generated. |
| CHATLIST-014 | New-chat entry point | ✅ | |
| CHATLIST-015 | Chat-list search | ✅ | |
| CHATLIST-016 | Add contact from search input | 🔁 | Detect and open a pasted peer-invite link; there is no address lookup. |
| CHATLIST-017 | Live re-sort on new activity | ✅ | |
| CHATLIST-018 | Keyboard chat navigation | ✅ | |
| CHATLIST-019 | Add/remove chat from home-screen widget | ✅ | |
| CHATLIST-020 | Aggregate unread on account button | ✅ | |

## CHAT — Chat View & Messaging Actions

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CHAT-001 | Open chat / message list | ✅ | |
| CHAT-002 | Day-marker date dividers | ✅ | |
| CHAT-003 | Scroll-to-bottom button | ✅ | |
| CHAT-004 | Scroll to first unread on open | ✅ | |
| CHAT-005 | Mark-as-read on view | 🔁 | Local unread state; optionally send durable encrypted `receipt` events (§6.3). |
| CHAT-006 | In-chat unread divider | ✅ | |
| CHAT-007 | Jump to message | ✅ | |
| CHAT-007.1 | Jump to quoted message | 🔁 | `text.reply_to` message ID (§6.3). |
| CHAT-007.2 | Jump-target back-stack | ✅ | |
| CHAT-007.3 | Go-to-original (saved msg) | ✅ | |
| CHAT-008 | Reply / quote a message | 🔁 | `text.reply_to` message ID (§6.3). |
| CHAT-008.1 | Reply privately | ✅ | Group → 1:1. |
| CHAT-009 | Forward message(s) | 🔁 | Re-send with `forwarded: true`; attachments upload as fresh opaque objects (§6.3, §7). |
| CHAT-009.1 | Swipe-to-reply | ✅ | |
| CHAT-010 | Message context menu | ✅ | |
| CHAT-011 | Delete message — for me | ✅ | Local. |
| CHAT-011.1 | Delete message — for everyone | 🔁 | Advisory `delete` applies only to the sender's own event (§6.3). |
| CHAT-012 | Copy message text / link | ✅ | |
| CHAT-012.1 | Copy image to clipboard | ✅ | |
| CHAT-013 | Message info / details | 🔁 | Signed sender timestamp, message ID, local relay receipts, and optional read receipts. |
| CHAT-014 | Resend failed message | 🔁 | Retry failed recipient destinations; duplicates are valid and locally suppressed (§4.1, §5). |
| CHAT-015 | Share message out of app | ✅ | |
| CHAT-016 | Save / unsave (bookmark) message | ✅ | Local; does not extend relay object TTL. |
| CHAT-017 | Saved-message back-reference | ✅ | |
| CHAT-018 | Multi-select messages | ✅ | |
| CHAT-019 | Contact-request accept/block/delete bar | 🔁 | Accept/reject a valid pending peer handshake; block and delete are local. |
| CHAT-020 | Chat header / title | ✅ | |
| CHAT-021 | Contextual empty-chat message | ✅ | |
| CHAT-022 | Search within current chat | ✅ | |
| CHAT-023 | Clear chat (delete all messages) | ✅ | Local. |
| CHAT-024 | Delete chat | 🔁 | Local wipe; group members also send `group-leave` so the owner can remove them (§6.3). |
| CHAT-025 | Per-chat background / wallpaper | ✅ | |
| CHAT-026 | Tap avatar → contact profile | ✅ | |
| CHAT-027 | Media entry from chat | ✅ | |
| CHAT-028 | Responsive single-pane mode | ✅ | |
| CHAT-029 ➕ | Typing indicators | ➕ | Encrypted `typing` sent with no relay storage or push (§3.6, §6.3). |
| CHAT-029.1 ➕ | Reciprocal typing toggle | ➕ | Off = neither send our typing nor show peers'. Local pref. |

## MSG — Message Types & Content

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| MSG-001 | Text messages | 🔁 | Signed encrypted `text` content (§4, §6.3). |
| MSG-002 | Enlarged emoji-only messages | ✅ | |
| MSG-003 | Link detection & open | ✅ | |
| MSG-003.6 | Inline markdown formatting | ✅ | Bold / italic / code spans rendered client-side. |
| MSG-003.1 | Address links | 🔁 | QXP peer-invite links; profiles have no public addresses (§2.2). |
| MSG-003.2 | Phone-number links | ✅ | |
| MSG-003.3 | Hashtag links | ✅ | |
| MSG-003.4 | Bot-command links | ✅ | `/command` is ordinary text interpreted by a bot client. |
| MSG-004 | Image messages | 🔁 | `object` event with encrypted opaque object (§6.3, §7). |
| MSG-005 | GIF messages | 🔁 | `object` with image/gif or image/webp MIME. |
| MSG-006 | Video messages | 🔁 | `object` with role `video`. |
| MSG-007 | Audio-file messages | 🔁 | `object` with role `audio`. |
| MSG-008 | Voice messages | 🔁 | `object` with role `voice` and duration (§6.3). |
| MSG-009 | File / document attachments | 🔁 | `object` with role `file`. |
| MSG-015 | Reactions on messages | 🔁 | `reaction`; a profile removes only its own reaction (§6.3). |
| MSG-016 | Reaction detail (who reacted) | 🔁 | |
| MSG-017 | System / info messages | 🔁 | Local UI derived from group state, handshakes, relay errors, and unsupported events; no wire `info` type. |
| MSG-018 | Forwarded-message indicator | 🔁 | `text.forwarded` flag (§6.3). |
| MSG-020 | Quoted-reply rendering | 🔁 | `reply_to`; render locally or show an unavailable placeholder (§6.3). |
| MSG-022 | Delivery status icons | 🔁 | Sent from local relay acceptance; read from optional encrypted receipts. No delivered-to-device receipt (§5). |
| MSG-024 | Download-on-demand state | 🔁 | Size-gated opaque-object fetch (§7, SETTINGS-010). |
| MSG-026 | Edited-message indicator | 🔁 | `edit` applies only to the sender's own known text event (§6.3). |
| MSG-027 | Saved-message indicator | ✅ | |
| MSG-028 | Message timestamps | 🔁 | Signed sender `created_at`; ordering is local and clock skew is accepted (§4.2). |
| MSG-029 | Author avatar + name in groups | 🔁 | Sender identity from the signature plus the latest accepted profile/member record. |

## COMPOSE — Composer

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| COMPOSE-001 | Multi-line text input | ✅ | |
| COMPOSE-002 | Send button | ✅ | |
| COMPOSE-002.1 | Configurable Enter-to-send | ✅ | |
| COMPOSE-003 | Emoji picker | ✅ | |
| COMPOSE-004 | Attachment menu | ✅ | |
| COMPOSE-004.1 | Send image(s) | ✅ | |
| COMPOSE-004.2 | Send file/document | ✅ | |
| COMPOSE-004.5 | Camera capture | ✅ | |
| COMPOSE-006 | Voice-message recording | ✅ | |
| COMPOSE-007 | Draft saving / restoring | ✅ | |
| COMPOSE-008 | Paste image into composer | ✅ | |
| COMPOSE-009 | Drag-and-drop attach | ✅ | |
| COMPOSE-010 | Attachment draft preview | ✅ | |
| COMPOSE-011 | Reply / quote bar | ✅ | |
| COMPOSE-012 | Select reply-to via keyboard | ✅ | |
| COMPOSE-013 | Edit a sent message | 🔁 | `edit` (§6.3). |
| COMPOSE-014 | Bot-command pre-fill | ✅ | Ordinary text convention. |
| COMPOSE-015 | Send quick reaction | 🔁 | `reaction` (§6.3). |
| COMPOSE-018 | GIF picker | ✅ | Giphy search panel; client-side integration, protocol-agnostic. |

## GROUP — Groups & Channels

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| GROUP-001 | Create encrypted group | 🔁 | Random group ID and owner-signed initial member state (§6.2). |
| GROUP-004 | Clone group | 🔁 | Create a fresh group when the old owner is unavailable or state forks. |
| GROUP-006 | Add members | 🔁 | Owner emits the next signed state and introduces member profiles and relay destinations (§6.2). |
| GROUP-006.1 | Remove members | 🔁 | Owner emits the next signed state to the union of old and new members (§6.2). |
| GROUP-007 | Member list | 🔁 | Highest accepted owner-signed group state. |
| GROUP-008 | Leave group | 🔁 | Member sends `group-leave`; owner removes them in the next group state (§6.3). |
| GROUP-010 | Verified-group indicator | 🔁 | Every member is directly verified or introduced by the verified group owner. |

## CONTACT — Contacts

Contact list = directly verified peers plus peers introduced through valid
owner-signed group state. Names may be overridden locally.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CONTACT-001 | Contact list | 🔁 | Directly verified and owner-introduced peer records. |
| CONTACT-002 | Create new contact | 🔁 | Scan or open a peer invite; there is no public lookup (§2.2). |
| CONTACT-002.1 | Create contact via QR scan | 🔁 | Peer-invite QR authenticates the profile and one-time handshake secret (§2.2). |
| CONTACT-003 | Edit contact name | ✅ | Local override included in device backups. |
| CONTACT-004 | View contact profile | ✅ | |
| CONTACT-005 | Contact profile actions | ✅ | |
| CONTACT-008 | Verified-contact indicator | 🔁 | Distinguish directly scanned peers from owner-introduced peers (§2, §6.2). |
| CONTACT-009 | Contact search | ✅ | |
| CONTACT-010 | Shared chats with a contact | ✅ | |
| CONTACT-011 | Media with a contact | ✅ | |
| CONTACT-012 | Delete contact | ✅ | Local removal. |
| CONTACT-013 | Start chat from contact | ✅ | |
| CONTACT-015 | Last-seen display | ❌ | Relays expose no presence service. |
| CONTACT-016 | Contact status / bio | 🔁 | Latest signed `profile-update.bio`; local contact name may override. |
| CONTACT-017 | Bot indicator | ✅ | Optional local label; bots are ordinary profiles and `/command` is a convention. |
| CONTACT-018 | Encryption info per contact | 🔁 | Profile ID, signing/decryption fingerprints, trust path, sequence, and advertised relays. |
| CONTACT-019 | Invite friends (share invite link) | 🔁 | One-time peer-invite QR/link generated and consumed by clients (§2.2). |
| CONTACT-020 ➕ | Last-seen visibility consent | ❌ | No presence or last-seen protocol. |

## ENCRYPT — Security & Encryption

Every interoperable event is signed and encrypted. The protocol intentionally
has no forward secrecy, post-compromise security, or per-device keys.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| ENCRYPT-001 | End-to-end encryption (default) | 🔁 | One signed shared ciphertext per event, placed in a recipient-specific HPKE packet (§4). |
| ENCRYPT-002 | Encryption-info dialog | 🔁 | Profile signing/decryption keys, trust path, and explicit v0 compromise limitations (§1, §10). |
| ENCRYPT-003 | Verified keys | 🔁 | Peer invite verifies the profile signing and decryption keys (§2.2). |
| ENCRYPT-004 | Protection-status info | ✅ | |
| ENCRYPT-005 | Verified badge / icon | ✅ | |
| ENCRYPT-006 | Fingerprint display & mismatch warning | 🔁 | A changed signing or decryption key is a new profile, never an automatic update. |
| ENCRYPT-007 | Read receipts toggle | 🔁 | Controls outgoing encrypted `receipt` events (§6.3). |
| ENCRYPT-009 | Cannot-encrypt warning | 🔁 | Missing peer key, invalid group state, no usable destination, or HPKE failure. |
| ENCRYPT-013 ➕ | Own device management | ❌ | Devices share one profile and have no protocol identity or individual revocation (§1.2). |
| ENCRYPT-014 ➕ | Trust policy | 🔁 | Allow owner introductions by default or require direct peer verification. |

## QR — QR Codes & Invites

Peer invites establish trust independently of relays. Relay invites authorize
mailbox creation independently of peers. Device-transfer QRs copy a profile.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| QR-001 | Scan QR via camera | ✅ | |
| QR-002 | Scan QR from image file | ✅ | |
| QR-003 | Scan QR from clipboard | ✅ | |
| QR-004 | Show own QR code | 🔁 | One-time peer-invite QR (§2.2). |
| QR-004.1 | Copy invite link | ✅ | |
| QR-004.2 | Share invite link | ✅ | |
| QR-004.3 | Copy QR image to clipboard | ✅ | |
| QR-004.4 | Render QR image | ✅ | Client-side QR rendering of the invite link. |
| QR-005 | Secure contact establishment | 🔁 | Shared invite secret authenticates the hello; signed accept authenticates the scanned profile (§2.2). |
| QR-007 | Withdraw invite | 🔁 | Delete the local pending invite; no relay state exists. |
| QR-008 | Revive invite | 🔁 | Generate a fresh invite ID and secret. |
| QR-009 | URI-scheme processing | 🔁 | Peer invite, relay invite, and device-transfer payloads; text/URL fallback. |
| QR-010 | Fingerprint-mismatch warning | 🔁 | Scanned profile and signed responder mismatch. |
| QR-011 | Unknown-content fallback | ✅ | |
| QR-012 | Tabbed scan/show QR UI | ✅ | |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| EPHEMERAL-002 | Auto-delete messages from device | ✅ | Local. |
| EPHEMERAL-003 | Auto-delete from server | 🔁 | Durable envelopes expire by TTL and are deleted after every subscription acknowledges; ephemeral events are never stored (§3.6, §3.7). |
| EPHEMERAL-004 | Deletion-count confirmation | ✅ | |

## MEDIA — Media, Gallery & Viewers

Pure client UI over encrypted opaque objects (§7) — the
viewing/browsing/recording surface, distinct from message content types
(MSG-*) and sending (COMPOSE-*).

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| MEDIA-001 | Per-chat gallery | ✅ | Grid of images / video / GIFs. |
| MEDIA-002 | All-media browser | ✅ | Tabs: images, video, audio, files. |
| MEDIA-002.1 | Global (all-chats) media view | ✅ | Desktop scopes the gallery across chats. |
| MEDIA-003 | Files / documents browser | ✅ | With filename search. |
| MEDIA-004 | Fullscreen media viewer | ✅ | Custom viewer + prev/next. |
| MEDIA-004.1 | Image zoom / pan | ✅ | |
| MEDIA-004.2 | Prev/next media navigation | ✅ | Swipe / arrow keys across media. |
| MEDIA-005 | Audio / video playback | ✅ | In gallery & fullscreen. |
| MEDIA-006 | Voice-message playback | ✅ | Waveform / progress. |
| MEDIA-007 | Global voice-message player | ✅ | Desktop: persistent player, auto-advances. |
| MEDIA-008 | Voice-message recorder | ✅ | |
| MEDIA-009 | Image cropper | ✅ | For avatars / group / profile images. |
| MEDIA-010 | Open / save / export attachment | ✅ | Save/export uses local decrypted cache; an expired relay object may be unavailable. |
| MEDIA-011 | Gallery date header on scroll | ✅ | Floating date label. |
| MEDIA-012 | Gallery item context menu | ✅ | "Show in chat", share, delete. |
| MEDIA-013 | Fullscreen avatar view | ✅ | |
| MEDIA-014 | Drag image out of app | ✅ | Desktop: drag files out. |
| MEDIA-015 | Gallery aspect-ratio option | ✅ | Desktop: keep-aspect vs cover. |

## NOTIF — Notifications

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| NOTIF-001 | Global notifications toggle | ✅ | |
| NOTIF-002 | System (OS) notifications | ✅ | |
| NOTIF-003 | Per-chat mute with durations | ✅ | Local filtering after generic push wake and encrypted fetch. |
| NOTIF-006 | Reaction notifications | 🔁 | `reaction` events. |
| NOTIF-008 | Notification grouping / threading | ✅ | |
| NOTIF-009 | App badge / unread counter | ✅ | |
| NOTIF-010 | Push notifications | 🔁 | Sender requests push; relay sends a content-free wake to subscriptions without an active receive request (§3.6, §3.8). |
| NOTIF-011 | Notification Service Extension | 🔁 | Fetches and decrypts waiting relay items after a generic wake. |
| NOTIF-011.1 | Silent badge-only notification | ✅ | |
| NOTIF-011.2 | Remote notification clearing | 🔁 | Driven by encrypted read receipts where enabled; otherwise local. |
| NOTIF-012 | Notification content privacy | ✅ | Protocol-native: push payload never has content. |
| NOTIF-013 | Connectivity toast / banner | ✅ | |
| NOTIF-014 | In-app sound for open chat | ✅ | |
| NOTIF-015 | Notification-click navigation | ✅ | |
| NOTIF-016 | Notification health diagnostics | ✅ | |
| NOTIF-017 | Notify-token in debug log | ✅ | |
| NOTIF-018 ➕ | Server-side muted-chat push filtering | ❌ | The identity-blind relay cannot identify conversations; mute filtering is local. |

## SEARCH — Search

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| SEARCH-001 | Global search | ✅ | Local DB. |
| SEARCH-001.1 | Search-term highlighting | ✅ | |
| SEARCH-002 | In-chat message search | ✅ | |
| SEARCH-003 | Contact / member search | ✅ | |
| SEARCH-004 | Gallery file search | ✅ | |
| SEARCH-006 | Help-page search | ✅ | |
| SEARCH-007 | Empty / no-result states | ✅ | |

## BACKUP — Backup & Multi-Device

History and profile state are client-owned. Backups and direct device transfer
are therefore load-bearing.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| BACKUP-001 | Backup export to file | 🔁 | Encrypted archive containing the profile seed, peers, groups, messages, objects, relay origins, and settings (§8.1). |
| BACKUP-002 | Backup import from file | ✅ | |
| BACKUP-004 | Multi-device message sync | 🔁 | Devices share the profile keys but create independent relay subscriptions; relay stores one envelope with per-subscription references (§1.2, §3.5, §8). |
| BACKUP-005 | "Backup too new" guard | ✅ | |

## SETTINGS — Settings & Appearance

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| SETTINGS-001 | Settings screen with sections | ✅ | |
| SETTINGS-002 | Profile settings | 🔁 | Local values advertised through handshakes and signed encrypted `profile-update`. |
| SETTINGS-003 | Light / dark / system theme | ✅ | |
| SETTINGS-004 | Custom themes | ✅ | |
| SETTINGS-005 | Chat background / wallpaper | ✅ | |
| SETTINGS-006 | System-UI font option | ✅ | |
| SETTINGS-007 | UI zoom | ✅ | |
| SETTINGS-008 | Language selection | ✅ | |
| SETTINGS-009 | Outgoing media quality | ✅ | |
| SETTINGS-010 | Download-on-demand size limit | 🔁 | Gates opaque-object fetch (§7). |
| SETTINGS-011 | Read receipts toggle | 🔁 | Controls encrypted `receipt` events. See ENCRYPT-007. |
| SETTINGS-013 | Auto-delete settings | ✅ | |
| SETTINGS-016 | Enter-key-sends toggle | ✅ | |
| SETTINGS-018 | Tray-icon toggle | ✅ | |
| SETTINGS-019 | Autostart / launch-on-login | ✅ | |
| SETTINGS-020 | App version display | ✅ | |
| SETTINGS-021 | Donate link | ✅ | |
| SETTINGS-022 | Window-bounds persistence | ✅ | |

## INTEGRATION — OS Integrations

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| INTEGRATION-001 | Receive shared content from OS | ✅ | |
| INTEGRATION-001.1 | Direct-share target | ✅ | |
| INTEGRATION-002 | URI-scheme handling | 🔁 | Peer, relay, and device-transfer QXP payloads (§2.2, §3.3, §8.2). |
| INTEGRATION-003 | Universal / deep links | 🔁 | QXP peer- and relay-invite links. |
| INTEGRATION-005 | External-link safety | ✅ | |
| INTEGRATION-006 | Single-instance / instance reuse | ✅ | |
| INTEGRATION-007 | Notification-click handling | ✅ | |
| INTEGRATION-008 | Drag-and-drop | ✅ | |
| INTEGRATION-009 | Spellcheck | ✅ | |
| INTEGRATION-010 | Native menu bar | ✅ | |
| INTEGRATION-011 | System tray | ✅ | |
| INTEGRATION-012 | Minimize to tray | ✅ | |
| INTEGRATION-013 | Autostart / launch-on-login | ✅ | |
| INTEGRATION-014 | Multi-window | ✅ | |
| INTEGRATION-016 | Media-access permissions | ✅ | |
| INTEGRATION-017 | Cross-platform desktop targets | ✅ | |
| INTEGRATION-018 | macOS frameless title-bar handling | ✅ | |
| INTEGRATION-019 | Always-on-top window | ✅ | |
| INTEGRATION-020 | Home-screen widget | ✅ | Chat shortcuts. |
| INTEGRATION-021 | App Clip | 🔁 | From QXP peer- or relay-invite links. |
| INTEGRATION-022 | Files-app integration | ✅ | |
| INTEGRATION-023 | iCloud key-value store | ✅ | |
| INTEGRATION-024 | Siri / Intents donation | ✅ | |
| INTEGRATION-025 | App Group + shared keychain | ✅ | |

## L10N — Localization & Accessibility

Entire domain unchanged (L10N-001 … L10N-010, all ✅); L10N-003 stock
strings now come from `qxp-core`.

## DEV — Developer, Experimental & Debug

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| DEV-001 | Log viewer | ✅ | |
| DEV-002 | Log file / folder access | ✅ | |
| DEV-003 | Experimental-features panel | ✅ | |
| DEV-004 | About dialog | ✅ | |
| DEV-005 | Storage-usage report | ✅ | |
| DEV-009 | Encrypted-accounts experiment | ✅ | Local DB encryption. |
| DEV-010 | Dev mode | ✅ | |
| DEV-011 | Experimental JS/RPC console | ✅ | Against qxp-core jsonrpc. |
| DEV-012 | JSON-RPC call counter / profiling | ✅ | |
| DEV-013 | CLI flags | ✅ | |
| DEV-014 | Bundled offline help | ✅ | |
| DEV-015 | NSE debug ring buffer | ✅ | |
| DEV-016 | Keyboard-shortcut system | ✅ | |
| DEV-016.1 | Keyboard-shortcut cheat sheet | ✅ | |
| DEV-018 | Device-owner auth gate | ✅ | |

---

## Maintenance

- IDs are stable, append-only, never renumbered.
- Retired IDs are never reused; reintroduce concepts via new appended IDs.
