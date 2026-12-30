// Shared UI pieces: the app context, headers, dialogs, formatting, the debug
// log, accent colors, notifications/push text, and text size.

import { h, icon } from './dom.js';
import { viewer } from './viewer.js';
import { bounds } from './engine.js';
import { logLine, summary } from './store.js';
import { metricsText } from './metrics.js';
import { t, locale } from './i18n.js';

/** @typedef {import('./model.js').Model} Model */
/** @typedef {import('./engine.js').Engine} Engine */

/**
 * A screen: its element, an optional `update` run after every change, and
 * an optional `dispose` run when it is left.
 * @typedef {{ el: HTMLElement, update?: (changed?: { keys: string[], conversations: string[] } | null) => void, dispose?: () => void }} Screen
 */

/**
 * @typedef {object} App
 * @property {Model} model
 * @property {Engine} engine
 * @property {(path: string) => void} go Navigates to a `#/` path.
 * @property {(message: string) => void} toast
 * @property {boolean} persisted Whether the browser agreed to keep the data.
 */

// Back is one thing, whether tapped or swiped: the back link goes back in
// the browser's history, as a swipe does, instead of adding an entry,
// which made back and forth go in circles. Each entry's state holds its
// depth in qxp (main.js show); at depth 0 nothing in qxp is behind it.
let backing = false;
if (typeof addEventListener === 'function') addEventListener('popstate', () => (backing = false));

/** Shows `target` in place of the current screen, adding no history entry. @param {string} target */
export function replaceRoute(target) {
  history.replaceState({ depth: history.state?.depth ?? 0 }, '', target);
  dispatchEvent(new HashChangeEvent('hashchange'));
}

/**
 * Goes back, as a swipe does; with nothing in qxp behind, shows `target`
 * in place instead. Once until the way back is done, however often called.
 * @param {string} target
 */
export function goBack(target) {
  if (backing) return;
  if ((history.state?.depth ?? 0) > 0) {
    backing = true;
    history.back();
  } else replaceRoute(target);
}

/**
 * A top bar with an optional back link and buttons.
 * @param {string} title
 * @param {{ back?: string, actions?: import('./dom.js').Child[], onTitle?: () => void }} [opts]
 */
export function header(title, opts = {}) {
  return h(
    'header',
    { class: 'bar' },
    // A back link to the chat list is hidden where the list is always shown.
    opts.back != null &&
      h(
        'a',
        {
          class: opts.back === '#/' ? 'icon home' : 'icon',
          href: opts.back,
          'aria-label': t('common.back'),
          onclick: (/** @type {Event} */ e) => (e.preventDefault(), goBack(/** @type {string} */ (opts.back))),
        },
        icon('back'),
      ),
    opts.onTitle
      ? h('button', { class: 'title', onclick: opts.onTitle }, title)
      : h('h1', { class: 'title' }, title),
    h('div', { class: 'actions' }, opts.actions ?? []),
  );
}

/** A link styled as a button. @param {string} href @param {string} label @param {string} [cls] */
export const linkButton = (href, label, cls = 'button') => h('a', { class: cls, href }, label);

/** One emoji: a pictograph or flag, with its modifiers and joiners. */
const EMOJI = /^(\p{Extended_Pictographic}|\p{Regional_Indicator}|[#*0-9]\uFE0F?\u20E3)/u;
const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

/**
 * How many emojis a message is made of, if it is only 1 to 3 emojis (spaces
 * allowed); else 0. Such messages are shown big.
 * @param {string} text
 */
export function emojiOnly(text) {
  let n = 0;
  for (const { segment } of graphemes.segment(text)) {
    if (/^\s+$/.test(segment)) continue;
    if (!EMOJI.test(segment) || ++n > 3) return 0;
  }
  return n;
}

/**
 * The deployed version (scripts/deploy-relay.sh writes version.txt), or
 * null in development or offline.
 * @returns {Promise<string | null>}
 */
export const fetchVersion = () =>
  fetch('version.txt', { cache: 'no-store' })
    .then((r) => (r.ok ? r.text() : null))
    .then((v) => v?.trim() || null)
    .catch(() => null);

/** localStorage key: the text size, a factor of the browser's. */
const TEXT_SIZE = 'qxp.text-size';
/** The text sizes Settings offers: their label keys. */
export const TEXT_SIZES = /** @type {const} */ ([
  ['ui.size.small', 0.9],
  ['ui.size.default', 1],
  ['ui.size.large', 1.15],
  ['ui.size.larger', 1.3],
]);

/** The chosen text size factor. */
export const textSize = () => Number(localStorage.getItem(TEXT_SIZE)) || 1;

/**
 * Scales all text (style.css sizes text in rem), keeping the browser's own
 * text size as the base. Without a factor, applies the saved one.
 * @param {number} [factor]
 */
export function setTextSize(factor) {
  if (factor !== undefined) {
    if (factor === 1) localStorage.removeItem(TEXT_SIZE);
    else localStorage.setItem(TEXT_SIZE, String(factor));
  }
  if (typeof document !== 'undefined') document.documentElement.style.fontSize = `${textSize() * 100}%`;
}

/** localStorage key: '0' when notifications while closed hide the text. */
export const NOTIFY_TEXT = 'qxp.notify-text';

/** localStorage key: '1' when pushes are on (notified while closed). */
export const PUSH = 'qxp.push';

/** localStorage key: notifications are on. */
export const NOTIFY = 'qxp.notify';

/** localStorage key: '0' when sounds are off. */
export const SOUNDS = 'qxp.sounds';

/** A labeled input: the label text above the field. @param {string} label @param {HTMLElement} input */
export const field = (label, input) => h('label', { class: 'field' }, h('span', null, label), input);

/**
 * A collapsed section: `summary` opens it.
 * @param {string} summary
 * @param {...import('./dom.js').Child} children
 */
export const disclosure = (summary, ...children) =>
  h('details', { class: 'disclosure' }, h('summary', null, summary), h('div', { class: 'flow' }, children));

/**
 * A titled group of rows.
 * @param {string | null} title
 * @param {...import('./dom.js').Child} rows
 */
export const section = (title, ...rows) =>
  h('section', { class: 'section flow' }, title && h('h3', { class: 'section-title' }, title), h('div', { class: 'group' }, rows));

/** An on/off switch row. @param {string} label @param {boolean} on @param {(on: boolean) => void} onchange */
export function switchRow(label, on, onchange) {
  const box = h('input', { type: 'checkbox', class: 'switch', checked: on });
  box.addEventListener('change', () => onchange(box.checked));
  return h('label', { class: 'row' }, h('span', { class: 'grow' }, label), box);
}

/**
 * A button that runs an async action, shows errors, and is disabled while
 * the action runs.
 * @param {App} app
 * @param {string} label
 * @param {() => Promise<unknown> | unknown} action
 * @param {{ class?: string, confirm?: string }} [opts]
 */
export function actionButton(app, label, action, opts = {}) {
  const b = h('button', {
    class: opts.class ?? 'button',
    onclick: async () => {
      if (opts.confirm && !(await ask(opts.confirm, label, (opts.class ?? '').includes('danger')))) return;
      // Disabling a focused button drops focus to the page; put it back after.
      const hadFocus = document.activeElement === b;
      b.disabled = true;
      try {
        await action();
      } catch (e) {
        app.toast(explain(e));
      } finally {
        b.disabled = false;
        if (hadFocus && b.isConnected && document.activeElement === document.body) b.focus({ preventScroll: true });
      }
    },
  });
  b.textContent = label;
  return b;
}

/** @type {(() => void) | null} */
let openSheet = null;

/** Closes the open sheet, if any. */
export const closeSheet = () => openSheet?.();

/**
 * A panel over the screen: at the bottom on phones and centered on wide
 * screens, or with `center` centered on all, or with an `anchor`, a popover
 * next to that element. Tapping outside it or Escape closes it; so does
 * opening another. It takes the focus, keeps it (the app behind is inert),
 * and gives it back when closed.
 * Screen readers name it by `label`, else by its heading if it starts
 * with one.
 * @param {(close: () => void) => import('./dom.js').Child} build its content
 * @param {{ anchor?: Element, center?: boolean, label?: string, onClose?: () => void }} [opts]
 * @returns {() => void} close
 */
export function sheet(build, opts = {}) {
  closeSheet();
  const before = document.activeElement;
  // What is behind takes no focus or clicks while the sheet is open.
  const app = document.getElementById('app');
  const backdrop = h('div', { class: opts.anchor ? 'sheet-backdrop clear' : opts.center ? 'sheet-backdrop center' : 'sheet-backdrop' });
  const onKey = (/** @type {KeyboardEvent} */ e) => e.key === 'Escape' && close();
  function close() {
    if (!backdrop.isConnected) return;
    backdrop.remove();
    document.removeEventListener('keydown', onKey);
    if (app) app.inert = false;
    if (openSheet === close) openSheet = null;
    if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
    opts.onClose?.();
  }
  backdrop.addEventListener('click', (e) => e.target === backdrop && close());
  const panel = h('div', { class: opts.anchor ? 'sheet popover flow' : 'sheet flow', role: 'dialog', 'aria-modal': 'true', tabindex: '-1' }, build(close));
  const label = opts.label ?? (panel.firstElementChild?.matches('h3') ? panel.firstElementChild.textContent : null);
  if (label) panel.setAttribute('aria-label', label);
  backdrop.append(panel);
  document.addEventListener('keydown', onKey);
  document.body.append(backdrop);
  if (app) app.inert = true;
  if (opts.anchor) place(panel, opts.anchor);
  // The panel itself, not a field in it: that would open the keyboard.
  panel.focus({ preventScroll: true });
  openSheet = close;
  return close;
}

/**
 * Asks before an action, in a dialog in the middle of the screen: the
 * question, Cancel, and a button named for the action.
 * @param {string} question @param {string} action its button's label
 * @param {boolean} [danger] whether the action destroys something
 * @returns {Promise<boolean>} whether the user went ahead
 */
export function ask(question, action, danger = false) {
  return new Promise((resolve) => {
    let ok = false;
    sheet(
      (close) => [
        h('p', null, question),
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: close }, t('common.cancel')),
          h('button', { class: danger ? 'button grow danger' : 'button grow primary', onclick: () => ((ok = true), close()) }, action),
        ),
      ],
      { center: true, label: action, onClose: () => resolve(ok) },
    );
  });
}

/** How long a chat can be muted for: the label keys. */
const MUTE = /** @type {const} */ ([
  ['ui.mute.hour', 3600e3],
  ['ui.mute.hours4', 4 * 3600e3],
  ['ui.mute.hours8', 8 * 3600e3],
  ['ui.mute.day', 24 * 3600e3],
  ['ui.mute.week', 7 * 24 * 3600e3],
  ['ui.mute.always', 0],
]);

/**
 * Asks for how long to mute a chat, then mutes it.
 * @param {App} app @param {import('./model.js').Conversation} c @param {Element} [anchor]
 */
export function muteMenu(app, c, anchor) {
  sheet((close) => [
    h('h3', { class: 'section-title' }, t('ui.mute.title', { title: c.title })),
    h(
      'div',
      { class: 'group' },
      MUTE.map(([label, ms]) => menuItem(app, close, t(label), 'muted', () => app.model.setMuted(c.id, ms ? Date.now() + ms : true))),
    ),
  ], { anchor });
}

/**
 * Puts a popover below its anchor, or above when there is no room, on the
 * anchor's side (own messages and the + button are on the right), inside
 * the window.
 * @param {HTMLElement} panel
 * @param {Element} anchor
 */
function place(panel, anchor) {
  const gap = 8;
  const a = anchor.getBoundingClientRect();
  const p = panel.getBoundingClientRect();
  let top = a.bottom + gap;
  if (top + p.height > innerHeight - gap) top = a.top - gap - p.height;
  top = Math.max(gap, Math.min(top, innerHeight - gap - p.height));
  let left = anchor.closest('.msg.mine, .fab') ? a.right - p.width : a.left;
  left = Math.max(gap, Math.min(left, innerWidth - gap - p.width));
  panel.style.top = `${top}px`;
  panel.style.left = `${left}px`;
}

/** The status of the failed relay answer, or "no answer". @param {{ engine: { downStatus: number } }} app */
export const downCode = (app) => (app.engine.downStatus ? String(app.engine.downStatus) : t('ui.noAnswer'));

/** The host of the relay that failed: a peer's relay may be the one down. @param {{ engine: { downOrigin: string } }} app */
export const downHost = (app) => {
  try {
    return new URL(app.engine.downOrigin).host;
  } catch {
    return app.engine.downOrigin;
  }
};

/**
 * A label whose `{code}` and `{origin}` are shown apart: the relay's answer
 * or that none came, and the relay it came from (§5.4).
 * @param {import('./i18n.js').Key} key @param {{ engine: { downStatus: number, downOrigin: string } }} app
 */
export const downLabel = (app, key) => {
  const text = t(key, { code: '\u0000', origin: '\u0001' });
  return text.split(/(\u0000|\u0001)/).filter(Boolean).map((part) => {
    if (part === '\u0000') return h('span', { class: 'down-code' }, downCode(app));
    if (part === '\u0001') return h('span', { class: 'down-origin' }, downHost(app));
    return part;
  });
};

