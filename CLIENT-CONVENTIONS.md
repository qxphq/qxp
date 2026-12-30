# qxp client conventions

This document is non-normative. `SPEC.md` defines the protocol and its bytes;
this document holds what qxp clients do on top of it. Two clients that
disagree here still interoperate: they lose a feature or show things
differently, but never lose data or break delivery. Sections marked **wire**
describe optional body keys that qxp clients share; a client MUST ignore
ones it does not read (§0.1 of `SPEC.md`).

## Wire: extra keys in a `text` body

A client MAY add optional keys to a `text` body. These are the ones qxp
clients share:

```js
{ "reply_to": h'message_id'?, "forwarded": bool?,
  "location": location?, "gif": gif? }

file = { ...the spec's file fields..., "width": uint?, "height": uint?,
         "duration": uint?, "voice": bool?, "thumb": bytes? }

location = { "lat": uint, "lon": uint, "accuracy": uint? }

gif = { "id": text, "width": uint?, "height": uint? }
```

- `reply_to` names an earlier message of the same conversation that this one
  answers.
- `forwarded: true` marks a message passed on from another chat; absent means
  false. It says nothing of where it came from or who wrote it. Forwarding a
  file MAY reuse its `file` value, which works until the blob expires.
- `file` hints: `width`, `height` (pixels), `duration` (milliseconds),
  `voice: true` for a recorded voice message, and `thumb`, a preview of at
  most 16384 bytes (§0.2 of `SPEC.md`), JPEG or WebP like `avatar`.
- `location` shares a place; `lat` is the latitude plus 90 and `lon` the
  longitude plus 180 (WGS 84), in millionths of a degree, so neither is
  negative, at most 180000000 and 360000000; `accuracy` is how far off it may
  be, in meters, at most 20000000.
- `gif` shares an animation from GIPHY; `id` is GIPHY's ID for it, 1 to 64
  characters from `A`–`Z`, `a`–`z`, and `0`–`9`; `width` and `height` are
  pixels, hints for laying it out. A receiver builds the address from the ID
  alone — `https://media.giphy.com/media/{id}/200.mp4`, and a still picture
  of its first frame from `https://media.giphy.com/media/{id}/100_s.gif` —
  never from an address the sender chose.
- `text` with `file`, `location`, or `gif` uses `text` as its caption and it
  may be empty. `edit` replaces only the caption.
- Validity: a body with both `file` and `location`, with `gif` and `file`, or
  with `gif` and `location`, or with `contact` and `location` or `gif`, or
  with a value out of range or a bad `gif` id, is invalid.

## Pictures

An `avatar` (`SPEC.md` §3.2) or `thumb` is a square JPEG or WebP image,
recognized by its first bytes (`ff d8 ff`, or `RIFF` and `WEBP` at offset 8);
clients SHOULD send avatars of 512×512 pixels. An avatar or thumb that is
neither is invalid. The group picture (`SPEC.md` §5.3) follows the same rule.

## Devices

A device sends a `device` sync record (`SPEC.md` §5.2) if it wants, with
optional keys `"name": text?` (within the `name` bound of `SPEC.md` §0.2) and
`"seen_at": uint` (when the device last ran, which only moves forward; absent
means 0). It
picks a random 32-byte `id` once, sends its record when it first reads its
mailbox, when its user renames it, and on other changes to it. Any device may
mark another `removed`, for one that is lost; a device that receives a newer
record marking itself removed while it still runs sends its record again with
`removed` false, dated one millisecond past the received `updated_at` when
that is later than its own clock. A device's own record about itself wins a
tie against another device's record about that device.

## History

The device asked for its history (`SPEC.md` §5.5) shows the request to its
user until answered, drops it once 7 days old, and its user confirms first.
A `history-answer` body MAY carry `"bytes": uint` and `"files": uint`: how
much will be uploaded and how many files that holds, so the asking device can
show progress; declined, both are 0; absent means 0, not known. Entries are not new: they never notify
and are not unread.

## Settings

`settings` (`SPEC.md` §5.2) holds the clients' preferences for the user's own
devices. Clients write a version key `"v"` with value `1`; a map without `"v"`
is read as version 1. A client changing it MUST keep the keys it does not
know and ignores a value it cannot read. A client that cannot read the map,
or whose version value is not 1, ignores it and MUST NOT overwrite it with
its own.

Shared settings (`qxp_client_core::settings`):

| Key | Value |
|---|---|
| `v` | the map version: `1` (plain integer); absent is read as `1` |
| `pinned`, `archived` | conversation IDs (base64url), separated by spaces |
| `muted` | the same; an ID may end with `:` and the end of the mute in Unix ms |
| `presence` | `off`: do not share when the user is online |
| `accent` | the web client's color name |
| `colors` | conversation IDs, like `pinned`, each with an `accent` name: the user's own bubble color there, picked on the contact's profile |

