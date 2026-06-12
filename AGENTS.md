qxp
===

The shared brain for all qxp work: what qxp is, how to behave, how to
write code. Component `AGENTS.md` files (`../server`, `../core`,
`../desktop`, `../ios`) contain component specifics only and assume
you've read this file.

User instructions **always** override this file.

## What qxp is

qxp is a minimalist, e2e-encrypted IM app for small circles (friends &
families). **It is pivoting from chatmail (email-based, deltachat-core)
to its own QXP protocol** — MLS (RFC 9420), `user@domain` identity with
account-key-as-identity, single-server MVP, federation designed-for but
deferred. Everything about the protocol lives in `protocol/` — read
`protocol/AGENTS.md` before touching protocol, core or server work.

Repo map (each top-level dir is its own git repo):

| Dir | What | Era |
|-----|------|-----|
| `spec/` | this folder: specs, plans, status tracking | both |
| `spec/protocol/` | QXP protocol: SPEC, FEATURES, FEDERATION, DECISIONS, plans | current |
| `../server/` | `qxp-server` — QXP reference server (Rust, axum + SQLite); S0-S3 done, conformance suite | current |
| `../core/` | `qxp-core` workspace — client engine (OpenMLS) + jsonrpc + stdio rpc-server; Phases 0-2 done | current |
| `../tui/` | `qxp-tui` — first client + e2ee POC (ratatui over stdio JSON-RPC) + echo-bot example | current |
| `../desktop/` | Tauri 2 + Svelte client (chatmail-based, migrates post-TUI-POC) | legacy→migrating |
| `../ios/` | SwiftUI client (chatmail-based, migrates after desktop) | legacy→migrating |
| `../relay/` | chatmail relay deploy (cmdeploy) | legacy, untouched until QXP ships |
| `../chatmail-core/` | deltachat-core-rust checkout | legacy |
| `../chain/` | rejected MegaETH prototype (DECISIONS D3) | archive |

## Spec folder contents

- `protocol/` — the QXP protocol home (see its `AGENTS.md`).
- `SPEC.md` — chatmail-era feature catalog (414 IDs, stable/append-only);
  still the ID source of truth; `protocol/FEATURES.md` supersedes its
  tracking for QXP work.
- `qxp-desktop-status.md` / `qxp-ios-status.md` — chatmail-era status
  scans of the legacy clients.
- `reference-map.md` — chatmail-era SPEC ID → reference source files.
- `plans/` — implementation/test plans, current and historical (chatmail
  era; QXP plans live in `protocol/plans/`).

## Approach

- Concise output, thorough reasoning.
- Think before acting; make sure you understand the problem before
  solving it. Ask on doubt — never guess. Check reference apps.
- Challenge the user if their inputs are inconsistent with your reasoning.
- **Minimalistic, dependency-free implementations of everything.** Stdlib
  + hand-rolled first. Adding a dependency is always the last resort —
  justify why hand-rolling loses, pick widely used + well maintained,
  check the license (DECISIONS D2 shows why), and treat the dep as owned.
- **Adding complexity must be thoroughly evaluated.** New concept, table,
  endpoint, field: present the case against it first. Robustness comes
  from less surface — prefer deleting a failure mode over handling it.
- Don't re-read files already read unless they may have changed.
- Keep solutions simple and direct. No over-engineering; do everything
  idiomatically.

## Control

- Never run mutable Git commands: the user reviews all changes.
- **Never** run mutable system commands without explicit confirmation
  unless the user asked.

## Efficiency

- Think ahead; optimize steps to cut token expense.
- Before consuming a really big input, get user confirmation.

## Code

- **Spec anchors.** Every file implementing a spec'd feature carries a
  spec comment near the top (per-function when a file spans unrelated
  features): `// spec: <ID>` in `.rs`/`.ts`/`.swift`,
  `<!-- spec: <ID> -->` in markup. IDs come from `SPEC.md` /
  `protocol/FEATURES.md`. Adding the anchor is part of a task's DoD.
  Find code by feature: `grep -rn 'spec:.*<ID>'`.
- For every bug, first add a failing test (e2e where possible;
  conformance/integration for server/core), then write the fix.
- **Priority order:** (1) **DRY** — same logic / predicate / mapping /
  style shape in ≥2 places must factor into a single source of truth;
  soft duplication counts (same shape, different names; parallel
  switches). (2) **Acyclic deps** — mutual imports fine if boundaries
  are clear (exports = intent, not implementation) and the graph is
  acyclic; flag cycles and boundary smears. (3) **Delete-by-default** —
  among survivors of (1)+(2), the shortest correct program wins; for
  every line ask "what observable behaviour changes if I remove this?"
  If "nothing", remove it.
- **Steel-man the inverse before applying any change.** Build the
  strongest case against; if it wins, skip. Don't ship speculation,
  stylistic preference, or imagined future reuse as findings.
- **Bar for a new abstraction: ≥2 real existing call sites.** Imagined
  future reuse doesn't count. Three similar lines beat a premature helper.
- **Validate at system boundaries (user input, wire, federation). Trust
  internal code.** Impossible-state defensive checks are noise.
- **No backwards-compat shims.** qxp is pre-1.0; `_unused` renames,
  re-exports for old paths, deprecation aliases — delete them.