/** A short user-facing reason for a failed action. @param {unknown} e */
export function explain(e) {
  const s = e instanceof Error ? e.message : String(e);
  if (s.includes('NoRelay')) return t('ui.error.noRelay');
  if (s.includes('Unsynced')) return t('ui.error.unsynced');
  if (s.includes('UnknownPeer')) return t('ui.error.unknownPeer');
  if (s.includes('relay refused the file') || s.includes('relay refused the upload')) return t('ui.error.fileRefused');
  if (s.includes('relay refused to send the file')) return t('ui.error.fileSendRefused');
  if (s.includes('relay refused the photo')) return t('ui.error.photoRefused');
  if (s.includes('relay refused the picture')) return t('ui.error.pictureRefused');
  if (s.includes('relay refused the history')) return t('ui.error.historyRefused');
  if (s.includes('GIPHY answered')) return t('ui.error.giphy');
  if (s.includes('Unreachable')) return t('ui.error.unreachable');
  if (s.includes('own invitation')) return t('ui.error.ownInvitation');
  if (s.includes('NotOwner')) return t('ui.error.notOwner');
  if (s.includes('AlreadyProvisioned')) return t('ui.error.alreadyProvisioned');
  if (s.includes('IsOwner')) return t('ui.error.isOwner');
  if (s.includes('NotMember')) return t('ui.error.notMember');
  if (s.includes('UnknownGroup')) return t('ui.error.unknownGroup');
  const big = s.match(/TooLarge\("([^"]+)"\)/)?.[1];
  if (big === 'group members') return t('ui.error.groupTooBig');
  if (big === 'name') return t('ui.error.nameTooLong');
  if (big === 'bio') return t('ui.error.bioTooLong');
  if (big === 'text') return t('ui.error.textTooLong');
  if (big === 'settings') return t('ui.error.settingsTooLarge');
  if (big === 'avatar' || big === 'thumb') return t('ui.error.pictureTooLarge');
  if (s.includes('TooLarge')) return t('ui.error.tooLong');
  if (s.includes('own contact')) return t('ui.error.ownContact');
  if (s.includes('encrypted qxp backup') || s.includes('backup passphrase')) return t('settings.backup.invalid');
  if (s.includes('base64url') || s.includes('Decode') || s.includes('Invalid')) return t('ui.error.badToken');
  return s;
}

/** The first long base64url run in pasted text, or the trimmed text. @param {string} text */
export function token(text) {
  return text.match(/[A-Za-z0-9_-]{40,}/)?.[0] ?? text.trim();
}

/** @type {Intl.DateTimeFormat | null} */
let clock = null;
/** @type {Intl.DateTimeFormat | null} */
let longDayFmt = null;
/** @type {Intl.DateTimeFormat | null} */
let shortDateFmt = null;

// Made on first use: the dictionary is loaded after this module.
/** @returns {Intl.DateTimeFormat} */
const clockFmt = () => (clock ??= new Intl.DateTimeFormat(locale(), { hour: 'numeric', minute: '2-digit' }));
/** @param {number} ms */
export const time = (ms) => clockFmt().format(ms);
/** @param {number | Date} ms */
const longDay = (ms) => (longDayFmt ??= new Intl.DateTimeFormat(locale(), { weekday: 'long', day: 'numeric', month: 'long' })).format(ms);
/** @param {number | Date} ms */
const shortDate = (ms) => (shortDateFmt ??= new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'short', year: 'numeric' })).format(ms);
/** @type {Intl.DateTimeFormat | null} */
let monthYearFmt = null;
/** A month and a year, as in "chatting since". @param {number | Date} ms */
export const monthYear = (ms) => (monthYearFmt ??= new Intl.DateTimeFormat(locale(), { month: 'short', year: 'numeric' })).format(ms);

/**
 * A message's time: "now" under a minute, "5 min" under an hour, else the
 * clock time. Elements with `data-at` are refreshed by `refreshStamps`.
 * @param {number} ms
 */
function stamp(ms) {
  const min = Math.floor((Date.now() - ms) / 60000);
  return min < 1 ? t('ui.stamp.now') : min < 60 ? t('ui.stamp.min', { n: min }) : time(ms);
}

/**
 * A message's `stamp`, as wide as it will ever be: the clock time and the
 * widest "min" are laid under it, unseen. A prefix goes in every layer, so
 * the spare room is left of it, not between it and the stamp.
 * @param {number} ms
 * @param {string} [prefix]
 */
export const stampEl = (ms, prefix = '') =>
  h(
    'span',
    { class: 'stamp' },
    h('span', {}, prefix, h('span', { 'data-at': ms, title: time(ms) }, stamp(ms))),
    h('span', { 'aria-hidden': 'true' }, prefix + time(ms)),
    h('span', { 'aria-hidden': 'true' }, prefix + t('ui.stamp.min', { n: 59 })),
  );

/** Refreshes every `[data-at]` element's `stamp`. */
export function refreshStamps() {
  for (const e of document.querySelectorAll('[data-at]')) {
    const s = stamp(Number(/** @type {HTMLElement} */ (e).dataset.at));
    if (e.textContent !== s) e.textContent = s;
  }
}

/** @param {number} ms */
export function day(ms) {
  const d = new Date(ms);
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return t('ui.day.today');
  if (d.toDateString() === new Date(today.getTime() - 86_400_000).toDateString()) return t('ui.day.yesterday');
  return d.getFullYear() === today.getFullYear() ? longDay(d) : shortDate(d);
}

/**
 * A contact's status line from its newest presence (§5.4): online while it
 * said so less than a minute ago, else when it was last seen.
 * @param {{ online: boolean, at: number } | undefined} p
 */
export function seen(p) {
  if (!p) return '';
  if (p.online && Date.now() - p.at < 60000) return t('ui.seen.online');
  const d = new Date(p.at).toDateString();
  const yesterday = new Date(Date.now() - 86_400_000).toDateString();
  const on = d === new Date().toDateString() ? t('ui.seen.today') : d === yesterday ? t('ui.seen.yesterday') : shortDate(p.at);
  return t('ui.seen.last', { when: on, time: time(p.at) });
}

/** Whether this profile shares, and so sees, online status (§5.4); a synced setting. @param {{ settings?: Record<string, string> }} state */
export const sharesPresence = (state) => state.settings?.presence !== 'off';

/** A byte count as people read it: "320 MB". @param {number} n */
export function size(n) {
  if (n < 1e6) return `${Math.max(1, Math.round(n / 1e3))} KB`;
  if (n < 1e9) return `${(n / 1e6).toFixed(n < 1e7 ? 1 : 0)} MB`;
  return `${(n / 1e9).toFixed(1)} GB`;
}

/** Time for a list row: the time today, else the date. @param {number} ms */
export function when(ms) {
  return new Date(ms).toDateString() === new Date().toDateString() ? time(ms) : shortDate(ms);
}

/** A profile's avatar: a tap on a photo opens it. @param {HTMLElement} el @param {string | null | undefined} photo */
export const bigAvatar = (el, photo) => (photo && el.addEventListener('click', () => viewer([{ url: photoUrl(photo), fill: true }])), el);

/** A transfer's progress in one line. @param {string} what @param {import('./engine.js').Progress | null | undefined} p */
export function progressLine(what, p) {
  if (!p?.total) return `${what}…`;
  const pct = Math.floor((100 * p.done) / p.total);
  const files = p.files ? t('ui.progress.file', { n: Math.min(p.file + 1, p.files), total: p.files }) : '';
  return t('ui.progress.line', { what, pct, done: size(p.done), total: size(p.total), files });
}

/** The route parts of a hash like `#/chat/<id>/<focus>`. @param {string} hash */
export const parseRoute = (hash) => hash.replace(/^#\/?/, '').split('/');

/** The hash of a chat, with an optional focused message key. @param {string} id @param {string} [focus] */
export const chatPath = (id, focus) => (focus ? `#/chat/${id}/${focus}` : `#/chat/${id}`);

/** One of eight color classes, fixed per key. @param {string} seed */
export function hue(seed) {
  let n = 0;
  for (let i = 0; i < seed.length; i++) n = (n * 31 + seed.charCodeAt(i)) >>> 0;
  return `c${n % 8}`;
}

/**
 * A round badge with a name's first letter, colored by `seed`.
 * @param {string} name
 * @param {string} seed a profile key or group id
 * @param {string | null} [photo] their picture (base64url or object URL), shown instead
 */
export const avatar = (name, seed, photo = null) =>
  photo
    ? h('img', { class: 'avatar', src: photoUrl(photo), alt: '' })
    : h('span', { class: `avatar ${hue(seed)}`, 'aria-hidden': 'true' }, [...name][0]?.toUpperCase() ?? '?');

/** A URL for a picture: base64url (JPEG or WebP) or an object URL as is. @param {string} b64url */
export function photoUrl(b64url) {
  if (/^(blob|data):/.test(b64url)) return b64url;
  const b = b64url.replace(/-/g, '+').replace(/_/g, '/');
  // JPEG starts with ff d8 ff, "/9j/" in base64.
  const type = b.startsWith('/9j/') ? 'image/jpeg' : 'image/webp';
  return `data:${type};base64,${b}${'='.repeat((4 - (b.length % 4)) % 4)}`;
}

/** @param {string} s */
const esc = (s) => s.replace(/[&<>"]/g, (c) => `&${{ '&': 'amp', '<': 'lt', '>': 'gt', '"': 'quot' }[c]};`);

/**
 * A chat history as one readable HTML file: names, times, replies, edits,
 * and reactions, styled inline so it opens anywhere.
 * @param {Model} m
 * @param {{ title: string, messages: import('./store.js').Message[] }[]} chats
 */
export function historyHtml(m, chats) {
  const full = new Intl.DateTimeFormat(locale(), { dateStyle: 'medium', timeStyle: 'short' });
  // With the year: an export can span several.
  const dayFull = new Intl.DateTimeFormat(locale(), { dateStyle: 'full' });
  const body = chats.map(({ title, messages }) => {
    /** @type {string[]} */
    const out = [`<h2>${esc(title)}</h2>`];
    let lastDay = '';
    for (const msg of messages) {
      const d = new Date(msg.created_at).toDateString();
      if (d !== lastDay) out.push(`<h3>${esc(dayFull.format(msg.created_at))}</h3>`);
      lastDay = d;
      if (msg.notice) {
        out.push(`<p class="gone">${esc(m.notice(msg).join('. '))}</p>`);
        continue;
      }
      const reply = msg.reply_to && m.replied(msg.conversation, msg.reply_to);
      const reactions = m.reactions(msg).map((r) => `${esc(r.emoji)} ${r.from.map((k) => esc(m.name(k))).join(', ')}`);
      const deleted = esc(t('ui.export.deleted'));
      out.push(
        `<div class="msg${msg.sender === m.me ? ' mine' : ''}">`,
        `<div class="meta"><b>${esc(m.name(msg.sender))}</b> · ${esc(full.format(msg.created_at))}${msg.edited_at ? ` · ${esc(t('ui.export.edited'))}` : ''}</div>`,
        reply ? `<blockquote><b>${esc(m.name(reply.sender))}</b> ${esc(reply.deleted ? deleted : summary(reply))}</blockquote>` : '',
        msg.deleted ? `<p class="gone">${deleted}</p>` : `<p>${esc(summary(msg))}</p>`,
        reactions.length ? `<div class="meta">${reactions.join(' · ')}</div>` : '',
        '</div>',
      );
    }
    if (!messages.length) out.push(`<p class="gone">${esc(t('ui.export.empty'))}</p>`);
    return out.join('\n');
  });
  const title = esc(t('ui.export.title'));
  return `<!DOCTYPE html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<style>
body { max-width: 720px; margin: 0 auto; padding: 16px; font: 16px/1.4 system-ui, sans-serif; color: #111; }
h2 { margin-top: 32px; } h3 { margin: 24px 0 8px; color: #666; font-size: 13px; text-align: center; }
.msg { margin: 8px 0; padding: 8px 12px; border-radius: 12px; background: #f1f1f1; }
.msg.mine { background: #d6f5ea; }
.meta { color: #666; font-size: 13px; } p { margin: 4px 0 0; white-space: pre-wrap; overflow-wrap: anywhere; }
blockquote { margin: 4px 0 0; padding: 4px 8px; border-left: 3px solid #14c79a; color: #444; font-size: 14px; }
.gone { color: #888; font-style: italic; }
</style></head><body>
<h1>${title}</h1>
<p class="meta">${esc(t('ui.export.by', { name: m.name(m.me), at: full.format(Date.now()) }))}</p>
${body.join('\n')}
</body></html>
`;
}

/** The HEIC decoder (vendor/libheif, libheif-js 1.23.7), loaded on first use. @type {Promise<any> | null} */
let libheif = null;

/** Whether a file is HEIC or HEIF, by type or by name. @param {File | Blob} file */
const isHeic = (file) => /^image\/hei[cf]/i.test(file.type) || /\.hei[cf]$/i.test(file instanceof File ? file.name : '');

/** @param {HTMLCanvasElement} canvas @param {string} type @param {number} quality */
const toBlob = (canvas, type, quality) => new Promise((resolve) => canvas.toBlob(resolve, type, quality));

/**
 * A HEIC or HEIF picture as a canvas: the browser's own decoder, else
 * libheif, fetched only now. Throws when neither can read it.
 * @param {File | Blob} file @returns {Promise<HTMLCanvasElement>}
 */
async function heicCanvas(file) {
  const canvas = document.createElement('canvas');
  const ctx = /** @type {CanvasRenderingContext2D} */ (canvas.getContext('2d'));
  try {
    const img = await createImageBitmap(file);
    canvas.width = img.width;
    canvas.height = img.height;
    ctx.drawImage(img, 0, 0);
    img.close();
    return canvas;
  } catch {
    libheif ??= (async () => {
      const base = new URL('../vendor/libheif/', import.meta.url);
      const [wasmBinary] = await Promise.all([
        fetch(new URL('libheif.wasm', base)).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`libheif.wasm: ${r.status}`)))),
        new Promise((resolve, reject) => document.head.append(h('script', { src: new URL('libheif.js', base).href, onload: resolve, onerror: reject }))),
      ]);
      // Given the binary, the module is ready at once.
      return /** @type {any} */ (globalThis).libheif({ wasmBinary });
    })().catch((e) => {
      libheif = null;
      throw e;
    });
    const [image] = new (await libheif).HeifDecoder().decode(new Uint8Array(await file.arrayBuffer()));
    if (!image) throw new Error('No picture in the HEIC file.');
    canvas.width = image.get_width();
    canvas.height = image.get_height();
    const data = ctx.createImageData(canvas.width, canvas.height);
    if (!(await new Promise((resolve) => image.display(data, resolve)))) throw new Error('HEIC decode failed.');
    ctx.putImageData(data, 0, 0);
    return canvas;
  }
}

