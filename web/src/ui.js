// Shared UI pieces: the app context, headers, dialogs, and formatting.

import { h, icon } from './dom.js';
import { bounds } from './engine.js';
import { IdbStore, summary } from './store.js';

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

// Back is one thing, whether tapped or swiped: the back link goes back in
// the browser's history, as a swipe does, instead of adding an entry,
// which made back and forth go in circles. Each entry's state holds its
// depth in qxp (main.js show); at depth 0 nothing in qxp is behind it.
let backing = false;
addEventListener('popstate', () => (backing = false));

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
          'aria-label': 'Back',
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
 * Message text with its web links (http and https only) clickable, opening
 * in a new tab. Punctuation after a link is not part of it, nor a closing
 * bracket without its opening one in the link.
 * @param {string} text @returns {import('./dom.js').Child[]}
 */
export function linkify(text) {
  /** @type {import('./dom.js').Child[]} */
  const out = [];
  let at = 0;
  for (const m of text.matchAll(/\bhttps?:\/\/[^\s<>"]+/gi)) {
    let url = m[0];
    /** @param {string} c @param {string} open */
    const more = (c, open) => url.split(c).length > url.split(open).length;
    for (;;) {
      const last = url.at(-1) ?? '';
      if (/[.,;:!?'*]/.test(last) || (last === ')' && more(')', '(')) || (last === ']' && more(']', '['))) url = url.slice(0, -1);
      else break;
    }
    if (!URL.canParse(url)) continue;
    out.push(text.slice(at, m.index), h('a', { href: url, target: '_blank', rel: 'noopener noreferrer' }, url));
    at = m.index + url.length;
  }
  out.push(text.slice(at));
  return out;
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

/** localStorage key: '0' when read receipts are off. */
export const READ_RECEIPTS = 'qxp.read-receipts';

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
 * screens, or with `center` centered on all, or with an `anchor`, a popover
 * next to that element. Tapping outside it or Escape closes it; so does
 * opening another. It takes the focus, and gives it back when closed.
 * Screen readers name it by `label`, else by its heading if it starts
 * with one.
 * @param {(close: () => void) => import('./dom.js').Child} build its content
 * @param {{ anchor?: Element, center?: boolean, label?: string, onClose?: () => void }} [opts]
 * @returns {() => void} close
 */
export function sheet(build, opts = {}) {
  closeSheet();
  const before = document.activeElement;
  const backdrop = h('div', { class: opts.anchor ? 'sheet-backdrop clear' : opts.center ? 'sheet-backdrop center' : 'sheet-backdrop' });
  const onKey = (/** @type {KeyboardEvent} */ e) => e.key === 'Escape' && close();
  function close() {
    if (!backdrop.isConnected) return;
    backdrop.remove();
    document.removeEventListener('keydown', onKey);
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
          h('button', { class: 'button grow', onclick: close }, 'Cancel'),
          h('button', { class: danger ? 'button grow danger' : 'button grow primary', onclick: () => ((ok = true), close()) }, action),
        ),
      ],
      { center: true, label: action, onClose: () => resolve(ok) },
    );
  });
}

/** How long a chat can be muted for. */
const MUTE = /** @type {const} */ ([
  ['1 hour', 3600e3],
  ['4 hours', 4 * 3600e3],
  ['8 hours', 8 * 3600e3],
  ['1 day', 24 * 3600e3],
  ['1 week', 7 * 24 * 3600e3],
  ['Always', 0],
]);

/**
 * Asks for how long to mute a chat, then mutes it.
 * @param {App} app @param {import('./model.js').Conversation} c @param {Element} [anchor]
 */
