// Push only (SPEC.md §6): no offline caching, no fetch handler. A push is
// an empty wake-up from the relay. This worker reads what waits in the
// mailbox, decrypts it on this device, and shows who wrote what, without
// changing anything stored: the app reads the messages as usual when it
// next runs. Each text is notified once: the mailbox keeps them until the
// app reads them, so every push finds the earlier ones again. A run claims
// what it shows in one transaction, and each notification is tagged with its
// message: iOS can hand one push to two overlapping runs, and the second then
// replaces the first's notification instead of adding one. If reading fails
// or finds no text, it shows "New message"; with text turned off, too.
// Safari drops the subscription of a site that gets a push and shows
// nothing, so every push shows a notification; the relay does not push a
// device while it has qxp open.

import init, { Client } from './pkg/qxp_wasm.js';
import { IdbStore, isMuted, summary } from './src/store.js';

/**
 * A line in the service worker's log, which Settings' Copy logs merges into
 * the app's (ui.js debugLogs). Rare events only; never message text, names,
 * or keys. Times are UTC, as in the app's.
 * @param {string} what
 */
async function log(what) {
  const line = `${new Date().toISOString().slice(5, 23).replace('T', ' ')} sw ${what.slice(0, 300).replace(/\n/g, ' ')}`;
  await IdbStore.open()
    .then((s) => s.appendLine('sw-log', line, 2000))
    .catch(() => {});
}

self.addEventListener('install', () => self.skipWaiting());

self.addEventListener('activate', (event) => {
  // Earlier versions cached files; this one never does.
  event.waitUntil(
    (async () => {
      await Promise.all((await caches.keys()).map((k) => caches.delete(k)));
      await self.clients.claim();
    })(),
  );
});

/** @typedef {{ position: number, conversation: string, sender: string, from: string | null, group?: string, text: string, file?: import('./src/store.js').FileRef, gif?: import('./src/store.js').Gif, location?: { lat: number, lon: number, accuracy?: number }, request?: boolean }} Preview */

/**
 * The texts waiting for this device from unmuted chats (`all`), and those
 * of them no earlier push showed (`fresh`).
 * @returns {Promise<{ all: Preview[], fresh: Preview[] }>}
 */
async function previews() {
  const none = { all: [], fresh: [] };
  const store = await IdbStore.open();
  // Encrypted by the desktop app, which has no pushes: nothing to show.
  const state = await store.load().catch(() => null);
  if (!state) return none;
  await init();
  const client = Client.load(state);
  const json = client.peek_request();
  if (!json) return none;
  const req = JSON.parse(json);
  // Plain http only where the app itself is (local testing).
  const url = self.location.protocol === 'http:' ? req.url.replace(/^https:/, 'http:') : req.url;
  const res = await fetch(url, { headers: { authorization: req.authorization } });
  if (!res.ok) return none;
  /** @type {Preview[]} */
  const found = JSON.parse(client.peek(new Uint8Array(await res.arrayBuffer())));
  const { settings } = JSON.parse(client.state());
  const all = found.filter((p) => !isMuted(settings, p.conversation));
  // Positions count per mailbox, so the mark is kept per relay.
  const mark = `notified:${JSON.parse(client.state()).relay?.origin}`;
  const done = await store.raiseSetting(mark, Math.max(0, ...found.map((p) => p.position)));
  return { all, fresh: all.filter((p) => p.position > done) };
}

/** @param {Preview} p */
function title(p) {
  const from = p.from ?? 'Someone';
  return p.group === undefined ? from : `${from} in ${p.group || 'a group'}`;
}

self.addEventListener('push', (event) => {
  event.waitUntil(
    (async () => {
      // While chasing double notifications: each run, what it found, what
      // was already shown, and what it shows.
      const run = Math.random().toString(16).slice(2, 6);
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true }).catch(() => []);
      await log(`${run} push, windows ${windows.map((w) => w.visibilityState).join(',') || 'none'}`);
      /** @type {{ all: Preview[], fresh: Preview[] }} */
      let found = { all: [], fresh: [] };
      try {
        let late = false;
        const timeout = new Promise((r) => setTimeout(() => ((late = true), r(found)), 8000));
        found = /** @type {typeof found} */ (await Promise.race([previews(), timeout]));
        if (late) await log(`${run} preview timed out`);
      } catch (e) {
        await log(`${run} preview failed: ${e}`);
      }
      const before = await self.registration.getNotifications().catch(() => []);
      const at = (/** @type {Preview[]} */ ps) => ps.map((p) => p.position).join(',') || '-';
      await log(`${run} found ${at(found.all)}, fresh ${at(found.fresh)}, already shown ${before.length}`);
      // The app icon's count: what was unread when qxp was last open, plus
      // what waits now (main.js saves the first).
      const store = await IdbStore.open().catch(() => null);
      const unread = Number((await store?.setting('unread')) ?? 0);
      await self.navigator.setAppBadge?.(unread + Math.max(found.all.length, 1)).catch(() => {});
      // Nothing fresh but texts waiting: another run claimed them. Show the
      // newest again under its tag, which replaces rather than adds.
      const shown = found.fresh.length ? found.fresh : found.all.slice(-1);
      /** @param {Preview} p */
      const tag = (p) => `${p.conversation}:${p.position}`;
      if (!shown.length || (await store?.setting('notify-text')) === false) {
        const p = shown.at(-1);
        await self.registration.showNotification('qxp', { body: 'New message', icon: 'icons/icon-192.png', ...(p && { tag: tag(p) }) });
        await log(`${run} showed generic${p ? ` at ${p.position}` : ''}, now shown ${(await self.registration.getNotifications().catch(() => [])).length}`);
        return;
      }
      // The latest text per chat.
      const latest = new Map(shown.map((p) => [p.conversation, p]));
      for (const p of latest.values()) {
        // A contact request (§3.4) opens the chat list, where it is answered.
        await self.registration.showNotification(title(p), {
          body: p.request ? 'Wants to add you as a contact' : summary(p).slice(0, 200),
          icon: 'icons/icon-192.png',
          tag: tag(p),
          data: p.request ? {} : { conversation: p.conversation },
        });
      }
      await log(`${run} showed ${at([...latest.values()])}, now shown ${(await self.registration.getNotifications().catch(() => [])).length}`);
    })(),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const conversation = event.notification.data?.conversation;
  const hash = conversation ? `#/chat/${conversation}` : '';
  event.waitUntil(
    (async () => {
      const open = (await self.clients.matchAll({ type: 'window', includeUncontrolled: true }))[0];
      if (open) {
        await open.focus();
        if (hash) await open.navigate(new URL(hash, open.url).href).catch(() => {});
      } else await self.clients.openWindow(`./${hash}`);
    })(),
  );
});