/**
 * A picture's pixels: an ImageBitmap, or a canvas for a HEIC picture libheif
 * decoded. Null when neither the browser nor libheif can read it.
 * @param {File | Blob} file @returns {Promise<ImageBitmap | HTMLCanvasElement | null>}
 */
async function pixels(file) {
  if (!isHeic(file)) {
    try {
      return await createImageBitmap(file);
    } catch {
      return null;
    }
  }
  try {
    return await heicCanvas(file);
  } catch (e) {
    debugLog(`HEIC: ${e}`);
    return null;
  }
}

/**
 * A HEIC or HEIF picture as JPEG, which every browser shows; any other file
 * as is. A file neither the browser nor libheif can read stays as is, sent as
 * a plain file.
 * @param {File | Blob} file
 * @returns {Promise<File | Blob>}
 */
export async function fromHeic(file) {
  if (!isHeic(file)) return file;
  const name = file instanceof File ? file.name : '';
  try {
    const src = await heicCanvas(file);
    const jpeg = await toBlob(src, 'image/jpeg', 0.9);
    if (!(jpeg instanceof Blob)) throw new Error('JPEG encode failed.');
    return new File([jpeg], name.replace(/\.hei[cf]$/i, '') + '.jpg', { type: 'image/jpeg' });
  } catch (e) {
    debugLog(`HEIC: ${e}`);
    return file;
  }
}

/** A photo's longer side, in pixels, and the size below which it is sent as is. */
const PHOTO_SIDE = 2048;
const PHOTO_BYTES = 300 * 1024;

/**
 * Whether a picture is animated and must be sent whole: an animated WebP
 * (an ANIM chunk) or an APNG (an acTL chunk), either seen in its first
 * kilobyte.
 * @param {File} file
 */
async function animated(file) {
  if (!/^(image\/webp|image\/png)$/i.test(file.type)) return false;
  const head = new TextDecoder('latin1').decode(await file.slice(0, 1024).arrayBuffer());
  return head.includes(file.type === 'image/webp' ? 'ANIM' : 'acTL');
}

/**
 * A photo to send: its longer side at most 2048 pixels, as WebP or (where the
 * browser cannot write WebP) JPEG at quality 0.8; a HEIC picture is always
 * converted. A photo already that small and under 300 KiB, a GIF, an SVG, an
 * animated WebP or APNG, and any picture neither the browser nor libheif can
 * read, is sent as it is. A file that says nothing about itself counts as a
 * photo when its name ends in a picture's extension.
 * @param {File} file
 * @returns {Promise<File>}
 */
export async function photo(file) {
  const heic = isHeic(file);
  const typed = /^image\//i.test(file.type);
  const guessed = /^(|application\/octet-stream)$/i.test(file.type) && /\.(jpe?g|png|webp|hei[cf])$/i.test(file.name ?? '');
  if (file.type === 'image/gif' || file.type === 'image/svg+xml' || (!heic && !typed && !guessed)) return file;
  if (await animated(file)) return file;
  /** @type {ImageBitmap | HTMLCanvasElement | null} */
  let src = null;
  try {
    src = await pixels(file);
    if (!src) return file;
    const scale = Math.min(1, PHOTO_SIDE / Math.max(src.width, src.height));
    if (scale === 1 && !heic && file.size <= PHOTO_BYTES) return file;
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(src.width * scale));
    canvas.height = Math.max(1, Math.round(src.height * scale));
    const ctx = canvas.getContext('2d');
    if (!ctx) return file;
    ctx.drawImage(src, 0, 0, canvas.width, canvas.height);
    let blob = await toBlob(canvas, 'image/webp', 0.8);
    if (!(blob instanceof Blob && blob.type === 'image/webp')) {
      // JPEG has no alpha: the picture goes on white.
      ctx.fillStyle = '#fff';
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(src, 0, 0, canvas.width, canvas.height);
      blob = await toBlob(canvas, 'image/jpeg', 0.8);
    }
    if (!(blob instanceof Blob) || !/^image\/(webp|jpeg)$/.test(blob.type)) return file;
    const base = (file.name ?? '').replace(/\.[^.]+$/, '');
    return new File([blob], `${base}.${blob.type === 'image/webp' ? 'webp' : 'jpg'}`, { type: blob.type });
  } catch (e) {
    debugLog(`photo: ${e}`);
    return file;
  } finally {
    if (src instanceof ImageBitmap) src.close();
  }
}

const AVATAR_SIDE = 512;

/**
 * Asks which square of a picture to use: drag to move it, the slider to
 * zoom. Resolves to the square in the picture's pixels, or null if cancelled.
 * @param {Blob} pic @param {number} w @param {number} hgt its size in pixels
 * @returns {Promise<{ x: number, y: number, side: number } | null>}
 */
function cropSquare(pic, w, hgt) {
  return new Promise((resolve) => {
    const url = URL.createObjectURL(pic);
    /** @type {{ x: number, y: number, side: number } | null} */
    let chosen = null;
    const img = h('img', { src: url, alt: '', draggable: false });
    const view = h('div', { class: 'crop' }, img);
    const zoom = h('input', { type: 'range', min: 1, max: 4, step: 0.01, value: 1, 'aria-label': t('ui.photo.zoom') });
    /** The square's side on screen, the picture's scale, and where its corner is. */
    let side = 0;
    let scale = 0;
    let ox = 0;
    let oy = 0;
    const clamp = () => {
      ox = Math.min(0, Math.max(side - w * scale, ox));
      oy = Math.min(0, Math.max(side - hgt * scale, oy));
      img.style.width = `${w * scale}px`;
      img.style.transform = `translate(${ox}px, ${oy}px)`;
    };
    /** Zooms around the middle of the square. */
    const setZoom = () => {
      const cx = (side / 2 - ox) / scale;
      const cy = (side / 2 - oy) / scale;
      scale = (side / Math.min(w, hgt)) * Number(zoom.value);
      ox = side / 2 - cx * scale;
      oy = side / 2 - cy * scale;
      clamp();
    };
    zoom.addEventListener('input', setZoom);
    let px = 0;
    let py = 0;
    view.addEventListener('pointerdown', (e) => {
      view.setPointerCapture(e.pointerId);
      px = e.clientX;
      py = e.clientY;
    });
    view.addEventListener('pointermove', (e) => {
      if (!view.hasPointerCapture(e.pointerId)) return;
      ox += e.clientX - px;
      oy += e.clientY - py;
      px = e.clientX;
      py = e.clientY;
      clamp();
    });
    sheet(
      (close) => [
        h('h3', null, t('ui.photo.choose')),
        view,
        zoom,
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: close }, t('common.cancel')),
          h('button', { class: 'button grow primary', onclick: () => ((chosen = { x: -ox / scale, y: -oy / scale, side: side / scale }), close()) }, t('ui.photo.use')),
        ),
      ],
      { onClose: () => (URL.revokeObjectURL(url), resolve(chosen)) },
    );
    // Centered, filling the square.
    side = view.clientWidth;
    scale = side / Math.min(w, hgt);
    ox = (side - w * scale) / 2;
    oy = (side - hgt * scale) / 2;
    clamp();
  });
}

/**
 * A picture for a profile or group (§3.2): the user picks a square of it,
 * then it is shrunk to 512×512 WebP, or JPEG where the browser cannot
 * write WebP, small enough to send. Null if the user cancelled.
 * @param {Blob} file
 * @returns {Promise<Uint8Array | null>}
 */
export async function avatarFrom(file) {
  const pic = await fromHeic(file);
  const img = await createImageBitmap(pic);
  const crop = await cropSquare(pic, img.width, img.height);
  if (!crop) return null;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = AVATAR_SIDE;
  const ctx = /** @type {CanvasRenderingContext2D} */ (canvas.getContext('2d'));
  ctx.drawImage(img, crop.x, crop.y, crop.side, crop.side, 0, 0, AVATAR_SIDE, AVATAR_SIDE);
  for (const [type, quality] of /** @type {const} */ ([['image/webp', 0.85], ['image/webp', 0.6], ['image/webp', 0.4], ['image/jpeg', 0.85], ['image/jpeg', 0.6], ['image/jpeg', 0.4]])) {
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, type, quality));
    if (blob instanceof Blob && blob.type === type && blob.size <= bounds().avatar) return new Uint8Array(await blob.arrayBuffer());
  }
  throw new Error(t('ui.error.pictureNotSmall'));
}

/**
 * The actions a chat's menu and its info screen share: each one's run and
 * how it asks first. Block and remove apply to contacts, leave to groups.
 * @param {App} app @param {import('./model.js').Conversation} c
 */
export function chatActions(app, c) {
  const { engine, model: m } = app;
  const profile = c.peer?.profile ?? '';
  /** @param {() => unknown} run @param {string} [confirm] @returns {[() => unknown, { danger?: boolean, confirm?: string }]} */
  const act = (run, confirm) => [run, confirm ? { danger: true, confirm } : {}];
  return {
    block: act(() => engine.setBlocked(profile, true), t('ui.chat.block', { title: c.title })),
    unblock: act(() => engine.setBlocked(profile, false)),
    remove: act(() => engine.removePeer(profile), t('ui.chat.remove', { title: c.title })),
    leave: act(() => engine.leaveGroup(c.id), t('ui.chat.leave', { title: c.title })),
    clear: act(async () => {
      await m.ensure(c.id);
      await m.deleteMessages(c.id, [...m.messages(c.id)]);
    }, t('ui.chat.clear')),
  };
}

/** Why the user cannot send here, or null. @param {import('./model.js').Conversation} c */
export function blockedReason(c) {
  if (c.group) {
    if (!c.group.listed) return c.group.status === 'left' ? t('ui.blocked.left') : t('ui.blocked.notMember');
    if (c.group.status === 'pending') return t('ui.blocked.join');
    if (c.group.status === 'left') return t('ui.blocked.left');
    return null;
  }
  if (c.peer?.blocked) return t('ui.blocked.blocked');
  if (c.peer?.gone) return t('ui.blocked.gone');
  if (c.peer && !c.peer.can_send) return t('ui.blocked.waiting');
  return null;
}

/**
 * Saves conversations' history as an HTML file: the share sheet where the
 * browser can share files (phones), else a download.
 * @param {App} app
 * @param {string[]} ids conversation IDs
 */
