# LLM ergonomics — qxp-wasm

qxp review prompt — one concern: **the JS-facing API is narrow, documented
on both sides of the boundary, and an agent changing a view or effect knows
exactly which JS code reads it.**

Read first: `reviews/llm-ergonomics-repo.md` "Per-component checks" (apply
all of them here), `crates/qxp-wasm/README.md`, `Cargo.toml` (the pinned
`wasm-bindgen` version), `src/lib.rs` (`Client`, every `*View`,
`EffectView`, `GroupChangeView`, `StateView`), `scripts/build-wasm.sh`, and
the JS readers of its output: `web/src/engine.js`, `web/src/model.js`,
`web/sw.js`, and the JSDoc typedefs that describe the views.

Verify with depth, beyond the per-component checks:

- Boundary contract: the header says IDs and keys cross as unpadded
  base64url strings and views and effects as JSON; check every method
  follows it and the exceptions (raw `&[u8]` bodies, `f64` IDs) are listed
  with their reason.
- Two-sided types: each `*View` field has a matching JSDoc typedef on the
  JS side with the same name and optionality; a renamed or added field that
  `tsc` cannot catch (JSON parsed as `any`) is a finding. Name where the
  typedefs live and whether they are the single JS-side source.
- Naming: Rust `snake_case` fields versus JS `camelCase` — one convention
  across the boundary, documented; the same concept named the same in core,
  wasm and JS.
- Build: the README's build steps, the wasm-bindgen version pin, and
  `build-wasm.sh` agree; the output path `web/pkg/` is ignored and
  documented as generated.
- Thinness: a reader can see at a glance that `lib.rs` only maps; any logic
  beyond mapping is flagged here for findability (its correctness belongs to
  `layer-boundaries.md`).

For each finding give the Rust line and the JS line, which side is wrong,
and the cost (a field silently `undefined` in the UI, a build that uses
the wrong bindgen version).

Out of scope: core behavior (its briefs), web module structure (see
`web-architecture.md`), and repository-level docs (see
`llm-ergonomics-repo.md`).
