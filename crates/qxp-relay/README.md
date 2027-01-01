# qxp-relay

The qxp relay server (`SPEC.md` §2): mailboxes, send tokens, the mailbox
log, blobs, request inboxes and push, over HTTP with SQLite storage.

**In scope:** the v0 relay API and status codes, provisioning invites,
long-poll reads, packet and blob expiry, inactivity (§2.5), request inboxes
(§3.4), Web Push wake-ups (§6), and CORS for web clients.

**Out of scope:** TLS (put a proxy in front; clients accept only `https://`
origins), rate limiting, and anything about profiles, contacts, or
plaintext, which the relay never sees.

`src/lib.rs` holds the schema (`SCHEMA`), the storage (`Relay`) and the
routes (`router`, each with its §); `src/push.rs` push (§6), its endpoints,
the VAPID header and the `push` table's rules; `src/main.rs` the commands
and the push sender.

## Install and run

```sh
cargo build --release -p qxp-relay
./target/release/qxp-relay serve --db relay.db --listen 127.0.0.1:8080

nix build .#qxp-relay
./result/bin/qxp-relay serve --db relay.db --listen 127.0.0.1:8080
nix profile add .#qxp-relay  # then `qxp-relay`
```

Any relay is yours to run; no instance is required or central.

```sh
QXP_PUSH_SUBJECT=https://relay.example qxp-relay serve --db relay.db --listen 127.0.0.1:8080
qxp-relay provision --db relay.db --origin https://relay.example
qxp-relay mailboxes --db relay.db
qxp-relay ban --db relay.db <mailbox-id>
```

`provision` prints a one-time provisioning record: the operator needs it only
for the first member, because every invitation a member makes also lets one
new person join. `mailboxes` lists who joined when and through whose
invitation; `ban` removes a mailbox for good (its blobs stay fetchable until
their own TTL, §2.4).

`scripts/deploy-relay.sh <host> <user>` installs or upgrades the relay and
the web app on an Ubuntu server, behind Caddy at `https://<host>`, and
hardens the host; the installed files are in `deploy/`. A third argument, a
relay id, adds a second relay on the same server: its own unit
`qxp-relay-<id>`, database `/var/lib/qxp-relay-<id>/`, port from 8081 up,
limits file `/etc/qxp-relay-<id>-limits.env` and Caddy site block in
`/etc/caddy/sites.d/`, sharing the binary, the `qxp-relay` user and the web
app. A fourth argument, `open-invites`, writes
`QXP_OPEN_INVITES=1` into its
`/etc/qxp-relay-<id>.env`, so its front page hands out invites. There is no
uninstall; remove the unit, `systemctl disable --now` it, and delete its
database directory, env files and site block.

`GET /v0/metrics` serves Prometheus text: `qxp_relay_requests_total` by
route template, method and status, and gauges for what the relay holds now
(mailboxes, packets, blob bytes, open reads, waits). It needs no capability
— it is for the operator, not the protocol, and `scripts/deploy-relay.sh`
puts a bearer token in front of it (`/etc/qxp-relay-metrics.env`); its
`/node-metrics` proxies node_exporter on the same host behind the same
token. `deploy/grafana-dashboard.json` plots them in Grafana, with a switch
between relays.

Push is on when `QXP_PUSH_SUBJECT` names a contact for push services
(`https://<host>` or `mailto:...`); the relay keeps its own signing key.

`QXP_MAX_TTL` sets the relay's `max_ttl` (§2.1): how long it keeps packets
added with a send token, and blobs, a number with `s`, `m`, `h` or `d`
(`1h`, `7d`), at most 365 days. Unset, it is 7 days. Contact requests keep
`REQUEST_TTL`, 7 days, whatever it is (§3.4). A device offline longer misses
packets without notice (§2.3), so keep it well above how long the group's
devices are usually away.

`QXP_MAX_BLOB` sets its `max_blob`: the largest blob it accepts, in bytes of
ciphertext, from 49168 (a group picture) to 67108864 (§0.2). Unset, it is
67108864. Clients read it when they create their mailbox and refuse to
upload a larger file.

`QXP_NEW_USERS_PER_HOUR` caps how many mailboxes the relay creates in an
hour (429 past it, §2.1), default 5; `QXP_MSGS_PER_MINUTE` caps how many
packets one send token adds in a minute (429 past it, §2.3), default 60. `0`
turns either off. The new-mailbox cap is counted from `members.joined_at`,
so it holds across a restart; the packet and mint counts live in memory
only, and a restart forgets them.

The deploy asks all four on the first run, writes them to
`/etc/qxp-relay-limits.env` and reuses them after. A relay deployed before
the rate limits have no such keys in its file and is not asked again: it
runs with the defaults, 5 and 120, until they are added there.

`QXP_OPEN_INVITES=1` (1 or 0) has the relay hand out invites to anyone: a
visitor asks at `POST /v0/invites` (§2.1), and the web client's welcome
screen offers one, as a QR to scan or to use right there.
`scripts/deploy-relay.sh` writes it for a relay deployed with `open-invites`,
and for no other. Each mint counts against `QXP_NEW_USERS_PER_HOUR` as a new
mailbox does: a mint is refused (429) once the hour's mints and new
mailboxes together reach the cap, and a mailbox creation once the hour's
mailboxes do. A deploy with `open-invites` sets it; that relay's front page
is where people join.

**Tests:** `cargo test -p qxp-relay` (`tests/relay.rs`, one test per area:
mailboxes, invites, send tokens, positions and expiry, contact requests,
bounds, long poll, CORS, push, blobs, inactivity, ban, rate limits, open
invites).