export async function exportHistory(app, ids) {
  const m = app.model;
  const chats = [];
  for (const id of ids) {
    const c = m.conversation(id);
    if (!c) continue;
    await m.ensure(id);
    chats.push({ id, title: c.title, messages: [...m.messages(id)] });
  }
  const name = `qxp-${chats.length === 1 ? chats[0].title.replace(/[^\p{L}\p{N}]+/gu, '-') : 'chats'}-${new Date().toISOString().slice(0, 10)}.html`;
  const file = new File([historyHtml(m, chats)], name, { type: 'text/html' });
  if (navigator.canShare?.({ files: [file] })) {
    try {
      await navigator.share({ files: [file] });
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') return;
      throw e;
    }
  } else {
    const url = URL.createObjectURL(file);
    h('a', { href: url, download: name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  }
}

// The app's log, for Settings' "Copy logs": rare events only, kept across
// reloads, and short enough to paste into one message (8192 bytes, §0.2)
// with the header. Never message text, names, or keys. While chasing a bug,
// more debugLog calls can come and go.
const LOG = 'qxp.log';
const LOG_BYTES = 7000;
/** @param {string} what */
export function debugLog(what) {
  const line = logLine(what);
  let log = `${localStorage.getItem(LOG) ?? ''}${line}\n`;
  const enc = new TextEncoder();
  let size = enc.encode(log).length;
  while (size > LOG_BYTES) {
    const cut = log.indexOf('\n') + 1;
    size -= enc.encode(log.slice(0, cut)).length;
    log = log.slice(cut);
  }
  try {
    localStorage.setItem(LOG, log);
  } catch {}
}
/**
 * The log, with the service worker's (sw.js) merged in by time, under a
 * line on this app and device. Times are UTC. @param {App} app
 */
export async function debugLogs(app) {
  // @ts-ignore Safari's Audio Session API
  const session = navigator.audioSession?.type ?? '-';
  const mode = matchMedia('(display-mode: standalone)').matches ? 'installed' : 'browser';
  const head = `qxp ${(await fetchVersion()) ?? 'development'}, ${mode}, audio ${audio?.state ?? 'none'}/${session}, ${navigator.userAgent}`;
  const sw = await app.engine.swLog().catch(() => '');
  /** @param {unknown} s */
  const lines = (/** @type {unknown} */ s) => (typeof s === 'string' ? s.split('\n').filter(Boolean) : []);
  // Oldest first, stable for lines of the same millisecond. A line without a
  // timestamp (`logLine`, store.js) is not ours: it counts as the oldest, so
  // the cap drops it before the lines this app wrote.
  /** @param {string} l */
  const when = (l) => (/^\d\d-\d\d \d\d:\d\d:\d\d/.test(l) ? l.slice(0, 18) : '');
  const all = [...lines(localStorage.getItem(LOG)), ...lines(sw)].sort((a, b) => (when(a) < when(b) ? -1 : when(a) > when(b) ? 1 : 0));
  const perf = await metricsText().catch(() => []);
  const enc = new TextEncoder();
  let perfSize = perf.reduce((n, l) => n + enc.encode(l).length + 1, 0);
  while (perf.length && perfSize > LOG_BYTES) perfSize -= enc.encode(/** @type {string} */ (perf.pop())).length + 1;
  const budget = Math.max(0, LOG_BYTES - perfSize - enc.encode(head).length - 2);
  let size = all.reduce((n, l) => n + enc.encode(l).length + 1, 0);
  while (all.length && size > budget) size -= enc.encode(/** @type {string} */ (all.shift())).length + 1;
  return `${head}\n${all.length ? `${all.join('\n')}\n` : 'no events\n'}${perf.length ? `${perf.join('\n')}\n` : ''}`;
}

/** Pushes (§6) notify while qxp is closed too, where the browser has them. */
export const pushable = () => 'PushManager' in window && 'serviceWorker' in navigator;

/**
 * Turns notifications on or off, pushes included where the browser has
 * them. On only once pushes work too: never shown on while they fail.
 * @param {App} app @param {boolean} want @returns {Promise<boolean>} whether it worked
 */
export async function setNotifications(app, want) {
  try {
    if (want) {
      if ((await Notification.requestPermission()) !== 'granted') throw new Error(t('ui.notify.blocked'));
      if (pushable()) {
        await app.engine.pushOn(await navigator.serviceWorker.register('sw.js', { type: 'module' }));
        localStorage.setItem(PUSH, '1');
      }
      localStorage.setItem(NOTIFY, '1');
      if (pushable()) app.toast(t('ui.notify.on'));
    } else {
      localStorage.removeItem(NOTIFY);
      if (localStorage.getItem(PUSH) === '1') {
        localStorage.removeItem(PUSH);
        await app.engine.pushOff(await navigator.serviceWorker.getRegistration());
      }
    }
    return true;
  } catch (e) {
    debugLog(`notifications ${want ? 'on' : 'off'} failed: ${e}`);
    app.toast(explain(e));
    return false;
  }
}

/** One shared context: a page may open only a few. @type {AudioContext | null} */
let audio = null;

/** @param {string} what */
export const logAudio = (what) => debugLog(`audio ${what}`);
/** The context, made on first use. */
function context() {
  if (!audio) audio = new AudioContext();
  return audio;
}
// iOS can leave a context "running" but silent after qxp was in the
// background or the audio route changed: back in view, a fresh one is made
// on the next sound.
if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState !== 'visible' || !audio) return;
    const a = audio;
    audio = null;
    a.close().catch(() => {});
  });
}

/**
 * A short falling tone, made on the spot: no sound file. iOS plays sound
 * only from a context a tap started; the phone's silent switch mutes it.
 * @param {number} from @param {number} to pitch, Hz @param {number} length seconds @param {number} volume 0 to 1
 * @param {number} [after] seconds from now
 */
function tone(from, to, length, volume, after = 0) {
  if (localStorage.getItem(SOUNDS) === '0') return;
  try {
    const audio = context();
    audio.resume().catch((e) => logAudio(`resume failed ${e}`));
    const at = audio.currentTime + after;
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    osc.frequency.setValueAtTime(from, at);
    osc.frequency.exponentialRampToValueAtTime(to, at + length * 0.75);
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(volume, at + 0.005);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + length);
    osc.connect(gain).connect(audio.destination);
    osc.start(at);
    osc.stop(at + length + 0.01);
  } catch {
    // No sound where audio is unavailable.
  }
}

/** A soft click for a sent message. Call it in the tap itself. */
export const sentSound = () => tone(450, 225, 0.08, 0.15);

/** Two soft notes, falling (G, then D), for a message in another chat. */
export function messageSound() {
  tone(784, 784, 0.08, 0.1);
  tone(587, 587, 0.14, 0.1, 0.07);
}

/** Two bright notes, rising (C, then G), for a reaction given or received. */
export function reactionSound() {
  tone(262, 262, 0.09, 0.12);
  tone(392, 392, 0.16, 0.12, 0.07);
}

/**
 * A short buzz for a menu opened by holding, or where the device cannot
 * vibrate (iOS) a tick instead.
 */
function haptic() {
  if (navigator.vibrate) navigator.vibrate(10);
  else tone(300, 200, 0.03, 0.16);
}

// A hold opens its menu from a timer, not a tap, so the first tap readies
// the sound for it.
if (typeof document !== 'undefined' && !navigator.vibrate)
  document.addEventListener('touchend', () => context().resume().catch(() => {}), { once: true, capture: true });

/** Copies text and confirms with a toast. @param {App} app @param {string} text */
export async function copy(app, text) {
  try {
    await navigator.clipboard.writeText(text);
    app.toast(t('ui.copied'));
  } catch {
    app.toast(t('ui.copy.failed'));
  }
}

/**
 * A short brightness flash on `el` (style.css .held): what a long press
 * holds.
 * @param {Element} el
 */
export function flash(el) {
  el.classList.remove('held');
  void (/** @type {HTMLElement} */ (el).offsetWidth);
  el.classList.add('held');
  el.addEventListener('animationend', () => el.classList.remove('held'), { once: true });
}

/**
 * Calls `run` when `el` is held, as a finger does for a menu, or
 * right-clicked. The click that ends a hold, which lands on whatever `run`
 * opened, is swallowed.
 * @param {HTMLElement} el @param {() => void} run
 */
export function onHold(el, run) {
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let timer;
  let id = -1;
  let x = 0;
  let y = 0;
  let held = false;
  /** @param {Event} e */
  const swallow = (e) => (e.stopPropagation(), e.preventDefault());
  // The press is followed on the window, not on `el`: a list re-render can
  // take `el` away under the finger, and its up would never come.
  /** @param {PointerEvent} e */
  const move = (e) => e.pointerId === id && Math.hypot(e.clientX - x, e.clientY - y) > 10 && cancel();
  /** @param {PointerEvent} e */
  const up = (e) => {
    if (e.pointerId !== id) return;
    cancel();
    if (!held) return;
    held = false;
    window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, { capture: true }), 500);
  };
  const cancel = () => {
    clearTimeout(timer);
    window.removeEventListener('pointermove', move, true);
    window.removeEventListener('pointerup', up, true);
    window.removeEventListener('pointercancel', up, true);
  };
  el.addEventListener('pointerdown', (e) => {
    held = false;
    if (e.pointerType !== 'touch') return;
    id = e.pointerId;
    x = e.clientX;
    y = e.clientY;
    timer = setTimeout(() => {
      if (!el.isConnected) return;
      held = true;
      haptic();
      flash(el);
      // Closes the keyboard, which would cover the menu.
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      run();
    }, 450);
    window.addEventListener('pointermove', move, true);
    window.addEventListener('pointerup', up, true);
    window.addEventListener('pointercancel', up, true);
  });
  el.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (held) {
      held = false;
      return;
    }
    flash(el);
    run();
  });
}

/** A full-width row that runs an action. @param {App} app @param {string} label @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts] */
export const actionRow = (app, label, action, opts = {}) => actionButton(app, label, action, { class: `row action${opts.danger ? ' danger' : ''}`, confirm: opts.confirm });

/**
 * A tile (style.css .tile): an emoji or an icon on a disc, with its label
 * under it if `caption`. Reactions and the send panel.
 * @param {string} label @param {string | Element} face an emoji, or an icon
 * @param {() => void} run @param {{ caption?: boolean, class?: string }} [opts]
 */
export const tile = (label, face, run, opts = {}) =>
  h(
    'button',
    { class: `tile ${opts.class ?? ''}`, 'aria-label': label, title: label, onclick: run },
    h('span', { class: 'disc' }, typeof face === 'string' ? h('span', { class: 'emoji' }, face) : face),
    opts.caption && h('span', { class: 'label' }, label),
  );

/**
 * A menu row with an icon that closes its menu and then acts.
 * @param {App} app @param {() => void} close the menu
 * @param {string} label @param {Parameters<typeof icon>[0]} name its icon
 * @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts]
 */
export function menuItem(app, close, label, name, action, opts) {
  const b = actionRow(app, label, async () => (close(), await action()), opts);
  b.prepend(icon(name));
  return b;
}

/**
 * Accent colors: the fill (dark enough for white text, contrast at least
 * 4.5), text on it, and text in the accent's color on a light and a dark
 * background. The user's choice syncs as the `accent`
 * setting (§5.2); the first is the default.
 */
export const ACCENTS = /** @type {const} */ ({
  mint: ['#0b8466', '#ffffff', '#08745a', '#3ddbb0'],
  teal: ['#0f766e', '#ffffff', '#0f766e', '#2dd4bf'],
  green: ['#15803d', '#ffffff', '#15803d', '#4ade80'],
  lime: ['#4d7c0f', '#ffffff', '#4d7c0f', '#a3e635'],
  cyan: ['#0e7490', '#ffffff', '#0e7490', '#22d3ee'],
  blue: ['#2563eb', '#ffffff', '#1d4ed8', '#60a5fa'],
  indigo: ['#4f46e5', '#ffffff', '#4338ca', '#818cf8'],
  purple: ['#7c3aed', '#ffffff', '#6d28d9', '#a78bfa'],
  pink: ['#db2777', '#ffffff', '#be185d', '#f472b6'],
  rose: ['#e11d48', '#ffffff', '#be123c', '#fb7185'],
  red: ['#dc2626', '#ffffff', '#b91c1c', '#f87171'],
  orange: ['#c2410c', '#ffffff', '#c2410c', '#fb923c'],
  gold: ['#a16207', '#ffffff', '#a16207', '#facc15'],
  brown: ['#8b5a2b', '#ffffff', '#8b5a2b', '#d6a77a'],
  slate: ['#475569', '#ffffff', '#475569', '#94a3b8'],
  gray: ['#52525b', '#ffffff', '#52525b', '#a1a1aa'],
});

/** Remembered here too, so the next start shows it before the core loads. */
const ACCENT = 'qxp.accent';

/** Shows an accent; unknown names show the default. @param {string | null | undefined} [name] */
export function applyAccent(name = localStorage.getItem(ACCENT)) {
  const key = name && name in ACCENTS ? /** @type {keyof typeof ACCENTS} */ (name) : 'mint';
  const [fill, on, light, dark] = ACCENTS[key];
  const root = document.documentElement.style;
  root.setProperty('--accent', fill);
  root.setProperty('--on-accent', on);
  root.setProperty('--accent-text-light', light);
  root.setProperty('--accent-text-dark', dark);
  if (localStorage.getItem(ACCENT) !== key) localStorage.setItem(ACCENT, key);
}

/** Reactions offered before any were used; the send panel shows one more. */
const REACTIONS = ['👍', '❤️', '😂', '😮', '🙏'];
/** The last reactions used, latest first: a stack, newest on top. */
const RECENT = 'qxp.recent-reactions';
/** The `n` latest. */
export const recent = (n = 4) => {
  /** @type {string[]} */
  let used = [];
  try {
    used = JSON.parse(localStorage.getItem(RECENT) ?? '[]');
  } catch {}
  return [...new Set([...used, ...REACTIONS])].slice(0, n);
};
/** Puts `e` on top of the stack; every one used is kept. @param {string} e */
export const used = (e) => localStorage.setItem(RECENT, JSON.stringify([e, ...recent(Infinity).filter((x) => x !== e)]));

/**
 * Every emoji: a search by name, the recent ones first (no heading, as
 * many as were used), then each group, with a bar to jump to a group.
 * @param {(e: string) => void} choose
 */
