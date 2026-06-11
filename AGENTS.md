qxp
===

> **Direction change (2026-06): qxp is pivoting to its own protocol.**
> Current work lives in `protocol/` — the QXP protocol (MLS-based,
> single-server MVP, federation deferred): `protocol/SPEC.md` (wire
> protocol), `protocol/FEATURES.md` (feature catalog, supersedes the
> tracking below), `protocol/FEDERATION.md`, `protocol/plans/`. Read
> `protocol/AGENTS.md` first. Everything below describes the chatmail era
> and remains accurate only for the existing (pre-pivot) implementations.

Spec folder for the cross-platform qxp chat app — a minimalist **chatmail
client**. qxp is *not* a Delta Chat client; Delta Chat is a separate chatmail
client used here only as a feature reference. Both build on the shared
`deltachat-core-rust` library.

## Implementations

- `../desktop`: Tauri 2 app — Svelte frontend, Rust daemon (`deltachat-jsonrpc`).
- `../ios`: native SwiftUI/UIKit app — `qxp/`, share extension, `notifier/` push.

Each has its own `AGENTS.md` and a read-only `references/` dir holding the
official Delta Chat client (`deltachat-desktop`/`deltachat-ios`); iOS also has
`Signal-iOS` as a design reference.

## Files

- `SPEC.md`: feature catalog from the reference clients. 22 domains, 414 IDs
  (`<DOMAIN>-<NNN>`, stable/append-only). `DT`/`iOS` columns = reference status.
- `reference-map.md`: each SPEC ID → reference source file(s).
- `qxp-desktop-status.md` / `qxp-ios-status.md`: qxp status vs `SPEC.md`'s
  `DT` / `iOS` column. Track the 381 in-scope IDs; scan-generated.
- `plans/`: implementation and test plans, current and historical.

## Scope

Calls and webxdc are out of scope. `SPEC.md` still defines the CALL/WEBXDC
domains (full catalog); the status docs omit them (33 IDs → 381 tracked).
