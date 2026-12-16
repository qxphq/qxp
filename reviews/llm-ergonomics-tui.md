# LLM ergonomics — qxp-tui

qxp review prompt — one concern: **an agent can go from a key, a screen or
a setting to the code that owns it in one hop, trust the module headers,
and change one behaviour without reading the whole crate.**

Read first: `crates/qxp-tui/README.md`, `src/tui/mod.rs` (module map),
every module header under `src/`, `src/guide.txt`, and `src/tui/tests.rs`
(header, fixture).

Verify with depth:

- Layout table: the README lists every file and folder with a correct
  one-line role; the module map in `tui/mod.rs` matches it.
- One hop: from a key in `HELP` to its handler (`keys/` then
  `actions::<file>::<fn>`), from a Settings row (`pages::Target`) to what
  Enter does, from a `Done` to where it is applied, from a stored setting
  (`prefs::PREF_*`) to its reader. Report each that needs a search.
- Size: a file over ~300 lines or a function over ~80, unless one concern
  needs it (`draw/chat.rs`'s message lines); name the split.
- Headers and docs: each module's `//!` says its job and its invariants,
  and they hold; doc comments say why, not what; no stale names (sidebar,
  menus) from earlier designs.
- Tests: a behaviour's test is easy to find from it; pure helpers are
  tested next to their code, screens in `tests.rs`; the fixture's header
  says what it sets up.
- Commands: `cargo test -p qxp-tui`, the README's manual testing steps,
  and `--help` run as written.

Out of scope: behaviour (see `tui-architecture.md`), look (see
`tui-ux.md`).
