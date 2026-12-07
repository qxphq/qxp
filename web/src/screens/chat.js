// A conversation, and its info screen.

import { h, fill, icon } from '../dom.js';
import { MAX_FILE } from '../engine.js';
import { fileKind, summary } from '../store.js';
import { actionButton, avatar, copy, day, emojiOnly, explain, exportHistory, header, hue, linkButton, photoUrl, section, sheet, stamp, switchRow, time } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../store.js').Message} Message */
/** @typedef {import('../model.js').Conversation} Conversation */
/** @typedef {import('../store.js').FileRef} FileRef */
/** @typedef {import('../engine.js').FileInfo} FileInfo */

/** Previews are at most 16 KiB (§0.2); their longer side has this many pixels. */
const THUMB_MAX = 16384;
const THUMB_SIDE = 160;

/**
 * A small JPEG or WebP preview of a picture or video frame, or undefined
 * if it cannot be made small enough.
 * @param {CanvasImageSource} src @param {number} w @param {number} hgt
 * @returns {Promise<Uint8Array | undefined>}
 */
async function thumbnail(src, w, hgt) {
  const scale = Math.min(1, THUMB_SIDE / Math.max(w, hgt));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(w * scale));
  canvas.height = Math.max(1, Math.round(hgt * scale));
  /** @type {CanvasRenderingContext2D} */ (canvas.getContext('2d')).drawImage(src, 0, 0, canvas.width, canvas.height);
  for (const [type, quality] of /** @type {const} */ ([['image/webp', 0.7], ['image/jpeg', 0.7], ['image/jpeg', 0.4]])) {
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, type, quality));
    if (blob instanceof Blob && blob.type === type && blob.size <= THUMB_MAX) return new Uint8Array(await blob.arrayBuffer());
  }
  return undefined;
}

/**
 * What a picked file says about itself: type, name, and for pictures and
 * videos their size, length, and a preview. Unreadable media is sent as is.
 * @param {File} file
 * @returns {Promise<FileInfo>}
 */
async function describe(file) {
  /** @type {FileInfo} */
  const info = { type: file.type || 'application/octet-stream', name: file.name };
  const kind = fileKind(info);
  try {
    if (kind === 'image') {
      const img = await createImageBitmap(file);
      Object.assign(info, { width: img.width, height: img.height, thumb: await thumbnail(img, img.width, img.height) });
      img.close();
    } else if (kind === 'video') {
      const url = URL.createObjectURL(file);
      const v = h('video', { muted: true, playsinline: true, preload: 'auto', src: url });
      try {
        await new Promise((resolve, reject) => {
          v.onloadeddata = resolve;
          v.onerror = reject;
          setTimeout(reject, 10000);
        });
        Object.assign(info, { width: v.videoWidth, height: v.videoHeight });
        if (Number.isFinite(v.duration)) info.duration = v.duration * 1000;
        info.thumb = await thumbnail(v, v.videoWidth, v.videoHeight);
      } finally {
        URL.revokeObjectURL(url);
      }
    } else if (kind === 'audio') {
      const url = URL.createObjectURL(file);
      const a = h('audio', { preload: 'metadata', src: url });
      try {
        await new Promise((resolve, reject) => {
          a.onloadedmetadata = resolve;
          a.onerror = reject;
          setTimeout(reject, 10000);
        });
        if (Number.isFinite(a.duration)) info.duration = a.duration * 1000;
      } finally {
        URL.revokeObjectURL(url);
      }
    }
  } catch {
    // Sent without the hints.
  }
  return info;
}

/**
 * A picture's or video's element attributes: its pixel size, which sets its
 * shape (style.css sets its width), and `portrait` when it is taller than
 * wide, shown cropped to a square.
 * @param {string} cls @param {number} [w] @param {number} [hgt]
 */
function shape(cls, w, hgt) {
  return w && hgt ? { width: w, height: hgt, class: hgt > w ? `${cls} portrait` : cls } : { class: cls };
}

/** Shapes an element once its own pixel size is known. @param {HTMLElement} el @param {number} w @param {number} hgt */
function reshape(el, w, hgt) {
  el.setAttribute('width', String(w));
  el.setAttribute('height', String(hgt));
  el.classList.toggle('portrait', hgt > w);
}

/** Bars in a voice message's wave, and the wave's size in CSS pixels. */
const BARS = 36;
const WAVE_W = 144;
const WAVE_H = 28;

/** Each sound file's wave, by blob ID: bar heights from 0 to 1. @type {Map<string, Promise<number[]>>} */
const waves = new Map();

/** One player per sound file, by blob ID, kept across redraws. @type {Map<string, HTMLAudioElement>} */
const players = new Map();

/**
 * A sound's wave: the loudest sample in each of `BARS` equal slices,
 * relative to the loudest of all. Flat where the browser cannot decode it.
 * @param {string} id @param {() => Promise<Blob | undefined>} read the file
 */
function wave(id, read) {
  let w = waves.get(id);
  if (!w) {
    w = (async () => {
      try {
        const file = await read();
        if (!file) throw new Error('gone');
        const data = await file.arrayBuffer();
        const samples = (await new OfflineAudioContext(1, 1, 44100).decodeAudioData(data)).getChannelData(0);
        const step = Math.max(1, Math.floor(samples.length / BARS));
        const peaks = Array.from({ length: BARS }, (_, i) => {
          let max = 0;
          for (let j = i * step; j < Math.min(samples.length, (i + 1) * step); j++) max = Math.max(max, Math.abs(samples[j]));
          return max;
        });
        const top = Math.max(...peaks) || 1;
        return peaks.map((p) => p / top);
      } catch {
        return Array(BARS).fill(0.15);
      }
    })();
    waves.set(id, w);
  }
  return w;
}

/**
 * A sound file as a play button, its wave, and its time. The wave fills
 * as it plays; a tap on it jumps there. Disabled until the file is here.
 * @param {FileRef} file @param {string | null} url
 * @param {() => Promise<Blob | undefined>} read the file's contents
 * @param {import('../dom.js').Child} note shown under it
 */
function voicePlayer(file, url, read, note) {
  const stop = (/** @type {Event} */ e) => e.stopPropagation();
  const dpr = devicePixelRatio || 1;
  const canvas = h('canvas', { class: 'wave', width: WAVE_W * dpr, height: WAVE_H * dpr, onclick: stop });
  const button = h('button', { class: 'play', 'aria-label': 'Play', disabled: !url }, icon('play'));
  const time = h('span', { class: 'voice-time' }, clock(file.duration ?? 0));
  /** @type {number[]} */
  let peaks = Array(BARS).fill(0.15);
  let audio = url ? players.get(file.id) : undefined;
  if (url && !audio) {
    audio = new Audio(url);
    audio.preload = 'metadata';
    players.set(file.id, audio);
  }
  /** Seconds: the file's own, else what the sender said (webm often has none). */
  const total = () => (audio && Number.isFinite(audio.duration) && audio.duration > 0 ? audio.duration : (file.duration ?? 0) / 1000);

  function draw() {
    const g = canvas.getContext('2d');
    if (!g) return;
    const played = audio && total() ? audio.currentTime / total() : 0;
    const color = getComputedStyle(canvas).color;
    const bar = (WAVE_W * dpr) / BARS;
    g.clearRect(0, 0, canvas.width, canvas.height);
    g.fillStyle = color;
    peaks.forEach((p, i) => {
      const height = Math.max(3 * dpr, p * WAVE_H * dpr);
      g.globalAlpha = (i + 0.5) / BARS <= played ? 1 : 0.4;
      g.beginPath();
      g.roundRect(i * bar + bar * 0.2, (WAVE_H * dpr - height) / 2, bar * 0.6, height, bar * 0.3);
      g.fill();
    });
  }

  function show() {
    if (!audio) return;
    const playing = !audio.paused && !audio.ended;
    button.replaceChildren(icon(playing ? 'pause' : 'play'));
    button.setAttribute('aria-label', playing ? 'Pause' : 'Play');
    time.textContent = clock(1000 * (playing || audio.currentTime ? audio.currentTime : total()));
    draw();
    if (playing && canvas.isConnected) requestAnimationFrame(show);
  }

  if (audio) {
    const a = audio;
    // Assigned, not added: a redraw takes the player over.
    a.onplay = a.onpause = a.onended = a.onseeked = show;
    a.onended = () => {
      a.currentTime = 0;
      show();
    };
    button.addEventListener('click', (e) => {
      stop(e);
      if (a.paused) {
        for (const other of players.values()) if (other !== a) other.pause();
        a.play().catch(() => {});
      } else a.pause();
    });
    canvas.addEventListener('click', (e) => {
      const at = e.offsetX / canvas.getBoundingClientRect().width;
      if (total()) a.currentTime = Math.max(0, Math.min(1, at)) * total();
      show();
    });
    wave(file.id, read).then((p) => {
      peaks = p;
      draw();
    });
  }
  queueMicrotask(audio ? show : draw);
  return h('div', { class: 'voice' }, button, h('div', { class: 'grow' }, canvas, h('div', { class: 'voice-row' }, time, note)));
}