export function muteMenu(app, c, anchor) {
  sheet((close) => [
    h('h3', { class: 'section-title' }, `Mute ${c.title}`),
    h(
      'div',
      { class: 'group' },
      MUTE.map(([label, ms]) => menuItem(app, close, label, 'muted', () => app.model.setMuted(c.id, ms ? Date.now() + ms : true))),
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

/** A short user-facing reason for a failed action. @param {unknown} e */
export function explain(e) {
  const s = e instanceof Error ? e.message : String(e);
  if (s.includes('NoRelay')) return 'Not connected to a relay yet.';
  if (s.includes('UnknownPeer')) return 'Unknown contact.';
  if (s.includes('Unreachable')) return "Can't reach them yet: the handshake hasn't finished, or they are blocked.";
  if (s.includes('own invitation')) return "That's your own invitation.";
  if (s.includes('NotOwner')) return 'Only the group owner can do that.';
  if (s.includes('AlreadyProvisioned')) return 'Already on that relay.';
  if (s.includes('base64url') || s.includes('Decode') || s.includes('Invalid'))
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
function stamp(ms) {
  const min = Math.floor((Date.now() - ms) / 60000);
  return min < 1 ? 'now' : min < 60 ? `${min} min` : time(ms);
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
    h('span', { 'aria-hidden': 'true' }, `${prefix}59 min`),
  );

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

/**
 * A contact's status line from its newest presence (§5.4): online while it
 * said so less than a minute ago, else when it was last seen.
 * @param {{ online: boolean, at: number } | undefined} p
 */
export function seen(p) {
  if (!p) return '';
  if (p.online && Date.now() - p.at < 60000) return 'online';
  const d = new Date(p.at).toDateString();
  const yesterday = new Date(Date.now() - 86_400_000).toDateString();
  const on = d === new Date().toDateString() ? 'today' : d === yesterday ? 'yesterday' : dateFmt.format(p.at);
  return `last seen ${on} at ${time(p.at)}`;
}

/** Whether this profile shares, and so sees, online status (§5.4); a synced setting. @param {{ settings?: Record<string, string> }} state */
export const sharesPresence = (state) => state.settings?.presence !== 'off';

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
export function photoUrl(b64url) {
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
function historyHtml(m, chats) {
  const full = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  // With the year: an export can span several.
  const dayFull = new Intl.DateTimeFormat(undefined, { dateStyle: 'full' });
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
      const reactions = m.reactions(msg).map((r) => `${r.emoji} ${r.from.map((k) => esc(m.name(k))).join(', ')}`);
      out.push(
        `<div class="msg${msg.sender === m.me ? ' mine' : ''}">`,
        `<div class="meta"><b>${esc(m.name(msg.sender))}</b> · ${esc(full.format(msg.created_at))}${msg.edited_at ? ' · edited' : ''}</div>`,
        reply ? `<blockquote><b>${esc(m.name(reply.sender))}</b> ${esc(reply.deleted ? 'Message deleted' : summary(reply))}</blockquote>` : '',
        msg.deleted ? '<p class="gone">Message deleted</p>' : `<p>${esc(summary(msg))}</p>`,
        reactions.length ? `<div class="meta">${reactions.join(' · ')}</div>` : '',
        '</div>',
      );
    }
    if (!messages.length) out.push('<p class="gone">No messages on this device.</p>');
    return out.join('\n');
  });
  return `<!DOCTYPE html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>qxp chats</title>
<style>
body { max-width: 720px; margin: 0 auto; padding: 16px; font: 16px/1.4 system-ui, sans-serif; color: #111; }
h2 { margin-top: 32px; } h3 { margin: 24px 0 8px; color: #666; font-size: 13px; text-align: center; }
.msg { margin: 8px 0; padding: 8px 12px; border-radius: 12px; background: #f1f1f1; }
.msg.mine { background: #d6f5ea; }
.meta { color: #666; font-size: 13px; } p { margin: 4px 0 0; white-space: pre-wrap; overflow-wrap: anywhere; }
blockquote { margin: 4px 0 0; padding: 4px 8px; border-left: 3px solid #14c79a; color: #444; font-size: 14px; }
.gone { color: #888; font-style: italic; }
</style></head><body>
<h1>qxp chats</h1>
<p class="meta">Exported by ${esc(m.name(m.me))} on ${esc(full.format(Date.now()))}, from one device: messages it never received or no longer has are missing.</p>
${body.join('\n')}
</body></html>
`;
}

/** The HEIC decoder (vendor/libheif, libheif-js 1.23.7), loaded on first use. @type {Promise<any> | null} */
let libheif = null;

/**
 * A HEIC or HEIF picture as JPEG, which every browser shows; any other file
 * as is. Safari decodes HEIC itself; elsewhere libheif does, fetched only
 * now. A file neither can read stays as is, sent as a plain file.
 * @param {File | Blob} file
 * @returns {Promise<File | Blob>}
 */
export async function fromHeic(file) {
  const name = file instanceof File ? file.name : '';
  if (!/^image\/hei[cf]/i.test(file.type) && !/\.hei[cf]$/i.test(name)) return file;
  try {
    const canvas = document.createElement('canvas');
    const ctx = /** @type {CanvasRenderingContext2D} */ (canvas.getContext('2d'));
    try {
      const img = await createImageBitmap(file);
      canvas.width = img.width;
      canvas.height = img.height;
      ctx.drawImage(img, 0, 0);
      img.close();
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
    }
    const jpeg = await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.9));
    if (!(jpeg instanceof Blob)) throw new Error('JPEG encode failed.');
    return new File([jpeg], name.replace(/\.hei[cf]$/i, '') + '.jpg', { type: 'image/jpeg' });
  } catch (e) {
    debugLog(`HEIC: ${e}`);
    return file;
  }
}

const AVATAR_SIDE = 256;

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
    const zoom = h('input', { type: 'range', min: 1, max: 4, step: 0.01, value: 1, 'aria-label': 'Zoom' });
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
        h('h3', null, 'Choose the photo'),
        view,
        zoom,
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: close }, 'Cancel'),
          h('button', { class: 'button grow primary', onclick: () => ((chosen = { x: -ox / scale, y: -oy / scale, side: side / scale }), close()) }, 'Use'),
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
 * then it is shrunk to 256×256 WebP, or JPEG where the browser cannot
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
  throw new Error('That picture could not be made small enough.');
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
    block: act(() => engine.setBlocked(profile, true), `Block ${c.title}? They will no longer be able to send you anything.`),
    unblock: act(() => engine.setBlocked(profile, false)),
    remove: act(
      () => engine.removePeer(profile),
      `Remove ${c.title}? They disappear from your contacts and chats on all your devices, and can no longer send you anything. You can add them again with a new invitation.`,
    ),
    leave: act(() => engine.leaveGroup(c.id), `Leave ${c.title}?`),
    clear: act(() => m.deleteMessages(c.id, [...m.messages(c.id)]), 'Delete all messages in this chat on this device?'),
  };
}

