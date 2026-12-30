# Relay

qxp review prompt — one concern: **the relay stores and serves exactly what
the capabilities allow, loses nothing it acknowledged before its TTL, and
cannot be made to misbehave by any request a stranger can send.**

Read first: `SPEC.md` §2 (all of it), §3.4, §6, and §7 ("What a relay sees",
"Capabilities are bearer secrets", "Blocking is observable", "Deletion is
observable", "Inactivity loses everything", "Silent loss", "Blobs"). Then
`crates/qxp-relay/src/lib.rs` in full, `crates/qxp-relay/src/main.rs`
(`serve`, `provision`, the operator commands `ban` and `mailboxes`, the
environment parsing `limits_from`, `throttle_from`, `flag_from`, the purge
loop, `push_worker`), and `crates/qxp-relay/tests/relay.rs`. Project rule: no
rate limits or quotas beyond the relay's own two (new mailboxes an hour, and
mints on a relay with open invites, §2.1; packets an hour per send token,
§2.3); abuse is handled by removing people, not by machinery.

Verify with depth — one handler at a time, from request to row:

- Authorization: for each route in `router`, which capability it needs,
  how `auth` parses it, how it is matched (only `cap_hash` is stored, so a
  lookup by hash discloses nothing), and what a missing, malformed, revoked
  or wrong-mailbox capability returns. Check every owner-only handler
  (`add_member_invite`, `register`, `revoke`, `set_push`, `set_expiry`,
  `expiry`, `read`, `put_blob`, `release_request`) cannot be reached with a
  send token, and that `get_blob`, `push_key` and `submit_request` need
  nothing by design, and `POST /v0/invites` only exists with open invites
  (§2.1).
- Limits on the wire (§2.1): the `limits` a relay advertises are the ones it
  enforces — `max_packet` at least 66560 and small enough that one item fits
  a read response, `max_blob` in 49168..=67108864, `max_ttl` positive and at
  most 365 days — and `max_ttl` bounds both packets added with a send token
  and blobs, while contact requests keep `REQUEST_TTL`. Environment parsing
  (`parse_ttl`, `parse_bytes`, `throttle_from`, `flag_from`, the asserts in
  `Relay::open`) fails closed: an unreadable value stops the relay instead
  of widening a limit, and no request can panic it.
- Rate limits (§2.1, §2.3): the operator's two caps, 429 past either, `0`
  turns one off. The new-mailbox cap is counted from `members.joined_at` and
  holds across a restart; the packet counts are in memory, keyed by send
  token hash, pruned by `purge_expired`. A stranger's token is refused before
  it is counted, a refused creation uses up no invite, a retry of a consumed
  invite is never 429, and a 429 says nothing about the capability. Check the
  `sent` map's growth against the send tokens a relay holds.
- Open invites (§2.1): `POST /v0/invites` exists only with
  `QXP_OPEN_INVITES=1` (404 otherwise; a GET answers 405 where the relay
  mints, which is how a client probes it), takes no capability, and returns
  a fresh random capability from the system CSPRNG on every call (not
  idempotent: a retry is a new invite). A mint and a mailbox creation share
  the hour's new-mailbox cap, so mints cannot exceed it; the operator's
  listing tells a minted invite from a provisioned one. With open invites
  and the cap off the path writes a `caps` row per request with no
  authentication — an unbounded write a stranger can trigger; check the
  relay refuses that combination or the operator is told.
- The log (§2.3): `submit` may store a retried packet twice, as the spec
  allows; sequence numbers are monotonic per mailbox and never reused after
  a purge; `read` with `after`
  returns exactly the items after the cursor, within the 256-item and 1 MiB
  bounds, and a reader that sends a stale cursor sees no gap and no
  duplicate beyond what the spec allows.
- Long poll: `read_wait`, the `Reading`/`ReadGuard` bookkeeping, wake-up on
  submit, timeout, and a client that disconnects mid-wait. Check two
  readers of one mailbox and a guard that leaks on an error path.
- Request inbox (§3.4): the 7-request cap, what an eighth does, release, and
  that a blocked sender sees exactly what §7 says.
- Blobs (§2.4): `put_blob` checks the capability before reading the body,
  then bounds the body at `max_blob` (`to_bytes` after `owner_only`) and the
  store path re-checks `max_blob`; `DefaultBodyLimit` covers the routes that
  buffer a body into `Bytes`; ID binds content, overwrite and re-upload
  behavior, expiry with its packet, `get_blob` for a missing or expired ID.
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
  input, and `unwrap` on request data. Blocking calls on the async runtime
  (file I/O in a handler).
- Hot paths: per-request queries and indexes for `submit`, `read`,
  `read_wait`; a full-table scan on a path every client hits.

Per finding, also: the route, the request (capability, body, ordering), and
the result: data served to the wrong party, an acknowledged packet lost, a
stuck reader, a crash.

Out of scope: encoding and status-code tables as such (see
`encoding-and-vectors.md`), the host and TLS in front of the relay (see
`deploy-hardening.md`), and client handling of relay responses (see
`events-and-receive.md`).
