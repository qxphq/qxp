// Boot: load the WASM core, take the profile lock, open or create the
// profile, then route between screens by the URL hash. The chat list stays
// in the side pane; every other screen goes in the main pane. Narrow windows
// show one pane at a time (style.css).

import init, { open_state, seal_state } from '../pkg/qxp_wasm.js';
import { Engine, holdLock, persistStorage } from './engine.js';
import { IdbStore, SETTING_UNREAD, summary } from './store.js';
import { Model } from './model.js';
import { h, fill } from './dom.js';
import { NOTIFY, NOTIFY_TEXT, PUSH, applyAccent, debugLog, sharesPresence, closeSheet, fetchVersion, goBack, messageSound, reactionSound, refreshStamps, setTextSize, sheet, parseRoute } from './ui.js';
import { onboarding, provision } from './screens/onboarding.js';
import { inviteInHash } from './qr.js';
import { chats, search } from './screens/chats.js';
import { chat, info } from './screens/chat.js';
import { add, contacts, editGroup, invite, newGroup } from './screens/people.js';
import { settings } from './screens/settings.js';
import { bootMark, measure, startRecord } from './metrics.js';
import { loadLabels, t } from './i18n.js';

/** @typedef {import('./ui.js').App} App */
/** @typedef {import('./ui.js').Screen} Screen */

await loadLabels();
bootMark('module');

document.querySelector('.booting')?.setAttribute('aria-label', t('main.loading'));
const root = /** @type {HTMLElement} */ (document.getElementById('app'));
const toasts = /** @type {HTMLElement} */ (document.getElementById('toasts'));

/** @param {string} message */
function toast(message) {
  const el = h('div', { class: 'toast', role: 'status' }, message);
  toasts.append(el);
  setTimeout(() => el.remove(), 4000);
}

// The desktop app tells where a download was saved (crates/qxp-app): the
// path in a toast, as the browser cannot show it.
if (/** @type {{ qxpApp?: boolean }} */ (globalThis).qxpApp) {
  window.addEventListener('qxp-download', (e) => toast(t('download.saved', { path: /** @type {CustomEvent<string>} */ (e).detail })));
}

/** Errors shown in the last minute. @type {Set<string>} */
const reported = new Set();

/**
 * Shows an unexpected error on screen, where it can be photographed on a
 * phone without developer tools. The same text shows at most once a minute.
 * @param {unknown} e
 */
function report(e) {
  const err = e instanceof Error ? e : null;
  const text = t('main.wentWrong', { error: err ? err.message : String(e) });
  if (reported.has(text)) return;
  reported.add(text);
  setTimeout(() => reported.delete(text), 60000);
  const where = err?.stack?.split('\n').slice(0, 3).join('\n');
  debugLog(`error: ${err ? err.message : String(e)}${where ? ` at ${where.split('\n').find((l) => l.includes(':')) ?? ''}` : ''}`);
  const el = h('div', { class: 'toast error-toast', role: 'alert', onclick: () => el.remove() }, text, where && h('pre', null, where));
  toasts.append(el);
  setTimeout(() => el.remove(), 15000);
}
setTextSize();
applyAccent();
/**
 * Whether an error event came from this app's own script. The app has no
 * inline script (its CSP forbids one), so an error whose file is the page
 * itself is an injected or extension script's, and one with no file is a
 * cross-origin script's ("Script error." in both Safari and Chromium).
 * @param {string} file
 */
function own(file) {
  if (!file) return false;
  try {
    const u = new URL(file, location.href);
    return u.origin === location.origin && u.pathname !== '/';
  } catch {
    return false;
  }
}
window.addEventListener('error', (e) => {
  if (own(e.filename)) report(e.error ?? e.message);
});
window.addEventListener('unhandledrejection', (e) => report(e.reason));
// iOS Safari ignores user-scalable=no; its pinch starts with gesturestart.
document.addEventListener('gesturestart', (e) => e.preventDefault());
// Right-click is a long press: what has a menu opens it (ui.js onHold); the
// browser's own menu only in fields, for paste and spelling.
document.addEventListener('contextmenu', (e) => {
  if (!(e.target instanceof Element && e.target.closest('input, textarea'))) e.preventDefault();
});
// Like a native app: links and images don't drag. Selected text still does.
document.addEventListener('dragstart', (e) => {
  if (e.target instanceof Element && !e.target.closest('input, textarea')) e.preventDefault();
});

