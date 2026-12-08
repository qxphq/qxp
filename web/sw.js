// Push only (SPEC.md §6): no offline caching, no fetch handler. A push is
// an empty wake-up from the relay. This worker reads what waits in the
// mailbox, decrypts it on this device, and shows who wrote what, without
// changing anything stored: the app reads the messages as usual when it
// next runs. If that fails, or text is turned off, it shows "New message".
// Safari drops the subscription of a site that gets a push and shows
// nothing, so every push shows a notification; the relay does not push a
// device while it has qxp open.

import init, { Client } from './pkg/qxp_wasm.js';
import { IdbStore, isMuted, summary } from './src/store.js';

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

/** @typedef {{ conversation: string, sender: string, from: string | null, group?: string, text: string, file?: import('./src/store.js').FileRef, location?: object }} Preview */

/** The new texts waiting for this device, from unmuted chats. @returns {Promise<Preview[]>} */
async function previews() {
  const store = await IdbStore.open();
  const state = await store.load();
  if (!state) return [];
  await init();
  const client = Client.load(state);
  const json = client.peek_request();
  if (!json) return [];
  const req = JSON.parse(json);
  // Plain http only where the app itself is (local testing).
  const url = self.location.protocol === 'http:' ? req.url.replace(/^https:/, 'http:') : req.url;
  const res = await fetch(url, { headers: { authorization: req.authorization } });
  if (!res.ok) return [];
  /** @type {Preview[]} */
  const found = JSON.parse(client.peek(new Uint8Array(await res.arrayBuffer())));
  const metas = await store.metas();
  return found.filter((p) => !isMuted(metas.get(p.conversation)));
}

/** @param {Preview} p */
function title(p) {
  const from = p.from ?? 'Someone';
  return p.group === undefined ? from : `${from} in ${p.group || 'a group'}`;
}

self.addEventListener('push', (event) => {
  event.waitUntil(
    (async () => {
      /** @type {Preview[]} */
      let found = [];
      try {
        const timeout = new Promise((r) => setTimeout(() => r([]), 8000));
        found = /** @type {Preview[]} */ (await Promise.race([previews(), timeout]));
      } catch (e) {
        console.warn('push preview', e);
      }
      // The app icon's count: what was unread when qxp was last open, plus
      // what waits now (main.js saves the first).
      const store = await IdbStore.open().catch(() => null);
      const unread = Number((await store?.setting('unread')) ?? 0);
      await self.navigator.setAppBadge?.(unread + Math.max(found.length, 1)).catch(() => {});
      if (!found.length || (await store?.setting('notify-text')) === false) {
        await self.registration.showNotification('qxp', { body: 'New message', icon: 'icons/icon-192.png' });
        return;
      }
      // The latest text per chat.
      const latest = new Map(found.map((p) => [p.conversation, p]));
      for (const p of latest.values()) {
        await self.registration.showNotification(title(p), {
          body: summary(p).slice(0, 200),
          icon: 'icons/icon-192.png',
          data: { conversation: p.conversation },
        });
      }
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
