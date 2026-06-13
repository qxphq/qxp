# QXP Protocol — Decision Log

Settled debates with their rationale, so the spec can stay rationale-free
("clean and crispy") without the reasoning being lost. One entry per
decision; newest last. Reopening a decision = new entry, never edit history.

## D1. Leave chatmail (2026-06)

Chatmail's blind relay made server-assisted features impossible: typing
indicators needed an iroh side channel, muted-chat push filtering needed
client-side NSE heuristics, group membership rode inside messages (desync).
Running a server anyway while getting no server features was the worst of
both worlds. The privacy-by-blindness property was real but paid for daily
in UX.

## D2. Reject XMPP pivot (2026-06)

Full evaluation done (catalog migrated, implementation notes written,
then deleted once QXP became the source of truth). Killer: OMEMO. No
maintainable Rust implementation — `libsignal` is AGPL and not consumable
as a crate, `libomemo-c` is GPLv3 (App Store conflict), community ports
unmaintained. Pragmatic alternative (vodozemac under an OMEMO-shaped
envelope) would break e2ee interop with the XMPP ecosystem — and a
closed-ecosystem XMPP has no reason to be XMPP. Plus: XML, XEP
negotiation sprawl, version fragmentation (legacy vs omemo:2).

## D3. Reject chain backend (2026-06)

MegaETH-as-relay prototype existed (`chain/README.md`). Leak analysis
killed it: receipt-triggered pruning = deterministic social-graph oracle;
calldata/event history is permanent (no deletion, harvest-now-decrypt-later
⇒ forward secrecy mandatory, ciphertext eternal anyway); sender + timing +
size public to the world, not just to one server; gas funding trail links
identity; fixes (global padded log, ephemeral senders, cover traffic,
paymaster) converge on running mixnet infrastructure plus a trusted
paymaster — complexity without the privacy payoff.

## D4. Own protocol over MLS (2026-06)

Requirements: open, small circles, e2ee, typing/last-seen/media, dead
simple, Rust, dumb clients. MLS (RFC 9420): IETF standard, group-native
(1:1 = group of 2, multi-device = leaves), FS + PCS built in, OpenMLS is
mature Rust under MIT/Apache — the OMEMO problem from D2 evaporates.
Server provides exactly the Delivery Service role MLS assumes (sequencing,
one commit per epoch). IETF MIMI validates the shape (HTTPS + MLS
federation); track its vocabulary.

## D5. JSON wire format, not CBOR (2026-06)

Media bypasses JSON entirely (raw blobs), so the base64 tax falls only on
the sub-MTU control plane (~100–300 B/message — no packet-count change, no
user-visible cost). JSON: stdlib everywhere incl. browsers, `curl | jq`
debugging, readable conformance fixtures, no multiple-valid-encodings
ambiguity. Versioning (§7) makes a later flip to CBOR a clean break if
measurement ever justifies it; the reverse migration never happens.
Rationale deliberately kept out of SPEC.md.

## D6. DNS-anchored addresses, key-anchored identity (2026-06)

Challenge: "why not pubkey identity with interchangeable relays?"
Resolution: split the concepts. Account key = identity (verification,
membership, continuity); `user@domain` = mutable locator. Pure-pubkey
locators just relocate discovery (DHT: NAT/battery/sybil + mailbox nodes
are servers again; relay-hints-in-links: migration choreography with
unreachability failure modes). DNS is the deployed zero-build resolver;
names are dictatable to grandma; domains give consent/spam an
accountability anchor. Relay-death recovery via `move` (§3.5):
rosters keyed by account key, member-signed locator updates. Device certs
and MLS credentials carry no address so they survive moves.

## D7. Web clients as linked devices, not phone-proxies (2026-06)

Old-WhatsApp proxy model rejected: new relay channel, double-hop,
phone-must-be-online. Modern model adopted and it improved §1.2 for all
devices: linking = new device shows QR, existing device signs the cert —
account key never moves; linked devices can't link further devices;
short-TTL device class for throwaway sessions. Web client itself is open
question #7 (wasm + IndexedDB is the real cost), not committed scope.
Honest note: this bought security/UX, not implementation simplicity.

## D8. Federation deferred from MVP (2026-06)

User call: "definitely won't be part of mvp". v0 single-server; §5 keeps
four binding invariants (user@domain form, key-keyed identity + move,
well-known + reserved server_key, no single-server shortcuts in
envelopes/group_ids/blob URLs) so federation lands as an addition.
Full s2s design preserved in FEDERATION.md (normative draft + activation
checklist); conformance suite guards the invariants early. Known risk
accepted: deferred federation tends to become never-federation — the
in-repo draft is the mitigation.

## D9. Mutes: account-level, lazy server-side expiry (2026-06)

Client-side expiry (re-PUT at wake) breaks on iOS: nothing wakes the app
at timer end — push would, but push is what's muted. So: `until` stored
server-side, evaluated lazily at push-decision time (no cron, no race),
expired entries GC'd on next PUT. Account-level not per-device — muting a
chat means the chat, everywhere (universal messenger mental model).
Metadata cost (server sees durations) accepted, same category as the
NOTIF-018 trade.

## D10. SQLite on both sides (2026-06)

