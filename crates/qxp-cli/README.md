# qxp-cli

A reference client for the terminal: a thin adapter that runs
`qxp-client-core` with SQLite storage and a blocking HTTP client.

**In scope:** one-shot commands for every core action (create, recover,
provision, invite, accept, send, files, groups, block, remove), listing stored messages
as they arrived (reactions, edits and deletes are not applied),
and a sync that sends and reads until nothing changes. It is the model for
other adapters and the quickest way to try a relay by hand.

**Out of scope:** a live interface, notifications, and anything the core
does not do.

```sh
qxp --dir alice create
qxp --dir alice provision <record>
qxp --dir alice send bob "hello"
```

`QXP_PLAIN_HTTP=1` sends `https://` origins over plain http, for a local
relay. Run `qxp` without arguments for all commands.

**Tests:** `cargo test -p qxp-cli` runs two profiles with two devices each
against a real relay: handshake, direct messages, recovery, a group, and a
block.
