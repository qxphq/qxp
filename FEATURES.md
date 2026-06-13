# qxp Feature Catalog — QXP Protocol Edition

The product feature catalog for the **QXP protocol**. IDs originated in the
chatmail-era Delta Chat client inventory (414 IDs / 381 in-scope) and were
re-pointed at QXP mechanisms during the pivot; that source doc is gone (git
history), and this catalog is now self-contained. Section references (§)
point into `SPEC.md` (same folder).

## ID rules

- **IDs are stable and append-only.** Never renumber.
- Features that don't survive are removed; their IDs are **retired**
  (Migration summary) and never reused.
- New features get appended IDs, marked ➕.
- `CALL`/`WEBXDC` domains were out of scope pre-pivot; omitted (33 IDs).
- **Federation is deferred** (SPEC §5, `FEDERATION.md`): all features hold
  single-server in MVP; cross-server behavior activates with federation,
  no catalog changes needed.
- Implementation status tracked in separate scan-generated docs
  (`qxp-core-status.md`, per-client docs), not columns here.

## Disposition legend (vs the chatmail-era client)

| Symbol | Meaning |
|--------|---------|
| ✅ | Unchanged (UI/platform feature, protocol-agnostic) |
| 🔁 | Same feature, QXP mechanism |
| 🧪 | Needs a SPEC.md addition not yet in v0 (content type or endpoint) |
| ➕ | New, enabled by the pivot |

---

## ACCT — Accounts & Profiles

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| ACCT-005 | Delete account | 🔁 | `DELETE /v1/account` (§4.1) — server-side wipe incl. push. |
| ACCT-005.1 | Device-owner auth gate on delete | ✅ | |
| ACCT-009 | Mark all chats as read | ✅ | |
| ACCT-010 | Edit own profile | 🔁 | `profile` content events (§3.2), e2ee, no server storage. |
| ACCT-010.1 | Display name | 🔁 | `profile.name`. |
| ACCT-010.2 | Avatar set / crop / remove | 🔁 | `profile.avatar` blob ref. |
| ACCT-010.3 | Status / bio text | 🔁 | `profile.bio`. |
| ACCT-011 | No-account / unconfigured states | ✅ | |
| ACCT-012 ➕ | Account migration / locator update | ➕ | `move` event — deferred with federation (`FEDERATION.md` §3a); identity = account key, address = mutable locator. |

## ONB — Onboarding & Login

No passwords anywhere: identity is the account key. "Login" = restoring the
account key on a device.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| ONB-001 | First-run welcome screen | ✅ | |
| ONB-002 | Instant onboarding | 🔁 | `POST /v1/register` with operator invite (§4.1); generates keys + recovery phrase (§1.2). |
| ONB-002.1 | Set name + avatar during signup | 🔁 | First `profile` event. |
| ONB-002.2 | Choose alternative server | 🔁 | Any QXP server; discovery via `/.well-known/qxp` (§1.3). |
| ONB-002.3 | Custom server via QR | 🔁 | Invite URL carries domain (§4.9). |
| ONB-002.4 | User agreement / privacy hint | ✅ | |
| ONB-003 | Log into existing account | 🔁 | Recovery phrase → account key → device cert + `POST /v1/login` (§4.1). |
| ONB-005 | Manual server URL override | 🔁 | Skip well-known, set server URL directly. |
| ONB-006 | QR account creation | 🔁 | Invite QR (§4.9). |
| ONB-007 | QR device add | 🔁 | New device shows QR; existing device signs its cert — account key never moves (§1.2). |
| ONB-008 | QR invite → onboarding + contact | 🔁 | Invite chains registration + first contact + key verification in one scan (§4.9). |
| ONB-009 | Backup import during setup | ✅ | |
| ONB-010 | Add as second device | 🔁 | Linked-device cert signing (§1.2) + history via backup transfer (BACKUP-003). |
| ONB-011 | "Backup too new" guard | ✅ | |
| ONB-012 | Configure-progress UI | ✅ | |
| ONB-015 | Cancel onboarding | ✅ | |
| ONB-016 | Scan invitation code during onboarding | ✅ | |

