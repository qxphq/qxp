# Test coverage and test quality

qxp review prompt — one concern: **every interop rule, every integrity
invariant, and every user journey that could lose data is pinned by a test
that fails when it breaks — at the cheapest layer that can see it.**

Read first: `AGENTS.md` (vectors, `scripts/test-web.sh`, manual testing);
`ARCHITECTURE.md` "Interoperability and bindings" (the conformance tests the
project should keep: relay status codes and idempotency, handshake retries,
device sync, group-state decisions); `SPEC.md` §8. Then every test:
`crates/qxp-protocol/tests/vectors.rs` and unit tests in `src/`,
`crates/qxp-relay/tests/relay.rs`, `crates/qxp-client-core/tests/sim.rs`,
`crates/qxp-cli/tests/gate.rs`, `web/test/gate.test.mjs`,
`browser.test.mjs`, `gif-cache.test.mjs`, `cdp.mjs`, `scale.mjs`, and
`scripts/test-web.sh`, `scripts/gen-test-vectors.py`.

Run what is read-only: `!cargo test --locked` and `!scripts/test-web.sh`
build into the tree, so give them as commands; read their output if the
user pastes it. Coverage tools that write into the tree are named, not run.

Verify with depth — map invariants to tests:

- Layer map: for each layer (protocol, relay, core, cli, wasm, web) list
  what its tests cover and what they do not. A rule tested only through the
  browser that a unit or `sim.rs` test could pin is a finding (slow, flaky,
  skipped without Chromium).
- Vectors: every `test-vectors.json` key and `must_reject` entry is consumed
  by `vectors.rs`; the web client is checked against them where it encodes
  or decodes itself.
- Relay: every route × every failure status, idempotent re-submit, cursor
  edges, the 256-item and size bounds, the request inbox cap, expiry and
  purge, blob put/get, push registration. List the missing cells.
- Core (`sim.rs`): handshake with retries and duplicates, contact requests,
  profile update, relay move, device sync with two and three devices and
  skewed clocks, group membership changes and late states, receive with
  duplicates and unknown kinds, outbox statuses, crash between read and
  save (reload from `save()`). The simulator controls clock and order — is
  a randomized-order run used, and is it seeded and reproducible?
- Web: store atomicity and upgrades, model `#apply` paths, engine against a
  real relay (`gate.test.mjs`), the browser journeys in `browser.test.mjs`
  (onboarding, invite, chat, media, groups, settings), and the push worker.
  `sw.js` and `IdbStore` upgrade paths are likely thin — check.
- Quality: tests that pass when the feature breaks (asserting the input,
  matching the sender's own text, a `sleep` standing in for a condition),
  shared state between tests, order dependence, network or time
  dependence, and silent skips. The browser test skips without Chromium —
  is that visible in the gate's output?
- Regression discipline: recent fix commits (`git log --oneline -50`) each
  came with a test at the right layer; list fixes with none.
- Gate: `scripts/test-web.sh` and the cargo commands run everything the
  docs say; nothing is excluded silently (ignored tests, `skip`, a test
  file not matched by the runner glob).

For each finding give the invariant or journey (`SPEC.md` §, `AGENTS.md` or
`ARCHITECTURE.md` line), the code `file:line`, the missing or weak test,
the layer it belongs at, and the regression it would let through.

Out of scope: test slop as a cleanup category (see `deslopification.md`)
and performance measurements (see `web-performance-and-snappiness.md`).
