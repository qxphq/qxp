# qxp-tui

The qxp terminal client: a ratatui TUI with the web client's chat features
that make sense in a terminal, and the look of a native terminal app.
It runs `qxp-client-core` through the adapter in
`qxp-cli`'s library (SQLite storage, blocking HTTP), as one more device of
the user's profile.

**In scope:** restoring or creating a profile, chats with replies,
reactions, edits, deletes, forwards, files, contact cards, read receipts
and typing; contacts, contact requests, invitations, groups; pinned, muted
and archived chats (synced, §5.2); profile, relay move, presence, devices,
and history to and from another device (§5.5); pictures drawn in the
terminal; the mouse; desktop notifications.

**Out of scope:** GIF search, recording voice, sharing places, push,
export and backup.

```sh
cargo build -p qxp-tui
./target/debug/qxp-tui --help     # keys, config, setup (src/guide.txt)
```

## Layout

| File | Responsibility |
|---|---|
| `src/main.rs` | entry: `--help` prints `guide.txt`, `--dir`, then the TUI |
| `src/guide.txt` | the help text: setup, keys, config, files |
| `src/config.rs` | `config.toml` (`QXP_TUI_CONFIG`), profile folder |
| `src/store.rs` | chat list, a chat's messages, unread, history merge, this device's settings (`prefs`), transcripts, cleanup, export |
| `src/stt.rs` | speech to text through the user's OpenAI-compatible server |
| `src/tui/mod.rs` | `App`, the run loop, `step` and effects, refresh, notifications |
| `src/tui/net.rs` | HTTP off the UI thread: sends, the long-poll read, files, history |
| `src/tui/pages.rs` | rows of the setup, People and Settings pages |
| `src/tui/actions.rs` | what keys do: setup, rows, chats, messages, composer |
| `src/tui/keys.rs` | key dispatch, line editing, hint line and help |
| `src/tui/mouse.rs` | clicks, wheel, drag-to-copy; `Hits` recorded by `draw` |
| `src/tui/images.rs` | pictures: protocol choice, decoded cache in memory |
| `src/tui/tests.rs` | screen tests: what is drawn, and what keys and the mouse do |
| `hm-module.nix` | Home Manager module: `programs.qxp-tui` |
| `src/tui/draw/` | rendering: `mod` (layout, sidebar, pages, status), `chat`, `popups`, `theme` |

Only the UI thread touches the core and the database; network threads
hand back outcomes, which `App::step` applies.

## Tests

`cargo test -p qxp-tui` runs the TUI's own behaviour (`src/tui/tests.rs`):
a profile in a temporary folder, drawn into an in-memory terminal, with
the screens, keys, composer and mouse checked on the text drawn. Rules of
the core and the adapter are tested in their crates, not here.

## Manual testing

Run it against a local relay in a detached tmux, with a sandbox profile
and config, and capture the pane:

```sh
S=$(mktemp -d)
cargo run -p qxp-relay -- serve --db $S/relay.db --listen 127.0.0.1:18080 &
export QXP_PLAIN_HTTP=1
qxp --dir $S/alice create && qxp --dir $S/alice provision \
  "$(cargo run -q -p qxp-relay -- provision --db $S/relay.db --origin https://127.0.0.1:18080)"
qxp --dir $S/alice invite > $S/inv      # paste into "New profile"
printf 'notify = false\n' > $S/cfg.toml
tmux -L t new -d -s t -x 110 -y 26 "env QXP_PLAIN_HTTP=1 QXP_TUI_CONFIG=$S/cfg.toml ./target/debug/qxp-tui --dir $S/bob"
tmux -L t capture-pane -p -t t
```

Check a normal (110×26) and a narrow (< 84 columns: one pane at a time)
size after changes to the screen.