## CONNECT — Connectivity & Networking

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CONNECT-001 | Connectivity status indicator | ✅ | |
| CONNECT-002 | Connectivity detail report | 🔁 | Core-generated: socket state, cursor lag, push registration. |
| CONNECT-003 | Network-change handling | ✅ | |
| CONNECT-004 | Reconnect on resume | 🔁 | Cursor resume on `/v1/sync` (§4.2) — lossless, cheap. |
| CONNECT-006 | Connectivity reconnect action | ✅ | |
| CONNECT-009 | Background message sync | 🔁 | Cursor catch-up on wake; desktop keeps socket open. |
| CONNECT-010 | Background fetch / push wakeups | 🔁 | Push `{group, seq}` wakes app (§4.5). |
| CONNECT-011 ➕ | Resumable sync | ➕ | Device cursor + at-least-once + dedup (§4.2). Protocol-native. |

## CHATLIST — Chat List

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CHATLIST-001 | Chat list rendering | ✅ | |
| CHATLIST-002 | Archived chats + archive view | ✅ | |
| CHATLIST-002.1 | Archive empty-state hint | ✅ | |
| CHATLIST-003 | Pinned chats | ✅ | |
| CHATLIST-004 | Muted indicator | ✅ | |
| CHATLIST-005 | Unread badges / counters | ✅ | |
| CHATLIST-006 | Delivery-status indicator on row | 🔁 | From own `/sync` echo and `read` events. |
| CHATLIST-007 | Contact-request & archived row labels | 🔁 | Request = incoming welcome from invite redemption. |
| CHATLIST-008 | Location-streaming row indicator | 🧪 | Follows DEV-006. |
| CHATLIST-008.1 | "Recently seen" avatar dot | 🔁 | Last-seen, consent-gated (§4.6). |
| CHATLIST-009 | Mark chat read / unread | ✅ | |
| CHATLIST-010 | Multi-select / edit mode | ✅ | |
| CHATLIST-011 | Per-chat quick actions | ✅ | |
| CHATLIST-012 | "Saved Messages" self-chat | 🔁 | Group of one; also the cross-device sync channel for personal state. |
| CHATLIST-013 | Device / system chat | ✅ | Core-generated. |
| CHATLIST-014 | New-chat entry point | ✅ | |
| CHATLIST-015 | Chat-list search | ✅ | |
| CHATLIST-016 | Add contact from search input | 🔁 | Address query → invite flow. |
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
| CHAT-005 | Mark-as-read on view | 🔁 | Durable `read` event (§3.2) — syncs own devices + receipts. |
| CHAT-006 | In-chat unread divider | ✅ | |
| CHAT-007 | Jump to message | ✅ | |
| CHAT-007.1 | Jump to quoted message | 🔁 | `re` event ref (§3.2). |
| CHAT-007.2 | Jump-target back-stack | ✅ | |
| CHAT-007.3 | Go-to-original (saved msg) | ✅ | |
| CHAT-008 | Reply / quote a message | 🔁 | `re` field (§3.2). |
| CHAT-008.1 | Reply privately | ✅ | Group → 1:1. |
| CHAT-009 | Forward message(s) | 🔁 | Re-send with `fwd: true` (§3.2). We own the schema — no longer custom. |
| CHAT-009.1 | Swipe-to-reply | ✅ | |
| CHAT-010 | Message context menu | ✅ | |
| CHAT-011 | Delete message — for me | ✅ | Local. |
| CHAT-011.1 | Delete message — for everyone | 🔁 | `delete` tombstone event (§3.2). |
| CHAT-012 | Copy message text / link | ✅ | |
| CHAT-012.1 | Copy image to clipboard | ✅ | |
| CHAT-013 | Message info / details | 🔁 | Per-member `read` state; server `seq`/`ts`. |
| CHAT-014 | Resend failed message | 🔁 | Conflicted/lost submit syncs, rebuilds, retries if still valid (§4.3). |
| CHAT-015 | Share message out of app | ✅ | |
| CHAT-016 | Save / unsave (bookmark) message | ✅ | |
| CHAT-017 | Saved-message back-reference | ✅ | |
| CHAT-018 | Multi-select messages | ✅ | |
| CHAT-019 | Contact-request accept/block/delete bar | 🔁 | Welcome accept/reject; block see CONTACT-006. |
| CHAT-020 | Chat header / title | ✅ | |
| CHAT-021 | Contextual empty-chat message | ✅ | |
| CHAT-022 | Search within current chat | ✅ | |
| CHAT-023 | Clear chat (delete all messages) | ✅ | Local. |
| CHAT-024 | Delete chat | ✅ | Leave (self-remove commit) + local wipe. |
| CHAT-025 | Per-chat background / wallpaper | ✅ | |
| CHAT-026 | Tap avatar → contact profile | ✅ | |
| CHAT-027 | Media entry from chat | ✅ | |
| CHAT-028 | Responsive single-pane mode | ✅ | |
| CHAT-029 ➕ | Typing indicators | ➕ | Ephemeral `typing` events (§3.2), e2ee. |
| CHAT-029.1 ➕ | Reciprocal typing toggle | ➕ | Off = neither send our typing nor show peers'. Local pref. |