/** Why the user cannot send here, or null. @param {import('./model.js').Conversation} c */
export function blockedReason(c) {
  if (c.group) {
    if (!c.group.listed) return c.group.status === 'left' ? 'You left this group.' : 'You are no longer in this group.';
    if (c.group.status === 'pending') return 'Join the group to send messages.';
    if (c.group.status === 'left') return 'You left this group.';
    return null;
  }
  if (c.peer?.blocked) return 'You blocked this contact.';
  if (c.peer?.gone) return 'This account was deleted.';
  if (c.peer?.pending) return 'Waiting for them to accept your invitation.';
  return null;
}

/**
 * Saves conversations' history as an HTML file: the share sheet where the
 * browser can share files (phones), else a download. With `remove`, then
 * offers to delete the exported messages from this device; messages that
 * arrived meanwhile stay.
 * @param {App} app
 * @param {string[]} ids conversation IDs
 * @param {boolean} remove
 */
export async function exportHistory(app, ids, remove) {
  const m = app.model;
  const chats = ids.flatMap((id) => {
    const c = m.conversation(id);
    return c ? [{ id, title: c.title, messages: [...m.messages(id)] }] : [];
  });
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
  const count = chats.reduce((n, c) => n + c.messages.length, 0);
  if (!remove || !count) return;
  if (!(await ask(`Was the file saved? Then remove the ${count} exported messages from this device. Your contacts and other devices keep them.`, 'Remove', true))) return;
  for (const c of chats) await m.deleteMessages(c.id, c.messages);
  app.toast('Exported messages removed from this device.');
}