/** The icon with a red dot, drawn once. @type {Promise<string> | null} */
let dotted = null;
/** Whether the dot should show now. */
let wantDot = false;

/** Shows a red dot on the tab icon while there are unread messages. @param {boolean} unread */
function favicon(unread) {
  const link = /** @type {HTMLLinkElement | null} */ (document.querySelector('link[rel=icon]'));
  wantDot = unread;
  if (!link) return;
  if (!unread) {
    if (link.getAttribute('href') !== 'icon.svg') link.href = 'icon.svg';
    return;
  }
  dotted ??= new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const c = document.createElement('canvas');
      c.width = c.height = 64;
      const g = /** @type {CanvasRenderingContext2D} */ (c.getContext('2d'));
      g.drawImage(img, 0, 0, 64, 64);
      g.fillStyle = '#ff3b30';
      g.strokeStyle = '#fff';
      g.lineWidth = 3.5;
      g.beginPath();
      g.arc(50, 14, 13, 0, 2 * Math.PI);
      g.fill();
      g.stroke();
      resolve(c.toDataURL('image/png'));
    };
    img.src = 'icon.svg';
  });
  dotted.then((url) => {
    // Read again: the dot may be gone by now.
    if (wantDot) link.href = url;
  });
}

/** The shown notification per conversation. @type {Map<string, Notification>} */
const shown = new Map();

/**
 * Notifies of a new message while qxp is in the background. Not from this
 * profile, not in a muted chat, not from the backlog a new device reads.
 * @param {App} app
 * @param {import('./store.js').Message} m
 */
function notify(app, m) {
  if (localStorage.getItem(NOTIFY) !== '1' || !('Notification' in window) || Notification.permission !== 'granted') return;
  if (document.visibilityState === 'visible' || m.sender === app.model.me || m.notice || Date.now() - m.created_at > 10 * 60000) return;
  const c = app.model.conversation(m.conversation);
  if (!c || app.model.isMuted(c.id)) return;
  try {
    // One per chat: a newer message replaces the shown one. Closed by hand,
    // not by `tag`: Brave shows a notification replacing a tagged one
    // silently, even with `renotify`.
    shown.get(m.conversation)?.close();
    const body = localStorage.getItem(NOTIFY_TEXT) === '0' ? t('main.newMessage') : summary(m).slice(0, 200);
    const n = new Notification(c.title, { body, icon: 'icons/icon-192.png' });
    shown.set(m.conversation, n);
    n.onclose = () => shown.get(m.conversation) === n && shown.delete(m.conversation);
    n.onclick = () => {
      window.focus();
      app.go(`#/chat/${m.conversation}`);
      n.close();
    };
  } catch {
    // Some browsers (iOS) only notify through a service worker.
  }
}

/**
 * Notifies a contact request (§3.4) while qxp is in the background; a tap
 * opens the chat list, where it is answered.
 * @param {App} app @param {string} sender
 */
function notifyRequest(app, sender) {
  if (localStorage.getItem(NOTIFY) !== '1' || !('Notification' in window) || Notification.permission !== 'granted') return;
  if (document.visibilityState === 'visible') return;
  const r = app.model.requests().find((x) => x.profile === sender);
  if (!r) return;
  try {
    const n = new Notification(r.name || t('main.someone'), { body: t('main.wantsContact'), icon: 'icons/icon-192.png' });
    n.onclick = () => {
      window.focus();
      app.go('#/');
      n.close();
    };
  } catch {
    // Some browsers (iOS) only notify through a service worker.
  }
}

/**
 * Notifies a history request to this device (§5.5) while qxp is in the
 * background; a tap opens the chat list, where it is answered.
 * @param {App} app @param {string} request
 */
function notifyHistory(app, request) {
  if (localStorage.getItem(NOTIFY) !== '1' || !('Notification' in window) || Notification.permission !== 'granted') return;
  if (document.visibilityState === 'visible') return;
  const s = app.model.state;
  const ask = s.history_requests.find((a) => a.id === request);
  if (!ask) return;
  const from = s.devices.find((d) => d.id === ask.from)?.name || t('main.anotherDevice');
  try {
    const n = new Notification(from, { body: t('main.asksMessages'), icon: 'icons/icon-192.png' });
    n.onclick = () => {
      window.focus();
      app.go('#/');
      n.close();
    };
  } catch {
    // Some browsers (iOS) only notify through a service worker.
  }
}