## MSG — Message Types & Content

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| MSG-001 | Text messages | 🔁 | `text` (§3.2). |
| MSG-002 | Enlarged emoji-only messages | ✅ | |
| MSG-003 | Link detection & open | ✅ | |
| MSG-003.6 | Inline markdown formatting | ✅ | Bold / italic / code spans rendered client-side. |
| MSG-003.1 | Address links | 🔁 | qxp invite/address links (§4.9). |
| MSG-003.2 | Phone-number links | ✅ | |
| MSG-003.3 | Hashtag links | ✅ | |
| MSG-003.4 | Bot-command links | 🔁 | `/command` convention (§4.7). |
| MSG-003.5 | Mention detection | 🧪 | Client-side `@name`; protocol mention field = future addition. |
| MSG-004 | Image messages | 🔁 | `media` + encrypted blob (§3.2, §3.4). |
| MSG-005 | GIF messages | 🔁 | `media`, gif/webp mime. |
| MSG-006 | Video messages | 🔁 | `media`. |
| MSG-007 | Audio-file messages | 🔁 | `file`, audio mime. |
| MSG-008 | Voice messages | 🔁 | `voice` + duration/waveform (§3.2). |
| MSG-009 | File / document attachments | 🔁 | `file`. |
| MSG-010 | Contact-card messages | 🧪 | Share address+fingerprint as invite link in `text`; dedicated type = future. |
| MSG-011 | Sticker messages | 🧪 | `media` + sticker flag = future addition. |
| MSG-012 | Location / POI messages | 🧪 | Future content type. |
| MSG-015 | Reactions on messages | 🔁 | `react` (§3.2). |
| MSG-016 | Reaction detail (who reacted) | 🔁 | |
| MSG-017 | System / info messages | 🔁 | `info` + core-generated. |
| MSG-018 | Forwarded-message indicator | 🔁 | `fwd` flag (§3.2). |
| MSG-020 | Quoted-reply rendering | 🔁 | `re` ref; render from local copy. |
| MSG-022 | Delivery status icons | 🔁 | sent (own `/sync` echo) / delivered (device ack visible to sender? no — read events only) / read (`read`). Sent/read in v0; per-device delivered = future. |
| MSG-024 | Download-on-demand state | 🔁 | Size-gated blob fetch (§3.4, SETTINGS-010). |
| MSG-026 | Edited-message indicator | 🔁 | `edit` (§3.2). |
| MSG-027 | Saved-message indicator | ✅ | |
| MSG-028 | Message timestamps | 🔁 | Server `ts` (§3.1) — single clock per group, no skew. |
| MSG-029 | Author avatar + name in groups | 🔁 | From `profile` events. |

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
| COMPOSE-004.3 | Send contact | 🧪 | See MSG-010. |
| COMPOSE-004.5 | Camera capture | ✅ | |
| COMPOSE-005 | Sticker sending | 🧪 | See MSG-011. |
| COMPOSE-006 | Voice-message recording | ✅ | |
| COMPOSE-007 | Draft saving / restoring | ✅ | |
| COMPOSE-008 | Paste image into composer | ✅ | |
| COMPOSE-009 | Drag-and-drop attach | ✅ | |
| COMPOSE-010 | Attachment draft preview | ✅ | |
| COMPOSE-011 | Reply / quote bar | ✅ | |
| COMPOSE-012 | Select reply-to via keyboard | ✅ | |
| COMPOSE-013 | Edit a sent message | 🔁 | `edit` (§3.2). |
| COMPOSE-014 | Bot-command pre-fill | 🔁 | §4.7. |
| COMPOSE-015 | Send quick reaction | 🔁 | `react`. |
| COMPOSE-017 | Location streaming toggle | 🧪 | |
| COMPOSE-018 | GIF picker | ✅ | Giphy search panel; client-side integration, protocol-agnostic. |

