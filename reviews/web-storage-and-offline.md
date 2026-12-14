# Web storage, offline, and push worker

qxp review prompt — one concern: **what the browser stores survives
restarts, crashes, app updates and storage pressure; the app starts and
behaves sanely without a network; and the push worker shows new texts
without changing anything stored.**

Read first: `ARCHITECTURE.md` "Client-core boundary" (state and effects in
one transaction) and the message-retention paragraph; `SPEC.md` §6 and §7
"Inactivity loses everything"; `web/README.md`; `NATIVE_APP_PLAN.md` "Why"
(storage eviction is a known pain). Then `web/src/store.js` in full
(`IdbStore`, `MemoryStore`, `commit`, `result`, `complete`, `gifsToDrop`,
`appendLine`, `destroy`), `web/src/engine.js` (`#persist`, `holdLock`,
`persistStorage`, `remove`, `start`, `pushOn`/`pushOff`, `#http`,
`#readOnce`), `web/src/model.js` (`prune`, `older`, `deleteMessages`),
`web/src/main.js` (boot, lock, `fetchVersion`), and `web/sw.js` in full.

Verify with depth:

- Atomicity: core state and drained effects in one IndexedDB transaction;
  check `commit` cannot resolve before the transaction completes, an
  aborted transaction is surfaced (not swallowed), and a tab closed
  mid-commit re-reads the same packets on the next start rather than skipping
  or doubling them.
- Schema and upgrades: the database version, `onupgradeneeded` paths, a
  user on any older schema, and a downgrade (an old cached app opening a
  newer database). A failed upgrade must not wipe data.
- Core state upgrades: a newer app loading an older `save()` blob, and the
  reverse; check `Core::load` errors reach the user instead of starting a
  fresh profile.
- Eviction and quota: `persistStorage` (`navigator.storage.persist`) result
  handling, what the user is told if denied, quota errors on `putFile`/
  `putGif`/`commit` (a failed commit must stop processing, not advance), the
  GIF cache cap (`gifsToDrop`), and file storage growth with retention.
- Retention: `prune` deletes messages older than the setting, their files,
  and nothing else; check notices, pinned chats and reply targets.
- Profile lock: `holdLock` (Web Locks) — a second tab, a crashed tab, a
  browser without Web Locks, and the push worker reading while the app
  writes.
- Offline: no service-worker caching by design (`sw.js` header) — check
  what the user sees when `index.html` or the WASM cannot load, and, once
  loaded, how the engine behaves with no network: queued sends survive a
  reload, reads back off (`#sleep`), and come back on `online`/
  `visibilitychange` without a reload.
- App updates: `fetchVersion` and how a new version reaches an open tab and
  an installed PWA; a new app with an old core-state blob; caching headers
  from the deploy (`deploy/caddy.conf`).
- Push worker: `previews` decrypts with stored keys and must not write core
  state; the one-transaction claim that prevents double notifications (two
  overlapping runs on iOS); behavior when the app is open, when the profile
  is locked by a tab, when storage is missing, and on a push with nothing
  waiting. Check `log` output contains no secrets.
- Remove profile: `remove`/`destroy` deletes every store and the lock; a
  half-finished removal leaves no profile that half works.

For each finding give the sequence (tab, worker, crash, update, quota
event), `file:line`, the rule it breaks, and the lasting outcome: lost
messages, a lost profile, a duplicate, an app that will not start.

Out of scope: blob transfer and media formats (see `media-and-blobs.md`),
secret exposure in storage (see `trust-and-secrets.md`), and the receive
pipeline in the core (see `events-and-receive.md`).
