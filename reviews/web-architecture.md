# Web architecture

qxp review prompt — one concern: **the web client is a small set of modules,
each with one job and one owner per piece of state, so a change lands in one
place and a reader can follow data from the core to the screen without
holding the whole app in mind.**

Read first: `web/README.md` (layout, "no framework and no bundler"),
`ARCHITECTURE.md` "Client-core boundary", and every module header. Then
`web/src/main.js` (boot, `run`, `route`, `notify`, `arrived`),
`web/src/engine.js` (`Engine`: `#act`, `#persist`, `#pump`, `#readOnce`,
`sync`, `start`, `away`/`here`/`back`/`kick`, the file and GIF methods),
`web/src/model.js` (`Model`: `#apply`, `onChange`, `#changed`, the
conversation, receipt, typing and presence state), `web/src/store.js`
(`IdbStore`/`MemoryStore`, `commit`), `web/src/ui.js` (the `App` context,
`sheet`, `ask`, routes, `localStorage` keys), `web/src/dom.js`, the five
screens under `web/src/screens/`, `web/sw.js`, `web/style.css`, and
`web/tsconfig.json`.

Verify with depth — follow the data, then the code shape:

- Layers in the client: engine (core, network, persistence) → model (what
  screens show) → screens (DOM). Check screens never call the WASM client
  or the store directly, the model never touches the DOM, and the engine
  never knows about screens. List every edge that skips a layer and say
  whether it is needed.
- State ownership: for each piece of state (core state, messages, file and
  GIF caches, per-conversation meta, pinned/muted/archived lists, unread
  counts, typing/presence, settings in `localStorage`, the current route,
  the open sheet), name its single owner and every reader. Two owners, or a
  copy that can go stale (a screen caching what the model owns), is a
  finding.
- Change propagation: one event path from engine to model to screens
  (`on`, `#emit`, `onChange`). Check what a screen re-renders on a change
  (all of it? the changed rows?), whether listeners are removed when a
  screen closes (`route` replacing a screen), and whether an event that
  arrives during a render is lost or applied twice.
- Async discipline: every engine action goes through `#act`; check races
  between a user action and a read applying (the profile lock covers tabs,
  not overlapping promises), unhandled rejections, and errors that reach
  `report`/`toast` versus ones that vanish.
- Rendering model: `h`/`fill` rebuild DOM; check where whole lists are
  rebuilt on every change, where element identity matters (focus, scroll
  position, a playing voice message, an open menu) and how it is kept.
- Cohesion: `screens/chat.js` (2.2k lines) holds the conversation, composer,
  media viewer, voice player, map view, menus and the info screen; `ui.js`
  and `engine.js` are the next largest. Report a split only where mixing
  forces a reader to hold two invariants at once or a change must touch
  unrelated code; propose the seam (e.g. composer, message row, media), not
  a line-count refactor.
- Idiom: plain ES modules, JSDoc types checked by `tsc`; check type coverage
  of module boundaries (`@typedef`s for engine events, model views, store
  rows), `any` escapes, and platform APIs used directly where a standard one
  exists (Web Locks, `navigator.storage`, `AbortController`, `IntersectionObserver`).
- Configuration: `localStorage` keys (`qxp.*`) are defined once and read
  through one helper; per-device settings versus synced settings
  (`setSetting` in the core) are not confused.
- Test seams: `MemoryStore`, the engine options, and what `web/test/` can
  drive without a browser; logic that only the browser test can reach but
  could be pure is a finding.

For each finding give `file:line` (both sides for duplication), the
ownership or layering rule it breaks, and the cost: a stale view, a lost
update, a change that must be made in two places, a bug class a test
cannot reach.

Out of scope: protocol rules duplicated in JS (see `layer-boundaries.md`),
speed (see `web-performance-and-snappiness.md`), look and feel (see
`web-ux-ui.md`), and storage durability (see `web-storage-and-offline.md`).