Server: state is small but relational — seq assignment + N-device fanout
must be one ACID transaction; mailbox reads are indexed range queries;
retention/eviction are predicate scans; blob *bytes* stay on the
filesystem (only metadata rows in DB). Alternatives lose: Postgres breaks
single-binary ops, KV stores mean hand-rolling transactions/indexes, flat
files re-create chatmaild's filedict races. Core: the device is the system
of record (server deletes on delivery) — and MLS decryption advances the
ratchet, so MLS-state and plaintext writes must commit atomically or a
crash loses the message unrecoverably; plus FTS5 = search for free;
SQLCipher = DEV-009. Every major messenger client made the same choice.

## D11. Group death = clone, not replication (2026-06)

Homing-server outage pauses a group (senders' servers queue ≥48h);
permanent death kills the group object but nothing of value: history,
membership, MLS state, verified keys all live on member devices. v0
recovery = admin clones (GROUP-004). Matrix-style replicated room state
(the alternative) is the complexity tar pit explicitly refused. v1 path:
"adoption" — homing state is reconstructible from any member device —
deferred for split-brain reasons (OQ#1).

## D12. Keep KeyPackages over join-handshakes (2026-06)

Challenged twice: (a) "invite + join-when-online" (external commits) —
rejected: kills 1:1 cold start (first message to offline peer lost or
needs outbox-replay machinery), adds per-commit GroupInfo upload forever,
join-token mechanism, and rides MLS's least-exercised path; (b) "simple
knock handshake, B responds with keys when online" — sound (≈ SimpleX)
but every add becomes a 3-leg rendezvous (A knock → B keys → A commit),
group assembly takes wall-clock days at family scale, and B's
auto-response artifact is a KeyPackage generated on demand anyway.
KeyPackage pool = the same handshake precomputed, 3 legs → 1. Cost: one
server table + publish/claim endpoints + replenish loop. Exhaustion
policy deliberately skipped in MVP: empty pool = add fails with clear
error, retry later.

## D13. Push embedded in server, no gateway binary (2026-06)

Separate push gateways exist so foreign servers can trigger pushes
without holding the app vendor's APNs/FCM keys — a federation problem.
Single-server MVP: operator = vendor, so qxp-server delivers to APNs/FCM
directly (credentials in config; absent = no push, sync unaffected).
Client-visible protocol unchanged. Gateway extraction is on the
FEDERATION.md activation checklist; push module kept behind a trait so
extraction stays mechanical. Closed open question "push gateway
operation" alongside "group homing failover" (→ FEDERATION.md §4a).

## D14. Zero-admin groups made unrepresentable (2026-06)

Orphaned-group problem (sole admin loses all devices → membership frozen
forever). Rejected: 30-day server-permitted admin claim (clients can't
verify "admin-less", would have to trust the server — takeover hole) and
admin-liveness signatures (subsystem for a corner case). Adopted, ~3
sentences in §3.3/§4.3: (a) a remove targeting a deviceless member may be
issued by any member (eviction cleanup no longer admin-gated); (b) a
commit that would leave zero admins deterministically promotes the
longest-standing member (earliest join seq) — pure function of group
state, server and clients verify independently, successor not choosable
by the issuer. Accepted residue: malicious server + colluder can remove a
member by faking devicelessness — loud and auditable, and a malicious
server can already censor that member silently.

## D15. No posting policies, no channels (2026-06)

User's "moderated groups" request meant membership control (admin
adds/bans), which roles deliver. The `policy: admins` posting restriction
(read-only channels) was extrapolated from the chatmail-era catalog and
is an org/community feature, not friends-and-family. It also created the
member-reactions-in-channels problem (server can't distinguish a react
from a text inside MLS ciphertext — fixing it needed a cleartext `class`
hint = protocol-wide metadata leak). Deleted: policy field, §3.3 rule 3,
server post-rejection path, GROUP-003/011/011.2 + COMPOSE-016 (retired).
All members of all groups post and react equally; roles govern membership
only. Re-add later, if ever, = one field via this log.

## D16. Single profile per install (2026-06)

qxp is one account per install — no multi-account switcher. The chatmail
client inherited multi-account (account rail, add/switch, per-account
badges/reorder/mute, restore-last-used, private profile tag); friends-and-
family don't juggle profiles, and the switcher is a large slice of client
state (account list, selection, per-account prefs, cross-account jump,
per-account id-wiping) for a power-user need qxp doesn't target. Core
refuses a second account (`single_account_id` guard); `account_id` stays
as stable RPC plumbing (always `1`) rather than churn ~40 methods across
three clients to remove a now-constant param. Retired ACCT-001, ACCT-002
(+.1–.7), ACCT-003, ACCT-004 (+.1), ACCT-006, ACCT-007, ACCT-008 (15 IDs).
Linked devices stay — multiple devices on one account is not multiple
profiles. Re-add multi-account later = unguard core + restore the rail.

## D17. CAS sequencer; sync is durable truth (2026-06)

Lost submit responses create ambiguity: server may have appended the event
while the client only saw a timeout. Considered stable operation IDs plus
a server dedup cache. Rejected for v0: more server state, and not needed
if the homing server is treated as a compare-and-swap sequencer and the
sync stream is the only authoritative state source. Adopted: app events
must carry `next_seq` and current MLS `epoch`; commits carry target
MLS `epoch`; stale submissions get `seq_conflict`/`epoch_conflict`; the
submitting device receives its own accepted event over `/sync`; clients
apply durable state only from `/sync`. On conflict or lost POST response,
clients sync, discard/rebuild stale attempts, and retry only if the user
intent still applies. Accepted trade: simultaneous normal messages can
conflict and cost another round trip. For qxp's small-circle target this
is simpler than operation-id dedup tables.
