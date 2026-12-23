# Review progress — round 2

Check off each review once it has been run, its findings triaged, and its
confirmed fixes shipped. The `next-review` skill
(`.agents/skills/next-review/SKILL.md`) runs the first unchecked one.
Review reports are stored under `reviews/result/<brief>.md`.

Starting a new round: bump the round number in the heading and uncheck every
box.

Simplicity and deslopification run early so later reviews do not fix, test
or document what they remove.

## Active todos

Not reviews: plain bullets, so `next-review` does not pick them up.

- From 2026-12-28, once every device has opened the app since 8b81768:
  remove the old-group cleanup. In `crates/qxp-client-core/src/lib.rs`
  `Core::load`, the `groups.retain` line and its test
  `groups_from_before_derived_conversation_ids_are_dropped`
  (`crates/qxp-client-core/tests/sim.rs:1670`); in
  `web/src/model.js` `#dropRemoved`, the rule for conversations that are
  neither a contact's nor a group's, and its step in
  `web/test/browser.test.mjs`.
- Later: encrypted export and import of the local state.

## Spec

- [x] [Spec coherence](spec-coherence.md)

## Removal

- [x] [Simplicity](simplicity.md)
- [x] [Deslopification](deslopification.md)

## Interop

- [x] [Encoding and test vectors](encoding-and-vectors.md)
- [x] [Spec conformance](spec-conformance.md)

## Security

- [x] [Keys and crypto](keys-and-crypto.md)
- [x] [Relay](relay.md)
- [x] [Trust and secrets](trust-and-secrets.md)
- [x] [Deploy hardening](deploy-hardening.md)

## Protocol state

- [x] [Peer trust](peer-trust.md)
- [x] [Device sync and recovery](device-sync.md)
- [x] [Groups](groups.md)
- [x] [Events and receiving](events-and-receive.md)
- [x] [Layer boundaries](layer-boundaries.md)

## Web client

- [x] [Web architecture](web-architecture.md)
- [x] [Web performance and snappiness](web-performance-and-snappiness.md)
- [x] [Web UX and UI](web-ux-ui.md)
- [x] [Web storage, offline, and push worker](web-storage-and-offline.md)
- [x] [Media and blobs](media-and-blobs.md)

## Terminal client

- [x] [Terminal client architecture](tui-architecture.md)
- [x] [Terminal client trust and secrets](tui-trust.md)
- [x] [Terminal client UX and UI](tui-ux.md)

## Tests

- [x] [Test coverage and test quality](test-coverage.md)

## LLM ergonomics

- [x] [Repository](llm-ergonomics-repo.md)
- [x] [qxp-protocol](llm-ergonomics-protocol.md)
- [ ] [qxp-relay](llm-ergonomics-relay.md)
- [ ] [qxp-client-core](llm-ergonomics-client-core.md)
- [x] [qxp-cli](llm-ergonomics-cli.md)
- [ ] [qxp-wasm](llm-ergonomics-wasm.md)
- [x] [Web client](llm-ergonomics-web.md)
- [ ] [qxp](llm-ergonomics-tui.md)
