// The picture surface over the whole window, for one picture or a gallery's;
// opened from the chat screen and, through `bigAvatar`, from ui.js.

import { h, icon } from './dom.js';
import { t } from './i18n.js';

/** @typedef {{ url?: string | null, load?: () => Promise<string | null>, fill?: boolean, save?: () => unknown }} Picture */

/**
 * Shows `pictures` over the whole window. A tap closes it; a zoomed picture
 * pans; an unzoomed one swipes up or down to close, and sideways (or with
 * the arrow keys) to the next or previous one.
 * @param {Picture[]} pictures
 */
export function viewer(pictures) {
  let i = 0;
  const img = /** @type {HTMLImageElement} */ (h('img', { alt: '', draggable: false }));
  const button = h(
    'button',
    { class: 'icon save', 'aria-label': t('common.save'), title: t('common.save'), onpointerdown: (/** @type {Event} */ e) => e.stopPropagation(), onclick: () => pictures[i].save?.() },
    icon('download'),
  );
  const count = h('span', { class: 'count', 'aria-hidden': 'true' });
  const el = h('div', { class: 'viewer', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('viewer.picture'), tabindex: '-1' }, img, button, pictures.length > 1 && count);
  const app = document.getElementById('app');
  const opener = document.activeElement;
  // Fingers: two pinch to zoom (and move), one moves a zoomed picture, or
  // swipes an unzoomed one: up or down to close, sideways to the next one;
  // a tap closes or unzooms.
  /** @type {Map<number, { x: number, y: number }>} */
  const fingers = new Map();
  let s = 1;
  let tx = 0;
  let ty = 0;
  /** The gesture's start: zoom, offset, and where its fingers were. */
  let from = { s: 1, tx: 0, ty: 0, x: 0, y: 0, d: 1 };
  let moved = false;
  const mid = () => {
    const p = [...fingers.values()];
    const x = p.reduce((a, q) => a + q.x, 0) / p.length;
    const y = p.reduce((a, q) => a + q.y, 0) / p.length;
    return { x, y, d: p.length > 1 ? Math.hypot(p[0].x - p[1].x, p[0].y - p[1].y) : 1 };
  };
  const begin = () => (from = { s, tx, ty, ...mid() });
  /** @param {boolean} [animate] */
  const show = (animate) => {
    img.style.transition = animate ? 'transform 0.2s ease-out' : '';
    img.style.transform = `translate(${tx}px, ${ty}px) scale(${s})`;
    el.style.backgroundColor = s === 1 && ty ? `rgba(0, 0, 0, ${0.9 * Math.max(0.2, 1 - Math.abs(ty) / 400)})` : '';
  };
  /**
   * Puts picture `i` up, slid in from the side it comes from.
   * @param {number} [dir] 1 for the next one, -1 for the one before
   */
  const picture = (dir = 0) => {
    const p = pictures[i];
    img.className = p.fill ? 'fill' : '';
    if (p.url) img.src = p.url;
    else {
      // Not read yet: it shows once it is, unless another is up by then.
      img.removeAttribute('src');
      const at = i;
      p.load?.().then((url) => at === i && url && (img.src = url));
    }
    button.hidden = !p.save;
    count.textContent = `${i + 1} / ${pictures.length}`;
    s = 1;
    tx = ty = 0;
    show();
    if (dir) img.animate([{ transform: `translateX(${dir * el.clientWidth}px)` }, { transform: 'translateX(0)' }], { duration: 200, easing: 'ease-out' });
  };
  /** @param {boolean} [tap] closed by a tap: the click it leaves is not on what was behind it */
  const close = (tap = false) => {
    el.remove();
    if (app) app.inert = false;
    if (opener instanceof HTMLElement && opener.isConnected) opener.focus({ preventScroll: true });
    document.removeEventListener('keydown', keys);
    if (!tap) return;
    // The tap's leftover mouse events land on what is under the finger:
    // swallow them so they focus or click through to the chat behind.
    const swallow = (/** @type {Event} */ e) => (e.stopPropagation(), e.preventDefault());
    const types = ['pointerdown', 'mousedown', 'click'];
    for (const t of types) window.addEventListener(t, swallow, { capture: true, once: true });
    setTimeout(() => {
      for (const t of types) window.removeEventListener(t, swallow, { capture: true });
    }, 300);
  };
  /** @param {KeyboardEvent} e */
  const keys = (e) => {
    if (e.key === 'Escape') close();
    else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') turn(e.key === 'ArrowRight' ? 1 : -1);
  };
  /** Swipes to the next picture, if there is one. @param {number} dir */
  const turn = (dir) => {
    if (i + dir < 0 || i + dir >= pictures.length) return;
    i += dir;
    picture(dir);
  };
  el.addEventListener('pointerdown', (e) => {
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (fingers.size === 1) moved = false;
    begin();
  });
  el.addEventListener('pointermove', (e) => {
    if (!fingers.has(e.pointerId)) return;
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const now = mid();
    if (Math.hypot(now.x - from.x, now.y - from.y) > 10 || fingers.size > 1) moved = true;
    if (!moved) return;
    if (fingers.size > 1) {
      // The point between the fingers stays under them; transforms work
      // from the picture's center.
      const r = el.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      s = Math.min(5, Math.max(1, (from.s * now.d) / from.d));
      tx = now.x - cx - ((from.x - cx - from.tx) * s) / from.s;
      ty = now.y - cy - ((from.y - cy - from.ty) * s) / from.s;
    } else if (s > 1) {
      tx = from.tx + now.x - from.x;
      ty = from.ty + now.y - from.y;
    } else if (pictures.length > 1 && Math.abs(now.x - from.x) > Math.abs(now.y - from.y)) {
      tx = now.x - from.x;
      ty = 0;
    } else {
      tx = 0;
      ty = now.y - from.y;
    }
    show();
  });
  /** @param {PointerEvent} e */
  const lift = (e) => {
    if (!fingers.delete(e.pointerId)) return;
    if (fingers.size) return begin();
    if (!moved) {
      if (s > 1) {
        s = 1;
        tx = ty = 0;
        show(true);
      } else close(true);
    } else if (s === 1) {
      const dir = tx < 0 ? 1 : -1;
      if (Math.abs(tx) > Math.min(120, el.clientWidth / 4) && pictures[i + dir]) turn(dir);
      else if (Math.abs(ty) > 120) close();
      else {
        tx = ty = 0;
        show(true);
      }
    }
  };
  el.addEventListener('pointerup', lift);
  el.addEventListener('pointercancel', lift);
  // A mouse wheel or trackpad pinch zooms too.
  el.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      s = Math.min(5, Math.max(1, s * Math.exp(-e.deltaY / 300)));
      if (s === 1) tx = ty = 0;
      show();
    },
    { passive: false },
  );
  document.addEventListener('keydown', keys);
  picture();
  if (app) app.inert = true;
  document.body.append(el);
  el.focus();
}