## GROUP — Groups & Channels

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| GROUP-001 | Create encrypted group | 🔁 | MLS group, homed on creator's server (§2). |
| GROUP-004 | Clone group | ✅ | |
| GROUP-005 | Edit group profile | 🧪 | Group name/avatar = content-layer group-profile event, future addition. |
| GROUP-006 | Add members | 🔁 | KeyPackage claim + commit with roster delta (§3.1). |
| GROUP-006.1 | Remove members | 🔁 | Admin roster commit (§3.3). |
| GROUP-007 | Member list | 🔁 | Roster, client-verified against MLS tree. |
| GROUP-008 | Leave group | 🔁 | Self-remove commit. |
| GROUP-009 | Group QR invite | 🧪 | v0: contact invite, then admin adds. Direct group-join token = future. |
| GROUP-010 | Verified-group indicator | 🔁 | All member account keys verified. |
| GROUP-013 | Group description | 🧪 | With GROUP-005. |
| GROUP-015 ➕ | Roles & moderation | ➕ | Admin/member; roles govern membership only (add/remove/ban, zero-admin promotion) — no posting policies (§3.3). |

## CONTACT — Contacts

Contact list = core-derived (group co-members + invite redemptions) + local
names; personal address book syncs across own devices via the self-group.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| CONTACT-001 | Contact list | 🔁 | Core-derived, see above. |
| CONTACT-002 | Create new contact | 🔁 | By address → invite flow (§4.9). |
| CONTACT-002.1 | Create contact via QR scan | 🔁 | Invite QR = address + fingerprint + token. |
| CONTACT-003 | Edit contact name | 🔁 | Local name; synced via self-group. |
| CONTACT-004 | View contact profile | ✅ | |
| CONTACT-005 | Contact profile actions | ✅ | |
| CONTACT-006 | Block / unblock contact | 🧪 | v0: client-side ignore + leave shared groups. Server-enforced block endpoint = v1. |
| CONTACT-007 | Blocked-contacts list | 🧪 | With CONTACT-006. |
| CONTACT-008 | Verified-contact indicator | 🔁 | Account-key fingerprint verified (§1.2). |
| CONTACT-009 | Contact search | ✅ | |
| CONTACT-010 | Shared chats with a contact | ✅ | |
| CONTACT-011 | Media with a contact | ✅ | |
| CONTACT-012 | Delete contact | ✅ | Local removal. |
| CONTACT-013 | Start chat from contact | ✅ | |
| CONTACT-014 | Share a contact | 🧪 | See MSG-010. |
| CONTACT-015 | Last-seen display | 🔁 | §4.6, consent-gated, contacts only. |
| CONTACT-016 | Contact status / bio | 🔁 | `profile.bio`. |
| CONTACT-017 | Bot indicator | 🔁 | `bot` flag (§4.7). |
| CONTACT-018 | Encryption info per contact | 🔁 | Device list + certs (§4.6). |
| CONTACT-019 | Invite friends (share invite link) | 🔁 | §4.9. |
| CONTACT-020 ➕ | Last-seen visibility consent | ➕ | `PUT /v1/last-seen` (§4.6). Recast from XMPP presence subscriptions. |

