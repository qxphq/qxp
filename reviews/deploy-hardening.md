# Deploy hardening

qxp review prompt — one concern: **a deploy is repeatable, changes only what
differs, never loses relay data, and leaves a host that exposes only what the
relay and the web app need.**

Read first: the header comments of `scripts/deploy-relay.sh` and
`deploy/install.sh`; `crates/qxp-relay/README.md`; `web/README.md` "Deploy".
Then every file in `deploy/` (`qxp-relay.service`, `caddy.conf`,
`caddy.sources`, `caddy.pref`, `caddy.asc`, `sshd.conf`, `sysctl.conf`,
`modprobe.conf`, `journald.conf`, `apt.conf`), `scripts/build-wasm.sh`, and
`crates/qxp-relay/src/main.rs` (flags, listen address, database path, and the
environment variables `QXP_MAX_TTL`, `QXP_MAX_BLOB`, `QXP_NEW_USERS_PER_HOUR`,
`QXP_MSGS_PER_MINUTE`, `QXP_OPEN_INVITES`, `QXP_PUSH_SUBJECT`).

Verify with depth — read as the attacker and as the operator:

- Idempotence: a second run with the same version changes nothing and
  restarts nothing; a new version replaces only what changed. Check every
  `put`/restart decision in `install.sh`, partial uploads, and a run
  interrupted midway (is the host left serving?).
- Data safety: the relay database is never overwritten, moved, or recreated;
  the previous binary is kept; a failed start after an upgrade is
  detectable and the rollback path is documented. Check what happens to
  blobs and the database on disk-full.
- Shell safety: `set -eu` everywhere, quoting of `<host>`/`<user>`, no
  `|| true` hiding a failed step, temp files created safely, `ssh`/`scp`
  options (host key checking not disabled).
- systemd: `qxp-relay.service` sandboxing (`DynamicUser` or a dedicated
  user, `ProtectSystem`, `ProtectHome`, `PrivateTmp`, `NoNewPrivileges`,
  `CapabilityBoundingSet`, `RestrictAddressFamilies`, `SystemCallFilter`,
  `ReadWritePaths` only for the database), restart policy, and that the
  relay listens on loopback only.
- Caddy: TLS, HSTS, the split between `/` (static app) and `/v0/` (relay),
  request body limits consistent with §0.2 and the 64 MiB blob bound,
  timeouts long enough for long-poll reads, security headers for the app
  (CSP is in `index.html` — check they do not conflict), caching headers
  that let a new app version reach users, and `version.txt`.
- Second relay on one server: `scripts/deploy-relay.sh <host> <user>
  <relay-id> [open-invites]`. Check the id validation (and that it reaches
  the unit name, database path, limits path and Caddy block without escaping
  them), the port probe (8081–8180, skipping ports a unit names or `ss`
  reports busy), the generated unit's every substituted line (name, db, env,
  limits, `StateDirectory`, listen address, `Description`), per-relay
  limits and env files, and that the shared binary restarts every relay unit
  while an unchanged binary restarts only the one that changed. Check the
  `sites.d/` requirement before anything is touched, that a rejected
  `caddy validate` restores the previous block, and that the main deploy's
  own Caddyfile is validated and replaced as safely. No uninstall: the
  documented manual removal must match what was installed.
- Limits and env files: a relay's limits are asked once, on its first
  deploy, and `install.sh` never overwrites `/etc/<name>-limits.env`; check
  the prompts accept exactly what the relay's parser accepts (`parse_ttl`,
  `parse_bytes`, `count_of`) and refuse the rest, that an older relay's file
  without the rate-limit keys keeps the defaults, and that `/etc/<name>.env`
  is the one file a deploy does rewrite (so a hand edit to it is lost).
- Open invites (§2.1): `open-invites` is written for a relay id and no
  other, and a re-deploy without it removes `QXP_OPEN_INVITES` from the env
  file. A relay deployed with it admits whoever reaches `POST /v0/invites`
  up to `QXP_NEW_USERS_PER_HOUR`; check that the printed operator hints,
  `crates/qxp-relay/README.md` and the README say so, and that the hourly cap
  is not off by default.
- Host: SSH (keys only, the one admin user, no root), firewall rules (only
  22, 80, 443), unattended upgrades, sysctl and modprobe choices, journald
  retention (no request bodies or capabilities in logs), and the apt pin to
  `caddy.asc`.
- Supply chain: the Caddy key and repository pin, the Rust build happening
  on the operator's machine, and what the upload trusts.

Per finding, also: how it is triggered (a re-run, a crash, a reboot, an
attacker on the network) and the failure (a lost database, a host that keeps
serving the old version, an exposed port, a secret in a log).

Out of scope: relay request handling (see `relay.md`) and the web app's own
security (see `trust-and-secrets.md`).