export function allEmoji(choose) {
  const groups = EMOJIS.map(([name, list]) => ({ name, items: list.split(';').map((x) => x.split(/ (.*)/s, 2)) }));
  sheet((close) => {
    /** @param {string[]} list */
    const grid = (list) => h('div', { class: 'emoji-grid' }, list.map((e) => h('button', { onclick: () => (close(), choose(e)) }, e)));
    const sections = groups.map((g) => h('section', null, h('h3', { class: 'section-title' }, g.name), grid(g.items.map(([e]) => e))));
    const all = h('div', null, grid(recent(Infinity)), sections);
    const found = h('div', { hidden: true });
    const scroll = h('div', { class: 'emoji-scroll' }, all, found);
    const search = h('input', {
      type: 'search',
      placeholder: t('ui.emoji.search'),
      'aria-label': t('ui.emoji.searchLabel'),
      oninput: () => {
        const words = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
        all.hidden = words.length > 0;
        found.hidden = !words.length;
        if (!words.length) return;
        const hits = groups.flatMap((g) => g.items).filter(([, n]) => words.every((w) => n.includes(w)));
        found.replaceChildren(hits.length ? grid(hits.map(([e]) => e)) : h('p', { class: 'muted' }, t('ui.emoji.none')));
        scroll.scrollTop = 0;
      },
    });
    const tabs = h(
      'div',
      { class: 'emoji-tabs' },
      groups.map((g, i) =>
        h('button', { 'aria-label': g.name, title: g.name, onclick: () => {
          search.value = '';
          all.hidden = false;
          found.hidden = true;
          scroll.scrollTop = sections[i].offsetTop - scroll.offsetTop;
        } }, g.items[0][0]),
      ),
    );
    return h('div', { class: 'emoji-picker' }, search, scroll, tabs);
  }, { label: t('ui.emoji.title') });
}

/**
 * Every emoji the picker offers, by group, each with its name to search
 * ("😀 grinning face;…"): Unicode's emoji-test.txt, fully qualified, up to
 * Emoji 15.0 so that phones a few years old show them, without skin tones.
 */
