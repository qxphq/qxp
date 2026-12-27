// The only way the UI builds the DOM. Strings always become text nodes;
// nothing is ever parsed as HTML, so text from other people cannot run code.

/** @typedef {Node | string | number | null | undefined | false | Child[]} Child */

/**
 * Creates an element. Props: `class`, `on<event>` handlers, `value`,
 * `checked`, `disabled`, and anything else as an attribute.
 * @template {keyof HTMLElementTagNameMap} K
 * @param {K} tag
 * @param {Record<string, any> | null} [props]
 * @param {...Child} children
 * @returns {HTMLElementTagNameMap[K]}
 */
export function h(tag, props, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props ?? {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'value' || k === 'checked' || k === 'disabled') /** @type {any} */ (el)[k] = v;
    else if (k === 'innerHTML' || k === 'style' || k.startsWith('srcdoc')) throw new Error(`refused prop ${k}`);
    else el.setAttribute(k, v === true ? '' : String(v));
  }
  append(el, children);
  return el;
}

/** @param {Node} parent @param {Child[]} children */
function append(parent, children) {
  for (const c of children) {
    if (c == null || c === false) continue;
    if (Array.isArray(c)) append(parent, c);
    else parent.appendChild(typeof c === 'object' ? c : document.createTextNode(String(c)));
  }
}

/** Replaces an element's children. @param {Element} el @param {...Child} children */
export function fill(el, ...children) {
  el.replaceChildren();
  append(el, children);
  return el;
}

/**
 * Plays `v` again each time it ends. WebKitGTK's `loop` attribute on a
 * cached GIF (a blob MP4) restarts early and drops the end frames; this
 * plays every frame, there and in the other browsers.
 * @template {HTMLVideoElement} V @param {V} v @returns {V}
 */
export function loopVideo(v) {
  v.addEventListener('ended', () => {
    v.currentTime = 0;
    v.play().catch(() => {});
  });
  return v;
}

/** Stroke paths for the few icons the UI uses (24×24 grid). */
const ICONS = {
  search: ['M11 4a7 7 0 1 0 0 14a7 7 0 1 0 0-14z', 'M20 20l-4-4'],
  // Gear outline from Feather (MIT).
  settings: [
    'M12 15a3 3 0 1 0 0-6a3 3 0 0 0 0 6z',
    'M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33a1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z',
  ],
  back: ['M15 5l-7 7l7 7'],
  send: ['M12 19V5', 'M5 12l7-7l7 7'],
  plus: ['M12 5v14', 'M5 12h14'],
  place: ['M12 21s-7-6.2-7-11.5a7 7 0 0 1 14 0C19 14.8 12 21 12 21z', 'M12 7a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5z'],
  close: ['M6 6l12 12', 'M18 6L6 18'],
  sidebar: ['M4 5h16v14H4z', 'M9 5v14'],
  pin: ['M12 17v5', 'M8 3h8l-1 7l4 4H5l4-4z'],
  muted: ['M13.7 21a2 2 0 0 1-3.4 0', 'M18 8a6 6 0 0 0-9.3-5', 'M6 8c0 7-3 9-3 9h14', 'M2 2l20 20'],
  reply: ['M9 14L4 9l5-5', 'M20 20v-7a4 4 0 0 0-4-4H4'],
  forward: ['M15 14l5-5l-5-5', 'M4 20v-7a4 4 0 0 1 4-4h12'],
  smile: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z', 'M8 14s1.5 2 4 2s4-2 4-2', 'M9 9.5h.01', 'M15 9.5h.01'],
  copy: ['M9 9h11v11H9z', 'M5 15H4V4h11v1'],
  download: ['M12 4v11', 'M7 10l5 5l5-5', 'M5 20h14'],
  edit: ['M4 20h4L19 9l-4-4L4 16z', 'M13 7l4 4'],
  trash: ['M4 7h16', 'M10 11v6', 'M14 11v6', 'M6 7l1 13h10l1-13', 'M9 7V4h6v3'],
  bell: ['M13.7 21a2 2 0 0 1-3.4 0', 'M18 8a6 6 0 1 0-12 0c0 7-3 9-3 9h18s-3-2-3-9'],
  archive: ['M3 4h18v4H3z', 'M5 8v12h14V8', 'M10 12h4'],
  check: ['M5 12l5 5L20 7'],
  unread: ['M12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16z'],
  block: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z', 'M5.6 5.6l12.8 12.8'],
  person: ['M12 4a4 4 0 1 0 0 8a4 4 0 1 0 0-8z', 'M4 20c0-4 3.5-6 8-6s8 2 8 6'],
  personAdd: ['M10 4a4 4 0 1 0 0 8a4 4 0 1 0 0-8z', 'M3 20c0-4 3-6 7-6s7 2 7 6', 'M19 8v6', 'M16 11h6'],
  group: ['M9 5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7z', 'M2 20c0-3.5 3-5.5 7-5.5s7 2 7 5.5', 'M16 5.2a3.5 3.5 0 0 1 0 6.6', 'M18 14.8c2.4.6 4 2.4 4 5.2'],
  paste: ['M9 3h6v3H9z', 'M9 4.5H6V21h12V4.5h-3'],
  info: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z', 'M12 11v6', 'M12 7.5h.01'],
  leave: ['M15 4h4v16h-4', 'M10 8l-4 4l4 4', 'M6 12h10'],
  play: ['M8 5l11 7l-11 7z'],
  pause: ['M9 5v14', 'M15 5v14'],
  eye: ['M2 12s3.5-7 10-7s10 7 10 7s-3.5 7-10 7S2 12 2 12z', 'M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6z'],
  eyeOff: ['M2 12s3.5-7 10-7s10 7 10 7s-3.5 7-10 7S2 12 2 12z', 'M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6z', 'M4 4l16 16'],
  text: ['M4 6h16', 'M4 12h16', 'M4 18h10'],
  camera: ['M4 8h3l2-3h6l2 3h3v11H4z', 'M12 10a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7z'],
  mic: ['M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z', 'M19 11a7 7 0 0 1-14 0', 'M12 18v3'],
  film: ['M4 5h16v14H4z', 'M8 5v14', 'M16 5v14', 'M4 9h4', 'M4 15h4', 'M16 9h4', 'M16 15h4'],
  image: ['M4 5h16v14H4z', 'M4 16l5-5l4 4l3-3l4 4', 'M15.5 8.5h.01'],
  keyboard: ['M3 6h18v12H3z', 'M7 10h.01', 'M11 10h.01', 'M15 10h.01', 'M7 14h10'],
};

/** An inline SVG icon. @param {keyof typeof ICONS} name */
export function icon(name) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('class', 'svg-icon');
  for (const d of ICONS[name]) {
    const p = document.createElementNS(ns, 'path');
    p.setAttribute('d', d);
    svg.append(p);
  }
  return svg;
}
