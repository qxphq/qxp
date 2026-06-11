# Plan: qxp-server — reference QXP server

**Goal:** the reference implementation of `../SPEC.md` §4-§6: one Rust
binary, axum + SQLite + blobdir, runs a family server on a $5 VPS.
Replaces `relay/` (chatmail) and `ios/notifier/` in the QXP world.

## Shape

```
server/
  qxp-server/        # the binary: c2s API, s2s federation, retention jobs
  qxp-push-gateway/  # APNs/FCM gateway (separate small binary, §9.2)
```

- State exactly as SPEC §6 tables; SQLite; blobs on disk.
- No MLS, no plaintext, no content parsing — envelopes in, envelopes out.
- Config: one TOML (domain, TLS via reverse proxy or rustls, invite policy,
  retention knobs with spec defaults).

## Milestones (slaved to core-library.md phases)

| | Delivers | Unblocks core phase |
|--|----------|--------------------|
| **S0** | register/login, `.well-known`, group create, event submit with seq, `/v1/sync` cursor socket | Phase 0 |
| **S1** | device certs validation + device endpoints (add/list/revoke, TTL), invites (issue/redeem/revoke), `DELETE /v1/account`, KeyPackages | Phases 1-2 |
| **S2** | roster deltas + role/policy enforcement, epoch-conflict 409, `move`, eviction job (90d), retention job (30d/all-acked) | Phases 3, 5 |
| **S3** | blob store: upload/fetch, capability ids, retention tied to events | Phase 4 |
| **S4 (G)** | push: registration, mute filtering, gateway binary with APNs/FCM backends + spec'd gateway API | Phase 6 |

Federation (s2s) is **not a milestone** — deferred per `../FEDERATION.md`;
its activation checklist becomes the milestone if/when requested. Keep the
binding invariants (SPEC §5) green in the conformance suite from S0 on.

## Testing

- **Conformance suite is a deliverable**, not an afterthought: black-box
  HTTP/WS tests against a running server — this is what makes a second
  implementation realistic (design rule 5) and doubles as CI.
- Property tests on retention/eviction jobs (never drop an unacked event;
  always drop expired ones).
- Invariant guards: tests assert the SPEC §5 federation invariants
  (global-random group_ids, absolute blob URLs, address grammar) so
  single-server shortcuts can't creep in.

## Deploy

- Single static binary + systemd unit + one TOML; reverse proxy optional.
- `scripts/` for backup (SQLite snapshot + blobdir) and restore.
- Ops runbook in repo once S2 lands (the `ios/notifier/README.md` style).

## Risks

1. **Push gateway = semi-central component** (Apple keys) — isolate in its
   own binary with a spec'd API so self-builders run their own (SPEC §9.2).
2. **SQLite write contention** under fan-out — fine at family scale;
   measure at S2, WAL mode from day one.
3. **Single-server assumptions creeping in** — mitigated by the invariant
   guards above; federation must stay an addition (`../FEDERATION.md`).
