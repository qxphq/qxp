# Media and blobs

qxp review prompt — one concern: **every file, picture, voice message, GIF
and location a user sends arrives intact or fails visibly, within the
bounds, without exhausting the device, and keeps working after reloads.**

Read first: `SPEC.md` §2.4, the `text` body in §5.4, §0.2 bounds (blob
64 MiB, `type`/`name` 256 bytes), §7 "Blobs"; `CLIENT-CONVENTIONS.md`
("Wire: extra keys in a `text` body", "Pictures", "Outside services") and
its `thumb` 16 KiB bound; `ARCHITECTURE.md` (blobs stay out of core state). Then `crates/qxp-protocol/src/blob.rs`, `crates/qxp-client-core/
src/lib.rs` (`blob_upload`, `send_text` with a file), `crates/qxp-client-core/
src/net.rs` (`blob_url`), `web/src/engine.js` (`bounds().file`, `sendFile`,
`forwardFile`, `#sendRef`, `fetchMissingFiles`, `fileUrl`, `fileError`,
`loadFile`, `#keepFile`, `#showFile`, `releaseMedia`, `safeType`, the GIF
methods), `web/src/store.js` (files, GIFs, `fileKind`, `gifsToDrop`),
`web/src/giphy.js`, `web/src/screens/chat.js` (`thumbnail`, `describe`,
`shape`/`reshape`, `wave`, `voicePlayer`, `viewer`, `mapView`, `osmUrl`,
the recorder and picker), `web/vendor/libheif/`, and the CLI's file send
(`guess_type`).

Verify with depth — one file through every state:

- Send path: pick or record → `describe` (type, size, dimensions, duration,
  thumb within 16 KiB) → seal → upload → send `text` with `file`. Check the
  order: a message is never sent for a blob that failed to upload; a failed
  upload is visible and retryable; a reload mid-upload does not leave a
  message pointing at nothing.
- Bounds: files at, just under and just over `bounds().file` (also `MAX_GIF`); a thumb or name
  over its bound; the error the user sees in each case. Check memory peaks
  for a 64 MiB file (read, seal, upload copies).
- Receive path: `fetchMissingFiles`, download, `blob::open` (size and ID
  check), store, show. Check a blob that is expired (410/404), tampered,
  truncated or of a different size than declared; each becomes a visible,
  final state, not a spinner forever or a retry loop.
- Types: `safeType` and the declared `type` decide how the file is shown;
  check HEIC (sent as JPEG, decoded via `vendor/libheif` only when needed),
  unknown types offered as downloads, SVG and HTML never rendered inline,
  and audio and video formats each platform can play (iOS Safari voice
  recordings versus Android/Chrome codecs: can every sender's voice message
  be played on every receiver?).
- Voice: recording (permissions, wake lock while recording, interruption by
  a call or tab switch), `duration`, `voice: true`, waveform `wave`, speed
  control, playback across chat switches, and read state for voice.
- Pictures: orientation (EXIF), dimensions for layout (`shape`), the
  viewer (`viewer`: zoom, swipe, close, save/share), and forwarded pictures
  reusing the blob (`forwardFile`) while it still exists.
- GIFs: GIPHY search (`CLIENT-CONVENTIONS.md` "Outside services"), `gif`
  body, cache cap and eviction, a GIF
  that GIPHY removed, offline display from cache, `gifFailed` path.
- Location: the body fields, `mapView`/`osmUrl` (what is sent to OSM and
  when), and a location with no network.
- Retention: files deleted with their messages by `prune`, object URLs
  revoked (`releaseMedia`), and storage that cannot grow without bound.

Per finding, also: the media type, the sequence, and the outcome: a lost or
corrupt file, a message that points at nothing, an unplayable voice message,
a frozen tab, storage that only grows.

Out of scope: blob crypto (see `keys-and-crypto.md`), relay blob storage
(see `relay.md`), and general storage durability (see
`web-storage-and-offline.md`).
