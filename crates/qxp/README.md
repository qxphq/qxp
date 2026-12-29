# qxp

The qxp terminal client: a ratatui TUI with the web client's chat features
that make sense in a terminal, and the look of a native terminal app.
It runs `qxp-client-core` through the adapter in
`qxp-cli`'s library (SQLite storage, blocking HTTP), as one more device of
the user's profile.

**In scope:** restoring or creating a profile, chats with replies,
reactions, edits, deletes, forwards, files, contact cards, read receipts
and typing; contacts, contact requests, invitations, groups; pinned, muted
and archived chats (synced, `CLIENT-CONVENTIONS.md`); profile and photo,
presence, devices, and history to and from another device (§5.5);
backups (`qxp_client_core::backup`), export, keeping messages for a while;
transcribing voice messages; pictures drawn in the terminal; the mouse;
desktop notifications.

**Out of scope:** GIF search, recording voice, sharing places, push.

## Install and run

```sh
cargo build --release -p qxp && ./target/release/qxp   # --help: keys, config, setup (src/guide.txt)

nix build .#qxp && ./result/bin/qxp
nix profile add .#qxp        # then `qxp`
```

Home Manager: `programs.qxp-tui.enable = true` from this flake's
`homeManagerModules.qxp-tui` (`hm-module.nix`).

## Layout

| File | Responsibility |
|---|---|
| `src/main.rs` | entry: `--help` prints `guide.txt`, `--dir`, then the TUI |
| `src/guide.txt` | the help text: setup, keys, config, files |
| `src/config.rs` | `config.toml` (`QXP_TUI_CONFIG`), XDG folders, profile folder |
| `src/store.rs` | chat list, a chat's messages, unread, history merge, this device's settings (`prefs`), transcripts, cleanup, export |
| `src/stt.rs` | speech to text through the user's OpenAI-compatible server |
| `src/tui/mod.rs` | `App` and its types, the run loop, start and stop, `$EDITOR` |
| `src/tui/sync.rs` | `App::step`, the core's effects, network outcomes |
| `src/tui/sidebar.rs` | the sidebar, switching items, loading the open chat, marking read |
| `src/tui/prefs.rs` | this device's settings, deleting old messages |
| `src/tui/presence.rs` | online status and typing (§5.4) |
| `src/tui/notify.rs` | desktop notifications, grouped; rings the terminal bell too |
| `src/tui/transcribe.rs` | the transcription queue |
| `src/tui/text.rs` | one-line summaries, times, the clipboard (OSC 52) |
| `src/tui/net.rs` | HTTP off the UI thread: sends, the long-poll read, files, history, backups |
| `src/tui/pages.rs` | rows of the setup, People and Settings pages |
| `src/tui/actions/` | what keys do: `setup`, `rows`, `people`, `settings`, `files`, `chat`, `message` |
| `src/tui/keys/` | key dispatch (`mod`), popups, line editing, help and hints |
| `src/tui/mouse.rs` | clicks, wheel, drag-to-copy; `Hits` recorded by `draw` |
| `src/tui/images.rs` | pictures: protocol choice, decoded cache in memory |
| `src/tui/draw/` | rendering: `mod` (layout, sidebar, pages, status), `chat`, `popups`, `theme` |
| `src/tui/tests.rs` | screen tests: what is drawn, and what keys and the mouse do |
| `hm-module.nix` | Home Manager module: `programs.qxp-tui` |

## Dependencies

Each earns its place: `ratatui` and `ratatui-image` (drawing, pictures),
`image` (decoding pictures, the profile photo; `ratatui-image` needs it
anyway), `notify-rust` (desktop notifications over D-Bus),
`chrono` (local times; std has no time zones), `toml` and `serde` (the
config file), `serde_json` and `ureq` (used by `stt.rs`; they also come with
the core and the adapter). Folders come from the XDG variables, not a crate.

Only the UI thread touches the core and the database; network threads
hand back outcomes, which `App::step` applies.

## Tests

`cargo test -p qxp` runs the TUI's own behaviour (`src/tui/tests.rs`):
a profile in a temporary folder, drawn into an in-memory terminal, with
the screens, keys, composer and mouse checked on the text drawn. Helper
tests live beside their code: `stt.rs` (the server's replies), `tui/text.rs`
(the clipboard encoding), `tui/notify.rs`, `tui/presence.rs`, the key list
(`tui/keys/help.rs`) and line editing (`tui/keys/line.rs`), the colours and
the chat drawing (`tui/draw/`), and free file names (`tui/actions/files.rs`).
Rules of the core and the adapter are tested in their crates, not here.

## Manual testing

Run it against a local relay in a detached tmux, with a sandbox profile
and config, and capture the pane:

```sh
cargo build -p qxp-cli -p qxp-relay
S=$(mktemp -d)
cargo run -p qxp-relay -- serve --db $S/relay.db --listen 127.0.0.1:18080 &
export QXP_PLAIN_HTTP=1
./target/debug/qxp-cli --dir $S/alice create
./target/debug/qxp-cli --dir $S/alice provision \
  "$(cargo run -q -p qxp-relay -- provision --db $S/relay.db --origin https://127.0.0.1:18080)"
./target/debug/qxp-cli --dir $S/alice invite > $S/inv      # paste into "New profile"
printf 'notify = false\n' > $S/cfg.toml
tmux -L t new -d -s t -x 110 -y 26 "env QXP_PLAIN_HTTP=1 QXP_TUI_CONFIG=$S/cfg.toml ./target/debug/qxp --dir $S/bob"
tmux -L t capture-pane -p -t t
```

Check a normal (110×26) size after changes to the screen.