/**
 * Sounds when someone reacts to one of the user's messages while qxp is in
 * view: not for removed reactions, muted chats, or the backlog of a
 * device catching up.
 * @param {App} app @param {import('./engine.js').Change} c
 */
function reacted(app, c) {
  const m = app.model;
  if (c.kind !== 'reaction' || !c.emoji || c.sender === m.me || document.visibilityState !== 'visible') return;
  if (Date.now() - c.created_at > 60000 || m.replied(c.conversation, c.target)?.sender !== m.me) return;
  const conv = m.conversation(c.conversation);
  if (conv && !m.isMuted(conv.id)) reactionSound();
}

/**
 * Sounds for a new message while qxp is in view: not from this profile, not
 * in muted chats, not the backlog of a device catching up.
 * @param {App} app @param {import('./store.js').Message} m
 */
function arrived(app, m) {
  if (document.visibilityState !== 'visible' || m.sender === app.model.me || m.notice) return;
  if (Date.now() - m.created_at > 60000) return;
  if (app.model.conversation(m.conversation) && !app.model.isMuted(m.conversation)) messageSound();
}

/** An invitation from a scanned link, for the Add contact screen next shown. */
let pending = '';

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
    case 'edit':
      if (id && app.model.group(id)?.owner === app.model.me) return editGroup(app, id);
      break;
    case 'archived':
      return chats(app, true);
    case 'search':
      return search(app);
    case 'contacts':
      return contacts(app);
    case 'invite':
      return invite(app);
    case 'add': {
      const invite = pending;
      pending = '';
      return add(app, invite);
    }
    case 'new-group':
      return newGroup(app);
    case 'settings':
      return settings(app);
  }
  return null;
}

/** Open now, or opened from one: the push notifications have done their job. */
function closeNotifications() {
  navigator.serviceWorker
    ?.getRegistration()
    .then((r) => r?.getNotifications())
    .then((ns) => ns?.forEach((n) => n.close()))
    .catch(() => {});
}