## ENCRYPT — Security & Encryption

MLS (RFC 9420) — see SPEC.md §2. No plaintext path exists in the protocol.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| ENCRYPT-001 | End-to-end encryption (default) | 🔁 | MLS, always, everything — incl. typing, reactions, profiles. |
| ENCRYPT-002 | Encryption-info dialog | 🔁 | Peer devices, certs, verification state. |
| ENCRYPT-003 | Verified keys | 🔁 | Account-key fingerprint QR (§1.2); covers all that account's devices. |
| ENCRYPT-004 | Protection-status info | ✅ | |
| ENCRYPT-005 | Verified badge / icon | ✅ | |
| ENCRYPT-006 | Fingerprint display & mismatch warning | 🔁 | Warn on account-key change; device adds shown as info events. |
| ENCRYPT-007 | Read receipts toggle | 🔁 | Suppress outgoing `read` events. |
| ENCRYPT-009 | Cannot-encrypt warning | 🔁 | KeyPackage claim / welcome failures → `info`. |
| ENCRYPT-013 ➕ | Own device management | ➕ | Device list + revoke; protocol-level 90-day eviction (§4.4). The "14 stale devices" fix. |
| ENCRYPT-014 ➕ | Trust policy | ➕ | TOFU on account keys (default) vs strict verified-only mode. |

## QR — QR Codes & Invites

One artifact: the invite link/QR = `address + account-key fingerprint +
one-time token` (§4.9). Scanning yields contact + verified key + consent in
one step.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| QR-001 | Scan QR via camera | ✅ | |
| QR-002 | Scan QR from image file | ✅ | |
| QR-003 | Scan QR from clipboard | ✅ | |
| QR-004 | Show own QR code | 🔁 | Invite QR. |
| QR-004.1 | Copy invite link | ✅ | |
| QR-004.2 | Share invite link | ✅ | |
| QR-004.3 | Copy QR image to clipboard | ✅ | |
| QR-004.4 | Render QR image | ✅ | Client-side QR rendering of the invite link. |
| QR-005 | Secure contact establishment | 🔁 | Invite redemption + fingerprint from QR = verified on first contact. |
| QR-006 | Group join QR | 🧪 | See GROUP-009. |
| QR-007 | Withdraw invite | 🔁 | `DELETE /v1/invites/{token}` (§4.9). |
| QR-008 | Revive invite | 🔁 | Issue new token. |
| QR-009 | URI-scheme processing | 🔁 | qxp invite URIs + device-add + backup-transfer schemes; text/url fallback. |
| QR-010 | Fingerprint-mismatch warning | 🔁 | Account-key mismatch. |
| QR-011 | Unknown-content fallback | ✅ | |
| QR-012 | Tabbed scan/show QR UI | ✅ | |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| EPHEMERAL-001 | Per-chat disappearing-message timer | 🧪 | Content-layer `ttl` field, future addition; we own the schema so it's a clean add. |
| EPHEMERAL-001.1 | Timer-change system messages | 🧪 | With EPHEMERAL-001. |
| EPHEMERAL-002 | Auto-delete messages from device | ✅ | Local. |
| EPHEMERAL-003 | Auto-delete from server | 🔁 | Protocol-native: mailbox retention, delivered-or-30d (§4.4). Nothing to configure. |
| EPHEMERAL-004 | Deletion-count confirmation | ✅ | |

## MEDIA — Media, Gallery & Viewers

