# Relay

qxp review prompt — one concern: **the relay stores and serves exactly what
the capabilities allow, loses nothing it acknowledged before its TTL, and
cannot be made to misbehave by any request a stranger can send.**

Read first: `SPEC.md` §2 (all of it), §3.4, §6, and §7 ("What a relay sees",
"Capabilities are bearer secrets", "Blocking is observable", "Deletion is
observable", "Inactivity loses everything", "Silent loss", "Blobs"). Then
`crates/qxp-relay/src/lib.rs` in full, `crates/qxp-relay/src/main.rs`
(`serve`, `provision`, the purge loop, `push_worker`), and
`crates/qxp-relay/tests/relay.rs`. Project rule: no rate limits or quotas
beyond the relay's own two (new mailboxes an hour, packets an hour per send
token, §2.1, §2.3); abuse is handled by removing people, not by machinery.

Verify with depth — one handler at a time, from request to row:

- Authorization: for each route in `router`, which capability it needs,
  how `auth` parses it, how it is matched (`cap_hash`, constant time), and
  what a missing, malformed, revoked or wrong-mailbox capability returns.
  Check every owner-only handler (`add_invite`, `register`, `revoke`,
  `set_push`, `set_expiry`, `get_expiry`, `read`, `put_blob`,
  `release_request`) cannot be reached with a send token, and `get_blob`
  needs nothing but the ID by design.
- The log (§2.3): `submit` is idempotent as specified; sequence numbers are
  monotonic per mailbox and never reused after a purge; `read` with `after`
  returns exactly the items after the cursor, within the 256-item and 1 MiB
  bounds, and a reader that sends a stale cursor sees no gap and no
  duplicate beyond what the spec allows.
- Long poll: `read_wait`, the `Reading`/`ReadGuard` bookkeeping, wake-up on
  submit, timeout, and a client that disconnects mid-wait. Check two
  readers of one mailbox and a guard that leaks on an error path.
- Request inbox (§3.4): the 7-request cap, what an eighth does, release, and
  that a blocked sender sees exactly what §7 says.
- Blobs (§2.4): `put_blob` size limit (`DefaultBodyLimit`), ID binds content,
  overwrite and re-upload behavior, expiry with its packet, `get_blob` for
  a missing or expired ID.
- Lifetimes: `purge_expired` (packets, blobs, inactive mailboxes),
  `set_expiry` bounds, 410 for a deleted mailbox, `ban`, and that nothing a
  client was told is stored disappears earlier than the spec says.
- Persistence: SQLite schema, transactions around multi-row changes, a
  crash between two writes, WAL/fsync settings, and migrations of an existing
  database (deploys never touch the database).
- Push (§6): `set_push` endpoint validation (`is_push_endpoint` — SSRF to
  internal hosts), `vapid_header`, the worker's error handling, `drop_push`
  on a dead endpoint, and that a push carries no content.
- Robustness without rate limits: a request a stranger can send that costs
  the relay unbounded memory, disk, CPU, or a held connection per request
  (not per volume — volume is out of scope by rule). Panics reachable from
  input, and `unwrap` on request data.
- Hot paths: per-request queries and indexes for `submit`, `read`,
  `read_wait`; a full-table scan on a path every client hits.

Per finding, also: the route, the request (capability, body, ordering), and
the result: data served to the wrong party, an acknowledged packet lost, a
stuck reader, a crash.

Out of scope: encoding and status-code tables as such (see
`encoding-and-vectors.md`), the host and TLS in front of the relay (see
`deploy-hardening.md`), and client handling of relay responses (see
`events-and-receive.md`).
