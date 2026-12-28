// Push only (SPEC.md §6): no offline caching, no fetch handler. Not type-checked by tsc. A push is
// an empty wake-up from the relay. This worker reads what waits in the
// mailbox, decrypts it on this device, and shows who wrote what, without
// changing anything stored except the notified mark and its log: the app
// reads the messages as usual when it next runs. Each text is notified once: the mailbox keeps them until the
// app reads them, so every push finds the earlier ones again. A run claims
// what it shows in one transaction, and each notification is tagged with its
// message: iOS can hand one push to two overlapping runs, and the second then
// replaces the first's notification instead of adding one. If reading fails
// or finds no text, it shows "New message"; with text turned off, too.
// Safari drops the subscription of a site that gets a push and shows
// nothing, so every push shows a notification; the relay pushes no device
// while the app is visible and in use (main.js).

import init, { Client } from './pkg/qxp_wasm.js';
import { IdbStore, LOCKED, SETTING_NOTIFIED, SETTING_NOTIFY_TEXT, SETTING_SW_LOG, SETTING_UNREAD, isMuted, logLine, summary } from './src/store.js';
import { measure, flushMetrics } from './src/metrics.js';
import { pickLang, setLabels, t } from './src/i18n.js';
import en from './src/lang/en.js';
import de from './src/lang/de.js';
import ru from './src/lang/ru.js';

// A worker cannot `import()` dynamically: every dictionary is imported here
// and the browser's language picked. The page fetches only one.
const dicts = { en, de, ru };
const systemLang = pickLang(navigator.languages?.length ? navigator.languages : [navigator.language]);
setLabels(dicts[systemLang] ?? en, dicts[systemLang] ? systemLang : 'en');

/**
 * A line in the service worker's log, which Settings' Copy logs merges into
 * the app's (ui.js debugLogs). Rare events only; never message text, names,
 * or keys. Times are UTC, as in the app's.
 * @param {string} what
 */
async function log(what) {
  const line = logLine(what, 'sw');
  await IdbStore.open()
    .then((s) => s.appendLine(SETTING_SW_LOG, line, 2000))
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
  const state = await store.load().catch((e) => {
    if (e instanceof Error && e.message === LOCKED) return null;
    throw e;
  });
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
  const mark = `${SETTING_NOTIFIED}${JSON.parse(client.state()).relay?.origin}`;
  const done = await store.raiseSetting(mark, Math.max(0, ...found.map((p) => p.position)));
  return { all, fresh: all.filter((p) => p.position > done) };
}

/** @param {Preview} p */
function title(p) {
  const from = p.from ?? t('sw.someone');
  return p.group === undefined ? from : t('sw.inGroup', { from, group: p.group || t('sw.aGroup') });
}

self.addEventListener('push', (event) => {
  const started = performance.now();
  event.waitUntil(
    (async () => {
      /** @type {{ all: Preview[], fresh: Preview[] }} */
      let found = { all: [], fresh: [] };
      const peekAt = performance.now();
      try {
        const timeout = new Promise((r) => setTimeout(() => r(found), 8000));
        found = /** @type {typeof found} */ (await Promise.race([previews(), timeout]));
      } catch (e) {
        await log(`preview failed: ${e}`);
      }
      measure('sw.peek', performance.now() - peekAt, { c: found.all.length, fresh: found.fresh.length });
      // The app icon's count: what was unread when qxp was last open, plus
      // what waits now (main.js saves the first).
      const store = await IdbStore.open().catch(() => null);
      const unread = Number((await store?.setting(SETTING_UNREAD)) ?? 0);
      await self.navigator.setAppBadge?.(unread + found.all.length).catch(() => {});
      // Nothing fresh but texts waiting: another run claimed them. Show the
      // newest again under its tag, which replaces rather than adds.
      const shown = found.fresh.length ? found.fresh : found.all.slice(-1);
      /** @param {Preview} p */
      const tag = (p) => `${p.conversation}:${p.position}`;
      const showAt = performance.now();
      if (!shown.length || (await store?.setting(SETTING_NOTIFY_TEXT)) === false) {
        const p = shown.at(-1);
        await self.registration.showNotification('qxp', { body: t('sw.newMessage'), icon: 'icons/icon-192.png', ...(p && { tag: tag(p) }) });
      } else {
        // The latest text per chat.
        const latest = new Map(shown.map((p) => [p.conversation, p]));
        for (const p of latest.values()) {
          // A contact request (§3.4) opens the chat list, where it is answered.
          await self.registration.showNotification(title(p), {
            body: p.request ? t('sw.wantsContact') : summary(p).slice(0, 200),
            icon: 'icons/icon-192.png',
            tag: tag(p),
            data: p.request ? {} : { conversation: p.conversation },
          });
        }
      }
      measure('sw.show', performance.now() - showAt, { c: shown.length });
      // A push that found nothing fresh re-showed what an earlier run already
      // did: rare, so it goes in the worker's log, without text or names.
      if (!found.fresh.length) await log('nothing fresh; re-showed');
      measure('sw.push', performance.now() - started);
      await flushMetrics();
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