Pure client UI over encrypted blobs (§3.4) — the viewing/browsing/recording
surface, distinct from message content types (MSG-*) and sending (COMPOSE-*).
Blobs are qxp-native (fetched via `fetch_media`), but the rendering carries
over unchanged.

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
| MEDIA-010 | Open / save / export attachment | ✅ | |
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
| NOTIF-003 | Per-chat mute with durations | 🔁 | Account-level mutes with `until`, lazy server-side expiry (§4.5). |
| NOTIF-004 | Mention notifications | 🧪 | Server can't see mentions (e2ee); client-side on sync. Muted groups stay silent — documented limit (§4.5). |
| NOTIF-006 | Reaction notifications | 🔁 | `react` events. |
| NOTIF-008 | Notification grouping / threading | ✅ | |
| NOTIF-009 | App badge / unread counter | ✅ | |
| NOTIF-010 | Push notifications | 🔁 | §4.5: `{group, seq}` only, via push gateway. Registration first-class, deletable. |
| NOTIF-011 | Notification Service Extension | 🔁 | Fetches exactly `(group, seq)`, decrypts. No mailbox-wide scan. |
| NOTIF-011.1 | Silent badge-only notification | ✅ | |
| NOTIF-011.2 | Remote notification clearing | 🔁 | `read` events from other devices. |
| NOTIF-012 | Notification content privacy | ✅ | Protocol-native: push payload never has content. |
| NOTIF-013 | Connectivity toast / banner | ✅ | |
| NOTIF-014 | In-app sound for open chat | ✅ | |
| NOTIF-015 | Notification-click navigation | ✅ | |
| NOTIF-016 | Notification health diagnostics | ✅ | |
| NOTIF-017 | Notify-token in debug log | ✅ | |
| NOTIF-018 ➕ | Server-side muted-chat push filtering | ➕ | §4.5. Muted = zero push. A primary pivot motivation. |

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

MLS forward secrecy keeps history device-local; mailbox retention is 30
days. Backup/transfer flows stay load-bearing.

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| BACKUP-001 | Backup export to file | ✅ | Encrypted archive: DB + account key + blobs. |
| BACKUP-002 | Backup import from file | ✅ | |
| BACKUP-003 | Backup transfer over local network | 🧪 | Flow stays; transport TBD (was iroh): LAN mDNS+TLS or blob via own server. |
| BACKUP-003.1 | Transfer sender | 🧪 | |
| BACKUP-003.2 | Transfer receiver (scan QR) | 🧪 | |
| BACKUP-003.3 | Copy transfer QR to clipboard | ✅ | |
| BACKUP-003.4 | Transfer troubleshooting guidance | ✅ | |
| BACKUP-004 | Multi-device message sync | 🔁 | Protocol-native: every device is an MLS leaf with its own mailbox (§2, §4.4). |
| BACKUP-005 | "Backup too new" guard | ✅ | |

## SETTINGS — Settings & Appearance

| ID | Feature | Disp | Notes |
|----|---------|------|-------|
| SETTINGS-001 | Settings screen with sections | ✅ | |
| SETTINGS-002 | Profile settings | 🔁 | `profile` events. |
| SETTINGS-003 | Light / dark / system theme | ✅ | |
| SETTINGS-004 | Custom themes | ✅ | |
| SETTINGS-005 | Chat background / wallpaper | ✅ | |
| SETTINGS-006 | System-UI font option | ✅ | |
| SETTINGS-007 | UI zoom | ✅ | |
| SETTINGS-008 | Language selection | ✅ | |
| SETTINGS-009 | Outgoing media quality | ✅ | |
| SETTINGS-010 | Download-on-demand size limit | 🔁 | Gates blob fetch (§3.4). |
| SETTINGS-011 | Read receipts toggle | 🔁 | See ENCRYPT-007. |
| SETTINGS-012 | Blocked-contacts management | 🧪 | See CONTACT-006/007. |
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
| INTEGRATION-002 | URI-scheme handling | 🔁 | qxp invite/device-add URIs (§4.9). |
| INTEGRATION-003 | Universal / deep links | 🔁 | qxp invite-link domain. |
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
| INTEGRATION-015 | Content protection / screenshot block | 🧪 | |
| INTEGRATION-016 | Media-access permissions | ✅ | |
| INTEGRATION-017 | Cross-platform desktop targets | ✅ | |
| INTEGRATION-018 | macOS frameless title-bar handling | ✅ | |
| INTEGRATION-019 | Always-on-top window | ✅ | |
| INTEGRATION-020 | Home-screen widget | ✅ | Chat shortcuts. |
| INTEGRATION-021 | App Clip | 🔁 | From qxp invite links. |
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
| DEV-006 | On-demand location streaming | 🧪 | Future content type. |
| DEV-007 | Content protection toggle | 🧪 | |
| DEV-009 | Encrypted-accounts experiment | ✅ | Local DB encryption. |
| DEV-010 | Dev mode | ✅ | |
| DEV-011 | Experimental JS/RPC console | ✅ | Against qxp-core jsonrpc. |
| DEV-012 | JSON-RPC call counter / profiling | ✅ | |
| DEV-013 | CLI flags | ✅ | |
| DEV-014 | Bundled offline help | ✅ | |
| DEV-015 | NSE debug ring buffer | ✅ | |
| DEV-016 | Keyboard-shortcut system | ✅ | |
| DEV-016.1 | Keyboard-shortcut cheat sheet | ✅ | |
| DEV-017 | Browser build target | 🧪 | WebSocket-native protocol helps; needs CORS/auth thought. |
| DEV-018 | Device-owner auth gate | ✅ | |

