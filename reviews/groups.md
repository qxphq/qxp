# Groups

qxp review prompt — one concern: **the owner alone decides a group's state,
every member converges on the latest state the owner published, and no
member is lost, kept, or added against the owner's decision.**

Read first: `SPEC.md` §5.3, the `group-state`/`group-join` rows of §5.4,
§0.2 (128 members), §7 "Groups trust the owner", and the `group` vectors;
`ARCHITECTURE.md` on group notices. Then `crates/qxp-protocol/src/types.rs`
(`Member`, `GroupState::validate`, `member`), `crates/qxp-client-core/src/
lib.rs` (`create_group`, `set_group_members`, `set_group_avatar`,
`owned_group`, `republish`, `member_list`, `publish`, `join_requests`,
`join_group`, `leave_group`, `others`, `my_member`, `member_card`),
`recv.rs` (`on_group_content` and the `group-state`/`group-join` paths),
`state.rs` (`Group`), and the group screens in `web/src/screens/people.js`
(`newGroup`, `members`) and `chat.js` (`info`).

Verify with depth — one group, all of its lifetimes:

- Authority: a `group-state` is accepted only when signed by the owner;
  check a member, an ex-member, or a stranger cannot publish one, and that
  the owner key is fixed at creation and cannot be changed by a state.
- Ordering: the rule that decides which state is newer, its tie-break, and
  a state that arrives late or twice. Two states published close together
  must leave every member on the same one.
- Membership changes: add, remove, leave, rejoin. Check "sent to: old and
  new members, including self", that a removed member stops receiving
  content (send tokens revoked, not just hidden), that a member who left
  cannot post into the group, and that a re-added member gets the state.
- Joins: `group-join` to the owner only, its checks, a join for a group the
  member was removed from, and an invitation that is never answered.
- Content authorization: group content from a non-member, an ex-member,
  or a member whose state the receiver has not seen yet. Messages in
  flight across a membership change — which are shown, which dropped —
  against what §5.3 says.
- Notices: `ARCHITECTURE.md` says notices are derived from state diffs,
  keyed by the state's `message_id`, stored once per device; check a
  device that misses states shows the net change, and that no notice is
  duplicated or lost on replay.
- Owner gone: the owner removes themselves, loses their relay, or leaves
  for good. The spec's outcome must hold and the members' clients must not
  get stuck retrying.
- Bounds: 128 members, the state's size bound with long names and avatars,
  and what the UI does when a change would exceed them.
- Device sync: group status in `device-sync` records — a group joined or
  left on one device ends the same on the others.

For each finding give the actors (owner, members, devices), the event
order, `file:line`, the `SPEC.md` § and line, and the lasting outcome (a
member who keeps reading after removal, a group split into two views, a
member who can never rejoin).

Out of scope: peer handshake (see `peer-trust.md`), generic receive steps
(see `events-and-receive.md`), and the trust the owner is given by design
(§7).
