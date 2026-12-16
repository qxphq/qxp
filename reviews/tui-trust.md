# Terminal client trust and secrets

qxp review prompt — one concern: **nothing a peer sends can act on the
user's terminal or files, and the TUI leaks no secret beyond what the user
chose to keep in plain state.**

Read first: `crates/qxp-tui/README.md`, `src/guide.txt` (files, config),
`src/config.rs`, `src/store.rs`, `src/stt.rs`, `src/tui/net.rs`,
`src/tui/text.rs` (`copy`), `src/tui/mod.rs` (`edit_in_editor`),
`src/tui/actions/files.rs`, `src/tui/notify.rs`, `src/tui/images.rs`,
`src/tui/draw/`. Accepted by the user, not findings: the recovery phrase
is kept in plain state, as `qxp-cli` keeps it; the profile folder's
permissions are the adapter's.

Verify with depth — read as a hostile peer:

- Terminal output: every string from a peer (names, bios, text, file names,
  group names, reactions, transcripts) reaches the screen only through
  ratatui spans, which drop control characters; find any `print!`, OSC
  sequence, or title set that carries peer text unfiltered.
- Files: a saved file's name comes from the sender — no path separators,
  no hidden or special names, never replaces an existing file; `o` opens
  with `xdg-open`: what a peer can make run that way, and whether the user
  is told the type first. Backups and restores: a crafted `.tar` (huge
  sizes, names, offsets) must fail cleanly, not exhaust memory or write
  outside the profile.
- Temp files and clipboard: `$EDITOR` drafts (new file, 0600, removed),
  OSC 52 copies (only on a user's key), notifications (does the server
  render markup in peer text?).
- Secrets: the transcription API key and server (sent only to that
  server, never logged or shown in full), the phrase popup (asks first),
  `.env`/`QXP_PHRASE` never read, nothing secret in status lines or
  `--help`.
- Network: transcription and picture fetches go only to the user's server
  and the file's relay; a picture or audio file's size bounds before
  download and decode (decompression bombs in `image`).

Per finding, also: what the peer sends, what happens on the user's
machine, and who can do it (any contact, a group member, a relay).

Out of scope: protocol crypto and peer trust (their briefs), and the
web client (see `trust-and-secrets.md`).
