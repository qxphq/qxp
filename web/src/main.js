// Boot: load the WASM core, take the profile lock, open or create the
// profile, then route between screens by the URL hash. The chat list stays
// in the side pane; every other screen goes in the main pane. Narrow windows
// show one pane at a time (style.css).

import init from '../pkg/qxp_wasm.js';
import { Engine, holdLock, persistStorage } from './engine.js';
import { IdbStore } from './store.js';
import { Model } from './model.js';
import { h, fill } from './dom.js';
import { onboarding, provision } from './screens/onboarding.js';
import { chats, search } from './screens/chats.js';
import { chat, info } from './screens/chat.js';
import { add, contacts, invite, members, newGroup } from './screens/people.js';
import { settings } from './screens/settings.js';

/** @typedef {import('./ui.js').App} App */
/** @typedef {import('./ui.js').Screen} Screen */

const root = /** @type {HTMLElement} */ (document.getElementById('app'));
const toasts = /** @type {HTMLElement} */ (document.getElementById('toasts'));

/** @param {string} message */
function toast(message) {
  const t = h('div', { class: 'toast', role: 'status' }, message);
  toasts.append(t);
  setTimeout(() => t.remove(), 4000);
}

/**
 * Shows an unexpected error on screen, where it can be photographed on a
 * phone without developer tools. The same text shows at most once a minute.
 * @param {unknown} e
 */
function report(e) {
  const err = e instanceof Error ? e : null;
  const text = `Something went wrong: ${err ? err.message : String(e)}`;
  if (reported.has(text)) return;
  reported.add(text);
  setTimeout(() => reported.delete(text), 60000);
  const where = err?.stack?.split('\n').slice(0, 3).join('\n');
  const t = h('div', { class: 'toast error-toast', role: 'alert', onclick: () => t.remove() }, text, where && h('pre', null, where));
  toasts.append(t);
  setTimeout(() => t.remove(), 15000);
}
/** @type {Set<string>} */
const reported = new Set();
window.addEventListener('error', (e) => report(e.error ?? e.message));
window.addEventListener('unhandledrejection', (e) => report(e.reason));

/** The main pane's screen, or null for none. @param {App} app @param {string[]} parts @returns {Screen | null} */
function route(app, parts) {
  const [page, id, extra] = parts;
  switch (page) {
    case 'chat':
      if (id && app.model.conversation(id)) return chat(app, id, extra);
      break;
    case 'info':
      if (id && app.model.conversation(id)) return info(app, id);
      break;
    case 'members':
      if (id && app.model.group(id)?.owner === app.model.me) return members(app, id);
      break;
    case 'archived':
      return chats(app, true);
    case 'search':
      return search(app);
    case 'contacts':
      return contacts(app);
    case 'invite':
      return invite(app);
    case 'add':
      return add(app);
    case 'new-group':
      return newGroup(app);
    case 'settings':
      return settings(app);
  }
  return null;
}

/** @param {Engine} engine @param {boolean} persisted */
async function run(engine, persisted) {
  const model = await Model.load(engine);
  /** @type {App} */
  const app = { model, engine, toast, persisted, go: (path) => (location.hash = path) };
  /** @type {Screen | null} */
  let screen = null;
  const list = chats(app);
  const main = h('div', { class: 'pane main' });
  const layout = h('div', { class: 'layout' }, h('div', { class: 'pane side' }, list.el), main);
  fill(root, layout);

  function show() {
    screen?.dispose?.();
    try {
      screen = route(app, location.hash.replace(/^#\/?/, '').split('/'));
    } catch (e) {
      screen = null;
      report(e);
    }
    layout.classList.toggle('detail', !!screen);
    fill(main, screen ? screen.el : h('div', { class: 'placeholder' }, 'Select a chat'));
    list.update?.();
  }
  window.addEventListener('hashchange', show);
  model.onChange(() => {
    list.update?.();
    screen?.update?.();
    if ('setAppBadge' in navigator) navigator.setAppBadge(model.totalUnread()).catch(() => {});
  });
  engine.on((e) => {
    if (e.type === 'request_failed' && e.status === 401) toast('A contact or relay refused a message. They may have blocked you or moved.');
  });
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') {
      engine.kick();
      list.update?.();
      screen?.update?.();
    }
  });
  window.addEventListener('online', () => engine.kick());
  show();
  engine.start();
}

async function main() {
  // Offline caching is off: remove any service worker an earlier version
  // installed (sw.js removes itself too).
  navigator.serviceWorker?.getRegistrations().then((rs) => rs.forEach((r) => r.unregister())).catch(() => {});
  await init();
  if (!(await holdLock())) {
    fill(root, h('main', { class: 'onboarding' }, h('h1', null, 'qxp is open in another tab'), h('p', null, 'Close it, then reload this one.')));
    return;
  }
  const persisted = await persistStorage();
  const store = await IdbStore.open();
  // Local development: a relay on this machine speaks plain http.
  const opts = { plainHttp: ['localhost', '127.0.0.1'].includes(location.hostname) };
  const engine = (await Engine.open(store, opts)) ?? (await onboarding(root, store, opts));
  const relay = engine.state.relay;
  // No relay yet, or one that refused the record with nothing left to send.
  if (!relay || (!relay.ready && !engine.state.queued)) await provision(root, engine);
  await run(engine, persisted);
}

main().catch((e) => {
  fill(root, h('main', { class: 'onboarding' }, h('h1', null, 'qxp could not start'), h('p', { class: 'error' }, String(e))));
});
