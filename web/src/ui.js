// Shared UI pieces: the app context, headers, dialogs, and formatting.

import { h, icon } from './dom.js';

/** @typedef {import('./model.js').Model} Model */
/** @typedef {import('./engine.js').Engine} Engine */

/**
 * A screen: its element, an optional `update` run after every change, and
 * an optional `dispose` run when it is left.
 * @typedef {{ el: HTMLElement, update?: () => void, dispose?: () => void }} Screen
 */

/**
 * @typedef {object} App
 * @property {Model} model
 * @property {Engine} engine
 * @property {(path: string) => void} go Navigates to a `#/` path.
 * @property {(message: string) => void} toast
 * @property {boolean} persisted Whether the browser agreed to keep the data.
 * @property {boolean} [updateReady] The server has a newer version than this page.
 */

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
    opts.back != null && h('a', { class: opts.back === '#/' ? 'icon home' : 'icon', href: opts.back, 'aria-label': 'Back' }, icon('back')),
    opts.onTitle
      ? h('button', { class: 'title link', onclick: opts.onTitle }, title)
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
/** The text sizes Settings offers. */
export const TEXT_SIZES = /** @type {const} */ ([['Small', 0.9], ['Default', 1], ['Large', 1.15], ['Larger', 1.3]]);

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
  document.documentElement.style.fontSize = `${textSize() * 100}%`;
}

/** localStorage key: notifications are on. */
export const NOTIFY = 'qxp.notify';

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
      if (opts.confirm && !confirm(opts.confirm)) return;
      b.disabled = true;
      try {
        await action();
      } catch (e) {
        app.toast(explain(e));
      } finally {
        b.disabled = false;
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
 * screens, or, with an `anchor`, a popover next to that element. Tapping
 * outside it or Escape closes it; so does opening another.
 * @param {(close: () => void) => import('./dom.js').Child} build its content
 * @param {{ anchor?: Element }} [opts]
 * @returns {() => void} close
 */
export function sheet(build, opts = {}) {
  closeSheet();
  const backdrop = h('div', { class: opts.anchor ? 'sheet-backdrop clear' : 'sheet-backdrop' });
  const onKey = (/** @type {KeyboardEvent} */ e) => e.key === 'Escape' && close();
  function close() {
    backdrop.remove();
    document.removeEventListener('keydown', onKey);
    if (openSheet === close) openSheet = null;
  }
  backdrop.addEventListener('click', (e) => e.target === backdrop && close());
  const panel = h('div', { class: opts.anchor ? 'sheet popover flow' : 'sheet flow', role: 'dialog', 'aria-modal': 'true' }, build(close));
  backdrop.append(panel);
  document.addEventListener('keydown', onKey);
  document.body.append(backdrop);
  if (opts.anchor) place(panel, opts.anchor);
  openSheet = close;
  return close;
}

/**
 * Puts a popover below its anchor, or above when there is no room, on the
 * anchor's side (own messages are on the right), inside the window.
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
  let left = anchor.closest('.msg.mine') ? a.right - p.width : a.left;
  left = Math.max(gap, Math.min(left, innerWidth - gap - p.width));
  panel.style.top = `${top}px`;
  panel.style.left = `${left}px`;
}

/** A short user-facing reason for a failed action. @param {unknown} e */
export function explain(e) {
  const s = e instanceof Error ? e.message : String(e);
  if (s.includes('NoRelay')) return 'Not connected to a relay yet.';
  if (s.includes('AlreadyPeer')) return 'Already a contact.';
  if (s.includes('UnknownPeer')) return 'Unknown contact.';
  if (s.includes('Unreachable')) return "Can't reach them yet: the handshake hasn't finished, or they are blocked.";
  if (s.includes('own invitation')) return "That's your own invitation.";
  if (s.includes('NotOwner')) return 'Only the group owner can do that.';
  if (s.includes('AlreadyProvisioned')) return 'Already on that relay.';
  if (s.includes('base64url') || s.includes('Decode') || s.includes('Invalid') || s.includes('InvalidOrigin'))
    return "That doesn't look right. Check that you pasted all of it.";
  return s;
}

/** The first long base64url run in pasted text, or the trimmed text. @param {string} text */
export function token(text) {
  return text.match(/[A-Za-z0-9_-]{40,}/)?.[0] ?? text.trim();
}

const timeFmt = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const dayFmt = new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
const dateFmt = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' });

/** @param {number} ms */
export const time = (ms) => timeFmt.format(ms);

/**
 * A message's time: "now" under a minute, "5 min" under an hour, else the
 * clock time. Elements with `data-at` are refreshed by `refreshStamps`.
 * @param {number} ms
 */
export function stamp(ms) {
  const min = Math.floor((Date.now() - ms) / 60000);
  return min < 1 ? 'now' : min < 60 ? `${min} min` : time(ms);
}

/** Refreshes every `[data-at]` element's `stamp`. */
export function refreshStamps() {
  for (const e of document.querySelectorAll('[data-at]')) {
    const t = stamp(Number(/** @type {HTMLElement} */ (e).dataset.at));
    if (e.textContent !== t) e.textContent = t;
  }
}

/** @param {number} ms */
export function day(ms) {
  const d = new Date(ms);
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return 'Today';
  if (d.toDateString() === new Date(today.getTime() - 86_400_000).toDateString()) return 'Yesterday';
  return d.getFullYear() === today.getFullYear() ? dayFmt.format(d) : dateFmt.format(d);
}

/** Time for a list row: the time today, else the date. @param {number} ms */
export function when(ms) {
  return new Date(ms).toDateString() === new Date().toDateString() ? time(ms) : dateFmt.format(ms);
}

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
 * @param {string | null} [photo] their picture (base64url), shown instead
 */
export const avatar = (name, seed, photo = null) =>
  photo
    ? h('img', { class: 'avatar', src: photoUrl(photo), alt: '' })
    : h('span', { class: `avatar ${hue(seed)}`, 'aria-hidden': 'true' }, [...name][0]?.toUpperCase() ?? '?');

/** A data: URL for a picture (JPEG or WebP, base64url). @param {string} b64url */
function photoUrl(b64url) {
  const b = b64url.replace(/-/g, '+').replace(/_/g, '/');
  // JPEG starts with ff d8 ff, "/9j/" in base64.
  const type = b.startsWith('/9j/') ? 'image/jpeg' : 'image/webp';
  return `data:${type};base64,${b}${'='.repeat((4 - (b.length % 4)) % 4)}`;
}

/** Copies text and confirms with a toast. @param {App} app @param {string} text */
export async function copy(app, text) {
  try {
    await navigator.clipboard.writeText(text);
    app.toast('Copied.');
  } catch {
    app.toast("Couldn't copy; select the text instead.");
  }
}