const EMOJIS = [
  ['Smileys', '😀 grinning face;😃 grinning face with big eyes;😄 grinning face with smiling eyes;😁 beaming face with smiling eyes;😆 grinning squinting face;😅 grinning face with sweat;🤣 rolling on the floor laughing;😂 face with tears of joy;🙂 slightly smiling face;🙃 upside-down face;🫠 melting face;😉 winking face;😊 smiling face with smiling eyes;😇 smiling face with halo;🥰 smiling face with hearts;😍 smiling face with heart-eyes;🤩 star-struck;😘 face blowing a kiss;😗 kissing face;☺️ smiling face;😚 kissing face with closed eyes;😙 kissing face with smiling eyes;🥲 smiling face with tear;😋 face savoring food;😛 face with tongue;😜 winking face with tongue;🤪 zany face;😝 squinting face with tongue;🤑 money-mouth face;🤗 smiling face with open hands;🤭 face with hand over mouth;🫢 face with open eyes and hand over mouth;🫣 face with peeking eye;🤫 shushing face;🤔 thinking face;🫡 saluting face;🤐 zipper-mouth face;🤨 face with raised eyebrow;😐 neutral face;😑 expressionless face;😶 face without mouth;🫥 dotted line face;😶‍🌫️ face in clouds;😏 smirking face;😒 unamused face;🙄 face with rolling eyes;😬 grimacing face;😮‍💨 face exhaling;🤥 lying face;🫨 shaking face;😌 relieved face;😔 pensive face;😪 sleepy face;🤤 drooling face;😴 sleeping face;😷 face with medical mask;🤒 face with thermometer;🤕 face with head-bandage;🤢 nauseated face;🤮 face vomiting;🤧 sneezing face;🥵 hot face;🥶 cold face;🥴 woozy face;😵 face with crossed-out eyes;😵‍💫 face with spiral eyes;🤯 exploding head;🤠 cowboy hat face;🥳 partying face;🥸 disguised face;😎 smiling face with sunglasses;🤓 nerd face;🧐 face with monocle;😕 confused face;🫤 face with diagonal mouth;😟 worried face;🙁 slightly frowning face;☹️ frowning face;😮 face with open mouth;😯 hushed face;😲 astonished face;😳 flushed face;🥺 pleading face;🥹 face holding back tears;😦 frowning face with open mouth;😧 anguished face;😨 fearful face;😰 anxious face with sweat;😥 sad but relieved face;😢 crying face;😭 loudly crying face;😱 face screaming in fear;😖 confounded face;😣 persevering face;😞 disappointed face;😓 downcast face with sweat;😩 weary face;😫 tired face;🥱 yawning face;😤 face with steam from nose;😡 enraged face;😠 angry face;🤬 face with symbols on mouth;😈 smiling face with horns;👿 angry face with horns;💀 skull;☠️ skull and crossbones;💩 pile of poo;🤡 clown face;👹 ogre;👺 goblin;👻 ghost;👽 alien;👾 alien monster;🤖 robot;😺 grinning cat;😸 grinning cat with smiling eyes;😹 cat with tears of joy;😻 smiling cat with heart-eyes;😼 cat with wry smile;😽 kissing cat;🙀 weary cat;😿 crying cat;😾 pouting cat;🙈 see-no-evil monkey;🙉 hear-no-evil monkey;🙊 speak-no-evil monkey;💌 love letter;💘 heart with arrow;💝 heart with ribbon;💖 sparkling heart;💗 growing heart;💓 beating heart;💞 revolving hearts;💕 two hearts;💟 heart decoration;❣️ heart exclamation;💔 broken heart;❤️‍🔥 heart on fire;❤️‍🩹 mending heart;❤️ red heart;🩷 pink heart;🧡 orange heart;💛 yellow heart;💚 green heart;💙 blue heart;🩵 light blue heart;💜 purple heart;🤎 brown heart;🖤 black heart;🩶 grey heart;🤍 white heart;💋 kiss mark;💯 hundred points;💢 anger symbol;💥 collision;💫 dizzy;💦 sweat droplets;💨 dashing away;🕳️ hole;💬 speech balloon;👁️‍🗨️ eye in speech bubble;🗨️ left speech bubble;🗯️ right anger bubble;💭 thought balloon;💤 zzz'],
  ['People', '👋 waving hand;🤚 raised back of hand;🖐️ hand with fingers splayed;✋ raised hand;🖖 vulcan salute;🫱 rightwards hand;🫲 leftwards hand;🫳 palm down hand;🫴 palm up hand;🫷 leftwards pushing hand;🫸 rightwards pushing hand;👌 ok hand;🤌 pinched fingers;🤏 pinching hand;✌️ victory hand;🤞 crossed fingers;🫰 hand with index finger and thumb crossed;🤟 love-you gesture;🤘 sign of the horns;🤙 call me hand;👈 backhand index pointing left;👉 backhand index pointing right;👆 backhand index pointing up;🖕 middle finger;👇 backhand index pointing down;☝️ index pointing up;🫵 index pointing at the viewer;👍 thumbs up;👎 thumbs down;✊ raised fist;👊 oncoming fist;🤛 left-facing fist;🤜 right-facing fist;👏 clapping hands;🙌 raising hands;🫶 heart hands;👐 open hands;🤲 palms up together;🤝 handshake;🙏 folded hands;✍️ writing hand;💅 nail polish;🤳 selfie;💪 flexed biceps;🦾 mechanical arm;🦿 mechanical leg;🦵 leg;🦶 foot;👂 ear;🦻 ear with hearing aid;👃 nose;🧠 brain;🫀 anatomical heart;🫁 lungs;🦷 tooth;🦴 bone;👀 eyes;👁️ eye;👅 tongue;👄 mouth;🫦 biting lip;👶 baby;🧒 child;👦 boy;👧 girl;🧑 person;👱 person: blond hair;👨 man;🧔 person: beard;🧔‍♂️ man: beard;🧔‍♀️ woman: beard;👨‍🦰 man: red hair;👨‍🦱 man: curly hair;👨‍🦳 man: white hair;👨‍🦲 man: bald;👩 woman;👩‍🦰 woman: red hair;🧑‍🦰 person: red hair;👩‍🦱 woman: curly hair;🧑‍🦱 person: curly hair;👩‍🦳 woman: white hair;🧑‍🦳 person: white hair;👩‍🦲 woman: bald;🧑‍🦲 person: bald;👱‍♀️ woman: blond hair;👱‍♂️ man: blond hair;🧓 older person;👴 old man;👵 old woman;🙍 person frowning;🙍‍♂️ man frowning;🙍‍♀️ woman frowning;🙎 person pouting;🙎‍♂️ man pouting;🙎‍♀️ woman pouting;🙅 person gesturing no;🙅‍♂️ man gesturing no;🙅‍♀️ woman gesturing no;🙆 person gesturing ok;🙆‍♂️ man gesturing ok;🙆‍♀️ woman gesturing ok;💁 person tipping hand;💁‍♂️ man tipping hand;💁‍♀️ woman tipping hand;🙋 person raising hand;🙋‍♂️ man raising hand;🙋‍♀️ woman raising hand;🧏 deaf person;🧏‍♂️ deaf man;🧏‍♀️ deaf woman;🙇 person bowing;🙇‍♂️ man bowing;🙇‍♀️ woman bowing;🤦 person facepalming;🤦‍♂️ man facepalming;🤦‍♀️ woman facepalming;🤷 person shrugging;🤷‍♂️ man shrugging;🤷‍♀️ woman shrugging;🧑‍⚕️ health worker;👨‍⚕️ man health worker;👩‍⚕️ woman health worker;🧑‍🎓 student;👨‍🎓 man student;👩‍🎓 woman student;🧑‍🏫 teacher;👨‍🏫 man teacher;👩‍🏫 woman teacher;🧑‍⚖️ judge;👨‍⚖️ man judge;👩‍⚖️ woman judge;🧑‍🌾 farmer;👨‍🌾 man farmer;👩‍🌾 woman farmer;🧑‍🍳 cook;👨‍🍳 man cook;👩‍🍳 woman cook;🧑‍🔧 mechanic;👨‍🔧 man mechanic;👩‍🔧 woman mechanic;🧑‍🏭 factory worker;👨‍🏭 man factory worker;👩‍🏭 woman factory worker;🧑‍💼 office worker;👨‍💼 man office worker;👩‍💼 woman office worker;🧑‍🔬 scientist;👨‍🔬 man scientist;👩‍🔬 woman scientist;🧑‍💻 technologist;👨‍💻 man technologist;👩‍💻 woman technologist;🧑‍🎤 singer;👨‍🎤 man singer;👩‍🎤 woman singer;🧑‍🎨 artist;👨‍🎨 man artist;👩‍🎨 woman artist;🧑‍✈️ pilot;👨‍✈️ man pilot;👩‍✈️ woman pilot;🧑‍🚀 astronaut;👨‍🚀 man astronaut;👩‍🚀 woman astronaut;🧑‍🚒 firefighter;👨‍🚒 man firefighter;👩‍🚒 woman firefighter;👮 police officer;👮‍♂️ man police officer;👮‍♀️ woman police officer;🕵️ detective;🕵️‍♂️ man detective;🕵️‍♀️ woman detective;💂 guard;💂‍♂️ man guard;💂‍♀️ woman guard;🥷 ninja;👷 construction worker;👷‍♂️ man construction worker;👷‍♀️ woman construction worker;🫅 person with crown;🤴 prince;👸 princess;👳 person wearing turban;👳‍♂️ man wearing turban;👳‍♀️ woman wearing turban;👲 person with skullcap;🧕 woman with headscarf;🤵 person in tuxedo;🤵‍♂️ man in tuxedo;🤵‍♀️ woman in tuxedo;👰 person with veil;👰‍♂️ man with veil;👰‍♀️ woman with veil;🤰 pregnant woman;🫃 pregnant man;🫄 pregnant person;🤱 breast-feeding;👩‍🍼 woman feeding baby;👨‍🍼 man feeding baby;🧑‍🍼 person feeding baby;👼 baby angel;🎅 santa claus;🤶 mrs. claus;🧑‍🎄 mx claus;🦸 superhero;🦸‍♂️ man superhero;🦸‍♀️ woman superhero;🦹 supervillain;🦹‍♂️ man supervillain;🦹‍♀️ woman supervillain;🧙 mage;🧙‍♂️ man mage;🧙‍♀️ woman mage;🧚 fairy;🧚‍♂️ man fairy;🧚‍♀️ woman fairy;🧛 vampire;🧛‍♂️ man vampire;🧛‍♀️ woman vampire;🧜 merperson;🧜‍♂️ merman;🧜‍♀️ mermaid;🧝 elf;🧝‍♂️ man elf;🧝‍♀️ woman elf;🧞 genie;🧞‍♂️ man genie;🧞‍♀️ woman genie;🧟 zombie;🧟‍♂️ man zombie;🧟‍♀️ woman zombie;🧌 troll;💆 person getting massage;💆‍♂️ man getting massage;💆‍♀️ woman getting massage;💇 person getting haircut;💇‍♂️ man getting haircut;💇‍♀️ woman getting haircut;🚶 person walking;🚶‍♂️ man walking;🚶‍♀️ woman walking;🧍 person standing;🧍‍♂️ man standing;🧍‍♀️ woman standing;🧎 person kneeling;🧎‍♂️ man kneeling;🧎‍♀️ woman kneeling;🧑‍🦯 person with white cane;👨‍🦯 man with white cane;👩‍🦯 woman with white cane;🧑‍🦼 person in motorized wheelchair;👨‍🦼 man in motorized wheelchair;👩‍🦼 woman in motorized wheelchair;🧑‍🦽 person in manual wheelchair;👨‍🦽 man in manual wheelchair;👩‍🦽 woman in manual wheelchair;🏃 person running;🏃‍♂️ man running;🏃‍♀️ woman running;💃 woman dancing;🕺 man dancing;🕴️ person in suit levitating;👯 people with bunny ears;👯‍♂️ men with bunny ears;👯‍♀️ women with bunny ears;🧖 person in steamy room;🧖‍♂️ man in steamy room;🧖‍♀️ woman in steamy room;🧗 person climbing;🧗‍♂️ man climbing;🧗‍♀️ woman climbing;🤺 person fencing;🏇 horse racing;⛷️ skier;🏂 snowboarder;🏌️ person golfing;🏌️‍♂️ man golfing;🏌️‍♀️ woman golfing;🏄 person surfing;🏄‍♂️ man surfing;🏄‍♀️ woman surfing;🚣 person rowing boat;🚣‍♂️ man rowing boat;🚣‍♀️ woman rowing boat;🏊 person swimming;🏊‍♂️ man swimming;🏊‍♀️ woman swimming;⛹️ person bouncing ball;⛹️‍♂️ man bouncing ball;⛹️‍♀️ woman bouncing ball;🏋️ person lifting weights;🏋️‍♂️ man lifting weights;🏋️‍♀️ woman lifting weights;🚴 person biking;🚴‍♂️ man biking;🚴‍♀️ woman biking;🚵 person mountain biking;🚵‍♂️ man mountain biking;🚵‍♀️ woman mountain biking;🤸 person cartwheeling;🤸‍♂️ man cartwheeling;🤸‍♀️ woman cartwheeling;🤼 people wrestling;🤼‍♂️ men wrestling;🤼‍♀️ women wrestling;🤽 person playing water polo;🤽‍♂️ man playing water polo;🤽‍♀️ woman playing water polo;🤾 person playing handball;🤾‍♂️ man playing handball;🤾‍♀️ woman playing handball;🤹 person juggling;🤹‍♂️ man juggling;🤹‍♀️ woman juggling;🧘 person in lotus position;🧘‍♂️ man in lotus position;🧘‍♀️ woman in lotus position;🛀 person taking bath;🛌 person in bed;🧑‍🤝‍🧑 people holding hands;👭 women holding hands;👫 woman and man holding hands;👬 men holding hands;💏 kiss;👩‍❤️‍💋‍👨 kiss: woman, man;👨‍❤️‍💋‍👨 kiss: man, man;👩‍❤️‍💋‍👩 kiss: woman, woman;💑 couple with heart;👩‍❤️‍👨 couple with heart: woman, man;👨‍❤️‍👨 couple with heart: man, man;👩‍❤️‍👩 couple with heart: woman, woman;👨‍👩‍👦 family: man, woman, boy;👨‍👩‍👧 family: man, woman, girl;👨‍👩‍👧‍👦 family: man, woman, girl, boy;👨‍👩‍👦‍👦 family: man, woman, boy, boy;👨‍👩‍👧‍👧 family: man, woman, girl, girl;👨‍👨‍👦 family: man, man, boy;👨‍👨‍👧 family: man, man, girl;👨‍👨‍👧‍👦 family: man, man, girl, boy;👨‍👨‍👦‍👦 family: man, man, boy, boy;👨‍👨‍👧‍👧 family: man, man, girl, girl;👩‍👩‍👦 family: woman, woman, boy;👩‍👩‍👧 family: woman, woman, girl;👩‍👩‍👧‍👦 family: woman, woman, girl, boy;👩‍👩‍👦‍👦 family: woman, woman, boy, boy;👩‍👩‍👧‍👧 family: woman, woman, girl, girl;👨‍👦 family: man, boy;👨‍👦‍👦 family: man, boy, boy;👨‍👧 family: man, girl;👨‍👧‍👦 family: man, girl, boy;👨‍👧‍👧 family: man, girl, girl;👩‍👦 family: woman, boy;👩‍👦‍👦 family: woman, boy, boy;👩‍👧 family: woman, girl;👩‍👧‍👦 family: woman, girl, boy;👩‍👧‍👧 family: woman, girl, girl;🗣️ speaking head;👤 bust in silhouette;👥 busts in silhouette;🫂 people hugging;👪 family;👣 footprints'],
  ['Nature', '🐵 monkey face;🐒 monkey;🦍 gorilla;🦧 orangutan;🐶 dog face;🐕 dog;🦮 guide dog;🐕‍🦺 service dog;🐩 poodle;🐺 wolf;🦊 fox;🦝 raccoon;🐱 cat face;🐈 cat;🐈‍⬛ black cat;🦁 lion;🐯 tiger face;🐅 tiger;🐆 leopard;🐴 horse face;🫎 moose;🫏 donkey;🐎 horse;🦄 unicorn;🦓 zebra;🦌 deer;🦬 bison;🐮 cow face;🐂 ox;🐃 water buffalo;🐄 cow;🐷 pig face;🐖 pig;🐗 boar;🐽 pig nose;🐏 ram;🐑 ewe;🐐 goat;🐪 camel;🐫 two-hump camel;🦙 llama;🦒 giraffe;🐘 elephant;🦣 mammoth;🦏 rhinoceros;🦛 hippopotamus;🐭 mouse face;🐁 mouse;🐀 rat;🐹 hamster;🐰 rabbit face;🐇 rabbit;🐿️ chipmunk;🦫 beaver;🦔 hedgehog;🦇 bat;🐻 bear;🐻‍❄️ polar bear;🐨 koala;🐼 panda;🦥 sloth;🦦 otter;🦨 skunk;🦘 kangaroo;🦡 badger;🐾 paw prints;🦃 turkey;🐔 chicken;🐓 rooster;🐣 hatching chick;🐤 baby chick;🐥 front-facing baby chick;🐦 bird;🐧 penguin;🕊️ dove;🦅 eagle;🦆 duck;🦢 swan;🦉 owl;🦤 dodo;🪶 feather;🦩 flamingo;🦚 peacock;🦜 parrot;🪽 wing;🐦‍⬛ black bird;🪿 goose;🐸 frog;🐊 crocodile;🐢 turtle;🦎 lizard;🐍 snake;🐲 dragon face;🐉 dragon;🦕 sauropod;🦖 t-rex;🐳 spouting whale;🐋 whale;🐬 dolphin;🦭 seal;🐟 fish;🐠 tropical fish;🐡 blowfish;🦈 shark;🐙 octopus;🐚 spiral shell;🪸 coral;🪼 jellyfish;🦀 crab;🦞 lobster;🦐 shrimp;🦑 squid;🦪 oyster;🐌 snail;🦋 butterfly;🐛 bug;🐜 ant;🐝 honeybee;🪲 beetle;🐞 lady beetle;🦗 cricket;🪳 cockroach;🕷️ spider;🕸️ spider web;🦂 scorpion;🦟 mosquito;🪰 fly;🪱 worm;🦠 microbe;💐 bouquet;🌸 cherry blossom;💮 white flower;🪷 lotus;🏵️ rosette;🌹 rose;🥀 wilted flower;🌺 hibiscus;🌻 sunflower;🌼 blossom;🌷 tulip;🪻 hyacinth;🌱 seedling;🪴 potted plant;🌲 evergreen tree;🌳 deciduous tree;🌴 palm tree;🌵 cactus;🌾 sheaf of rice;🌿 herb;☘️ shamrock;🍀 four leaf clover;🍁 maple leaf;🍂 fallen leaf;🍃 leaf fluttering in wind;🪹 empty nest;🪺 nest with eggs;🍄 mushroom'],
  ['Food', '🍇 grapes;🍈 melon;🍉 watermelon;🍊 tangerine;🍋 lemon;🍌 banana;🍍 pineapple;🥭 mango;🍎 red apple;🍏 green apple;🍐 pear;🍑 peach;🍒 cherries;🍓 strawberry;🫐 blueberries;🥝 kiwi fruit;🍅 tomato;🫒 olive;🥥 coconut;🥑 avocado;🍆 eggplant;🥔 potato;🥕 carrot;🌽 ear of corn;🌶️ hot pepper;🫑 bell pepper;🥒 cucumber;🥬 leafy green;🥦 broccoli;🧄 garlic;🧅 onion;🥜 peanuts;🫘 beans;🌰 chestnut;🫚 ginger root;🫛 pea pod;🍞 bread;🥐 croissant;🥖 baguette bread;🫓 flatbread;🥨 pretzel;🥯 bagel;🥞 pancakes;🧇 waffle;🧀 cheese wedge;🍖 meat on bone;🍗 poultry leg;🥩 cut of meat;🥓 bacon;🍔 hamburger;🍟 french fries;🍕 pizza;🌭 hot dog;🥪 sandwich;🌮 taco;🌯 burrito;🫔 tamale;🥙 stuffed flatbread;🧆 falafel;🥚 egg;🍳 cooking;🥘 shallow pan of food;🍲 pot of food;🫕 fondue;🥣 bowl with spoon;🥗 green salad;🍿 popcorn;🧈 butter;🧂 salt;🥫 canned food;🍱 bento box;🍘 rice cracker;🍙 rice ball;🍚 cooked rice;🍛 curry rice;🍜 steaming bowl;🍝 spaghetti;🍠 roasted sweet potato;🍢 oden;🍣 sushi;🍤 fried shrimp;🍥 fish cake with swirl;🥮 moon cake;🍡 dango;🥟 dumpling;🥠 fortune cookie;🥡 takeout box;🍦 soft ice cream;🍧 shaved ice;🍨 ice cream;🍩 doughnut;🍪 cookie;🎂 birthday cake;🍰 shortcake;🧁 cupcake;🥧 pie;🍫 chocolate bar;🍬 candy;🍭 lollipop;🍮 custard;🍯 honey pot;🍼 baby bottle;🥛 glass of milk;☕ hot beverage;🫖 teapot;🍵 teacup without handle;🍶 sake;🍾 bottle with popping cork;🍷 wine glass;🍸 cocktail glass;🍹 tropical drink;🍺 beer mug;🍻 clinking beer mugs;🥂 clinking glasses;🥃 tumbler glass;🫗 pouring liquid;🥤 cup with straw;🧋 bubble tea;🧃 beverage box;🧉 mate;🧊 ice;🥢 chopsticks;🍽️ fork and knife with plate;🍴 fork and knife;🥄 spoon;🔪 kitchen knife;🫙 jar;🏺 amphora'],
  ['Travel', '🌍 globe showing europe-africa;🌎 globe showing americas;🌏 globe showing asia-australia;🌐 globe with meridians;🗺️ world map;🗾 map of japan;🧭 compass;🏔️ snow-capped mountain;⛰️ mountain;🌋 volcano;🗻 mount fuji;🏕️ camping;🏖️ beach with umbrella;🏜️ desert;🏝️ desert island;🏞️ national park;🏟️ stadium;🏛️ classical building;🏗️ building construction;🧱 brick;🪨 rock;🪵 wood;🛖 hut;🏘️ houses;🏚️ derelict house;🏠 house;🏡 house with garden;🏢 office building;🏣 japanese post office;🏤 post office;🏥 hospital;🏦 bank;🏨 hotel;🏩 love hotel;🏪 convenience store;🏫 school;🏬 department store;🏭 factory;🏯 japanese castle;🏰 castle;💒 wedding;🗼 tokyo tower;🗽 statue of liberty;⛪ church;🕌 mosque;🛕 hindu temple;🕍 synagogue;⛩️ shinto shrine;🕋 kaaba;⛲ fountain;⛺ tent;🌁 foggy;🌃 night with stars;🏙️ cityscape;🌄 sunrise over mountains;🌅 sunrise;🌆 cityscape at dusk;🌇 sunset;🌉 bridge at night;♨️ hot springs;🎠 carousel horse;🛝 playground slide;🎡 ferris wheel;🎢 roller coaster;💈 barber pole;🎪 circus tent;🚂 locomotive;🚃 railway car;🚄 high-speed train;🚅 bullet train;🚆 train;🚇 metro;🚈 light rail;🚉 station;🚊 tram;🚝 monorail;🚞 mountain railway;🚋 tram car;🚌 bus;🚍 oncoming bus;🚎 trolleybus;🚐 minibus;🚑 ambulance;🚒 fire engine;🚓 police car;🚔 oncoming police car;🚕 taxi;🚖 oncoming taxi;🚗 automobile;🚘 oncoming automobile;🚙 sport utility vehicle;🛻 pickup truck;🚚 delivery truck;🚛 articulated lorry;🚜 tractor;🏎️ racing car;🏍️ motorcycle;🛵 motor scooter;🦽 manual wheelchair;🦼 motorized wheelchair;🛺 auto rickshaw;🚲 bicycle;🛴 kick scooter;🛹 skateboard;🛼 roller skate;🚏 bus stop;🛣️ motorway;🛤️ railway track;🛢️ oil drum;⛽ fuel pump;🛞 wheel;🚨 police car light;🚥 horizontal traffic light;🚦 vertical traffic light;🛑 stop sign;🚧 construction;⚓ anchor;🛟 ring buoy;⛵ sailboat;🛶 canoe;🚤 speedboat;🛳️ passenger ship;⛴️ ferry;🛥️ motor boat;🚢 ship;✈️ airplane;🛩️ small airplane;🛫 airplane departure;🛬 airplane arrival;🪂 parachute;💺 seat;🚁 helicopter;🚟 suspension railway;🚠 mountain cableway;🚡 aerial tramway;🛰️ satellite;🚀 rocket;🛸 flying saucer;🛎️ bellhop bell;🧳 luggage;⌛ hourglass done;⏳ hourglass not done;⌚ watch;⏰ alarm clock;⏱️ stopwatch;⏲️ timer clock;🕰️ mantelpiece clock;🕛 twelve o’clock;🕧 twelve-thirty;🕐 one o’clock;🕜 one-thirty;🕑 two o’clock;🕝 two-thirty;🕒 three o’clock;🕞 three-thirty;🕓 four o’clock;🕟 four-thirty;🕔 five o’clock;🕠 five-thirty;🕕 six o’clock;🕡 six-thirty;🕖 seven o’clock;🕢 seven-thirty;🕗 eight o’clock;🕣 eight-thirty;🕘 nine o’clock;🕤 nine-thirty;🕙 ten o’clock;🕥 ten-thirty;🕚 eleven o’clock;🕦 eleven-thirty;🌑 new moon;🌒 waxing crescent moon;🌓 first quarter moon;🌔 waxing gibbous moon;🌕 full moon;🌖 waning gibbous moon;🌗 last quarter moon;🌘 waning crescent moon;🌙 crescent moon;🌚 new moon face;🌛 first quarter moon face;🌜 last quarter moon face;🌡️ thermometer;☀️ sun;🌝 full moon face;🌞 sun with face;🪐 ringed planet;⭐ star;🌟 glowing star;🌠 shooting star;🌌 milky way;☁️ cloud;⛅ sun behind cloud;⛈️ cloud with lightning and rain;🌤️ sun behind small cloud;🌥️ sun behind large cloud;🌦️ sun behind rain cloud;🌧️ cloud with rain;🌨️ cloud with snow;🌩️ cloud with lightning;🌪️ tornado;🌫️ fog;🌬️ wind face;🌀 cyclone;🌈 rainbow;🌂 closed umbrella;☂️ umbrella;☔ umbrella with rain drops;⛱️ umbrella on ground;⚡ high voltage;❄️ snowflake;☃️ snowman;⛄ snowman without snow;☄️ comet;🔥 fire;💧 droplet;🌊 water wave'],
  ['Activities', '🎃 jack-o-lantern;🎄 christmas tree;🎆 fireworks;🎇 sparkler;🧨 firecracker;✨ sparkles;🎈 balloon;🎉 party popper;🎊 confetti ball;🎋 tanabata tree;🎍 pine decoration;🎎 japanese dolls;🎏 carp streamer;🎐 wind chime;🎑 moon viewing ceremony;🧧 red envelope;🎀 ribbon;🎁 wrapped gift;🎗️ reminder ribbon;🎟️ admission tickets;🎫 ticket;🎖️ military medal;🏆 trophy;🏅 sports medal;🥇 1st place medal;🥈 2nd place medal;🥉 3rd place medal;⚽ soccer ball;⚾ baseball;🥎 softball;🏀 basketball;🏐 volleyball;🏈 american football;🏉 rugby football;🎾 tennis;🥏 flying disc;🎳 bowling;🏏 cricket game;🏑 field hockey;🏒 ice hockey;🥍 lacrosse;🏓 ping pong;🏸 badminton;🥊 boxing glove;🥋 martial arts uniform;🥅 goal net;⛳ flag in hole;⛸️ ice skate;🎣 fishing pole;🤿 diving mask;🎽 running shirt;🎿 skis;🛷 sled;🥌 curling stone;🎯 bullseye;🪀 yo-yo;🪁 kite;🔫 water pistol;🎱 pool 8 ball;🔮 crystal ball;🪄 magic wand;🎮 video game;🕹️ joystick;🎰 slot machine;🎲 game die;🧩 puzzle piece;🧸 teddy bear;🪅 piñata;🪩 mirror ball;🪆 nesting dolls;♠️ spade suit;♥️ heart suit;♦️ diamond suit;♣️ club suit;♟️ chess pawn;🃏 joker;🀄 mahjong red dragon;🎴 flower playing cards;🎭 performing arts;🖼️ framed picture;🎨 artist palette;🧵 thread;🪡 sewing needle;🧶 yarn;🪢 knot'],
  ['Objects', '👓 glasses;🕶️ sunglasses;🥽 goggles;🥼 lab coat;🦺 safety vest;👔 necktie;👕 t-shirt;👖 jeans;🧣 scarf;🧤 gloves;🧥 coat;🧦 socks;👗 dress;👘 kimono;🥻 sari;🩱 one-piece swimsuit;🩲 briefs;🩳 shorts;👙 bikini;👚 woman’s clothes;🪭 folding hand fan;👛 purse;👜 handbag;👝 clutch bag;🛍️ shopping bags;🎒 backpack;🩴 thong sandal;👞 man’s shoe;👟 running shoe;🥾 hiking boot;🥿 flat shoe;👠 high-heeled shoe;👡 woman’s sandal;🩰 ballet shoes;👢 woman’s boot;🪮 hair pick;👑 crown;👒 woman’s hat;🎩 top hat;🎓 graduation cap;🧢 billed cap;🪖 military helmet;⛑️ rescue worker’s helmet;📿 prayer beads;💄 lipstick;💍 ring;💎 gem stone;🔇 muted speaker;🔈 speaker low volume;🔉 speaker medium volume;🔊 speaker high volume;📢 loudspeaker;📣 megaphone;📯 postal horn;🔔 bell;🔕 bell with slash;🎼 musical score;🎵 musical note;🎶 musical notes;🎙️ studio microphone;🎚️ level slider;🎛️ control knobs;🎤 microphone;🎧 headphone;📻 radio;🎷 saxophone;🎺 trumpet;🪗 accordion;🎸 guitar;🎹 musical keyboard;🎻 violin;🪕 banjo;🥁 drum;🪘 long drum;🪇 maracas;🪈 flute;📱 mobile phone;📲 mobile phone with arrow;☎️ telephone;📞 telephone receiver;📟 pager;📠 fax machine;🔋 battery;🪫 low battery;🔌 electric plug;💻 laptop;🖥️ desktop computer;🖨️ printer;⌨️ keyboard;🖱️ computer mouse;🖲️ trackball;💽 computer disk;💾 floppy disk;💿 optical disk;📀 dvd;🧮 abacus;🎥 movie camera;🎞️ film frames;📽️ film projector;🎬 clapper board;📺 television;📷 camera;📸 camera with flash;📹 video camera;📼 videocassette;🔍 magnifying glass tilted left;🔎 magnifying glass tilted right;🕯️ candle;💡 light bulb;🔦 flashlight;🏮 red paper lantern;🪔 diya lamp;📔 notebook with decorative cover;📕 closed book;📖 open book;📗 green book;📘 blue book;📙 orange book;📚 books;📓 notebook;📒 ledger;📃 page with curl;📜 scroll;📄 page facing up;📰 newspaper;🗞️ rolled-up newspaper;📑 bookmark tabs;🔖 bookmark;🏷️ label;🪙 coin;💰 money bag;💴 yen banknote;💵 dollar banknote;💶 euro banknote;💷 pound banknote;💸 money with wings;💳 credit card;🧾 receipt;💹 chart increasing with yen;✉️ envelope;📧 e-mail;📨 incoming envelope;📩 envelope with arrow;📤 outbox tray;📥 inbox tray;📦 package;📫 closed mailbox with raised flag;📪 closed mailbox with lowered flag;📬 open mailbox with raised flag;📭 open mailbox with lowered flag;📮 postbox;🗳️ ballot box with ballot;✏️ pencil;✒️ black nib;🖋️ fountain pen;🖊️ pen;🖌️ paintbrush;🖍️ crayon;📝 memo;💼 briefcase;📁 file folder;📂 open file folder;🗂️ card index dividers;📅 calendar;📆 tear-off calendar;🗒️ spiral notepad;🗓️ spiral calendar;📇 card index;📈 chart increasing;📉 chart decreasing;📊 bar chart;📋 clipboard;📌 pushpin;📍 round pushpin;📎 paperclip;🖇️ linked paperclips;📏 straight ruler;📐 triangular ruler;✂️ scissors;🗃️ card file box;🗄️ file cabinet;🗑️ wastebasket;🔒 locked;🔓 unlocked;🔏 locked with pen;🔐 locked with key;🔑 key;🗝️ old key;🔨 hammer;🪓 axe;⛏️ pick;⚒️ hammer and pick;🛠️ hammer and wrench;🗡️ dagger;⚔️ crossed swords;💣 bomb;🪃 boomerang;🏹 bow and arrow;🛡️ shield;🪚 carpentry saw;🔧 wrench;🪛 screwdriver;🔩 nut and bolt;⚙️ gear;🗜️ clamp;⚖️ balance scale;🦯 white cane;🔗 link;⛓️ chains;🪝 hook;🧰 toolbox;🧲 magnet;🪜 ladder;⚗️ alembic;🧪 test tube;🧫 petri dish;🧬 dna;🔬 microscope;🔭 telescope;📡 satellite antenna;💉 syringe;🩸 drop of blood;💊 pill;🩹 adhesive bandage;🩼 crutch;🩺 stethoscope;🩻 x-ray;🚪 door;🛗 elevator;🪞 mirror;🪟 window;🛏️ bed;🛋️ couch and lamp;🪑 chair;🚽 toilet;🪠 plunger;🚿 shower;🛁 bathtub;🪤 mouse trap;🪒 razor;🧴 lotion bottle;🧷 safety pin;🧹 broom;🧺 basket;🧻 roll of paper;🪣 bucket;🧼 soap;🫧 bubbles;🪥 toothbrush;🧽 sponge;🧯 fire extinguisher;🛒 shopping cart;🚬 cigarette;⚰️ coffin;🪦 headstone;⚱️ funeral urn;🧿 nazar amulet;🪬 hamsa;🗿 moai;🪧 placard;🪪 identification card'],
  ['Symbols', '🏧 atm sign;🚮 litter in bin sign;🚰 potable water;♿ wheelchair symbol;🚹 men’s room;🚺 women’s room;🚻 restroom;🚼 baby symbol;🚾 water closet;🛂 passport control;🛃 customs;🛄 baggage claim;🛅 left luggage;⚠️ warning;🚸 children crossing;⛔ no entry;🚫 prohibited;🚳 no bicycles;🚭 no smoking;🚯 no littering;🚱 non-potable water;🚷 no pedestrians;📵 no mobile phones;🔞 no one under eighteen;☢️ radioactive;☣️ biohazard;⬆️ up arrow;↗️ up-right arrow;➡️ right arrow;↘️ down-right arrow;⬇️ down arrow;↙️ down-left arrow;⬅️ left arrow;↖️ up-left arrow;↕️ up-down arrow;↔️ left-right arrow;↩️ right arrow curving left;↪️ left arrow curving right;⤴️ right arrow curving up;⤵️ right arrow curving down;🔃 clockwise vertical arrows;🔄 counterclockwise arrows button;🔙 back arrow;🔚 end arrow;🔛 on! arrow;🔜 soon arrow;🔝 top arrow;🛐 place of worship;⚛️ atom symbol;🕉️ om;✡️ star of david;☸️ wheel of dharma;☯️ yin yang;✝️ latin cross;☦️ orthodox cross;☪️ star and crescent;☮️ peace symbol;🕎 menorah;🔯 dotted six-pointed star;🪯 khanda;♈ aries;♉ taurus;♊ gemini;♋ cancer;♌ leo;♍ virgo;♎ libra;♏ scorpio;♐ sagittarius;♑ capricorn;♒ aquarius;♓ pisces;⛎ ophiuchus;🔀 shuffle tracks button;🔁 repeat button;🔂 repeat single button;▶️ play button;⏩ fast-forward button;⏭️ next track button;⏯️ play or pause button;◀️ reverse button;⏪ fast reverse button;⏮️ last track button;🔼 upwards button;⏫ fast up button;🔽 downwards button;⏬ fast down button;⏸️ pause button;⏹️ stop button;⏺️ record button;⏏️ eject button;🎦 cinema;🔅 dim button;🔆 bright button;📶 antenna bars;🛜 wireless;📳 vibration mode;📴 mobile phone off;♀️ female sign;♂️ male sign;⚧️ transgender symbol;✖️ multiply;➕ plus;➖ minus;➗ divide;🟰 heavy equals sign;♾️ infinity;‼️ double exclamation mark;⁉️ exclamation question mark;❓ red question mark;❔ white question mark;❕ white exclamation mark;❗ red exclamation mark;〰️ wavy dash;💱 currency exchange;💲 heavy dollar sign;⚕️ medical symbol;♻️ recycling symbol;⚜️ fleur-de-lis;🔱 trident emblem;📛 name badge;🔰 japanese symbol for beginner;⭕ hollow red circle;✅ check mark button;☑️ check box with check;✔️ check mark;❌ cross mark;❎ cross mark button;➰ curly loop;➿ double curly loop;〽️ part alternation mark;✳️ eight-spoked asterisk;✴️ eight-pointed star;❇️ sparkle;©️ copyright;®️ registered;™️ trade mark;#️⃣ keycap: #;*️⃣ keycap: *;0️⃣ keycap: 0;1️⃣ keycap: 1;2️⃣ keycap: 2;3️⃣ keycap: 3;4️⃣ keycap: 4;5️⃣ keycap: 5;6️⃣ keycap: 6;7️⃣ keycap: 7;8️⃣ keycap: 8;9️⃣ keycap: 9;🔟 keycap: 10;🔠 input latin uppercase;🔡 input latin lowercase;🔢 input numbers;🔣 input symbols;🔤 input latin letters;🅰️ a button (blood type);🆎 ab button (blood type);🅱️ b button (blood type);🆑 cl button;🆒 cool button;🆓 free button;ℹ️ information;🆔 id button;Ⓜ️ circled m;🆕 new button;🆖 ng button;🅾️ o button (blood type);🆗 ok button;🅿️ p button;🆘 sos button;🆙 up! button;🆚 vs button;🈁 japanese “here” button;🈂️ japanese “service charge” button;🈷️ japanese “monthly amount” button;🈶 japanese “not free of charge” button;🈯 japanese “reserved” button;🉐 japanese “bargain” button;🈹 japanese “discount” button;🈚 japanese “free of charge” button;🈲 japanese “prohibited” button;🉑 japanese “acceptable” button;🈸 japanese “application” button;🈴 japanese “passing grade” button;🈳 japanese “vacancy” button;㊗️ japanese “congratulations” button;㊙️ japanese “secret” button;🈺 japanese “open for business” button;🈵 japanese “no vacancy” button;🔴 red circle;🟠 orange circle;🟡 yellow circle;🟢 green circle;🔵 blue circle;🟣 purple circle;🟤 brown circle;⚫ black circle;⚪ white circle;🟥 red square;🟧 orange square;🟨 yellow square;🟩 green square;🟦 blue square;🟪 purple square;🟫 brown square;⬛ black large square;⬜ white large square;◼️ black medium square;◻️ white medium square;◾ black medium-small square;◽ white medium-small square;▪️ black small square;▫️ white small square;🔶 large orange diamond;🔷 large blue diamond;🔸 small orange diamond;🔹 small blue diamond;🔺 red triangle pointed up;🔻 red triangle pointed down;💠 diamond with a dot;🔘 radio button;🔳 white square button;🔲 black square button'],
  ['Flags', '🏁 chequered flag;🚩 triangular flag;🎌 crossed flags;🏴 black flag;🏳️ white flag;🏳️‍🌈 rainbow flag;🏳️‍⚧️ transgender flag;🏴‍☠️ pirate flag;🇦🇨 ascension island;🇦🇩 andorra;🇦🇪 united arab emirates;🇦🇫 afghanistan;🇦🇬 antigua & barbuda;🇦🇮 anguilla;🇦🇱 albania;🇦🇲 armenia;🇦🇴 angola;🇦🇶 antarctica;🇦🇷 argentina;🇦🇸 american samoa;🇦🇹 austria;🇦🇺 australia;🇦🇼 aruba;🇦🇽 åland islands;🇦🇿 azerbaijan;🇧🇦 bosnia & herzegovina;🇧🇧 barbados;🇧🇩 bangladesh;🇧🇪 belgium;🇧🇫 burkina faso;🇧🇬 bulgaria;🇧🇭 bahrain;🇧🇮 burundi;🇧🇯 benin;🇧🇱 st. barthélemy;🇧🇲 bermuda;🇧🇳 brunei;🇧🇴 bolivia;🇧🇶 caribbean netherlands;🇧🇷 brazil;🇧🇸 bahamas;🇧🇹 bhutan;🇧🇻 bouvet island;🇧🇼 botswana;🇧🇾 belarus;🇧🇿 belize;🇨🇦 canada;🇨🇨 cocos (keeling) islands;🇨🇩 congo - kinshasa;🇨🇫 central african republic;🇨🇬 congo - brazzaville;🇨🇭 switzerland;🇨🇮 côte d’ivoire;🇨🇰 cook islands;🇨🇱 chile;🇨🇲 cameroon;🇨🇳 china;🇨🇴 colombia;🇨🇵 clipperton island;🇨🇷 costa rica;🇨🇺 cuba;🇨🇻 cape verde;🇨🇼 curaçao;🇨🇽 christmas island;🇨🇾 cyprus;🇨🇿 czechia;🇩🇪 germany;🇩🇬 diego garcia;🇩🇯 djibouti;🇩🇰 denmark;🇩🇲 dominica;🇩🇴 dominican republic;🇩🇿 algeria;🇪🇦 ceuta & melilla;🇪🇨 ecuador;🇪🇪 estonia;🇪🇬 egypt;🇪🇭 western sahara;🇪🇷 eritrea;🇪🇸 spain;🇪🇹 ethiopia;🇪🇺 european union;🇫🇮 finland;🇫🇯 fiji;🇫🇰 falkland islands;🇫🇲 micronesia;🇫🇴 faroe islands;🇫🇷 france;🇬🇦 gabon;🇬🇧 united kingdom;🇬🇩 grenada;🇬🇪 georgia;🇬🇫 french guiana;🇬🇬 guernsey;🇬🇭 ghana;🇬🇮 gibraltar;🇬🇱 greenland;🇬🇲 gambia;🇬🇳 guinea;🇬🇵 guadeloupe;🇬🇶 equatorial guinea;🇬🇷 greece;🇬🇸 south georgia & south sandwich islands;🇬🇹 guatemala;🇬🇺 guam;🇬🇼 guinea-bissau;🇬🇾 guyana;🇭🇰 hong kong sar china;🇭🇲 heard & mcdonald islands;🇭🇳 honduras;🇭🇷 croatia;🇭🇹 haiti;🇭🇺 hungary;🇮🇨 canary islands;🇮🇩 indonesia;🇮🇪 ireland;🇮🇱 israel;🇮🇲 isle of man;🇮🇳 india;🇮🇴 british indian ocean territory;🇮🇶 iraq;🇮🇷 iran;🇮🇸 iceland;🇮🇹 italy;🇯🇪 jersey;🇯🇲 jamaica;🇯🇴 jordan;🇯🇵 japan;🇰🇪 kenya;🇰🇬 kyrgyzstan;🇰🇭 cambodia;🇰🇮 kiribati;🇰🇲 comoros;🇰🇳 st. kitts & nevis;🇰🇵 north korea;🇰🇷 south korea;🇰🇼 kuwait;🇰🇾 cayman islands;🇰🇿 kazakhstan;🇱🇦 laos;🇱🇧 lebanon;🇱🇨 st. lucia;🇱🇮 liechtenstein;🇱🇰 sri lanka;🇱🇷 liberia;🇱🇸 lesotho;🇱🇹 lithuania;🇱🇺 luxembourg;🇱🇻 latvia;🇱🇾 libya;🇲🇦 morocco;🇲🇨 monaco;🇲🇩 moldova;🇲🇪 montenegro;🇲🇫 st. martin;🇲🇬 madagascar;🇲🇭 marshall islands;🇲🇰 north macedonia;🇲🇱 mali;🇲🇲 myanmar (burma);🇲🇳 mongolia;🇲🇴 macao sar china;🇲🇵 northern mariana islands;🇲🇶 martinique;🇲🇷 mauritania;🇲🇸 montserrat;🇲🇹 malta;🇲🇺 mauritius;🇲🇻 maldives;🇲🇼 malawi;🇲🇽 mexico;🇲🇾 malaysia;🇲🇿 mozambique;🇳🇦 namibia;🇳🇨 new caledonia;🇳🇪 niger;🇳🇫 norfolk island;🇳🇬 nigeria;🇳🇮 nicaragua;🇳🇱 netherlands;🇳🇴 norway;🇳🇵 nepal;🇳🇷 nauru;🇳🇺 niue;🇳🇿 new zealand;🇴🇲 oman;🇵🇦 panama;🇵🇪 peru;🇵🇫 french polynesia;🇵🇬 papua new guinea;🇵🇭 philippines;🇵🇰 pakistan;🇵🇱 poland;🇵🇲 st. pierre & miquelon;🇵🇳 pitcairn islands;🇵🇷 puerto rico;🇵🇸 palestinian territories;🇵🇹 portugal;🇵🇼 palau;🇵🇾 paraguay;🇶🇦 qatar;🇷🇪 réunion;🇷🇴 romania;🇷🇸 serbia;🇷🇺 russia;🇷🇼 rwanda;🇸🇦 saudi arabia;🇸🇧 solomon islands;🇸🇨 seychelles;🇸🇩 sudan;🇸🇪 sweden;🇸🇬 singapore;🇸🇭 st. helena;🇸🇮 slovenia;🇸🇯 svalbard & jan mayen;🇸🇰 slovakia;🇸🇱 sierra leone;🇸🇲 san marino;🇸🇳 senegal;🇸🇴 somalia;🇸🇷 suriname;🇸🇸 south sudan;🇸🇹 são tomé & príncipe;🇸🇻 el salvador;🇸🇽 sint maarten;🇸🇾 syria;🇸🇿 eswatini;🇹🇦 tristan da cunha;🇹🇨 turks & caicos islands;🇹🇩 chad;🇹🇫 french southern territories;🇹🇬 togo;🇹🇭 thailand;🇹🇯 tajikistan;🇹🇰 tokelau;🇹🇱 timor-leste;🇹🇲 turkmenistan;🇹🇳 tunisia;🇹🇴 tonga;🇹🇷 türkiye;🇹🇹 trinidad & tobago;🇹🇻 tuvalu;🇹🇼 taiwan;🇹🇿 tanzania;🇺🇦 ukraine;🇺🇬 uganda;🇺🇲 u.s. outlying islands;🇺🇳 united nations;🇺🇸 united states;🇺🇾 uruguay;🇺🇿 uzbekistan;🇻🇦 vatican city;🇻🇨 st. vincent & grenadines;🇻🇪 venezuela;🇻🇬 british virgin islands;🇻🇮 u.s. virgin islands;🇻🇳 vietnam;🇻🇺 vanuatu;🇼🇫 wallis & futuna;🇼🇸 samoa;🇽🇰 kosovo;🇾🇪 yemen;🇾🇹 mayotte;🇿🇦 south africa;🇿🇲 zambia;🇿🇼 zimbabwe;🏴󠁧󠁢󠁥󠁮󠁧󠁿 england;🏴󠁧󠁢󠁳󠁣󠁴󠁿 scotland;🏴󠁧󠁢󠁷󠁬󠁳󠁿 wales'],
];

