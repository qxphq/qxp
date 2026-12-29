# qxp-cli

The `qxp-cli` command line client, for people and for AI agents: a thin
adapter that runs `qxp-client-core` with SQLite storage and a blocking HTTP
client. It is also the model for other adapters and the quickest way to try
a relay by hand. Its library (`src/lib.rs`: storage, sync, files) is
shared with `qxp`; the binary (`src/main.rs`) adds the commands.

**In scope:** one-shot commands for every core action a chat needs
(profiles, contacts and requests, messages with replies, reactions, edits
and deletes, files, groups, blocking), waiting for new messages
(`unread --wait`), read receipts and typing, and compact output: one line
per item, short IDs, newlines escaped.

**Out of scope:** what only people looking at a screen need: presence,
GIF search, places, group pictures, mute, pin, archive, push and
notifications.

```sh
qxp-cli create
qxp-cli provision <record>
qxp-cli unread --wait 60
qxp-cli send bob "hello" --reply Ab3dE5fG
```

The profile is `--dir DIR`, else `$QXP_DIR`, else `$XDG_DATA_HOME/qxp-cli`
(`~/.local/share/qxp-cli`). One command runs per profile at a time; another
waits its turn, up to 120 s, then fails.
`qxp-cli --help` lists the commands; `qxp-cli skill` prints a `SKILL.md` for
agents (save it as `~/.claude/skills/qxp/SKILL.md`, or wherever an agent
loads skills from). `QXP_PLAIN_HTTP=1` sends `https://` origins over plain
http, for a local relay.

## Install and run

```sh
cargo build --release -p qxp-cli && ./target/release/qxp-cli --help
nix build .#qxp-cli && ./result/bin/qxp-cli --help
nix profile add .#qxp-cli       # then `qxp-cli`
```

**Tests:** `cargo test -p qxp-cli` runs two profiles with two devices each
against a real relay: handshake, direct messages, recovery, a group, a
file, unread and waiting, a reply, reaction, edit, delete, and a block.
