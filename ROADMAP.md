# qxp Client Roadmap

This roadmap assigns the stable feature IDs in `FEATURES.md` to implementation
milestones. It is a product sequence, not an expansion of the relay protocol.
Later milestones add encrypted content conventions and client UI while the
relay remains a capability mailbox for opaque envelopes and objects.

Compatibility rule: from M1 onward, the core must retain valid signed events
with unknown content kinds or ignore them safely, and must never require a
peer to expose a newer UI feature before accepting ordinary text traffic.

## M1 — Profile, Relay, and Text DM

Goal: two developer-provisioned profiles can join relays, exchange encrypted
text, receive independently on multiple devices, acknowledge durable relay
items, and reconnect without losing unacknowledged messages.

Feature IDs:

`ACCT-011`, `ONB-001`, `ONB-002`, `ONB-002.2`, `ONB-005`, `ONB-012`,
`ONB-015`, `CONNECT-001`, `CONNECT-003`, `CONNECT-004`, `CONNECT-006`,
`CONNECT-009`, `CONNECT-011`, `CONNECT-013`, `CHATLIST-001`,
`CHATLIST-005`, `CHATLIST-012`, `CHATLIST-014`, `CHATLIST-017`,
`CHATLIST-020`, `CHAT-001`, `CHAT-002`, `CHAT-003`, `CHAT-020`,
`CHAT-021`, `CHAT-028`, `MSG-001`, `MSG-028`, `COMPOSE-001`,
`COMPOSE-002`, `CONTACT-001`, `CONTACT-013`, `ENCRYPT-001`,
`ENCRYPT-004`, `ENCRYPT-009`, `QR-011`, `EPHEMERAL-003`,
`SETTINGS-020`.

## M2 — Relay and Peer Invites

Goal: make provisioning usable without developer tools: relay-invite
onboarding, independent peer handshakes, QR/link handling, direct trust, and
basic contact management.

Feature IDs:

`ONB-002.3`, `ONB-002.4`, `ONB-006`, `ONB-008`, `ONB-016`,
`CHATLIST-007`, `CHATLIST-016`, `CHAT-019`, `MSG-003.1`,
`CONTACT-002`, `CONTACT-002.1`, `CONTACT-004`, `CONTACT-005`,
`CONTACT-008`, `CONTACT-009`, `CONTACT-012`, `CONTACT-018`,
`CONTACT-019`, `ENCRYPT-002`, `ENCRYPT-003`, `ENCRYPT-005`,
`ENCRYPT-006`, `ENCRYPT-014`, `QR-001`, `QR-002`, `QR-003`, `QR-004`,
`QR-004.1`, `QR-004.2`, `QR-004.3`, `QR-004.4`, `QR-005`, `QR-007`,
`QR-008`, `QR-009`, `QR-010`, `QR-012`.

## M3 — Local Chat Ergonomics

Goal: make everyday text chat comfortable using client-owned state:
navigation, drafts, local search, markdown, archiving, and local-only
actions.

Feature IDs:

`ACCT-009`, `CHATLIST-002`, `CHATLIST-002.1`, `CHATLIST-003`,
`CHATLIST-009`, `CHATLIST-010`, `CHATLIST-011`, `CHATLIST-013`,
`CHATLIST-015`, `CHATLIST-018`, `CHAT-004`, `CHAT-006`, `CHAT-007`,
`CHAT-007.2`, `CHAT-007.3`, `CHAT-010`, `CHAT-011`, `CHAT-012`,
`CHAT-015`, `CHAT-016`, `CHAT-017`, `CHAT-018`, `CHAT-022`, `CHAT-023`,
`CHAT-025`, `MSG-002`, `MSG-003`, `MSG-003.2`, `MSG-003.3`,
`MSG-003.6`, `MSG-017`, `MSG-027`, `COMPOSE-002.1`, `COMPOSE-003`,
`COMPOSE-007`, `SETTINGS-016`, `SEARCH-001`, `SEARCH-001.1`,
`SEARCH-002`, `SEARCH-007`.

## M4 — Message Actions and Ephemeral Events

Goal: add replies, edits, deletes, reactions, optional read receipts,
typing, forwarding, and recipient-by-recipient resend behavior.

Feature IDs:

`CHATLIST-006`, `CHAT-005`, `CHAT-007.1`, `CHAT-008`, `CHAT-009`,
`CHAT-009.1`, `CHAT-011.1`, `CHAT-013`, `CHAT-014`, `CHAT-029`,
`CHAT-029.1`, `MSG-015`, `MSG-016`, `MSG-018`, `MSG-020`, `MSG-022`,
`MSG-026`, `COMPOSE-011`, `COMPOSE-012`, `COMPOSE-013`, `COMPOSE-015`,
`ENCRYPT-007`, `SETTINGS-011`, `NOTIF-006`, `NOTIF-011.2`.

## M5 — Profiles and Owner-Managed Groups

Goal: add signed profile updates and client-side groups with one owner,
member introductions, sequential group state, leave requests, shared chats,
and group-safe author rendering.

Feature IDs:

`ACCT-010`, `ACCT-010.1`, `ACCT-010.2`, `ACCT-010.3`, `ONB-002.1`,
`CHAT-008.1`, `CHAT-024`, `CHAT-026`, `MSG-029`, `GROUP-001`,
`GROUP-004`, `GROUP-006`, `GROUP-006.1`, `GROUP-007`, `GROUP-008`,
`GROUP-010`, `CONTACT-003`, `CONTACT-010`, `CONTACT-016`,
`CONTACT-017`, `SETTINGS-002`.