/** @typedef {{ lat: number, lon: number, accuracy?: number }} Place */

/** Map tiles: their size in pixels, and the zoom shown (streets). */
const TILE = 256;
const ZOOM = 16;

/**
 * A place as a small map from OpenStreetMap tiles with a pin in the middle,
 * linking to it on openstreetmap.org (§5.4).
 * @param {{ lat: number, lon: number }} place
 */
export function mapView(place) {
  const n = 2 ** ZOOM;
  // Web Mercator, in pixels of the whole world at this zoom.
  const x = ((place.lon + 180) / 360) * n * TILE;
  const r = (place.lat * Math.PI) / 180;
  const y = ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * n * TILE;
  // Enough tiles for the widest map, with the place in the middle.
  const [w, hgt] = [3 * TILE, 2 * TILE];
  const [left, top] = [x - w / 2, y - hgt / 2];
  const tiles = [];
  for (let tx = Math.floor(left / TILE); tx * TILE < left + w; tx++) {
    for (let ty = Math.max(0, Math.floor(top / TILE)); ty * TILE < top + hgt && ty < n; ty++) {
      const img = h('img', {
        alt: '',
        draggable: 'false',
        // The tile servers want to know which site asks (their usage policy).
        referrerpolicy: 'origin',
        src: `https://tile.openstreetmap.org/${ZOOM}/${((tx % n) + n) % n}/${ty}.png`,
      });
      img.style.left = `${tx * TILE - left}px`;
      img.style.top = `${ty * TILE - top}px`;
      tiles.push(img);
    }
  }
  // On a phone, the map app that takes geo: links (RFC 5870); elsewhere,
  // openstreetmap.org.
  const phone = matchMedia('(pointer: coarse)').matches;
  const [lat, lon] = [place.lat.toFixed(5), place.lon.toFixed(5)];
  return h(
    'a',
    {
      class: 'media map',
      href: phone ? `geo:${lat},${lon}?q=${lat},${lon}` : osmUrl(place),
      target: phone ? undefined : '_blank',
      rel: 'noopener noreferrer',
      'aria-label': phone ? t('ui.map.open') : t('ui.map.openOsm'),
      onclick: (/** @type {Event} */ e) => e.stopPropagation(),
    },
    h('div', { class: 'tiles' }, tiles),
    h('div', { class: 'pin' }, icon('place')),
    h('span', { class: 'attribution' }, '© OpenStreetMap'),
  );
}


/** The place on openstreetmap.org. @param {Place} place */
export function osmUrl(place) {
  const [lat, lon] = [place.lat.toFixed(5), place.lon.toFixed(5)];
  return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=17/${lat}/${lon}`;
}

/** A place's coordinates, and how far off they may be. @param {Place} place */
export const coords = (place) =>
  h(
    'div',
    { class: 'coords' },
    `${place.lat.toFixed(5)}, ${place.lon.toFixed(5)}${place.accuracy ? ` · ${t('ui.coords.accuracy', { n: Math.round(place.accuracy) })}` : ''}`,
  );
