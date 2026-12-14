# Device sync and recovery

qxp review prompt — one concern: **every device of a profile converges on
the same contacts, groups, settings and profile, and recovery from the
phrase restores what §1.2 promises — with no permanent divergence and no
extra machinery for transient differences.**

Read first: `AGENTS.md` "Design principle" (transient differences are fine);
`SPEC.md` "Where state lives", "What qxp does not do", §1.1–§1.2, §5.2, the
`device-sync` rows in §5.4, §7 "Clocks", and the `device_sync` vectors.
Then `crates/qxp-client-core/src/lib.rs` (`self_record`, `peer_record`,
`invite_record`, `group_record`, `all_records`, `sync`, `sync_now`,
`self_event`, `set_setting`, `settings`, `recover`, `create`),
`crates/qxp-client-core/src/recv.rs` (`on_sync`, `on_sync_request`),
`state.rs`, and `crates/qxp-client-core/tests/sim.rs`.

Verify with depth — model two and three devices:

- Record types: for each `SyncRecord` kind (self, peer, invite, group, and
  the removed and gone peer cases), what it carries, when it is sent, and
  the merge rule on receipt. Each rule must be a total order (newer-wins
  with a deterministic tie-break); a tie broken differently on two devices
  is permanent divergence and critical.
- Clocks: a device with a clock far ahead or behind (§7). Check it cannot
  win every future merge forever, or that the spec admits this and the code
  does no worse.
- Coverage: every piece of durable state that the user would expect on all
  devices is either in a record or derived; list anything that lives on one
  device only and is not documented as local (message history, local
  conversation settings, and message expiry are local by design).
- Bounds: the 256-record cap and the 4096-byte `settings` cap; check a
  profile with more peers and groups than fit splits into several events
  and the receiver applies each independently.
- Remove versus re-add: a peer removed on one device and re-added on
  another; a group left on one device and joined on another; a record for
  a peer the receiving device does not know yet. The end state must be the
  same on both devices once all events are read.
- Recovery (§1.2): `recover` from the phrase on a fresh device restores
  identity and mailbox; check `device-sync-request` gets a full answer
  when another device exists, and that with no other device the loss is
  exactly what §1.2 says (contacts gone, identity kept) — nothing more.
- New device: a device added while others are offline, then reading a long
  backlog; a device that misses a sync event because of TTL (§7 "Silent
  loss") — does the next change repair it, or is it stuck?
- No over-engineering: a mechanism that exists only to make devices agree
  sooner on something that would heal on its own is a finding against the
  code (see `simplicity.md` for the general audit).

For each finding give the device timeline (device, action, clock, event
read order), `file:line`, the `SPEC.md` § and line, and the end state on
each device.

Out of scope: peer handshake semantics (see `peer-trust.md`), group-state
rules (see `groups.md`), and the receive pipeline's generic steps (see
`events-and-receive.md`).
