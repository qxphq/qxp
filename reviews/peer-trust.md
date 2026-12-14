# Peer trust

qxp review prompt — one concern: **a profile becomes a trusted peer only
through the handshake or an accepted contact request, stays reachable across
profile and relay changes, and stops being trusted exactly when the user
says so.**

Read first: `SPEC.md` §3 (3.1 invitation and handshake, 3.2 profile update,
3.3 relay loss, 3.4 contact requests), §2.2 (send tokens), §6 (push), and §7
("Anyone can post a contact request", "Blocking is observable"). Then
`crates/qxp-client-core/src/lib.rs` (`create_invite`, `accept_invite`,
`send_request`, `accept_request`, `decline_request`, `remove_peer`,
`set_blocked`, `set_profile`, `profile_update_for`, `provision`,
`move_relay`, `switch_relay`, `announce`, `set_push`),
`crates/qxp-client-core/src/recv.rs` (`on_hello`, `on_accept`, `on_request`,
`retire_invites`, `on_profile_update`), `state.rs` (`Peer`, `Invite`,
`PendingRequest`), `crates/qxp-protocol/src/types.rs` (`PeerInvite`,
`PeerHello`, `PeerAccept`, `ProfileUpdate`), and the web screens that drive
them (`web/src/screens/people.js`, the request UI in `chats.js`/`chat.js`).

Verify with depth — walk each state of a peer:

- Handshake: invite → hello → accept, with both sides' state after each
  step. Check the invitation secret is checked (`PeerHello::matches`) before
  any state change, an invitation is single-use or retired as §3.1 says,
  a retried or duplicated hello/accept is idempotent, two profiles that
  invite each other at once end with one peer record each, and a lost
  accept is recovered by the retry the spec defines.
- Tokens: the send token registered for a new peer, its revocation on
  remove/block, invitation-token retirement, and what happens when
  registration fails (a peer that can never write to us is a lasting loss).
- Contact requests (§3.4): who can post, the 3-request inbox, release,
  accept (becomes a peer without a second round trip?), decline, a request
  from an existing or blocked peer, and that a request's contents are not
  trusted until accepted.
- Profile update (§3.2): newer-wins on name/bio/avatar, bounds, an update
  from a non-peer, and an update that changes the peer's destination
  (relay move) — the old destination must stop being used only once the new
  one is known.
- Relay loss and move (§3.3, `move_relay`): peers learn the new destination,
  tokens are re-registered, queued sends to the old relay are not lost or
  sent forever, and a peer that missed the announce is handled as §3.3
  says.
- Block and remove: what each changes locally, on the relay, and on other
  devices (sync record); unblock restores reachability; a removed peer's
  later packets are dropped, not shown; §7 observability holds and nothing
  more leaks.
- Lasting-loss scenarios: name every sequence (crash, retry, relay error,
  concurrent device action) that leaves a contact permanently one-way or
  gone. Transient states that the next update fixes are not findings.

For each finding give the sequence (who sends what, in which order, which
step fails), `file:line`, the `SPEC.md` § and line, and the lasting outcome
(a one-way peer, a lost contact, a stranger treated as a peer).

Out of scope: how peer records sync across one's own devices (see
`device-sync.md`), group membership (see `groups.md`), and the HTTP layer
(see `relay.md`).
