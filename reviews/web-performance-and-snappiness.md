# Web performance and snappiness

qxp review prompt — one concern: **the app opens fast, every tap answers
within a frame or two, a long chat scrolls without jank, and an idle app
costs no CPU, network or battery it does not need.**

Read first: `web/README.md`, `web/index.html`, `web/sw.js`, then
`web/src/main.js` (`main`, `run`), `web/src/engine.js` (`start`, `#pump`,
`#readOnce`, `sync`, `#sleep`, `away`/`here`/`back`/`kick`, `#persist`,
`loadFile`, `loadGif`, `fetchMissingFiles`, `releaseMedia`),
`web/src/model.js` (`#apply`, `#changed`, `conversations`, `messages`,
`search`, `prune`, `totalUnread`), `web/src/store.js` (`IdbStore` reads and
`commit`), `web/src/screens/chat.js` and `chats.js` (render paths),
`web/style.css`, `web/test/scale.mjs` (model timing) and `web/test/cdp.mjs`
(headless Chromium driver).

Measure, do not only read. Use `node web/test/scale.mjs` for the model and
a `cdp.mjs`-driven script under the system temp dir for the browser
(Performance timeline, `Runtime.evaluate` timings, CPU throttling 4×,
mobile viewport). A run that needs `scripts/build-wasm.sh` or writes in the
tree is given as `!cmd`. Label an estimate when no run is possible.

Verify with depth — time the journeys a user repeats:

- Cold start: HTML → WASM fetch and compile (size of `web/pkg/*.wasm`,
  streaming compile?) → profile lock → `store.load` → first chat list
  paint. Then warm start from the HTTP cache. Identify what blocks first
  paint and what could come after it; check `index.html`'s module loading
  and the `fetchVersion` call.
- Open a chat: with 100, 5 000 and 50 000 messages. Does it read all
  messages from IndexedDB, build every row, decode every thumbnail? Check
  `messages`, `receipts`, `reactions` per row, and scroll-to-bottom cost.
- Typing: per keystroke in the composer — typing events (`sendTyping`
  throttle), re-renders, draft saves, layout. Measure input latency at 4×
  throttling.
- Scrolling: long chat with images, voice and GIFs; layout shifts when
  media loads (`shape`/`reshape` reserving space), GIF decode cost, offscreen
  media still playing.
- Send and receive: tap send → bubble shown (optimistic?) → delivered tick.
  A burst of 200 incoming messages: one `commit` and one render per batch,
  or per message? Check `#changed` coalescing and unread/favicon updates.
- Chat list and search: `conversations()` and `search()` with 20 chats and
  100 000 messages (`scale.mjs` shapes); sorting and preview cost per change.
- Idle and background: long-poll cadence, timers (`refreshStamps`, typing
  and presence expiry, `#sleep` backoff), wakeups while hidden (`away`),
  and what runs on `visibilitychange`. An idle tab should hold one pending
  read and no interval doing work. Measure CPU over 60 s idle.
- Memory: object URLs for files and GIFs (`releaseMedia`), caches without a
  bound, listeners kept after a screen closes, message arrays copied per
  change. Heap after opening 20 chats and returning to the list.
- Media work: HEIC decoding via `vendor/libheif` (loaded lazily?), image
  `thumbnail`, voice waveform (`wave`), blob sealing for a 64 MiB file
  (main thread blocked? memory peak = 2–3× file?).
- Persistence: size of each `commit` (whole core state every call?) and its
  frequency during a burst; IndexedDB transaction count per user action.

For each finding give the journey, the measured or labelled time, CPU or
memory, `file:line`, the operation that scales (with what), and the
user-visible symptom: a slow first paint, typing lag, scroll jank, a burst
that freezes the UI, battery drain. No micro-optimization without a
measurement; never trade the one-transaction persistence rule
(`ARCHITECTURE.md`) for speed without saying so.

Out of scope: relay-side performance (see `relay.md`), module structure as
such (see `web-architecture.md`), and visual design (see `web-ux-ui.md`).