## Group notices and local cleanup

Group notices ("Bob joined", "Alice changed the group photo") are not sent.
When a member's core accepts a new `group-state` (`SPEC.md` §5.3), it compares
it with the previous one and emits the changes as a notice keyed by that
state's `message_id`, so every device stores the same one once. Only members
that have joined get them; a device that missed some states shows the net
change.

Each device can delete its messages after a period (Settings: 1 day to 3
months), counted from when they first reached one of the profile's devices
(`received_at`, kept by history transfer). It is local storage cleanup,
not a protocol feature: other devices and contacts keep their copies.

## History UI

Settings lists the profile's devices; "Sync messages" next to one asks it for
everything this device would keep (`since` from the cleanup period). The
device asked shows the request in the chat list's notice bar, and as a
notification, with Decline and Send. Sending counts the bytes first (history
parts plus the files it still holds), answers with them, then uploads with a
progress bar in the same place; the asking device shows the same counts while
waiting, then its download progress. The terminal client answers the same way
from its Settings page, and fetches each file again to put it on its relay,
since it keeps no files.

## Receipts, typing, presence

- Sending receipts is optional, and one receipt may cover many messages.
  Receipts never cause a notification.
- `typing` is sent at most every few seconds while the user types. A receiver
  shows it for a few seconds or until the sender's next `text`, and never
  stores it. Sending it is optional; a client that hides read receipts should
  not send it either.
- `presence`: a device sends `online: true` to every peer when it comes to
  the foreground and every 30 seconds while it stays there, and `online:
  false` when it leaves. A receiver shows the peer as online while the newest
  is `online` and less than 1 minute old, else as last seen at that time. Any
  other event from the peer moves that time forward to its `created_at`,
  whatever its kind or conversation. Sending presence is optional; a client
  that does not send it should not show others' either.

## Push

- A device pushed within the last 30 seconds is not pushed again.
- A device is open for 5 seconds after a read with its `device_id` ends.
- A device names itself in reads only while the user is at it: shown,
  focused, and used within the last 2 minutes. When the user leaves, it ends
  its read at once and reads on without `device`.
- A device that gets a push shows a notification: browsers require one per
  push. It MAY read its mailbox and show the new texts, decrypted on the
  device, without processing them (the app does that when it runs), leaving
  out those its own profile's receipts there mark as read; else it shows one
  without content.

## Relay rate limits

- A relay MAY rate-limit new mailboxes and packets per send token, an hour
  each (`SPEC.md` §2.1, §2.3). Both answer 429.
- A 429 is transient, like a 5xx: the request is kept where it is and sent
  again later, not dropped, and the client backs off as it does for an
  unreachable relay. Nothing is lost: a message waits in the outbox until
  the hour turns, and an invitation is still good when creation is retried.
- A 429 says nothing about the credentials. A send token that got 429 stays
  registered and works when the hour turns.

## Sharing and input

- How invitations and provisioning records are shared is out of scope
  (`SPEC.md` §0.5). QR, links, NFC, or copied files are optional encodings
  and MUST keep secrets out of HTTP paths and query strings.
- A client MAY lowercase a relay origin the user typed before checking it
  against `SPEC.md` §2.1.
- A client at a relay that mints invites (`SPEC.md` §2.1) MAY create a
  profile without asking for an invitation and take one from the relay: it
  tells such a relay by a `GET /v0/invites` answered 405, where another
  answers 404, and mints with the `POST` when the user joins the relay — not
  before, and not when an invitation is already in hand. Each `POST` mints
  and counts a new invite and MUST NOT be retried; when it is refused, the
  client asks for an invitation by hand instead.
- The inactivity period (`SPEC.md` §2.5) is shown as 1, 3, 6, or 12 months.

## Outside services

- **GIFs.** Showing a `gif` fetches it from GIPHY, which sees the viewer's IP
  address and when it looked; searching sends GIPHY what the user types.
  Because the receiver builds the address from the ID alone, a sender cannot
  make it fetch anything else.
- **Maps.** Showing a `location` loads map tiles from OpenStreetMap, which
  sees the viewer's IP address, when it looked, and roughly where the place
  is.
- **Transcription.** A client MAY turn voice messages into text through a
  speech-to-text server the user sets up. The client sends the audio there in
  plaintext, so it is only as private as that server. Nothing about it goes on
  the wire: a transcript stays on the device, and a recording turned into
  text is sent as an ordinary text body.
