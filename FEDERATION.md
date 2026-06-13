# QXP Federation — normative draft, deferred

**Status: designed, not in MVP.** v0 deployments are single-server: an
account talks only to accounts on its own server. This document is the
normative design for server-to-server federation so it can be added as a
protocol *addition* (v1), not a redesign. `SPEC.md` §5 lists the binding
invariants v0 must preserve; this file holds the deferred mechanics.

Moved out of `SPEC.md` when federation was cut from the MVP; kept normative
so the design stays reviewable and single-server assumptions don't silently
accrete.

## 1. Transport & auth

Single endpoint:

```
POST https://<server>/v1/s2s/deliver
```

Body: `{ "origin": "a.org", "ts": ..., "deliveries": [ ... ] }`. Each
delivery is one of exactly five shapes:

| `type` | Payload | Direction |
|--------|---------|-----------|
| `event` | envelope (SPEC §3.1) + `from` (sender account pubkey) | member's server → homing server as an unsequenced CAS submit; homing server → member servers with `seq`/`ts` |
| `welcome` | MLS Welcome + `to` (addresses) + `from` | adder's server → invitee's server |
| `keypackage_claim` | `user` (address), `count` | request/response pair |
| `user_read` | `user` (address), `what`: keys \| last-seen, `on_behalf_of` (account pubkey) | proxied SPEC §4.6 reads |
| `move` | `move` body (SPEC §3.5) | new server → homing servers |

`from` / `on_behalf_of` let the receiving server enforce roles (SPEC §3.3)
and consent by account key — it never takes the origin server's word for
*who* is acting, only verifies the origin transported it (sender
authenticity inside groups is MLS's job; `move` is self-signed).

Auth: detached Ed25519 signature by the origin's `server_key`
(SPEC §1.3) over `SHA-256(body) | ts`, sent as `QXP-Signature` header.
`ts` within ±300s. No mutual TLS, no certificate exchange protocols — one
signed POST.

Retries (durable deliveries): at-least-once with exponential backoff for
≥48h. Sequenced homing-server deliveries are deduped by
`(origin, group, seq)`. Unsequenced member-server submits use the SPEC
§2.1 CAS rules (`next_seq`/`epoch` for app events, target `epoch` for
commits); stale retries get `seq_conflict`/`epoch_conflict`, and the
origin waits for the sequenced fanout or rebuilds from its refreshed group
log. Ephemeral events: fire once, never retried, never queued.

## 2. Consent rule

A receiving server accepts a delivery iff one of:

1. it concerns a group a local user is already a member of;
2. it is a welcome/contact-initiation carrying a valid local invite token;
3. origin server is on the local allowlist (e.g. a friend family-server).

Everything else: `403 no_consent`, no queuing, no retry signal. This single
rule is the spam architecture.

## 3. Federated flows

**Message in a remote-homed group** — client talks only to its home server:

```
bob@b.org client ──► b.org ──deliver──► a.org (homing: assigns seq)
                                          │
                              ┌───deliver─┴─deliver───┐
                            b.org                  c.org ...
                              │                       │
                          bob's devices          carol's devices
```

Two hops, uniform: clients never contact foreign servers (except blob GETs
— blob URLs are absolute and capability-authenticated, so cross-server
fetch needs no extra mechanism).

**Adding a remote member**: claim KeyPackages via
`deliver{type: keypackage_claim}` → commit to homing server → welcome
delivered to invitee's server → invitee's devices join, sync from `seq` of
their welcome onward. (History before join is not available — by design.)

**Cross-server `move`**: after a server death, a member re-registers
elsewhere with the same account key and submits `move` to each surviving
group's homing server — see §3a below.

## 3a. Locator updates (`move`)

A member who changed servers announces the new address with a `move`
envelope (`kind: "move"`, reserved in SPEC §3.1), submitted per group from
the **new** server:

```json
{
  "group": "<id>",
  "kind": "move",
  "move": {
    "key": "<account pubkey>",
    "to": "alice@b.org",
    "ts": 1718000000000,
    "sig": "<account-key signature over 'qxp-move|'+group+'|'+to+'|'+ts>"
  }
}
```

- The homing server verifies `sig` against the member's account key,
  updates the roster routing entry, and sequences the event like any
  durable event — members' clients update their contact's locator.
- Consent is satisfied by membership-by-key: the sender's server is
  accepted because the key is in the roster, regardless of address.
- Certs, credentials, devices and history are unaffected — none of them
  embed the address (SPEC §1.2, §2).
- Any member may submit `move` for themselves — it is not a roster
  change requiring admin (SPEC §3.3 rule 1 covers commits only).
- Planned migration: send `move` while the old server is still up. Sudden
  death: the flow recovers every contact sharing at least one group homed
  on a surviving server; contacts with no surviving shared channel need a
  fresh invite (SPEC §4.9). The account key makes re-verification
  unnecessary either way.

## 4. Server-state additions

Federation adds to the SPEC §6 table: `s2s dedup` and `outbound retry
queue` bookkeeping, plus per-member origin-server tracking in `groups`
(the `server` field, reserved in v0).

## 4a. Future work: group adoption (homing failover)

Outage = paused (origin servers queue ≥48h); permanent homing death = any
admin clones the group (v0 answer, DECISIONS D11). Beyond that: "adoption"
— re-homing a group under its original group_id on a surviving member's
server. Feasible because homing state (roster, epoch high-water, next seq)
is fully reconstructible from any member device; the homing server holds
nothing original. Unsolved: split-brain (old server resurrects; two admins
adopt concurrently) — needs a signed handoff or a deterministic winner
rule. Only meaningful with federation (single-server: no surviving server
to adopt from); revisit when activating this document.

## 4b. Watch: IETF MIMI

MIMI ("More Instant Messaging Interoperability") is standardizing
provider-to-provider IM interop over MLS + HTTPS — the same shape as this
document. Before activating federation, diff against MIMI's then-current
drafts and adopt vocabulary/framing where it's free; if MIMI shipped
meanwhile, evaluate full alignment (potential bridge to mainstream
networks).

## 5. Activation checklist (v0 → federated v1)

- [ ] `server_key` in `.well-known/qxp` becomes load-bearing (reserved in v0).
- [ ] `/v1/s2s/deliver` endpoint + signature verification.
- [ ] Outbound retry queue + dedup tables.
- [ ] Consent rule on inbound deliveries.
- [ ] KeyPackage claim + user_read proxying.
- [ ] Conformance suite: two-server CI topology, retry/dedup/CAS property
      tests, including origin-server receipt of its own homed fanout.
- [ ] Registration: reject addresses whose domain doesn't resolve to this
      server (v0 may ignore the domain part).
- [ ] Extract push into a vendor-run gateway with a spec'd API: foreign
      servers must trigger pushes without ever holding the app vendor's
      APNs/FCM keys (v0 embeds push in qxp-server because operator =
      vendor).
