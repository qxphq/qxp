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
 */
export const avatar = (name, seed) =>
  h('span', { class: `avatar ${hue(seed)}`, 'aria-hidden': 'true' }, [...name][0]?.toUpperCase() ?? '?');

/** Copies text and confirms with a toast. @param {App} app @param {string} text */
export async function copy(app, text) {
  try {
    await navigator.clipboard.writeText(text);
    app.toast('Copied.');
  } catch {
    app.toast("Couldn't copy; select the text instead.");
  }
}