/** `m:ss` for a duration in milliseconds. @param {number} ms */
const clock = (ms) => {
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
};

/** A byte count for people. @param {number} n */
const bytes = (n) => (n < 1000 ? `${n} B` : n < 1e6 ? `${Math.round(n / 1e3)} kB` : `${(n / 1e6).toFixed(1)} MB`);

/** A picture over the whole window; a tap closes it. @param {string} url */
function viewer(url) {
  const img = h('img', { src: url, alt: '', draggable: false });
  const el = h('div', { class: 'viewer', role: 'dialog', 'aria-label': 'Picture' }, img);
  // Fingers: two pinch to zoom (and move), one moves a zoomed picture, or
  // swipes an unzoomed one down to close it; a tap closes or unzooms.
  /** @type {Map<number, { x: number, y: number }>} */
  const fingers = new Map();
  let s = 1;
  let tx = 0;
  let ty = 0;
  /** The gesture's start: zoom, offset, and where its fingers were. */
  let from = { s: 1, tx: 0, ty: 0, x: 0, y: 0, d: 1 };
  let moved = false;
  const at = () => {
    const p = [...fingers.values()];
    const x = p.reduce((a, q) => a + q.x, 0) / p.length;
    const y = p.reduce((a, q) => a + q.y, 0) / p.length;
    return { x, y, d: p.length > 1 ? Math.hypot(p[0].x - p[1].x, p[0].y - p[1].y) : 1 };
  };
  const begin = () => (from = { s, tx, ty, ...at() });
  /** @param {boolean} [animate] */
  const show = (animate) => {
    img.style.transition = animate ? 'transform 0.2s ease-out' : '';
    img.style.transform = `translate(${tx}px, ${ty}px) scale(${s})`;
    el.style.backgroundColor = s === 1 && ty ? `rgba(0, 0, 0, ${0.9 * Math.max(0.2, 1 - Math.abs(ty) / 400)})` : '';
  };
  const close = () => {
    el.remove();
    document.removeEventListener('keydown', esc);
  };
  const esc = (/** @type {KeyboardEvent} */ e) => e.key === 'Escape' && close();
  el.addEventListener('pointerdown', (e) => {
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (fingers.size === 1) moved = false;
    begin();
  });
  el.addEventListener('pointermove', (e) => {
    if (!fingers.has(e.pointerId)) return;
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const now = at();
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
      } else close();
    } else if (s === 1) {
      if (Math.abs(ty) > 120) close();
      else {
        ty = 0;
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
  document.addEventListener('keydown', esc);
  document.body.append(el);
}

/**
 * Calls `run` when `el` is held, as a finger does for a menu, or
 * right-clicked. The click that ends a hold, which lands on whatever `run`
 * opened, is swallowed.
 * @param {HTMLElement} el @param {() => void} run
 */
function onHold(el, run) {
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
      navigator.vibrate?.(10);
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

/** `text` bodies are at most 8192 bytes (§5.4). */
const MAX_TEXT = 8192;

/** Why the user cannot send here, or null. @param {Conversation} c */
function blockedReason(c) {
  if (c.group) {
    if (c.group.status === 'pending') return 'Join the group to send messages.';
    if (c.group.status === 'left') return 'You left this group.';
    return null;
  }
  if (c.peer?.blocked) return 'You blocked this contact.';
  if (c.peer?.pending) return 'Waiting for them to accept your invitation.';
  return null;
}

/** @param {Message} m */
const msgKey = (m) => `${m.sender}.${m.message_id}`;

/** Messages rendered at first, and added per scroll to the top. */
const PAGE = 100;

/** The reactions the message menu offers. */
/** Reactions offered before any were used. */
const REACTIONS = ['👍', '❤️', '😂', '😮'];
/** The last reactions used, latest first. */
const RECENT = 'qxp.recent-reactions';
const recent = () => {
  /** @type {string[]} */
  let used = [];
  try {
    used = JSON.parse(localStorage.getItem(RECENT) ?? '[]');
  } catch {}
  return [...new Set([...used, ...REACTIONS])].slice(0, REACTIONS.length);
};
/** @param {string} e */
const used = (e) => localStorage.setItem(RECENT, JSON.stringify([e, ...recent().filter((x) => x !== e)]));

/**
 * Every emoji the picker offers, by group: Unicode's emoji-test.txt, fully
 * qualified, up to Emoji 15.0 so that phones a few years old show them,
 * without skin tones.
 */
const EMOJI = [
  ['Smileys', '😀 😃 😄 😁 😆 😅 🤣 😂 🙂 🙃 🫠 😉 😊 😇 🥰 😍 🤩 😘 😗 ☺️ 😚 😙 🥲 😋 😛 😜 🤪 😝 🤑 🤗 🤭 🫢 🫣 🤫 🤔 🫡 🤐 🤨 😐 😑 😶 🫥 😶‍🌫️ 😏 😒 🙄 😬 😮‍💨 🤥 🫨 😌 😔 😪 🤤 😴 😷 🤒 🤕 🤢 🤮 🤧 🥵 🥶 🥴 😵 😵‍💫 🤯 🤠 🥳 🥸 😎 🤓 🧐 😕 🫤 😟 🙁 ☹️ 😮 😯 😲 😳 🥺 🥹 😦 😧 😨 😰 😥 😢 😭 😱 😖 😣 😞 😓 😩 😫 🥱 😤 😡 😠 🤬 😈 👿 💀 ☠️ 💩 🤡 👹 👺 👻 👽 👾 🤖 😺 😸 😹 😻 😼 😽 🙀 😿 😾 🙈 🙉 🙊 💌 💘 💝 💖 💗 💓 💞 💕 💟 ❣️ 💔 ❤️‍🔥 ❤️‍🩹 ❤️ 🩷 🧡 💛 💚 💙 🩵 💜 🤎 🖤 🩶 🤍 💋 💯 💢 💥 💫 💦 💨 🕳️ 💬 👁️‍🗨️ 🗨️ 🗯️ 💭 💤'],
  ['People', '👋 🤚 🖐️ ✋ 🖖 🫱 🫲 🫳 🫴 🫷 🫸 👌 🤌 🤏 ✌️ 🤞 🫰 🤟 🤘 🤙 👈 👉 👆 🖕 👇 ☝️ 🫵 👍 👎 ✊ 👊 🤛 🤜 👏 🙌 🫶 👐 🤲 🤝 🙏 ✍️ 💅 🤳 💪 🦾 🦿 🦵 🦶 👂 🦻 👃 🧠 🫀 🫁 🦷 🦴 👀 👁️ 👅 👄 🫦 👶 🧒 👦 👧 🧑 👱 👨 🧔 🧔‍♂️ 🧔‍♀️ 👨‍🦰 👨‍🦱 👨‍🦳 👨‍🦲 👩 👩‍🦰 🧑‍🦰 👩‍🦱 🧑‍🦱 👩‍🦳 🧑‍🦳 👩‍🦲 🧑‍🦲 👱‍♀️ 👱‍♂️ 🧓 👴 👵 🙍 🙍‍♂️ 🙍‍♀️ 🙎 🙎‍♂️ 🙎‍♀️ 🙅 🙅‍♂️ 🙅‍♀️ 🙆 🙆‍♂️ 🙆‍♀️ 💁 💁‍♂️ 💁‍♀️ 🙋 🙋‍♂️ 🙋‍♀️ 🧏 🧏‍♂️ 🧏‍♀️ 🙇 🙇‍♂️ 🙇‍♀️ 🤦 🤦‍♂️ 🤦‍♀️ 🤷 🤷‍♂️ 🤷‍♀️ 🧑‍⚕️ 👨‍⚕️ 👩‍⚕️ 🧑‍🎓 👨‍🎓 👩‍🎓 🧑‍🏫 👨‍🏫 👩‍🏫 🧑‍⚖️ 👨‍⚖️ 👩‍⚖️ 🧑‍🌾 👨‍🌾 👩‍🌾 🧑‍🍳 👨‍🍳 👩‍🍳 🧑‍🔧 👨‍🔧 👩‍🔧 🧑‍🏭 👨‍🏭 👩‍🏭 🧑‍💼 👨‍💼 👩‍💼 🧑‍🔬 👨‍🔬 👩‍🔬 🧑‍💻 👨‍💻 👩‍💻 🧑‍🎤 👨‍🎤 👩‍🎤 🧑‍🎨 👨‍🎨 👩‍🎨 🧑‍✈️ 👨‍✈️ 👩‍✈️ 🧑‍🚀 👨‍🚀 👩‍🚀 🧑‍🚒 👨‍🚒 👩‍🚒 👮 👮‍♂️ 👮‍♀️ 🕵️ 🕵️‍♂️ 🕵️‍♀️ 💂 💂‍♂️ 💂‍♀️ 🥷 👷 👷‍♂️ 👷‍♀️ 🫅 🤴 👸 👳 👳‍♂️ 👳‍♀️ 👲 🧕 🤵 🤵‍♂️ 🤵‍♀️ 👰 👰‍♂️ 👰‍♀️ 🤰 🫃 🫄 🤱 👩‍🍼 👨‍🍼 🧑‍🍼 👼 🎅 🤶 🧑‍🎄 🦸 🦸‍♂️ 🦸‍♀️ 🦹 🦹‍♂️ 🦹‍♀️ 🧙 🧙‍♂️ 🧙‍♀️ 🧚 🧚‍♂️ 🧚‍♀️ 🧛 🧛‍♂️ 🧛‍♀️ 🧜 🧜‍♂️ 🧜‍♀️ 🧝 🧝‍♂️ 🧝‍♀️ 🧞 🧞‍♂️ 🧞‍♀️ 🧟 🧟‍♂️ 🧟‍♀️ 🧌 💆 💆‍♂️ 💆‍♀️ 💇 💇‍♂️ 💇‍♀️ 🚶 🚶‍♂️ 🚶‍♀️ 🧍 🧍‍♂️ 🧍‍♀️ 🧎 🧎‍♂️ 🧎‍♀️ 🧑‍🦯 👨‍🦯 👩‍🦯 🧑‍🦼 👨‍🦼 👩‍🦼 🧑‍🦽 👨‍🦽 👩‍🦽 🏃 🏃‍♂️ 🏃‍♀️ 💃 🕺 🕴️ 👯 👯‍♂️ 👯‍♀️ 🧖 🧖‍♂️ 🧖‍♀️ 🧗 🧗‍♂️ 🧗‍♀️ 🤺 🏇 ⛷️ 🏂 🏌️ 🏌️‍♂️ 🏌️‍♀️ 🏄 🏄‍♂️ 🏄‍♀️ 🚣 🚣‍♂️ 🚣‍♀️ 🏊 🏊‍♂️ 🏊‍♀️ ⛹️ ⛹️‍♂️ ⛹️‍♀️ 🏋️ 🏋️‍♂️ 🏋️‍♀️ 🚴 🚴‍♂️ 🚴‍♀️ 🚵 🚵‍♂️ 🚵‍♀️ 🤸 🤸‍♂️ 🤸‍♀️ 🤼 🤼‍♂️ 🤼‍♀️ 🤽 🤽‍♂️ 🤽‍♀️ 🤾 🤾‍♂️ 🤾‍♀️ 🤹 🤹‍♂️ 🤹‍♀️ 🧘 🧘‍♂️ 🧘‍♀️ 🛀 🛌 🧑‍🤝‍🧑 👭 👫 👬 💏 👩‍❤️‍💋‍👨 👨‍❤️‍💋‍👨 👩‍❤️‍💋‍👩 💑 👩‍❤️‍👨 👨‍❤️‍👨 👩‍❤️‍👩 👨‍👩‍👦 👨‍👩‍👧 👨‍👩‍👧‍👦 👨‍👩‍👦‍👦 👨‍👩‍👧‍👧 👨‍👨‍👦 👨‍👨‍👧 👨‍👨‍👧‍👦 👨‍👨‍👦‍👦 👨‍👨‍👧‍👧 👩‍👩‍👦 👩‍👩‍👧 👩‍👩‍👧‍👦 👩‍👩‍👦‍👦 👩‍👩‍👧‍👧 👨‍👦 👨‍👦‍👦 👨‍👧 👨‍👧‍👦 👨‍👧‍👧 👩‍👦 👩‍👦‍👦 👩‍👧 👩‍👧‍👦 👩‍👧‍👧 🗣️ 👤 👥 🫂 👪 👣'],
  ['Nature', '🐵 🐒 🦍 🦧 🐶 🐕 🦮 🐕‍🦺 🐩 🐺 🦊 🦝 🐱 🐈 🐈‍⬛ 🦁 🐯 🐅 🐆 🐴 🫎 🫏 🐎 🦄 🦓 🦌 🦬 🐮 🐂 🐃 🐄 🐷 🐖 🐗 🐽 🐏 🐑 🐐 🐪 🐫 🦙 🦒 🐘 🦣 🦏 🦛 🐭 🐁 🐀 🐹 🐰 🐇 🐿️ 🦫 🦔 🦇 🐻 🐻‍❄️ 🐨 🐼 🦥 🦦 🦨 🦘 🦡 🐾 🦃 🐔 🐓 🐣 🐤 🐥 🐦 🐧 🕊️ 🦅 🦆 🦢 🦉 🦤 🪶 🦩 🦚 🦜 🪽 🐦‍⬛ 🪿 🐸 🐊 🐢 🦎 🐍 🐲 🐉 🦕 🦖 🐳 🐋 🐬 🦭 🐟 🐠 🐡 🦈 🐙 🐚 🪸 🪼 🦀 🦞 🦐 🦑 🦪 🐌 🦋 🐛 🐜 🐝 🪲 🐞 🦗 🪳 🕷️ 🕸️ 🦂 🦟 🪰 🪱 🦠 💐 🌸 💮 🪷 🏵️ 🌹 🥀 🌺 🌻 🌼 🌷 🪻 🌱 🪴 🌲 🌳 🌴 🌵 🌾 🌿 ☘️ 🍀 🍁 🍂 🍃 🪹 🪺 🍄'],
  ['Food', '🍇 🍈 🍉 🍊 🍋 🍌 🍍 🥭 🍎 🍏 🍐 🍑 🍒 🍓 🫐 🥝 🍅 🫒 🥥 🥑 🍆 🥔 🥕 🌽 🌶️ 🫑 🥒 🥬 🥦 🧄 🧅 🥜 🫘 🌰 🫚 🫛 🍞 🥐 🥖 🫓 🥨 🥯 🥞 🧇 🧀 🍖 🍗 🥩 🥓 🍔 🍟 🍕 🌭 🥪 🌮 🌯 🫔 🥙 🧆 🥚 🍳 🥘 🍲 🫕 🥣 🥗 🍿 🧈 🧂 🥫 🍱 🍘 🍙 🍚 🍛 🍜 🍝 🍠 🍢 🍣 🍤 🍥 🥮 🍡 🥟 🥠 🥡 🍦 🍧 🍨 🍩 🍪 🎂 🍰 🧁 🥧 🍫 🍬 🍭 🍮 🍯 🍼 🥛 ☕ 🫖 🍵 🍶 🍾 🍷 🍸 🍹 🍺 🍻 🥂 🥃 🫗 🥤 🧋 🧃 🧉 🧊 🥢 🍽️ 🍴 🥄 🔪 🫙 🏺'],
  ['Travel', '🌍 🌎 🌏 🌐 🗺️ 🗾 🧭 🏔️ ⛰️ 🌋 🗻 🏕️ 🏖️ 🏜️ 🏝️ 🏞️ 🏟️ 🏛️ 🏗️ 🧱 🪨 🪵 🛖 🏘️ 🏚️ 🏠 🏡 🏢 🏣 🏤 🏥 🏦 🏨 🏩 🏪 🏫 🏬 🏭 🏯 🏰 💒 🗼 🗽 ⛪ 🕌 🛕 🕍 ⛩️ 🕋 ⛲ ⛺ 🌁 🌃 🏙️ 🌄 🌅 🌆 🌇 🌉 ♨️ 🎠 🛝 🎡 🎢 💈 🎪 🚂 🚃 🚄 🚅 🚆 🚇 🚈 🚉 🚊 🚝 🚞 🚋 🚌 🚍 🚎 🚐 🚑 🚒 🚓 🚔 🚕 🚖 🚗 🚘 🚙 🛻 🚚 🚛 🚜 🏎️ 🏍️ 🛵 🦽 🦼 🛺 🚲 🛴 🛹 🛼 🚏 🛣️ 🛤️ 🛢️ ⛽ 🛞 🚨 🚥 🚦 🛑 🚧 ⚓ 🛟 ⛵ 🛶 🚤 🛳️ ⛴️ 🛥️ 🚢 ✈️ 🛩️ 🛫 🛬 🪂 💺 🚁 🚟 🚠 🚡 🛰️ 🚀 🛸 🛎️ 🧳 ⌛ ⏳ ⌚ ⏰ ⏱️ ⏲️ 🕰️ 🕛 🕧 🕐 🕜 🕑 🕝 🕒 🕞 🕓 🕟 🕔 🕠 🕕 🕡 🕖 🕢 🕗 🕣 🕘 🕤 🕙 🕥 🕚 🕦 🌑 🌒 🌓 🌔 🌕 🌖 🌗 🌘 🌙 🌚 🌛 🌜 🌡️ ☀️ 🌝 🌞 🪐 ⭐ 🌟 🌠 🌌 ☁️ ⛅ ⛈️ 🌤️ 🌥️ 🌦️ 🌧️ 🌨️ 🌩️ 🌪️ 🌫️ 🌬️ 🌀 🌈 🌂 ☂️ ☔ ⛱️ ⚡ ❄️ ☃️ ⛄ ☄️ 🔥 💧 🌊'],
  ['Activities', '🎃 🎄 🎆 🎇 🧨 ✨ 🎈 🎉 🎊 🎋 🎍 🎎 🎏 🎐 🎑 🧧 🎀 🎁 🎗️ 🎟️ 🎫 🎖️ 🏆 🏅 🥇 🥈 🥉 ⚽ ⚾ 🥎 🏀 🏐 🏈 🏉 🎾 🥏 🎳 🏏 🏑 🏒 🥍 🏓 🏸 🥊 🥋 🥅 ⛳ ⛸️ 🎣 🤿 🎽 🎿 🛷 🥌 🎯 🪀 🪁 🔫 🎱 🔮 🪄 🎮 🕹️ 🎰 🎲 🧩 🧸 🪅 🪩 🪆 ♠️ ♥️ ♦️ ♣️ ♟️ 🃏 🀄 🎴 🎭 🖼️ 🎨 🧵 🪡 🧶 🪢'],
  ['Objects', '👓 🕶️ 🥽 🥼 🦺 👔 👕 👖 🧣 🧤 🧥 🧦 👗 👘 🥻 🩱 🩲 🩳 👙 👚 🪭 👛 👜 👝 🛍️ 🎒 🩴 👞 👟 🥾 🥿 👠 👡 🩰 👢 🪮 👑 👒 🎩 🎓 🧢 🪖 ⛑️ 📿 💄 💍 💎 🔇 🔈 🔉 🔊 📢 📣 📯 🔔 🔕 🎼 🎵 🎶 🎙️ 🎚️ 🎛️ 🎤 🎧 📻 🎷 🎺 🪗 🎸 🎹 🎻 🪕 🥁 🪘 🪇 🪈 📱 📲 ☎️ 📞 📟 📠 🔋 🪫 🔌 💻 🖥️ 🖨️ ⌨️ 🖱️ 🖲️ 💽 💾 💿 📀 🧮 🎥 🎞️ 📽️ 🎬 📺 📷 📸 📹 📼 🔍 🔎 🕯️ 💡 🔦 🏮 🪔 📔 📕 📖 📗 📘 📙 📚 📓 📒 📃 📜 📄 📰 🗞️ 📑 🔖 🏷️ 🪙 💰 💴 💵 💶 💷 💸 💳 🧾 💹 ✉️ 📧 📨 📩 📤 📥 📦 📫 📪 📬 📭 📮 🗳️ ✏️ ✒️ 🖋️ 🖊️ 🖌️ 🖍️ 📝 💼 📁 📂 🗂️ 📅 📆 🗒️ 🗓️ 📇 📈 📉 📊 📋 📌 📍 📎 🖇️ 📏 📐 ✂️ 🗃️ 🗄️ 🗑️ 🔒 🔓 🔏 🔐 🔑 🗝️ 🔨 🪓 ⛏️ ⚒️ 🛠️ 🗡️ ⚔️ 💣 🪃 🏹 🛡️ 🪚 🔧 🪛 🔩 ⚙️ 🗜️ ⚖️ 🦯 🔗 ⛓️ 🪝 🧰 🧲 🪜 ⚗️ 🧪 🧫 🧬 🔬 🔭 📡 💉 🩸 💊 🩹 🩼 🩺 🩻 🚪 🛗 🪞 🪟 🛏️ 🛋️ 🪑 🚽 🪠 🚿 🛁 🪤 🪒 🧴 🧷 🧹 🧺 🧻 🪣 🧼 🫧 🪥 🧽 🧯 🛒 🚬 ⚰️ 🪦 ⚱️ 🧿 🪬 🗿 🪧 🪪'],
  ['Symbols', '🏧 🚮 🚰 ♿ 🚹 🚺 🚻 🚼 🚾 🛂 🛃 🛄 🛅 ⚠️ 🚸 ⛔ 🚫 🚳 🚭 🚯 🚱 🚷 📵 🔞 ☢️ ☣️ ⬆️ ↗️ ➡️ ↘️ ⬇️ ↙️ ⬅️ ↖️ ↕️ ↔️ ↩️ ↪️ ⤴️ ⤵️ 🔃 🔄 🔙 🔚 🔛 🔜 🔝 🛐 ⚛️ 🕉️ ✡️ ☸️ ☯️ ✝️ ☦️ ☪️ ☮️ 🕎 🔯 🪯 ♈ ♉ ♊ ♋ ♌ ♍ ♎ ♏ ♐ ♑ ♒ ♓ ⛎ 🔀 🔁 🔂 ▶️ ⏩ ⏭️ ⏯️ ◀️ ⏪ ⏮️ 🔼 ⏫ 🔽 ⏬ ⏸️ ⏹️ ⏺️ ⏏️ 🎦 🔅 🔆 📶 🛜 📳 📴 ♀️ ♂️ ⚧️ ✖️ ➕ ➖ ➗ 🟰 ♾️ ‼️ ⁉️ ❓ ❔ ❕ ❗ 〰️ 💱 💲 ⚕️ ♻️ ⚜️ 🔱 📛 🔰 ⭕ ✅ ☑️ ✔️ ❌ ❎ ➰ ➿ 〽️ ✳️ ✴️ ❇️ ©️ ®️ ™️ #️⃣ *️⃣ 0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟 🔠 🔡 🔢 🔣 🔤 🅰️ 🆎 🅱️ 🆑 🆒 🆓 ℹ️ 🆔 Ⓜ️ 🆕 🆖 🅾️ 🆗 🅿️ 🆘 🆙 🆚 🈁 🈂️ 🈷️ 🈶 🈯 🉐 🈹 🈚 🈲 🉑 🈸 🈴 🈳 ㊗️ ㊙️ 🈺 🈵 🔴 🟠 🟡 🟢 🔵 🟣 🟤 ⚫ ⚪ 🟥 🟧 🟨 🟩 🟦 🟪 🟫 ⬛ ⬜ ◼️ ◻️ ◾ ◽ ▪️ ▫️ 🔶 🔷 🔸 🔹 🔺 🔻 💠 🔘 🔳 🔲'],
  ['Flags', '🏁 🚩 🎌 🏴 🏳️ 🏳️‍🌈 🏳️‍⚧️ 🏴‍☠️ 🇦🇨 🇦🇩 🇦🇪 🇦🇫 🇦🇬 🇦🇮 🇦🇱 🇦🇲 🇦🇴 🇦🇶 🇦🇷 🇦🇸 🇦🇹 🇦🇺 🇦🇼 🇦🇽 🇦🇿 🇧🇦 🇧🇧 🇧🇩 🇧🇪 🇧🇫 🇧🇬 🇧🇭 🇧🇮 🇧🇯 🇧🇱 🇧🇲 🇧🇳 🇧🇴 🇧🇶 🇧🇷 🇧🇸 🇧🇹 🇧🇻 🇧🇼 🇧🇾 🇧🇿 🇨🇦 🇨🇨 🇨🇩 🇨🇫 🇨🇬 🇨🇭 🇨🇮 🇨🇰 🇨🇱 🇨🇲 🇨🇳 🇨🇴 🇨🇵 🇨🇷 🇨🇺 🇨🇻 🇨🇼 🇨🇽 🇨🇾 🇨🇿 🇩🇪 🇩🇬 🇩🇯 🇩🇰 🇩🇲 🇩🇴 🇩🇿 🇪🇦 🇪🇨 🇪🇪 🇪🇬 🇪🇭 🇪🇷 🇪🇸 🇪🇹 🇪🇺 🇫🇮 🇫🇯 🇫🇰 🇫🇲 🇫🇴 🇫🇷 🇬🇦 🇬🇧 🇬🇩 🇬🇪 🇬🇫 🇬🇬 🇬🇭 🇬🇮 🇬🇱 🇬🇲 🇬🇳 🇬🇵 🇬🇶 🇬🇷 🇬🇸 🇬🇹 🇬🇺 🇬🇼 🇬🇾 🇭🇰 🇭🇲 🇭🇳 🇭🇷 🇭🇹 🇭🇺 🇮🇨 🇮🇩 🇮🇪 🇮🇱 🇮🇲 🇮🇳 🇮🇴 🇮🇶 🇮🇷 🇮🇸 🇮🇹 🇯🇪 🇯🇲 🇯🇴 🇯🇵 🇰🇪 🇰🇬 🇰🇭 🇰🇮 🇰🇲 🇰🇳 🇰🇵 🇰🇷 🇰🇼 🇰🇾 🇰🇿 🇱🇦 🇱🇧 🇱🇨 🇱🇮 🇱🇰 🇱🇷 🇱🇸 🇱🇹 🇱🇺 🇱🇻 🇱🇾 🇲🇦 🇲🇨 🇲🇩 🇲🇪 🇲🇫 🇲🇬 🇲🇭 🇲🇰 🇲🇱 🇲🇲 🇲🇳 🇲🇴 🇲🇵 🇲🇶 🇲🇷 🇲🇸 🇲🇹 🇲🇺 🇲🇻 🇲🇼 🇲🇽 🇲🇾 🇲🇿 🇳🇦 🇳🇨 🇳🇪 🇳🇫 🇳🇬 🇳🇮 🇳🇱 🇳🇴 🇳🇵 🇳🇷 🇳🇺 🇳🇿 🇴🇲 🇵🇦 🇵🇪 🇵🇫 🇵🇬 🇵🇭 🇵🇰 🇵🇱 🇵🇲 🇵🇳 🇵🇷 🇵🇸 🇵🇹 🇵🇼 🇵🇾 🇶🇦 🇷🇪 🇷🇴 🇷🇸 🇷🇺 🇷🇼 🇸🇦 🇸🇧 🇸🇨 🇸🇩 🇸🇪 🇸🇬 🇸🇭 🇸🇮 🇸🇯 🇸🇰 🇸🇱 🇸🇲 🇸🇳 🇸🇴 🇸🇷 🇸🇸 🇸🇹 🇸🇻 🇸🇽 🇸🇾 🇸🇿 🇹🇦 🇹🇨 🇹🇩 🇹🇫 🇹🇬 🇹🇭 🇹🇯 🇹🇰 🇹🇱 🇹🇲 🇹🇳 🇹🇴 🇹🇷 🇹🇹 🇹🇻 🇹🇼 🇹🇿 🇺🇦 🇺🇬 🇺🇲 🇺🇳 🇺🇸 🇺🇾 🇺🇿 🇻🇦 🇻🇨 🇻🇪 🇻🇬 🇻🇮 🇻🇳 🇻🇺 🇼🇫 🇼🇸 🇽🇰 🇾🇪 🇾🇹 🇿🇦 🇿🇲 🇿🇼 🏴󠁧󠁢󠁥󠁮󠁧󠁿 🏴󠁧󠁢󠁳󠁣󠁴󠁿 🏴󠁧󠁢󠁷󠁬󠁳󠁿'],
];

/** Date and time, to the second. @param {number} ms */
const full = (ms) => new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

/** A label and a value on one row. @param {string} label @param {import('../dom.js').Child} value */
const infoRow = (label, value) => h('div', { class: 'row' }, h('span', { class: 'grow muted' }, label), h('span', null, value));

/**
 * @param {App} app
 * @param {string} id
 * @param {string} [focus] `sender.message_id` to scroll to
 * @returns {Screen}
 */
export function chat(app, id, focus) {
  const m = app.model;
  /** @type {Message | null} */
  let replyTo = null;
  /** The own message being edited, and the draft to restore afterwards. */
  /** @type {Message | null} */
  let editing = null;
  let draftBefore = '';
  let first = true;
  /** Index in `m.messages(id)` of the first rendered message, or -1. */
  let start = -1;
  /** Keys of the rendered messages, in order. */
  /** @type {string[]} */
  let rendered = [];
  /** Each rendered message's `rev`, to redraw it when it changes. */
  /** @type {Map<string, number>} */
  const revs = new Map();
  /** @type {string | null} */
  let lastDay = null;

  const title = h('span');
  const banner = h('div', { class: 'banner' });
  const list = h('div', { class: 'messages' });
  const scroller = h('main', { class: 'scroll chat' }, list);
  const replyBar = h('div', { class: 'reply-bar' });
  const input = h('textarea', { rows: 1, placeholder: 'Message', 'aria-label': 'Message' });
  const sendButton = h('button', { class: 'send', 'aria-label': 'Send' }, icon('send'));
  const picker = h('input', { type: 'file', multiple: true, hidden: true });
  const attachButton = h('button', { class: 'icon attach', 'aria-label': 'Attach files', onclick: () => picker.click() }, icon('clip'));
  const micButton = h('button', { class: 'send', 'aria-label': 'Record a voice message', onclick: () => record() }, icon('mic'));
  const status = h('div', { class: 'compose-status muted', hidden: true });
  const recordBar = h('div', { class: 'compose-row recording', hidden: true });
  const composeRow = h('div', { class: 'compose-row' }, attachButton, input, sendButton, micButton, picker);
  const composer = h('footer', { class: 'composer' }, replyBar, status, composeRow, recordBar);
  /** Files being uploaded. */
  let uploading = 0;

  input.value = m.meta(id).draft ?? '';
  const showSend = () => {
    const empty = !input.value.trim();
    sendButton.hidden = empty && !editing?.file;
    micButton.hidden = !sendButton.hidden || !!editing || !navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === 'undefined';
    attachButton.hidden = !!editing;
  };
  showSend();
  picker.addEventListener('change', () => {
    const files = [...(picker.files ?? [])];
    picker.value = '';
    sendFiles(files);
  });
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let draftTimer;
  input.addEventListener('input', () => {
    autosize();
    showSend();
    clearTimeout(draftTimer);
    if (!editing) draftTimer = setTimeout(() => m.setMeta(id, { draft: input.value }), 400);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && matchMedia('(pointer: fine)').matches) {
      e.preventDefault();
      send();
    }
    // Up in an empty composer edits the latest own message.
    if (e.key === 'ArrowUp' && !input.value && !editing && !e.isComposing) {
      const c = m.conversation(id);
      const last = c && !blockedReason(c) && m.messages(id).findLast((x) => x.sender === m.me && !x.deleted);
      if (last) {
        e.preventDefault();
        startEdit(last);
      }
    }
  });
  // Keep focus in the composer: a tap would move it to the button, and on
  // iOS losing focus closes the keyboard after every message.
  sendButton.addEventListener('mousedown', (e) => e.preventDefault());
  sendButton.addEventListener('click', send);
  scroller.addEventListener('scroll', () => {
    if (scroller.scrollTop > 40 || start <= 0) return;
    const fromBottom = scroller.scrollHeight - scroller.scrollTop;
    start = Math.max(0, start - PAGE);
    renderAll(/** @type {Conversation} */ (m.conversation(id)));
    scroller.scrollTop = scroller.scrollHeight - fromBottom;
  });

  function autosize() {
    // The feed keeps what is at its bottom in place while the composer
    // grows or shrinks, instead of moving with each line.
    const below = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight;
    const before = input.style.height;
    input.style.height = 'auto';
    input.style.height = `${Math.min(input.scrollHeight, 160)}px`;
    input.style.overflowY = input.scrollHeight > 160 ? 'auto' : 'hidden';
    if (input.style.height !== before) scroller.scrollTop = scroller.scrollHeight - scroller.clientHeight - below;
  }

  /** Shows how many files are on their way. */
  function showStatus() {
    status.hidden = !uploading;
    status.textContent = uploading === 1 ? 'Sending a file…' : `Sending ${uploading} files…`;
  }

  /**
   * Uploads and sends files, the composer's text as the caption of the
   * first. @param {File[]} files
   */
  async function sendFiles(files) {
    if (!files.length) return;
    const big = files.find((f) => f.size > MAX_FILE);
    if (big) {
      app.toast(`${big.name} is larger than 64 MB.`);
      return;
    }
    let caption = input.value.trim();
    if (new TextEncoder().encode(caption).length > MAX_TEXT) caption = '';
    else if (caption) {
      input.value = '';
      autosize();
      showSend();
      clearTimeout(draftTimer);
      m.setMeta(id, { draft: '' });
    }
    let reply = replyTo?.message_id ?? null;
    replyTo = null;
    update();
    for (const file of files) {
      uploading++;
      showStatus();
      try {
        await app.engine.sendFile(id, file, await describe(file), caption, reply);
        scroller.scrollTop = scroller.scrollHeight;
      } catch (e) {
        app.toast(explain(e));
      } finally {
        uploading--;
        showStatus();
      }
      caption = '';
      reply = null;
    }
  }

  /** Records a voice message until it is sent or cancelled. */
  async function record() {
    /** @type {MediaStream} */
    let stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      app.toast("Can't use the microphone. Allow it in the browser's settings.");
      return;
    }
    const type = ['audio/webm;codecs=opus', 'audio/mp4', 'audio/ogg;codecs=opus'].find((t) => MediaRecorder.isTypeSupported(t));
    const rec = new MediaRecorder(stream, type ? { mimeType: type } : undefined);
    /** @type {Blob[]} */
    const chunks = [];
    rec.ondataavailable = (e) => e.data.size && chunks.push(e.data);
    const started = Date.now();
    const elapsed = h('span', { class: 'grow' }, '● 0:00');
    const tick = setInterval(() => (elapsed.textContent = `● ${clock(Date.now() - started)}`), 500);
    /** @param {boolean} keep */
    const stop = (keep) => {
      clearInterval(tick);
      recordBar.hidden = true;
      composeRow.hidden = false;
      const duration = Date.now() - started;
      rec.onstop = () => {
        for (const t of stream.getTracks()) t.stop();
        if (!keep || duration < 500) return;
        const blob = new Blob(chunks, { type: rec.mimeType });
        const reply = replyTo?.message_id ?? null;
        replyTo = null;
        update();
        uploading++;
        showStatus();
        app.engine
          .sendFile(id, blob, { type: rec.mimeType.split(';')[0], voice: true, duration }, '', reply)
          .then(() => (scroller.scrollTop = scroller.scrollHeight))
          .catch((e) => app.toast(explain(e)))
          .finally(() => {
            uploading--;
            showStatus();
          });
      };
      rec.stop();
    };
    fill(
      recordBar,
      h('button', { class: 'icon', 'aria-label': 'Cancel recording', onclick: () => stop(false) }, icon('close')),
      elapsed,
      h('button', { class: 'send', 'aria-label': 'Send voice message', onclick: () => stop(true) }, icon('send')),
    );
    composeRow.hidden = true;
    recordBar.hidden = false;
    rec.start(1000);
  }

  async function send() {
    const text = input.value.trim();
    if (!text && !editing?.file) return;
    if (new TextEncoder().encode(text).length > MAX_TEXT) {
      app.toast('That message is too long.');
      return;
    }
    try {
      if (editing) {
        if (text !== editing.text) await app.engine.edit(id, editing.message_id, text);
        stopEditing();
        return;
      }
      await app.engine.sendText(id, text, replyTo?.message_id ?? null);
      input.value = '';
      autosize();
      showSend();
      replyTo = null;
      clearTimeout(draftTimer);
      await m.setMeta(id, { draft: '' });
      scroller.scrollTop = scroller.scrollHeight;
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /** @param {Message} msg */
  function startReply(msg) {
    if (editing) stopEditing();
    replyTo = msg;
    update();
    input.focus();
  }

  /** @param {Message} msg */
  function startEdit(msg) {
    if (!editing) draftBefore = input.value;
    editing = msg;
    replyTo = null;
    input.value = msg.text;
    autosize();
    showSend();
    update();
    input.focus();
  }

  function stopEditing() {
    editing = null;
    input.value = draftBefore;
    autosize();
    showSend();
    update();
  }

  /** Opens the direct chat with the sender, quoting the message. @param {Message} msg @param {string} conversation */
  async function replyPrivately(msg, conversation) {
    const text = summary(msg);
    const quote = text.length > 80 ? `${text.slice(0, 80)}…` : text;
    await m.setMeta(conversation, { draft: `“${quote}”\n` });
    app.go(`#/chat/${conversation}`);
  }

  /** @param {Message} msg @param {Element} anchor the message's bubble */
  function forward(msg, anchor) {
    const targets = m.conversations().filter((x) => !blockedReason(x));
    sheet((close) => [
      h('h3', { class: 'section-title' }, 'Forward to'),
      targets.length
        ? h(
            'div',
            { class: 'group' },
            targets.map((x) =>
              actionButton(
                app,
                x.title,
                async () => {
                  close();
                  if (msg.file) await app.engine.forwardFile(x.id, msg.file, msg.text);
                  else await app.engine.sendText(x.id, msg.text);
                  app.toast(`Forwarded to ${x.title}.`);
                },
                { class: 'row action' },
              ),
            ),
          )
        : h('p', { class: 'muted' }, 'No chat to forward to.'),
    ], { anchor });
  }

  /** Who sent it and when, and who reacted. @param {Message} msg @param {Element} anchor the message's bubble */
  function details(msg, anchor) {
    const reactions = Object.entries(msg.reactions ?? {}).filter(([, r]) => r.emoji);
    sheet(() => [
      h('h3', { class: 'section-title' }, 'Message'),
      h(
        'div',
        { class: 'group' },
        infoRow('From', m.name(msg.sender)),
        infoRow('Sent', full(msg.created_at)),
        infoRow('Received', full(msg.received_at)),
        msg.edited_at && !msg.deleted && infoRow('Edited', full(msg.edited_at)),
        msg.deleted && infoRow('Status', 'Deleted'),
      ),
      msg.sender === m.me && !msg.deleted && receiptRows(msg),
      reactions.length > 0 && [
        h('h3', { class: 'section-title' }, 'Reactions'),
        h('div', { class: 'group' }, reactions.map(([who, r]) => infoRow(m.name(who), r.emoji))),
      ],
    ], { anchor });
  }

  /** ✓ delivered (to anyone), ✓✓ read (by everyone). @param {Message} msg */
  function ticks(msg) {
    const r = m.receipts(msg);
    const read = r.readers.length > 0 && r.read.length === r.readers.length;
    if (!read && !r.delivered.length) return null;
    return h('span', { class: read ? 'ticks read' : 'ticks', title: read ? 'Read' : 'Delivered' }, read ? ' ✓✓' : ' ✓');
  }

  /** Who has read, and who only has, an own message. @param {Message} msg */
  function receiptRows(msg) {
    const r = m.receipts(msg);
    const only = r.delivered.filter((k) => !r.read.includes(k));
    return [
      r.read.length > 0 && [h('h3', { class: 'section-title' }, 'Read by'), h('div', { class: 'group' }, r.read.map((k) => infoRow(m.name(k), '✓✓')))],
      only.length > 0 && [h('h3', { class: 'section-title' }, 'Delivered to'), h('div', { class: 'group' }, only.map((k) => infoRow(m.name(k), '✓')))],
    ];
  }

  /**
   * The last used reactions and a fifth button for any emoji; choosing the
   * one already given takes it back.
   * @param {Message} msg @param {() => void} close
   */
  function reactRow(msg, close) {
    const own = msg.reactions?.[m.me]?.emoji;
    /** @param {string} e */
    const react = async (e) => {
      close();
      if (e !== own) used(e);
      await app.engine.react(id, msg.message_id, e === own ? '' : e);
    };
    const shown = recent();
    if (own && !shown.includes(own)) shown[shown.length - 1] = own;
    return h(
      'div',
      { class: 'react-pick' },
      shown.map((e) => actionButton(app, e, () => react(e), { class: e === own ? 'on' : '' })),
      h('button', { class: 'more', 'aria-label': 'More reactions', title: 'More reactions', onclick: () => (close(), allEmoji(react)) }, icon('plus')),
    );
  }

  /** Every emoji, by group. @param {(e: string) => void} choose */
  function allEmoji(choose) {
    sheet((close) =>
      h(
        'div',
        { class: 'emoji-all' },
        EMOJI.map(([group, list]) => [
          h('h3', { class: 'section-title' }, group),
          h(
            'div',
            { class: 'emoji-grid' },
            list.split(' ').map((e) => h('button', { onclick: () => (close(), choose(e)) }, e)),
          ),
        ]),
      ),
    );
  }

  /** Just the reactions, next to the hovered message's quick actions. @param {Message} msg @param {Element} anchor */
  function reactPicker(msg, anchor) {
    sheet((close) => reactRow(msg, close), { anchor });
  }

  /** The message menu, next to the message. @param {Message} msg @param {Conversation} c @param {Element} anchor its bubble */
  function menu(msg, c, anchor) {
    const mine = msg.sender === m.me;
    const live = !msg.deleted;
    const canSend = live && !blockedReason(c);
    const peer = c.group && !mine ? m.peer(msg.sender) : null;
    sheet((close) => {
      /** @param {string} label @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts] */
      const item = (label, action, opts = {}) =>
        actionButton(
          app,
          label,
          async () => {
            close();
            await action();
          },
          { class: `row action${opts.danger ? ' danger' : ''}`, confirm: opts.confirm },
        );
      return [
        canSend && reactRow(msg, close),
        h(
          'div',
          { class: 'group' },
          canSend && item('Reply', () => startReply(msg)),
          live && peer && !peer.pending && !peer.blocked && item('Reply privately', () => replyPrivately(msg, peer.conversation)),
          live && item('Forward', () => forward(msg, anchor)),
          live && msg.text && item('Copy', () => copy(app, msg.text)),
          live && msg.file && item('Save file', () => save(/** @type {FileRef} */ (msg.file))),
          canSend && mine && item('Edit', () => startEdit(msg)),
        ),
        h(
          'div',
          { class: 'group' },
          item('Delete for me', () => m.deleteMessages(id, [msg]), { danger: true }),
          canSend &&
            mine &&
            item('Delete for everyone', () => app.engine.deleteForEveryone(id, msg.message_id), {
              danger: true,
              confirm: 'Delete this message for everyone?',
            }),
        ),
      ];
    }, { anchor });
  }

  /** Saves a file to the device. @param {FileRef} file */
  async function save(file) {
    try {
      const url = await app.engine.loadFile(file);
      h('a', { href: url, download: file.name || (file.voice ? 'voice message' : 'file') }).click();
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /**
   * A file in a bubble: pictures, videos, and sound inline once fetched,
   * other files as a row to save. @param {FileRef} file
   */
  function fileView(file) {
    const url = app.engine.fileUrl(file);
    const error = url ? null : app.engine.fileError(file);
    if (!url && !error) app.engine.loadFile(file).catch(() => {});
    const kind = fileKind(file);
    const stop = (/** @type {Event} */ e) => e.stopPropagation();
    const size = shape('media', file.width, file.height);
    const known = !!(file.width && file.height);
    if (url && kind === 'image') {
      const img = h('img', { src: url, alt: file.name ?? 'Photo', ...size, onclick: (/** @type {Event} */ e) => (stop(e), viewer(url)) });
      if (!known) img.addEventListener('load', () => reshape(img, img.naturalWidth, img.naturalHeight), { once: true });
      return img;
    }
    if (url && kind === 'video') {
      const v = h('video', { src: url, controls: true, playsinline: true, preload: 'metadata', ...size, onclick: stop });
      if (!known) v.addEventListener('loadedmetadata', () => reshape(v, v.videoWidth, v.videoHeight), { once: true });
      return v;
    }
    const retry = error && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (stop(e), app.engine.loadFile(file).catch(() => {})) }, 'Retry');
    if (kind === 'audio')
      return voicePlayer(file, url, () => app.engine.store.getFile(file.id), error ? [error, ' ', retry] : file.voice ? null : file.name);
    const label = [`📄 ${file.name || 'File'}`, file.duration ? clock(file.duration) : bytes(file.size)].join(' · ');
    if (!url && file.thumb && (kind === 'image' || kind === 'video'))
      return h(
        'div',
        shape('media pending', file.width, file.height),
        h('img', { src: photoUrl(file.thumb), alt: '', width: file.width, height: file.height }),
        h('span', { class: 'media-note' }, error ?? 'Loading…', retry),
      );
    return h(
      'div',
      { class: 'file-row' },
      h('span', { class: 'grow' }, label, h('div', { class: 'small' }, error ?? (url ? '' : 'Loading…'))),
      url && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (stop(e), save(file)) }, 'Save'),
      retry,
    );
  }

  /** @param {Message} msg @param {Conversation} c */
  function bubble(msg, c) {
    const mine = msg.sender === m.me;
    const key = msgKey(msg);
    const quoted = msg.reply_to && !msg.deleted ? m.replied(id, msg.reply_to) : null;
    const emoji = msg.deleted || msg.file ? 0 : emojiOnly(msg.text);
    // Pictures and videos reach the bubble's edges; a picture without a
    // caption is the whole bubble, with the time over it.
    const kind = msg.deleted || !msg.file ? null : fileKind(msg.file);
    const kindClass = kind === 'image' || kind === 'video' ? (msg.text || msg.reply_to || kind === 'video' ? ' has-media' : ' has-media media-only') : '';
    const reactions = m.reactions(msg);
    revs.set(key, msg.rev ?? 0);
    const canSend = !msg.deleted && !blockedReason(c);
    // A new sender's run of messages starts with more room above.
    const all = m.messages(id);
    const prev = all[all.indexOf(msg) - 1];
    const first = !prev || prev.sender !== msg.sender;
    /** @param {string} label @param {'smile' | 'reply' | 'forward'} name @param {(anchor: Element) => void} run */
    const quick = (label, name, run) =>
      h('button', { class: 'icon small', 'aria-label': label, title: label, onclick: (/** @type {Event} */ e) => run(/** @type {Element} */ (e.currentTarget)) }, icon(name));
    const node = h(
      'div',
      { class: `msg ${mine ? 'mine' : 'theirs'}${first ? ' first' : ''}${focus === key ? ' focus' : ''}`, 'data-key': key },
      h(
        'div',
        { class: 'msg-body' },
        h(
          'div',
          {
            // Only emojis: big, and without a bubble unless it quotes.
            class: (emoji && !msg.reply_to ? 'bubble bare' : 'bubble') + kindClass,
            onclick: (/** @type {Event} */ e) => {
              // Selecting message text is not a tap.
              if (getSelection()?.toString()) return;
              menu(msg, /** @type {Conversation} */ (m.conversation(id)), /** @type {Element} */ (e.currentTarget));
            },
          },
          c.group && !mine && h('div', { class: `sender ${hue(msg.sender)}` }, m.name(msg.sender)),
          msg.reply_to &&
            !msg.deleted &&
            h(
              'button',
              {
                class: 'quote',
                onclick: (/** @type {Event} */ e) => {
                  e.stopPropagation();
                  if (quoted) scrollTo(msgKey(quoted));
                },
              },
              quoted ? [h('b', null, m.name(quoted.sender)), h('span', { class: 'quoted' }, summary(quoted))] : 'Earlier message',
            ),
          !msg.deleted && msg.file && fileView(msg.file),
          msg.deleted
            ? h('div', { class: 'text deleted' }, 'Message deleted')
            : (msg.text || !msg.file) && h('div', { class: emoji ? `text emoji e${emoji}` : 'text' }, msg.text),
          h(
            'div',
            { class: 'meta' },
            msg.edited_at && !msg.deleted && 'edited · ',
            h('span', { 'data-at': msg.created_at, title: time(msg.created_at) }, stamp(msg.created_at)),
            mine && !msg.deleted && ticks(msg),
          ),
        ),
        reactions.length > 0 &&
          h(
            'button',
            {
              class: 'reactions',
              'aria-label': 'Reactions',
              onclick: (/** @type {Event} */ e) => details(msg, /** @type {Element} */ (e.currentTarget)),
            },
            reactions.map((r) => h('span', { class: r.from.includes(m.me) ? 'own' : '' }, r.emoji, r.from.length > 1 && ` ${r.from.length}`)),
          ),
      ),
      !msg.deleted &&
        h(
          'div',
          { class: 'msg-actions' },
          canSend && quick('React', 'smile', (a) => reactPicker(msg, a)),
          canSend && quick('Reply', 'reply', () => startReply(msg)),
          quick('Forward', 'forward', (a) => forward(msg, a)),
        ),
    );
    const bubble = /** @type {HTMLElement} */ (node.querySelector('.bubble'));
    onHold(bubble, () => menu(msg, /** @type {Conversation} */ (m.conversation(id)), bubble));
    return node;
  }

  /** Re-renders one message in place. @param {string} key */
  function redraw(key) {
    const c = m.conversation(id);
    const old = list.querySelector(`[data-key="${CSS.escape(key)}"]`);
    const msg = m.messages(id).find((x) => msgKey(x) === key);
    if (c && old && msg) old.replaceWith(bubble(msg, c));
  }

  /** Appends one message, with a day divider when the day changes. @param {Message} msg @param {Conversation} c */
  function append(msg, c) {
    const d = day(msg.created_at);
    if (d !== lastDay) list.append(h('div', { class: 'day' }, d));
    lastDay = d;
    list.append(bubble(msg, c));
    rendered.push(msgKey(msg));
  }

  /** Renders messages from `start` on, from scratch. @param {Conversation} c */
  function renderAll(c) {
    const all = m.messages(id);
    const latest = Math.max(0, all.length - PAGE);
    start = start < 0 ? latest : Math.min(start, latest);
    rendered = [];
    revs.clear();
    lastDay = null;
    list.replaceChildren();
    for (const msg of all.slice(start)) append(msg, c);
    if (!all.length) list.append(h('p', { class: 'empty' }, 'No messages yet.'));
  }

  /** Appends new messages, or renders again if earlier ones changed. @param {Conversation} c */
  function sync(c) {
    const tail = start < 0 ? [] : m.messages(id).slice(start);
    const same = start >= 0 && rendered.length > 0 && rendered.length <= tail.length && rendered.every((k, i) => k === msgKey(tail[i]));
    if (!same) return renderAll(c);
    for (const msg of tail.slice(0, rendered.length)) if ((msg.rev ?? 0) !== revs.get(msgKey(msg))) redraw(msgKey(msg));
    for (const msg of tail.slice(rendered.length)) append(msg, c);
  }

  /** @param {string} key */
  function scrollTo(key) {
    const el = list.querySelector(`[data-key="${CSS.escape(key)}"]`);
    el?.scrollIntoView({ block: 'center' });
    el?.classList.add('focus');
    setTimeout(() => el?.classList.remove('focus'), 1500);
  }

  function update() {
    const c = m.conversation(id);
    if (!c) {
      app.go('#/');
      return;
    }
    title.textContent = c.title;
    const reason = blockedReason(c);
    fill(
      banner,
      c.group?.status === 'pending' && [
        h('span', null, `${m.name(c.group.owner)} added you to this group.`),
        actionButton(app, 'Join', () => app.engine.joinGroup(id), { class: 'button small primary' }),
        actionButton(app, 'Decline', () => app.engine.leaveGroup(id), { class: 'button small' }),
      ],
      c.group?.status !== 'pending' && reason,
    );
    banner.hidden = !banner.childNodes.length;
    composer.hidden = !!reason;
    fill(
      replyBar,
      editing && [
        h('div', { class: 'quote grow' }, h('b', null, editing.file ? 'Edit caption' : 'Edit message'), editing.text),
        h('button', { class: 'icon', 'aria-label': 'Cancel edit', onclick: stopEditing }, icon('close')),
      ],
      replyTo && [
        h('div', { class: 'quote grow' }, h('b', null, m.name(replyTo.sender)), summary(replyTo)),
        h(
          'button',
          {
            class: 'icon',
            'aria-label': 'Cancel reply',
            onclick: () => {
              replyTo = null;
              update();
            },
          },
          icon('close'),
        ),
      ],
    );
    replyBar.hidden = !replyTo && !editing;

    const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
    const before = scroller.scrollTop;
    sync(c);
    if (first) {
      if (focus) {
        const all = m.messages(id);
        const i = all.findIndex((x) => msgKey(x) === focus);
        if (i >= 0 && i < start) {
          start = i;
          renderAll(c);
        }
      }
      // The first render happens before the screen is on the page, where
      // nothing can scroll yet: place it once it is shown (main.js).
      queueMicrotask(() => (focus ? scrollTo(focus) : (scroller.scrollTop = scroller.scrollHeight)));
    } else if (atBottom) scroller.scrollTop = scroller.scrollHeight;
    else scroller.scrollTop = before;
    first = false;
    if (document.visibilityState === 'visible') m.markRead(id);
  }

  const el = h(
    'div',
    { class: 'screen' },
    header('', { back: m.meta(id).archived ? '#/archived' : '#/', onTitle: () => app.go(`#/info/${id}`) }),
    banner,
    scroller,
    composer,
  );
  el.querySelector('.title')?.append(title);
  update();
  queueMicrotask(() => {
    autosize();
    // On desktop, typing goes straight to the composer. Not on touch, where
    // focus would pop up the keyboard.
    if (!composer.hidden && matchMedia('(pointer: fine)').matches) input.focus({ preventScroll: true });
  });
  return {
    el,
    update,
    dispose: () => {
      clearTimeout(draftTimer);
      const draft = editing ? draftBefore : input.value;
      if (draft !== (m.meta(id).draft ?? '')) m.setMeta(id, { draft });
    },
  };
}

/** A full-width row that runs an action. @param {App} app @param {string} label @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts] */
const actionRow = (app, label, action, opts = {}) => actionButton(app, label, action, { class: `row action${opts.danger ? ' danger' : ''}`, confirm: opts.confirm });

/** @param {App} app @param {string} id @returns {Screen} */
export function info(app, id) {
  const m = app.model;
  const body = h('main', { class: 'scroll pad flow' });
  const el = h('div', { class: 'screen' }, header('Info', { back: `#/chat/${id}` }), body);

  function update() {
    const c = m.conversation(id);
    if (!c) {
      app.go('#/');
      return;
    }
    const meta = m.meta(id);
    const switches = section(
      null,
      switchRow('Pin', !!meta.pinned, (on) => m.setMeta(id, { pinned: on })),
      switchRow('Mute', !!meta.muted, (on) => m.setMeta(id, { muted: on })),
      switchRow('Archive', !!meta.archived, (on) => m.setMeta(id, { archived: on })),
    );
    const exports = section(
      null,
      actionRow(app, 'Export chat', () => exportHistory(app, [id], false)),
      actionRow(app, 'Export and remove from this device', () => exportHistory(app, [id], true), { danger: true }),
    );
    const clear = actionRow(app, 'Clear chat on this device', () => m.deleteMessages(id, [...m.messages(id)]), {
      danger: true,
      confirm: 'Delete all messages in this chat on this device?',
    });
    if (c.peer) {
      const p = c.peer;
      fill(
        body,
        h('div', { class: 'profile' }, avatar(c.title, p.profile, p.avatar), h('h2', null, c.title), p.bio && h('p', { class: 'muted' }, p.bio)),
        p.pending && h('p', { class: 'notice' }, 'Waiting for them to accept your invitation.'),
        switches,
        exports,
        section(
          'Profile key',
          h('div', { class: 'row' }, h('code', { class: 'grow key' }, p.profile), h('button', { class: 'text-button', onclick: () => copy(app, p.profile) }, 'Copy')),
        ),
        p.mailbox &&
          section(
            'Mailbox',
            h(
              'div',
              { class: 'row' },
              h('div', { class: 'grow' }, h('code', { class: 'key' }, p.mailbox), h('div', { class: 'muted small' }, p.relay)),
              h('button', { class: 'text-button', onclick: () => copy(app, p.mailbox ?? '') }, 'Copy'),
            ),
          ),
        section(
          null,
          p.blocked
            ? actionRow(app, 'Unblock', () => app.engine.setBlocked(p.profile, false))
            : actionRow(app, 'Block', () => app.engine.setBlocked(p.profile, true), {
                danger: true,
                confirm: `Block ${c.title}? They will no longer be able to send you anything.`,
              }),
          clear,
        ),
      );
    } else if (c.group) {
      const g = c.group;
      const owner = g.owner === m.me;
      fill(
        body,
        h('div', { class: 'profile' }, avatar(c.title, g.id), h('h2', null, c.title), h('p', { class: 'muted' }, `Owner: ${m.name(g.owner)}`)),
        h(
          'section',
          { class: 'section flow' },
          h('div', { class: 'section-head' }, h('h3', { class: 'section-title' }, `${g.members.length} members`), owner && linkButton(`#/members/${id}`, 'Edit', 'text-button')),
          h(
            'div',
            { class: 'group' },
            g.members.map((k) => h('div', { class: 'row' }, avatar(m.name(k), k, m.photo(k)), h('span', { class: 'grow' }, m.name(k)))),
          ),
        ),
        switches,
        exports,
        section(
          null,
          !owner &&
            (g.status === 'joined'
              ? actionRow(app, 'Leave group', () => app.engine.leaveGroup(id), { danger: true, confirm: `Leave ${c.title}?` })
              : actionRow(app, 'Join group', () => app.engine.joinGroup(id))),
          clear,
        ),
      );
    }
  }
  update();
  return { el, update };
}