/** @param {Engine} engine @param {boolean} persisted */
async function run(engine, persisted) {
  const model = await Model.load(engine);
  bootMark('model');
  /** @type {App} */
  const app = { model, engine, toast, persisted, go: (path) => (location.hash = path) };
  /** @type {Screen | null} */
  let screen = null;
  const list = chats(app);
  const main = h('div', { class: 'pane main' });
  const layout = h('div', { class: 'layout' }, h('div', { class: 'pane side' }, list.el), main);
  fill(root, layout);
  bootMark('layout');

  // A history entry's depth in qxp (ui.js goBack): one more than the
  // entry it was added after; kept by the entry when going back to it.
  let depth = 0;
  if (typeof history.state?.depth !== 'number') history.replaceState({ depth: 0 }, '');
  function show() {
    const t0 = performance.now();
    if (typeof history.state?.depth !== 'number') history.replaceState({ depth: depth + 1 }, '');
    depth = history.state.depth;
    closeSheet();
    screen?.dispose?.();
    const parts = parseRoute(location.hash);
    const page = parts[0] || 'home';
    try {
      screen = route(app, parts);
    } catch (e) {
      screen = null;
      report(e);
    }
    const routed = performance.now();
    // A screen gone since (a removed chat, say): back past it.
    if (!screen && location.hash.replace(/^#\/?/, '') !== '') goBack('#/');
    layout.classList.toggle('detail', !!screen);
    fill(main, screen ? screen.el : h('div', { class: 'placeholder' }, t('main.selectChat')));
    list.update?.();
    const done = performance.now();
    measure('ui.route', routed - t0, { p: page });
    measure('ui.show', done - t0, { p: page });
  }
  window.addEventListener('hashchange', () => {
    // An invitation scanned while qxp is open, as at boot: to Add contact,
    // with the link out of the address bar.
    const invited = inviteInHash(location.hash);
    if (invited) {
      pending = invited;
      history.replaceState({ depth }, '', '#/add');
    }
    show();
  });
  // Title, favicon dot and app icon badge: once at start, then on every change.
  let savedUnread = -1;
  function syncUnread() {
    const unread = model.totalUnread();
    // A chat marked unread (chats.js): the app icon shows an empty badge.
    // A muted chat is as quiet here as it is in the count above.
    const marked = model.conversations().some((c) => c.marked && !model.isMuted(c.id));
    document.title = unread ? `(${unread}) qxp` : 'qxp';
    favicon(unread > 0 || marked);
    if ('setAppBadge' in navigator) {
      if (unread > 0) navigator.setAppBadge(unread).catch(() => {});
      else if (marked) navigator.setAppBadge().catch(() => {});
      else navigator.clearAppBadge?.().catch(() => {});
    }
    // For the service worker, which adds what arrives while qxp is closed.
    if (unread !== savedUnread) engine.setDeviceSetting(SETTING_UNREAD, (savedUnread = unread)).catch(() => {});
  }
  // The accent the user picked on any of its devices (§5.2).
  // No accent set means the default, not the one remembered here.
  applyAccent(engine.state.settings?.accent ?? null);
  model.onChange((changed) => {
    const t0 = performance.now();
    applyAccent(engine.state.settings?.accent ?? null);
    const t1 = performance.now();
    list.update?.(changed);
    const t2 = performance.now();
    screen?.update?.(changed);
    const t3 = performance.now();
    syncUnread();
    measure('ui.change', performance.now() - t0, {
      c: changed && Array.isArray(changed.keys) ? changed.keys.length : 0,
      acc: Math.round(t1 - t0),
      list: Math.round(t2 - t1),
      scr: Math.round(t3 - t2),
    });
  });
  engine.on((e) => {
    if (e.type === 'message') (notify(app, e.message), arrived(app, e.message));
    if (e.type === 'contact_request') notifyRequest(app, e.sender);
    if (e.type === 'history_request') notifyHistory(app, e.request);
    if (e.type === 'change') reacted(app, e.change);
    if (e.type === 'request_failed') debugLog(`refused: ${e.status}${e.body ? ` ${e.body}` : ''} (${e.kind})`);
    if (e.type === 'read_failed') debugLog(`read refused: ${e.status}${e.body ? ` ${e.body}` : ''}`);
    // Nothing more is saved or read (engine.js #persist): the user must
    // reload, from the last good save.
    if (e.type === 'save_failed') {
      closeSheet();
      fill(
        root,
        h(
          'main',
          { class: 'onboarding' },
          h('h1', null, t('main.saveFailedTitle')),
          h('p', null, t('main.saveFailedBody')),
          h('button', { class: 'button primary', onclick: () => location.reload() }, t('common.reload')),
        ),
      );
    }
    if (e.type === 'request_failed' && e.kind === 'contact_request' && e.status === 409) toast(t('main.tooManyRequests'));
    else if (e.type === 'request_failed' && e.status === 401) {
      if (e.kind === 'invitation') toast(t('main.invitationInvalid'));
      else if (e.kind === 'peer' || e.kind === 'contact_request') toast(t('main.refused'));
      // Own-mailbox and stale-group refusals: setup and self-healing cases.
    }
  });
  document.addEventListener('visibilitychange', () => {
    // In the background, pushes notify (sw.js); without them, this page
    // reads on and notifies itself.
    if (document.visibilityState === 'hidden') {
      present(false);
      if (localStorage.getItem(PUSH) === '1') engine.away();
    }
    if (document.visibilityState === 'visible') {
      const t0 = performance.now();
      model.prune().catch(report);
      closeNotifications();
      engine.back();
      engine.kick();
      present(true);
      refreshStamps();
      list.update?.();
      screen?.update?.();
      checkVersion();
      measure('ui.resume', performance.now() - t0);
    }
  });
  // The user is here while the page is shown and focused and was used in
  // the last 2 minutes: then no device of the profile is pushed (§6).
  let used = Date.now();
  const here = () => engine.here(document.visibilityState === 'visible' && document.hasFocus() && Date.now() - used < 120_000);
  for (const e of ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart']) window.addEventListener(e, () => ((used = Date.now()), here()), { capture: true, passive: true });
  for (const e of ['focus', 'blur']) window.addEventListener(e, here);
  document.addEventListener('visibilitychange', here);
  setInterval(here, 15_000);
  here();
  window.addEventListener('online', () => (debugLog('network online'), engine.kick()));
  window.addEventListener('offline', () => debugLog('network offline'));

  // iOS keeps the page its full height under the keyboard and scrolls it
  // to follow the caret, so the whole app moved with every line typed.
  // The app fills just what is visible, and the page never scrolls.
  const vv = window.visualViewport;
  if (vv) {
    const fit = () => {
      if (Math.abs(vv.scale - 1) > 0.01) return;
      document.documentElement.style.setProperty('--app-height', `${Math.round(vv.height)}px`);
      if (window.scrollY || vv.offsetTop) window.scrollTo(0, 0);
    };
    vv.addEventListener('resize', fit);
    vv.addEventListener('scroll', fit);
    // The page's own scroll comes first: undone there, before it is drawn.
    window.addEventListener('scroll', fit);
    fit();
  }

  // A page left open across a deploy offers to reload, over any screen.
  // The page's own version is the server's when it started.
  const started = fetchVersion();
  /** @type {string | null} */
  let version = null;
  started.then((v) => {
    version = v;
    debugLog(`start ${v ?? 'development'}, storage ${persisted ? 'kept' : 'may be cleared'}, push ${localStorage.getItem(PUSH) === '1' ? 'on' : 'off'}`);
  });
  // Asked again at the next check unless the user chose Later: moving to
  // another screen closes the dialog too.
  let later = false;
  /** @type {HTMLElement | null} */
  let asking = null;
  async function checkVersion() {
    const [mine, now] = await Promise.all([started, fetchVersion()]);
    if (mine && now && now !== mine && !later && !asking?.isConnected) {
      debugLog(`update offered ${mine} to ${now}`);
      asking = h('h3', { class: 'section-title' }, t('main.updateTitle'));
      sheet((close) => [
        asking,
        h('p', null, t('main.updateAvailable')),
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: () => ((later = true), close()) }, t('common.later')),
          h('button', { class: 'button primary grow', onclick: () => location.reload() }, t('common.reload')),
        ),
      ], { center: true });
    }
  }
  setInterval(checkVersion, 30 * 60000);
  // Messages past what this device keeps (Settings) go at start, in view,
  // and hourly.
  model.prune().catch(report);
  setInterval(() => model.prune().catch(report), 3600000);
  // Relative message times ("5 min") move on, and "online" turns into
  // "last seen".
  setInterval(() => {
    refreshStamps();
    screen?.update?.();
  }, 30000);
  // Online status (§5.4): on coming to the foreground, every 30 seconds
  // there, and on leaving; not when the user turned it off.
  /** @param {boolean} online */
  function present(online) {
    if (engine.state.relay?.ready && sharesPresence(engine.state)) engine.presence(online).catch(() => {});
  }
  setInterval(() => document.visibilityState === 'visible' && present(true), 30000);
  show();
  bootMark('first-render');
  syncUnread();
  // Listed among the profile's devices (§5.2), named once.
  engine.startDevice().catch(report);
  engine.start();
  bootMark('start');
  // Usable: after the first screen has had a chance to paint. The start row
  // is stored with the boot timeline up to here, whatever the version fetch
  // did by now.
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      bootMark('usable');
      startRecord({
        v: version ?? 'unknown',
        mode: matchMedia('(display-mode: standalone)').matches ? 'standalone' : 'browser',
        storage: persisted ? 'kept' : 'cleared',
        push: localStorage.getItem(PUSH) === '1' ? 'on' : 'off',
        chats: model.conversations().length,
      });
    }),
  );
  if (document.visibilityState === 'visible') (present(true), closeNotifications());
  // Pushes on: register the endpoint once connected and again after a
  // relay move, as the browser may have renewed it or the mailbox changed.
  if ('serviceWorker' in navigator) {
    /** @type {string | null} */
    let pushOrigin = null;
    engine.on(() => {
      if (localStorage.getItem(PUSH) !== '1' || !engine.state.relay?.ready) {
        pushOrigin = null;
        return;
      }
      const origin = engine.state.relay.origin;
      if (origin === pushOrigin) return;
      pushOrigin = origin;
      navigator.serviceWorker
        .register('sw.js', { type: 'module' })
        .then((reg) => engine.pushOn(reg))
        .catch((e) => debugLog(`push setup failed: ${e}`));
    });
  }
}

