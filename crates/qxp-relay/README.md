# qxp-relay

The qxp relay server (`SPEC.md` §2): mailboxes, send tokens, and the mailbox
log, and blobs, over HTTP with SQLite storage.

**In scope:** the v0 relay API and status codes, provisioning invites,
long-poll reads, packet and blob expiry, and CORS for web clients.

**Out of scope:** TLS (put a proxy in front; clients accept only `https://`
origins), push (§6), rate limiting, and anything about profiles, contacts,
or plaintext, which the relay never sees.

```sh
qxp-relay serve --db relay.db --listen 127.0.0.1:8080
qxp-relay provision --db relay.db --origin https://relay.example
qxp-relay mailboxes --db relay.db
qxp-relay ban --db relay.db <mailbox-id>
```

`provision` prints a one-time provisioning record: the operator needs it only
for the first member, because every invitation a member makes also lets one
new person join. `mailboxes` lists who joined when and through whose
invitation; `ban` removes a mailbox for good.

`scripts/deploy-relay.sh <host> <user>` installs or upgrades the relay and
the web app on an Ubuntu server, behind Caddy at `https://<host>`, and
hardens the host; the installed files are in `deploy/`.

**Tests:** `cargo test -p qxp-relay` covers status codes, idempotent retries,
positions and `last`, `ttl` clamping, size bounds, expiry, and CORS.
