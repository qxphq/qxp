# Events and receiving

qxp review prompt — one concern: **every packet read from the mailbox is
checked in the order §4 prescribes, applied at most once, recorded durably
before the cursor moves, and every §5.4 kind does exactly what the table
says — while losses the spec admits stay quiet and nothing else is lost.**

Read first: `SPEC.md` §4, §5.1, §5.4, §2.3 (read cursor), §7 "Silent loss"
and "Signatures are transferable", and the `direct_message`,
`message_changes`, `blob` vectors; `ARCHITECTURE.md` "Client-core boundary"
("process, then advance the cursor", "never lose a queued send"). Then
`crates/qxp-client-core/src/recv.rs` in full, `lib.rs` (`on_read`,
`read_request`, `peek_request`, `peek`, `on_response`, `pending`,
`take_effects`, `send_text`, `react`, `edit`, `delete`, `receipt`,
`typing`, `presence`, `send_change`, `send_content`, `submits`,
`event_to`), `net.rs` (`Op`, `Followup`, `Request`, `Outcome`), and how the
adapters persist (`web/src/engine.js`, `web/src/store.js`,
`crates/qxp-cli/src/main.rs`).

Verify with depth — one packet from read to effect:

- Step order: size bound, open (HPKE), verify signature, authorize sender
  for the conversation and kind, then apply. Check no effect, state change,
  or allocation proportional to the packet happens before the step that
  should guard it; `is_bootstrap` kinds take the narrower path the spec
  allows and no other kind can use it.
- At-most-once: duplicate suppression by `message_id` across replays,
  restarts and reads from two devices; an `edit`/`delete`/`reaction`/
  `receipt` that arrives before its target; a second `delete`. State the
  memory bound of the suppression set and what happens past it.
- Durability: after `on_read`, the adapter stores state and effects in one
  transaction before the next read uses the new cursor. Check every adapter
  does this (web `engine.js`/`store.js`, CLI SQLite), and that a crash
  between the read and the store re-reads rather than skips.
- Outbox: lanes per mailbox, head-of-line sends, status handling in
  `on_response` (`Outcome::from_status`) — which statuses retry, which drop,
  which surface to the user. A permanent error that retries forever blocks a
  lane (lasting loss for that peer); a transient one that drops loses a
  message.
- Kinds: for every §5.4 kind, the sender's recipient list ("sent to")
  and the receiver's authorization match the table. `typing` and
  `presence` are optional — check their absence or garbage changes nothing
  else. Edits and deletes only by the author; receipts only to the author
  and self.
- Unknown and malformed: an unknown kind, an unknown field, a body over its
  bound, a wrong conversation ID, a self-addressed event from a stranger.
  Each is dropped without stalling the cursor or the lane.
- Peek: `peek` (used by the push worker) must not change state and must
  agree with `on_read` on what it shows.
- Admitted loss: TTL expiry and lost packets are not detected (§5, "What
  qxp does not do"); a finding here is only a loss the spec does not admit.

For each finding give the packet (kind, sender, order), `file:line`, the
`SPEC.md` § and line, and the result: a message applied twice, a message
lost, a stalled lane or cursor, a forged event accepted.

Out of scope: the semantics of handshake, sync and group kinds beyond the
generic pipeline (see `peer-trust.md`, `device-sync.md`, `groups.md`), and
crypto primitives (see `keys-and-crypto.md`).