async function main() {
  // The core first: nothing before Engine.open needs it, so it downloads
  // and compiles while the steps below run. Handled where awaited.
  const core = init();
  core.catch(() => {});
  core.then(
    () => bootMark('wasm'),
    () => bootMark('wasm-failed'),
  );
  // The service worker only receives pushes (sw.js); without pushes there
  // is none, and one an earlier version installed goes.
  if (localStorage.getItem(PUSH) !== '1')
    navigator.serviceWorker?.getRegistrations().then((rs) => rs.forEach((r) => r.unregister())).catch(() => {});
  if (!(await holdLock())) {
    bootMark('locked-other-tab');
    fill(root, h('main', { class: 'onboarding' }, h('h1', null, t('main.lockedTitle')), h('p', null, t('main.lockedBody'))));
    return;
  }
  bootMark('lock');
  const persisted = await persistStorage();
  bootMark('storage');
  const store = await IdbStore.open('qxp', stateCrypt());
  bootMark('idb');
  await core;
  bootMark('wasm-ready');
  // Local development: a relay on this machine speaks plain http, when the
  // app itself came over plain http too (a page on https keeps https).
  const opts = { plainHttp: location.protocol === 'http:' && ['localhost', '127.0.0.1'].includes(location.hostname), log: debugLog };
  // An invitation link a phone scanned (the QR on the invitation screen):
  // `#/join/<invitation>`. Out of the address bar, kept for the form.
  const scanned = inviteInHash(location.hash) ?? '';
  if (scanned) history.replaceState(null, '', '#/');
  const opened = await Engine.open(store, opts);
  bootMark('engine');
  const engine = opened ?? (await onboarding(root, store, opts));
  if (!opened) bootMark('onboarded');
  const relay = engine.state.relay;
  // No relay yet, or one that refused the record with nothing left to send.
  if (!relay || (!relay.ready && !engine.state.queued)) await provision(root, engine, scanned);
  // Already on qxp: the invitation is the next contact to add.
  else if (opened && scanned) {
    pending = scanned;
    history.replaceState({ depth: 0 }, '', '#/add');
  }
  bootMark('provisioned');
  await run(engine, persisted);
}

