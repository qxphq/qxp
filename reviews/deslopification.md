# Deslopification

qxp review prompt — one concern: **every line earns its place; nothing exists
only because it was cheap to generate.**

Read first: `AGENTS.md` (design principle; "Be terse. A justification or
rationale is one short clause"), the crates' `README.md`s and
`web/README.md` ("no framework and no bundler"), then scan all of
`crates/*/src`, `crates/*/tests`, `web/src`, `web/sw.js`, `web/test`,
`scripts/`, `deploy/`, and `assets/scripts`.

Definition: slop is code, comment, test, or doc text whose deletion or
collapse changes nothing a user, a test, an interop rule, or an `AGENTS.md`
rule depends on — or whose presence hides a failure the contract wants
surfaced. The removal test decides: delete or collapse it; if behavior is
unchanged (or an error now reaches the user where it should), it was slop.

Verify with depth — enumerate mechanically per tree (the pattern lists
below), then judge each hit, do not skim. Every tree gets every category:

- No failure-hiding fallbacks: every swallow site either has a reason at the
  site (best-effort cleanup, a cancelled request, a closed tab) or is a
  finding. A fallback that substitutes a plausible value for an error — a
  default for a malformed record, an empty list for an unreadable store, a
  fresh profile for an unloadable state, `0` for an unparseable field — is
  the most harmful slop: it turns a visible failure into silent loss.
- No improbable-case defense: guards, retries, re-validation and recovery
  for states the code's own invariants rule out (a value already validated
  in `qxp-protocol`, a race the profile lock or the single core owner rules
  out, an internal call that cannot fail). These should be a plain `expect`
  or nothing.
- Fixes stayed cheap: where a change added machinery (a cache, a flag, a
  state field, a retry loop, a second code path) for a case one guard or
  skipping the path would handle, the simpler alternative is the finding.
  Compare recent fix commits (`git log`) against the cheapest fix.
- No dead or vestigial code: `pub` items or exports with no caller outside
  their module or only in tests, parameters every caller passes the same
  value, unreachable branches, half-removed features (an `Effect` or
  `EffectView` variant nothing handles, a CSS class nothing uses, an icon
  nothing references, a `localStorage` key nothing reads, a CLI command the
  README does not list), `#[allow(dead_code)]`, and test-only helpers that
  exist only to be tested.
- No duplicated facts or logic: the same literal (a bound, a path, a
  timeout, a key name) or near-identical body in two places — across
  crates, between Rust and JS, between `engine.js` and `sw.js`, between the
  generator and the code. One owner, referenced everywhere.
- No avoidable ceremony: pass-through functions that only rename, a trait
  or generic with one implementation, a struct or builder for one call site,
  JS wrappers that only forward to WASM, and knobs (a flag, an env variable,
  a setting) with no demonstrated need. An unused dependency or feature is
  this category too.
- No comment slop: comments that restate the code, defensive essays,
  "previously…/now…" notes, decorative banners, and comments that
  contradict the code.
- No test slop: assertions that recompute the implementation, tests that
  still pass when the feature breaks (a browser check matching text the
  test itself typed, a `sleep` standing in for a condition, a skip that
  reports a pass), copy-pasted bodies that should be one table.
- No unverified claims: numbers and certainties in comments and READMEs
  ("always", "never", sizes, timeouts) that nothing measures or checks.

Enumeration patterns per tree (starting points, not limits):

- Rust (`crates/`): `let _ =`, `.ok()`, `unwrap_or`/`unwrap_or_default`/
  `unwrap_or_else(|_| …)`, `Err(_) =>`, `if let Ok` with no `else`,
  `#[allow(...)]`, `.clone()` without need, `as` casts, `unreachable!`,
  `format!` errors repeated with one word changed.
- JS (`web/`): `catch {}`/`catch (_) {}`, `.catch(() => {})`, `?? ''`/
  `|| 0`/`|| []` on data from storage or the network, `try` around a whole
  function, `@ts-ignore`/`any`, unused exports, `setTimeout` used to wait for
  state, `console.*` left in, DOM queries for elements the code just built.
- Tests: constant-equals-constant, recomputed formulas, sleeps, silent
  skips (the browser test without Chromium), copy-pasted setup.
- Shell and deploy (`scripts/`, `deploy/`): `|| true`, `2>/dev/null`,
  missing `set -eu`, duplicated host, path or version literals.

Coverage table (required in the report, after the checks): one row per tree
× category with the sites enumerated and the findings, so a thin row is
visible before triage.

Per finding, beyond the common fields: the category, what deleting or
collapsing it changes ("nothing" or "surfaces a failure", and to whom), and
the net lines it removes.

Fix rule: a deslop fix removes or collapses code. Collapsing repetition
into one small private helper in the owning module is a collapse; a new
module or abstraction is not. Removing a failure-hiding fallback gets a
regression test proving the error now surfaces. Removing a documented flag,
setting or behavior changes its README in the same commit and is
needs-input.

Out of scope: protocol mechanisms and synced state (see `simplicity.md`),
doc freshness (see the `llm-ergonomics-*` briefs), missing tests as such
(see `test-coverage.md`), and formatting that `cargo fmt`, clippy or `tsc`
enforce.

Order findings within a severity: failure-hiding first, then improbable-
case defense and over-complex fixes, then by net lines removed.