## M6 — Opaque Objects and Media

Goal: implement one-upload encrypted objects, streaming authenticated
encryption, independent downloads, local media retention, and all attachment
viewing and sending surfaces.

Feature IDs:

`CHAT-012.1`, `CHAT-027`, `MSG-004`, `MSG-005`, `MSG-006`, `MSG-007`,
`MSG-008`, `MSG-009`, `MSG-024`, `COMPOSE-004`, `COMPOSE-004.1`,
`COMPOSE-004.2`, `COMPOSE-004.5`, `COMPOSE-006`, `COMPOSE-008`,
`COMPOSE-009`, `COMPOSE-010`, `COMPOSE-018`, `CONTACT-011`, `MEDIA-001`,
`MEDIA-002`, `MEDIA-002.1`, `MEDIA-003`, `MEDIA-004`, `MEDIA-004.1`,
`MEDIA-004.2`, `MEDIA-005`, `MEDIA-006`, `MEDIA-007`, `MEDIA-008`,
`MEDIA-009`, `MEDIA-010`, `MEDIA-011`, `MEDIA-012`, `MEDIA-013`,
`MEDIA-014`, `MEDIA-015`, `SETTINGS-009`, `SETTINGS-010`.

## M7 — Recovery, Backup, and Device Transfer

Goal: restore profile keys from the recovery phrase, export/import full
encrypted backups, transfer a complete profile over an authenticated QR
channel, and create fresh relay subscriptions on every added device.

Feature IDs:

`ACCT-005`, `ACCT-005.1`, `ONB-003`, `ONB-007`, `ONB-009`, `ONB-010`,
`ONB-011`, `BACKUP-001`, `BACKUP-002`, `BACKUP-004`, `BACKUP-005`,
`DEV-018`.

## M8 — Push, Notifications, Mutes, and Expiry

Goal: add content-free push wakeups, local notification filtering and mutes,
notification diagnostics, per-device auto-delete, and connectivity detail.

Feature IDs:

`CONNECT-002`, `CONNECT-010`, `CHATLIST-004`, `EPHEMERAL-002`,
`EPHEMERAL-004`, `NOTIF-001`, `NOTIF-002`, `NOTIF-003`, `NOTIF-008`,
`NOTIF-009`, `NOTIF-010`, `NOTIF-011`, `NOTIF-011.1`, `NOTIF-012`,
`NOTIF-013`, `NOTIF-014`, `NOTIF-015`, `NOTIF-016`, `NOTIF-017`,
`SETTINGS-013`.

## M9 — Settings, Localization, and Accessibility

Goal: finish cross-client baseline polish: settings shell, appearance,
language/accessibility, app metadata, and persisted window/UI state.

Feature IDs:

`SETTINGS-001`, `SETTINGS-003`, `SETTINGS-004`, `SETTINGS-005`,
`SETTINGS-006`, `SETTINGS-007`, `SETTINGS-008`, `SETTINGS-021`,
`SETTINGS-022`, `L10N-001`, `L10N-002`, `L10N-003`, `L10N-004`,
`L10N-005`, `L10N-006`, `L10N-007`, `L10N-008`, `L10N-009`, `L10N-010`.

## M10 — OS Integration

Goal: integrate QXP payloads and local client state with share sheets, deep
links, notifications, tray/widgets, desktop windows, mobile intents, and
shared app storage.

Feature IDs:

`CHATLIST-019`, `INTEGRATION-001`, `INTEGRATION-001.1`, `INTEGRATION-002`,
`INTEGRATION-003`, `INTEGRATION-005`, `INTEGRATION-006`, `INTEGRATION-007`,
`INTEGRATION-008`, `INTEGRATION-009`, `INTEGRATION-010`, `INTEGRATION-011`,
`INTEGRATION-012`, `INTEGRATION-013`, `INTEGRATION-014`, `INTEGRATION-016`,
`INTEGRATION-017`, `INTEGRATION-018`, `INTEGRATION-019`, `INTEGRATION-020`,
`INTEGRATION-021`, `INTEGRATION-022`, `INTEGRATION-023`, `INTEGRATION-024`,
`INTEGRATION-025`, `SETTINGS-018`, `SETTINGS-019`.

## M11 — Search, Bots, and Developer Tools

Goal: complete power-user and developer surfaces: remaining search, bot text
conventions, logs, help, debug tooling, shortcuts, and local database
experiments.

Feature IDs:

`MSG-003.4`, `COMPOSE-014`, `SEARCH-003`, `SEARCH-004`, `SEARCH-006`,
`DEV-001`, `DEV-002`, `DEV-003`, `DEV-004`, `DEV-005`, `DEV-009`,
`DEV-010`, `DEV-011`, `DEV-012`, `DEV-013`, `DEV-014`, `DEV-015`,
`DEV-016`, `DEV-016.1`.

## Retired IDs

These IDs remain reserved and are intentionally absent from milestones:

- `CHATLIST-008.1` — recently seen;
- `CONTACT-015` — last seen;
- `CONTACT-020` — last-seen visibility;
- `ENCRYPT-013` — cryptographic per-device management;
- `NOTIF-018` — server-side per-chat push filtering.

## Coverage Rule

Each non-retired feature ID from `FEATURES.md` must appear in exactly one
milestone. The L10N catalog section is range-based, so this roadmap expands
L10N-001 through L10N-010 explicitly.