/**
 * The desktop app (crates/qxp-app) gives the page a key from the system
 * keyring: the saved state is then encrypted with it. Browsers give none.
 * @returns {import('./store.js').StateCrypt | null}
 */
function stateCrypt() {
  const hex = /** @type {{ qxpStateKey?: unknown }} */ (globalThis).qxpStateKey;
  if (typeof hex !== 'string' || !/^[0-9a-f]{64}$/.test(hex)) return null;
  const key = Uint8Array.from(/** @type {string[]} */ (hex.match(/../g)), (b) => parseInt(b, 16));
  return { seal: (state) => seal_state(key, state), open: (sealed) => open_state(key, sealed) };
}

main().catch(async (e) => {
  // Nothing to wipe on a device that never saved a profile: a boot that
  // fails before one exists (the core, the store's open) says only this.
  const wipeable = await (async () => {
    try {
      const s = await IdbStore.open('qxp');
      try {
        return await s.hasState();
      } finally {
        s.db.close();
      }
    } catch {
      return false;
    }
  })();
  const startOver = h('button', { class: 'button wide' }, t('main.startOver'));
  startOver.addEventListener('click', async () => {
    if (!confirm(t('main.startOverConfirm'))) return;
    for (const k of Object.keys(localStorage)) if (k.startsWith('qxp')) localStorage.removeItem(k);
    try {
      await IdbStore.destroy('qxp');
    } catch (e) {
      fill(root, h('main', { class: 'onboarding flow' }, h('h1', null, t('main.startOverFailed')), h('p', { class: 'error' }, String(e))));
      return;
    }
    location.reload();
  });
  fill(
    root,
    h(
      'main',
      { class: 'onboarding flow' },
      h('div', { class: 'logo', 'aria-hidden': 'true' }),
      h('h1', null, t('main.startFailed')),
      h('p', { class: 'error' }, String(e)),
      h('button', { class: 'button primary wide', onclick: () => location.reload() }, t('common.reload')),
      ...(wipeable ? [h('p', { class: 'wipe-warning' }, t('main.startOverWarning')), startOver] : []),
    ),
  );
});