// The app's log, for Settings' "Copy logs": rare events only, kept across
// reloads, and short enough to paste into one message (8192 bytes, §0.2)
// with the header. Never message text, names, or keys. While chasing a bug,
// more debugLog calls can come and go.
const LOG = 'qxp.log';
const LOG_BYTES = 7000;
/** @param {string} what */
export function debugLog(what) {
  const line = `${new Date().toISOString().slice(5, 23).replace('T', ' ')} ${what.slice(0, 300).replace(/\n/g, ' ')}`;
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
 * line on this app and device. Times are UTC.
 */
export async function debugLogs() {
  // @ts-ignore Safari's Audio Session API
  const session = navigator.audioSession?.type ?? '-';
  const app = matchMedia('(display-mode: standalone)').matches ? 'installed' : 'browser';
  const head = `qxp ${(await fetchVersion()) ?? 'development'}, ${app}, audio ${audio?.state ?? 'none'}/${session}, ${navigator.userAgent}`;
  const sw = await IdbStore.open()
    .then((s) => s.setting('sw-log'))
    .catch(() => '');
  /** @param {unknown} t */
  const lines = (t) => (typeof t === 'string' ? t.split('\n').filter(Boolean) : []);
  // Stable: lines of the same millisecond keep their order.
  const all = [...lines(localStorage.getItem(LOG)), ...lines(sw)].sort((a, b) => (a.slice(0, 18) < b.slice(0, 18) ? -1 : a.slice(0, 18) > b.slice(0, 18) ? 1 : 0));
  const enc = new TextEncoder();
  let size = all.reduce((n, l) => n + enc.encode(l).length + 1, 0);
  while (size > LOG_BYTES) size -= enc.encode(/** @type {string} */ (all.shift())).length + 1;
  return `${head}\n${all.length ? `${all.join('\n')}\n` : 'no events\n'}`;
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
      if ((await Notification.requestPermission()) !== 'granted') throw new Error('Notifications are blocked in the browser settings for this site.');
      if (pushable()) {
        await app.engine.pushOn(await navigator.serviceWorker.register('sw.js', { type: 'module' }));
        localStorage.setItem(PUSH, '1');
      }
      localStorage.setItem(NOTIFY, '1');
      if (pushable()) app.toast('You get a notification for new messages, even when qxp is closed.');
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
  if (!audio) {
    audio = new AudioContext();
    logAudio(`new ${audio.state}`);
    const a = audio;
    a.onstatechange = () => logAudio(a.state);
  }
  return audio;
}
// iOS can leave a context "running" but silent after qxp was in the
// background or the audio route changed: back in view, a fresh one is made
// on the next sound. The log notes whether the old one's clock still moved.
document.addEventListener('visibilitychange', () => {
  const a = audio;
  if (document.visibilityState !== 'visible' || !a) return;
  audio = null;
  const t = a.currentTime;
  setTimeout(() => {
    logAudio(`old clock +${Math.round((a.currentTime - t) * 1000)}ms/250`);
    a.close().catch(() => {});
  }, 250);
});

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
    if (audio.state !== 'running') logAudio(`tone while ${audio.state}`);
    audio.resume().catch((e) => logAudio(`resume failed ${e}`));
    const t = audio.currentTime + after;
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    osc.frequency.setValueAtTime(from, t);
    osc.frequency.exponentialRampToValueAtTime(to, t + length * 0.75);
    gain.gain.setValueAtTime(0.0001, t);
    gain.gain.exponentialRampToValueAtTime(volume, t + 0.005);
    gain.gain.exponentialRampToValueAtTime(0.0001, t + length);
    osc.connect(gain).connect(audio.destination);
    osc.start(t);
    osc.stop(t + length + 0.01);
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
    app.toast('Copied.');
  } catch {
    app.toast("Couldn't copy; select the text instead.");
  }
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
  let x = 0;
  let y = 0;
  let held = false;
  const cancel = () => clearTimeout(timer);
  /** @param {Event} e */
  const swallow = (e) => (e.stopPropagation(), e.preventDefault());
  el.addEventListener('pointerdown', (e) => {
    held = false;
    if (e.pointerType !== 'touch') return;
    x = e.clientX;
    y = e.clientY;
    timer = setTimeout(() => {
      held = true;
      haptic();
      // Closes the keyboard, which would cover the menu.
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      run();
    }, 450);
  });
  el.addEventListener('pointermove', (e) => Math.hypot(e.clientX - x, e.clientY - y) > 10 && cancel());
  el.addEventListener('pointercancel', cancel);
  el.addEventListener('pointerup', () => {
    cancel();
    if (!held) return;
    window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, { capture: true }), 500);
  });
  el.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (!held) run();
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