---

## Migration summary

- **Retired in the chatmail→pivot migration (33)** — email/webxdc/call
  artifacts, numbers never reused: ONB-004, ONB-005.1, ONB-005.2, ONB-013,
  ONB-013.1, ONB-013.2, ONB-013.3, ONB-013.4, CONNECT-007, CONNECT-008,
  MSG-013, MSG-014, MSG-019, MSG-021, MSG-023, COMPOSE-004.4, GROUP-001.1,
  GROUP-002, GROUP-007.1, GROUP-011.1, GROUP-012, GROUP-014, ENCRYPT-010,
  ENCRYPT-011, ENCRYPT-012, NOTIF-005, NOTIF-007, SEARCH-005, SETTINGS-014,
  SETTINGS-015, SETTINGS-017, INTEGRATION-004, DEV-008.
- **Retired in the XMPP→QXP move (5)** — XMPP-specific, obsolete under QXP:
  ONB-005.3, ONB-005.4 (TLS is pinned, no cert/security modes),
  CONNECT-012 (no CSI; background = drop socket + push), ENCRYPT-008
  (no plaintext path exists in QXP), MSG-025 (encryption is uniform;
  per-message indicator meaningless).
- **Retired as single-profile (15)** — qxp is one profile per install
  (DECISIONS D16): no account switcher, add/switch-account, per-account
  badges/reorder/mute, restore-last-used, or private profile tag:
  ACCT-001, ACCT-002, ACCT-002.1, ACCT-002.2, ACCT-002.3, ACCT-002.4,
  ACCT-002.5, ACCT-002.6, ACCT-002.7, ACCT-003, ACCT-004, ACCT-004.1,
  ACCT-006, ACCT-007, ACCT-008.
- **Retired in spec refinement (10)** — channels/posting-policy dropped
  (DECISIONS D15; roles govern membership only): GROUP-003, GROUP-011,
  GROUP-011.2, COMPOSE-016. Proxy support dropped from MVP (client speaks
  pinned HTTPS+WSS only; censorship circumvention deferred): ONB-014,
  CONNECT-005, CONNECT-005.1, CONNECT-005.2, CONNECT-005.3, CONNECT-005.4.
- **New (➕, 8):** ACCT-012 account migration, CHAT-029 typing, CONNECT-011
  resumable sync, GROUP-015 roles/moderation, CONTACT-020 last-seen
  consent, ENCRYPT-013 own-device management, ENCRYPT-014 trust policy,
  NOTIF-018 server-side mute filtering.
- **🧪 = backlog of SPEC.md additions**, each a clean content-type or
  endpoint add (we own the schema): stickers, contact cards, location,
  mentions, group profile/description, group-join tokens, ephemeral
  timers, server-enforced blocking, backup-transfer transport.

## Maintenance

- IDs are stable, append-only, never renumbered.
- Retired IDs are never reused; reintroduce concepts via new appended IDs.
- When a 🧪 lands in `SPEC.md`, flip it to 🔁 here with the § reference.
