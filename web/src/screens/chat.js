// A conversation, and its info screen.

import { h, fill, icon } from '../dom.js';
import { bounds } from '../engine.js';
import { fileKind, summary } from '../store.js';
import { giphyKey, searchGifs } from '../giphy.js';
import { sttConfig, transcribe } from '../stt.js';
import { actionButton, ask, fromHeic, logAudio, actionRow, avatar, chatActions, copy, seen as lastSeen, sharesPresence, menuItem, muteMenu, onHold, day, emojiOnly, explain, exportHistory, header, hue, linkButton, linkify, photoUrl, goBack, reactionSound, section, sentSound, sheet, shrink, stampEl, switchRow, tile } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../store.js').Message} Message */
/** @typedef {import('../model.js').Conversation} Conversation */
/** @typedef {import('../store.js').FileRef} FileRef */
/** @typedef {import('../engine.js').FileInfo} FileInfo */

/** Previews are at most 16 KiB (§0.2); their longer side has this many pixels. */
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
    if (blob instanceof Blob && blob.type === type && blob.size <= bounds().thumb) return new Uint8Array(await blob.arrayBuffer());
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

/** An empty picture, for a photo unloaded far from the screen. */
const BLANK = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';

/** Bars in a voice message's wave, and the wave's size in CSS pixels. */
const BARS = 36;
const WAVE_W = 144;
const WAVE_H = 28;

/** Each sound file's wave, by blob ID: bar heights from 0 to 1. @type {Map<string, Promise<number[]>>} */
const waves = new Map();

/** One player per sound file, by blob ID, kept across redraws. @type {Map<string, HTMLAudioElement>} */
const players = new Map();

/** Voice playback speeds a tap cycles through; the choice is kept. */
const SPEEDS = [1, 1.5, 2];
const SPEED = 'qxp.voice-speed';
const speed = () => (SPEEDS.includes(Number(localStorage.getItem(SPEED))) ? Number(localStorage.getItem(SPEED)) : 1);
/** Shows speed `n` on a speed button. @param {Element} b @param {number} n */
const label = (b, n) => {
  b.textContent = `${n}×`;
  b.setAttribute('aria-label', `Playback speed ${n}×`);
};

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
 * @param {[HTMLElement, HTMLElement] | null} [transcript] its label and text
 */
function voicePlayer(file, url, read, note, transcript = null) {
  const stop = (/** @type {Event} */ e) => e.stopPropagation();
  const dpr = devicePixelRatio || 1;
  const canvas = h('canvas', { class: 'wave', width: WAVE_W * dpr, height: WAVE_H * dpr, onclick: stop });
  const button = h('button', { class: 'play', 'aria-label': 'Play', disabled: !url }, icon('play'));
  const time = h('span', null, clock(file.duration ?? 0));
  // Shown only once the sound has started, like other chat apps.
  const rate = h('button', { class: 'speed idle', disabled: !url });
  label(rate, speed());
  /** @type {number[]} */
  let peaks = Array(BARS).fill(0.15);
  let audio = url ? players.get(file.id) : undefined;
  if (url && !audio) {
    audio = new Audio(url);
    audio.preload = 'metadata';
    audio.preservesPitch = true;
    audio.addEventListener('error', () => logAudio(`voice message failed to play: ${audio?.error?.code} ${file.type}`));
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
    rate.classList.toggle('idle', !playing && !audio.currentTime);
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
        // iOS's lock screen player: our opaque icon, else it shows one on white.
        if ('mediaSession' in navigator)
          navigator.mediaSession.metadata = new MediaMetadata({ title: file.voice ? 'Voice message' : file.name, artist: 'qxp', artwork: [{ src: 'icons/icon-180.png', sizes: '180x180', type: 'image/png' }] });
        a.play()
          // iOS can play silently until a seek: seek to where it is.
          .then(() => (a.currentTime = a.currentTime))
          .catch((/** @type {unknown} */ e) => logAudio(`voice play refused: ${e instanceof Error ? e.name : e} ${file.type}`));
      } else a.pause();
    });
    a.playbackRate = speed();
    rate.addEventListener('click', (e) => {
      stop(e);
      const next = SPEEDS[(SPEEDS.indexOf(speed()) + 1) % SPEEDS.length];
      localStorage.setItem(SPEED, String(next));
      for (const p of players.values()) p.playbackRate = next;
      for (const b of document.querySelectorAll('.voice .speed')) label(b, next);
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
  const player = h('div', { class: 'voice' }, button, h('div', { class: 'grow' }, canvas, h('div', { class: 'voice-row' }, time, note, transcript?.[0])), rate);
  return transcript ? h('div', null, player, transcript[1]) : player;
}

/** Transcripts by blob ID, read or being made; a failed one is dropped. @type {Map<string, Promise<string>>} */
const transcripts = new Map();
/** Transcripts shown open, by blob ID, kept across redraws. */
const opened = new Set();
/** The end of the queue: one transcription at a time. @type {Promise<unknown>} */
let queue = Promise.resolve();

/**
 * A voice message's transcript: kept on this device, else made through the
 * endpoint in Settings (§7), after those already queued.
 * @param {App} app @param {FileRef} file
 */
function transcriptOf(app, file) {
  let t = transcripts.get(file.id);
  if (!t) {
    const store = app.engine.store;
    t = store.getTranscript(file.id).then((kept) => {
      if (kept !== undefined) return kept;
      const run = queue.then(async () => {
        const c = sttConfig();
        const data = await store.getFile(file.id);
        if (!c || !data) throw new Error('Transcription is not set up.');
        const text = await transcribe(c, data, file.type);
        await store.putTranscript(file.id, text);
        return text;
      });
      queue = run.catch(() => {});
      return run;
    });
    t.catch(() => transcripts.delete(file.id));
    transcripts.set(file.id, t);
  }
  return t;
}

/**
 * A voice message's transcript as a label that opens it under the player.
 * @param {App} app @param {FileRef} file
 * @returns {[HTMLElement, HTMLElement]} the label and the text
 */
function transcriptView(app, file) {
  const text = h('p', { class: 'transcript', hidden: !opened.has(file.id) });
  const label = h('button', { class: 'text-button', disabled: true }, 'Transcribing…');
  const toggle = () => {
    const open = !opened.delete(file.id);
    if (open) opened.add(file.id);
    text.hidden = !open;
    label.textContent = open ? 'Hide text' : 'Show text';
  };
  const start = () =>
    transcriptOf(app, file).then(
      (t) => {
        text.textContent = t || '(No speech)';
        label.disabled = false;
        label.textContent = opened.has(file.id) ? 'Hide text' : 'Show text';
        label.onclick = (e) => (e.stopPropagation(), toggle());
      },
      (e) => {
        logAudio(`transcription failed: ${e instanceof Error ? e.message : e}`);
        label.disabled = false;
        label.textContent = 'Transcription failed · Retry';
        label.title = explain(e);
        label.onclick = (ev) => {
          ev.stopPropagation();
          label.disabled = true;
          label.textContent = 'Transcribing…';
          label.onclick = null;
          start();
        };
      },
    );
  start();
  return [label, text];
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


/** Why the user cannot send here, or null. @param {Conversation} c */
function blockedReason(c) {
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

/** @param {Message} m */
const msgKey = (m) => `${m.sender}.${m.message_id}`;

/**
 * A contact card in a message (§5.4): who it is, and adding them with a
 * contact request (§3.4), or a way to their chat if they are a contact.
 * @param {App} app @param {import('../store.js').Card} card
 */
function cardView(app, card) {
  const m = app.model;
  const p = m.peer(card.profile);
  const name = p?.name || card.name || 'Someone';
  const known = p && !p.removed;
  const action =
    card.profile === m.me || p?.blocked
      ? null
      : known && !p.pending
        ? linkButton(`#/chat/${p.conversation}`, 'Message', 'button small')
        : actionButton(
            app,
            known ? 'Ask again' : 'Add contact',
            async () => {
              await app.engine.sendRequest(card);
              app.toast(`Asked ${name} to add you.`);
            },
            { class: 'button small primary' },
          );
  return h(
    'div',
    // Its buttons are not a tap on the message.
    { class: 'contact-card', onclick: (/** @type {Event} */ e) => e.target instanceof Element && e.target.closest('button, a') && e.stopPropagation() },
    avatar(name, card.profile, m.photo(card.profile)),
    h('div', { class: 'grow' }, h('div', { class: 'name' }, name), h('div', { class: 'small' }, known && p.pending ? 'Waiting for them to accept' : 'Contact')),
    action,
  );
}

/**
 * Sends a contact's card to a chat the user picks (§5.4).
 * @param {App} app @param {import('../store.js').Card} card @param {Element} [anchor]
 */
function shareContact(app, card, anchor) {
  const m = app.model;
  const name = m.name(card.profile);
  const targets = m.conversations().filter((x) => !blockedReason(x) && x.peer?.profile !== card.profile);
  sheet((close) => [
    h('h3', { class: 'section-title' }, `Share ${name} with`),
    targets.length
      ? h(
          'div',
          { class: 'group' },
          targets.map((x) =>
            menuItemRow(x, async () => {
              close();
              sentSound();
              await app.engine.sendContact(x.id, card);
              app.toast(`Shared ${name} with ${x.title}.`);
            }),
          ),
        )
      : h('p', { class: 'muted' }, 'No chat to share with.'),
  ], { anchor });
}

/** A chat to pick in a sheet. @param {Conversation} c @param {() => unknown} pick */
function menuItemRow(c, pick) {
  return h('button', { class: 'row action', onclick: pick }, avatar(c.title, c.peer?.profile ?? c.id, c.photo), c.title);
}

/** Messages rendered at first, and added per scroll to the top. */
const PAGE = 100;

/** Reactions offered before any were used; the send panel shows one more. */
const REACTIONS = ['👍', '❤️', '😂', '😮', '🙏'];
/** The last reactions used, latest first. */
const RECENT = 'qxp.recent-reactions';
/** The `n` latest. */
const recent = (n = 4) => {
  /** @type {string[]} */
  let used = [];
  try {
    used = JSON.parse(localStorage.getItem(RECENT) ?? '[]');
  } catch {}
  return [...new Set([...used, ...REACTIONS])].slice(0, n);
};
/** Pictures hidden on this device, by message key. */
const VEILED = 'qxp.hidden-pictures';
const veiled = () => {
  /** @type {string[]} */
  let keys = [];
  try {
    keys = JSON.parse(localStorage.getItem(VEILED) ?? '[]');
  } catch {}
  return keys;
};
/** What of a message can be hidden on this device: 'picture', 'video', 'GIF', or ''. @param {Message} msg */
const veilable = (msg) => (msg.gif ? 'GIF' : msg.file && fileKind(msg.file) === 'image' ? 'picture' : msg.file && fileKind(msg.file) === 'video' ? 'video' : '');
/** @param {string} e */
const used = (e) => localStorage.setItem(RECENT, JSON.stringify([e, ...recent(REACTIONS.length).filter((x) => x !== e)]));

/**
 * Every emoji the picker offers, by group, each with its name to search
 * ("😀 grinning face;…"): Unicode's emoji-test.txt, fully qualified, up to
 * Emoji 15.0 so that phones a few years old show them, without skin tones.
 */
const EMOJI = [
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

/** Map tiles: their size in pixels, and the zoom shown (streets). */
const TILE = 256;
const ZOOM = 16;

/**
 * A place as a small map from OpenStreetMap tiles with a pin in the middle,
 * linking to it on openstreetmap.org (§5.4).
 * @param {{ lat: number, lon: number }} place
 */
function mapView(place) {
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
      'aria-label': phone ? 'Open in maps' : 'Open in OpenStreetMap',
      onclick: (/** @type {Event} */ e) => e.stopPropagation(),
    },
    h('div', { class: 'tiles' }, tiles),
    h('div', { class: 'pin' }, icon('place')),
    h('span', { class: 'attribution' }, '© OpenStreetMap'),
  );
}

/** @typedef {{ lat: number, lon: number, accuracy?: number }} Place */

/** The place on openstreetmap.org. @param {Place} place */
function osmUrl(place) {
  const [lat, lon] = [place.lat.toFixed(5), place.lon.toFixed(5)];
  return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=17/${lat}/${lon}`;
}

/** A place's coordinates, and how far off they may be. @param {Place} place */
const coords = (place) =>
  h('div', { class: 'coords' }, `${place.lat.toFixed(5)}, ${place.lon.toFixed(5)}${place.accuracy ? ` · ±${Math.round(place.accuracy)} m` : ''}`);

/** Date and time, to the second. @param {number} ms */
const full = (ms) => new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

/** A label and a value on one row. @param {string} label @param {import('../dom.js').Child} value */
const infoRow = (label, value) => h('div', { class: 'row info-row' }, h('span', { class: 'muted' }, label), h('span', { class: 'value' }, value));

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
  /** The own message being edited, and the draft to restore afterwards. @type {Message | null} */
  let editing = null;
  let draftBefore = '';
  let first = true;
  /** Index in `m.messages(id)` of the first rendered message, or -1. */
  let start = -1;
  /** Keys of the rendered messages, in order. @type {string[]} */
  let rendered = [];
  /**
   * Each rendered message's `rev`, and for a contact card whether that
   * person is a contact yet, to redraw it when either changes.
   * @type {Map<string, string>}
   */
  const revs = new Map();
  /** @param {Message} msg */
  const version = (msg) => {
    const p = msg.contact && m.peer(msg.contact.profile);
    return `${msg.rev ?? 0}${p ? `:${p.pending}:${p.blocked}:${p.removed}` : ''}`;
  };
  /** @type {string | null} */
  let lastDay = null;

  // The header shows who the chat is with: their photo (or initial) and name.
  const title = h('span', { class: 'who' });
  const typingLine = h('span', { class: 'status' });
  let shown = '';
  const banner = h('div', { class: 'banner' });
  const list = h('div', { class: 'messages' });
  const scroller = h('main', { class: 'scroll chat' }, list);
  const toBottom = () => void (scroller.scrollTop = scroller.scrollHeight);
  /** The pending reply's message ID, now taken. */
  const takeReply = () => {
    const reply = replyTo?.message_id ?? null;
    replyTo = null;
    update();
    return reply;
  };
  const replyBar = h('div', { class: 'reply-bar' });
  const input = h('textarea', { rows: 1, placeholder: 'Message', 'aria-label': 'Message' });
  const sendButton = h('button', { class: 'send', 'aria-label': 'Send' }, icon('send'));
  const picker = h('input', { type: 'file', multiple: true, hidden: true });
  // GIFs only where the deployment has a GIPHY key.
  let gifs = false;
  giphyKey().then((k) => (gifs = !!k));
  /** What to send, in the keyboard's place. */
  const panel = h('div', { class: 'send-panel', hidden: true });
  const attachButton = h('button', { class: 'icon attach', 'aria-label': 'Attach', onclick: () => togglePanel() }, icon('plus'));
  // Keep the keyboard closed while the panel opens in its place.
  attachButton.addEventListener('mousedown', (e) => e.preventDefault());
  const micButton = h('button', { class: 'send', 'aria-label': 'Record a voice message', onclick: () => record() }, icon('mic'));
  const status = h('div', { class: 'compose-status muted', hidden: true });
  const recordBar = h('div', { class: 'compose-row recording', hidden: true });
  const composeRow = h('div', { class: 'compose-row' }, attachButton, input, sendButton, micButton, picker);
  /** Files picked, dropped, or pasted, sent with the next Send. */
  const tray = h('div', { class: 'tray', hidden: true });
  const composer = h('footer', { class: 'composer' }, replyBar, status, tray, composeRow, recordBar, panel);
  // Select mode: taps pick messages to forward, copy, or delete together.
  /** The picked messages' keys; null outside select mode. @type {Set<string> | null} */
  let selected = null;
  const selectCount = h('span', { class: 'grow' });
  const selectButton = (/** @type {string} */ label, /** @type {Parameters<typeof icon>[0]} */ name, /** @type {(anchor: Element) => void} */ run) =>
    h('button', { class: 'icon', 'aria-label': label, title: label, onclick: (/** @type {Event} */ e) => run(/** @type {Element} */ (e.currentTarget)) }, icon(name));
  const forwardSelected = selectButton('Forward', 'forward', (a) => forward(picked().filter((x) => !x.deleted), a));
  const copySelected = selectButton('Copy', 'copy', () => {
    copy(app, picked().filter((x) => !x.deleted && x.text).map((x) => x.text).join('\n\n'));
    endSelect();
  });
  const selectBar = h(
    'footer',
    { class: 'composer', hidden: true },
    h('div', { class: 'compose-row select-row' }, selectButton('Cancel', 'close', () => endSelect()), selectCount, copySelected, forwardSelected, selectButton('Delete', 'trash', (a) => deleteSelected(a))),
  );
  /** The picked messages, oldest first. */
  const picked = () => m.messages(id).filter((x) => selected?.has(msgKey(x)));
  /** Picks a message or unpicks it; the first pick starts select mode, the last unpick ends it. @param {string} key */
  function select(key) {
    selected ??= new Set();
    if (!selected.delete(key)) selected.add(key);
    list.querySelector(`[data-key="${CSS.escape(key)}"]`)?.classList.toggle('selected', selected.has(key));
    if (!selected.size) selected = null;
    if (selected) closePanel();
    update();
  }
  function endSelect() {
    for (const el of list.querySelectorAll('.msg.selected')) el.classList.remove('selected');
    selected = null;
    update();
  }
  /** @param {Element} anchor */
  function deleteSelected(anchor) {
    const msgs = picked();
    const c = /** @type {Conversation} */ (m.conversation(id));
    const n = msgs.length === 1 ? 'this message' : `these ${msgs.length} messages`;
    const everyone = !blockedReason(c) && msgs.every((x) => x.sender === m.me && !x.deleted);
    sheet((close) => [
      h(
        'div',
        { class: 'group' },
        menuItem(app, close, 'Delete for me', 'trash', () => (endSelect(), m.deleteMessages(id, msgs)), { danger: true, confirm: `Delete ${n} on this device?` }),
        everyone &&
          menuItem(app, close, 'Delete for everyone', 'trash', async () => {
            endSelect();
            for (const x of msgs) await app.engine.deleteForEveryone(id, x.message_id);
          }, { danger: true, confirm: `Delete ${n} for everyone?` }),
      ),
    ], { anchor });
  }
  // In select mode a tap anywhere on a message picks it, whatever it hits.
  list.addEventListener(
    'click',
    (e) => {
      if (!selected) return;
      e.preventDefault();
      e.stopPropagation();
      const row = /** @type {HTMLElement | null} */ (/** @type {Element} */ (e.target).closest('.msg'));
      if (row?.dataset.key) select(row.dataset.key);
    },
    true,
  );
  /** Files being uploaded. */
  let uploading = 0;
  /** Recordings being turned into text for the message box. */
  let transcribing = 0;
  /** The tray's files, each with a preview URL for pictures. @type {{ file: File, url: string | null }[]} */
  let staged = [];
  /** Ends a recording in progress, sending it or not. @type {((keep: boolean) => void) | null} */
  let stopRecording = null;

  input.value = m.meta(id).draft ?? '';
  const showSend = () => {
    const empty = !input.value.trim() && !staged.length;
    sendButton.hidden = empty && !editing?.file;
    micButton.hidden = !sendButton.hidden || !!editing || !navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === 'undefined';
    attachButton.hidden = !!editing;
  };
  showSend();
  picker.addEventListener('change', () => {
    const files = [...(picker.files ?? [])];
    picker.value = '';
    stage(files);
  });
  input.addEventListener('paste', (e) => {
    const files = [...(e.clipboardData?.files ?? [])];
    if (!files.length) return;
    e.preventDefault();
    stage(files);
  });
  // Typing, or a tap on the chat, puts the keyboard back.
  input.addEventListener('focus', () => closePanel());
  // On touch the screen stays on while the keyboard is up: dictation
  // touches nothing, so the phone would sleep mid-sentence.
  /** @type {WakeLockSentinel | null} */
  let wakeLock = null;
  const releaseWake = () => {
    wakeLock?.release().catch(() => {});
    wakeLock = null;
  };
  input.addEventListener('focus', () => {
    if (wakeLock || matchMedia('(pointer: fine)').matches || !navigator.wakeLock) return;
    navigator.wakeLock
      .request('screen')
      .then((l) => {
        if (document.activeElement === input && !wakeLock) wakeLock = l;
        else l.release().catch(() => {});
      })
      .catch(() => {});
  });
  input.addEventListener('blur', releaseWake);
  scroller.addEventListener('click', () => closePanel());
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let draftTimer;
  input.addEventListener('input', () => {
    autosize();
    showSend();
    clearTimeout(draftTimer);
    if (!editing) draftTimer = setTimeout(() => m.setMeta(id, { draft: input.value }), 400);
    if (!editing && input.value.trim()) m.sendTyping(id);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && matchMedia('(pointer: fine)').matches) {
      e.preventDefault();
      send();
    }
    // Up in an empty composer edits the latest own message.
    if (e.key === 'ArrowUp' && !input.value && !editing && !e.isComposing) {
      const c = m.conversation(id);
      const last = c && !blockedReason(c) && m.messages(id).findLast((x) => x.sender === m.me && !x.deleted && !x.notice);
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
  // When the feed itself gets shorter or taller (the keyboard opens, the
  // composer grows a line, the window resizes), what is at its bottom
  // stays in place instead of what is at its top. At the bottom, it stays
  // there while its content grows, such as a picture or video loading.
  let below = 0;
  let height = 0;
  /** The content's height as the observer last saw it. */
  let seen = 0;
  const keep = new ResizeObserver(() => {
    if (scroller.clientHeight !== height || below < 2) scroller.scrollTop = scroller.scrollHeight - scroller.clientHeight - below;
    height = scroller.clientHeight;
    seen = scroller.scrollHeight;
  });
  keep.observe(scroller);
  keep.observe(list);
  scroller.addEventListener('scroll', () => {
    // Measured against the content the observer has handled: a scroll event
    // can see content that grew before the observer has kept the bottom.
    if (scroller.clientHeight === height) below = seen - scroller.scrollTop - scroller.clientHeight;
    if (scroller.scrollTop > 40 || start <= 0) return;
    const fromBottom = scroller.scrollHeight - scroller.scrollTop;
    start = Math.max(0, start - PAGE);
    renderAll(/** @type {Conversation} */ (m.conversation(id)));
    scroller.scrollTop = scroller.scrollHeight - fromBottom;
  });

  /** The composer's height, where CSS cannot size it to its text. */
  function autosize() {
    if (CSS.supports('field-sizing', 'content')) return;
    input.style.height = 'auto';
    input.style.height = `${input.scrollHeight}px`;
  }

  /** Shows how many files are on their way. */
  function showStatus() {
    status.hidden = !uploading && !transcribing;
    status.textContent = transcribing ? 'Transcribing…' : uploading === 1 ? 'Sending a file…' : `Sending ${uploading} files…`;
  }

  /** How tall the keyboard was last, for the panel to take its place. */
  const KEYBOARD = 'qxp.keyboard-height';
  const vv = window.visualViewport;
  const noteKeyboard = () => {
    const kb = vv ? window.innerHeight - vv.height : 0;
    if (document.activeElement === input && kb > 150) localStorage.setItem(KEYBOARD, String(Math.round(kb)));
  };
  vv?.addEventListener('resize', noteKeyboard);
  /** @type {IntersectionObserver | null} */
  let panelObserver = null;

  /** Shows the panel where the keyboard was, or the keyboard again. */
  async function togglePanel() {
    // Read first, so a popover is placed at its full size. Just their IDs.
    const cached = gifs && panel.hidden ? await app.engine.cachedGifs().catch(() => []) : [];
    // Without a touch screen, no on-screen keyboard: a popover over the +.
    if (!matchMedia('(pointer: coarse)').matches) {
      sheet(
        (close) => {
          const box = h('div', { class: 'send-panel' });
          fillPanel(box, close, cached);
          return [box];
        },
        { anchor: attachButton, label: 'Attach' },
      );
      return;
    }
    if (!panel.hidden) {
      closePanel();
      input.focus();
      return;
    }
    noteKeyboard();
    const kb = Number(localStorage.getItem(KEYBOARD)) || 300;
    panel.style.height = `${Math.min(kb, Math.round(window.innerHeight * 0.5))}px`;
    fillPanel(panel, closePanel, cached);
    panel.hidden = false;
    fill(attachButton, icon('keyboard'));
    attachButton.setAttribute('aria-label', 'Keyboard');
    input.blur();
  }

  function closePanel() {
    if (panel.hidden) return;
    panel.hidden = true;
    panelObserver?.disconnect();
    panel.replaceChildren();
    fill(attachButton, icon('plus'));
    attachButton.setAttribute('aria-label', 'Attach');
  }

  /**
   * What to send: photos or files, the location, all emojis, or a GIF
   * search; then the most used emojis; then the GIFs cached here (`cached`). Fills `box`; `close` closes it.
   * @param {HTMLElement} box @param {() => void} close @param {import('../store.js').Gif[]} cached
   */
  function fillPanel(box, close, cached) {
    /** @param {string} cls @param {string} label @param {() => void} run @param {...import('../dom.js').Child} content */
    const button = (cls, label, run, ...content) =>
      h('button', { class: cls, 'aria-label': label, title: label, onclick: () => (close(), run()) }, ...content);
    /** @param {string} label @param {Parameters<typeof icon>[0]} name @param {() => void} run */
    const named = (label, name, run) => tile(label, icon(name), () => (close(), run()), { caption: true });
    panelObserver?.disconnect();
    panelObserver = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          panelObserver?.unobserve(e.target);
          const img = /** @type {HTMLImageElement} */ (e.target);
          app.engine.gifThumb(JSON.parse(img.dataset.gif ?? '{}')).then((url) => (img.src = url)).catch(() => {});
        }
      },
      { root: box, rootMargin: '200px 0px' },
    );
    /**
     * A GIF's still first frame, never its video: a panel of videos froze
     * the iPhone. Read once near view.
     * @param {import('../store.js').Gif} g
     */
    const still = (g) => {
      const img = /** @type {HTMLImageElement} */ (h('img', { alt: '', 'data-gif': JSON.stringify(g) }));
      panelObserver?.observe(img);
      return img;
    };
    /**
     * Sends it sized as shown, if its size was not known.
     * @param {import('../store.js').Gif} g
     */
    const gifTile = (g) => {
      const v = still(g);
      const send = () => sendGif(g.width && g.height ? g : { ...g, width: v.naturalWidth || undefined, height: v.naturalHeight || undefined });
      return button('gif-tile', 'Send this GIF', send, v);
    };

    fill(
      box,
      h(
        'div',
        { class: 'send-row' },
        // Any file: on the iPhone its menu offers photos and files alike.
        named('Photos', 'image', () => picker.click()),
        named('Location', 'place', shareLocation),
        named('Contact', 'person', contactPicker),
        named('Emojis', 'smile', () => allEmoji(sendEmoji)),
        gifs && named('GIFs', 'film', gifPicker),
      ),
      h(
        'div',
        { class: 'send-row' },
        recent(5).map((e) => tile(`Send ${e}`, e, () => (close(), sendEmoji(e)))),
      ),
      // The GIFs this device has, sent or received: no download to show them.
      cached.length > 0 && h('div', { class: 'gif-tiles' }, cached.map(gifTile)),
    );
  }

  /** Sends one emoji as a message, as a reply if one is pending. @param {string} e */
  async function sendEmoji(e) {
    used(e);
    sentSound();
    const reply = takeReply();
    try {
      await app.engine.sendText(id, e, reply);
      toBottom();
    } catch (err) {
      app.toast(explain(err));
    }
  }

  /**
   * The GIFs the user sent lately while the search is empty (trending
   * ones until there are any), else GIPHY's results; sends the GIF tapped,
   * as a reply if one is pending (§5.4).
   */
  function gifPicker() {
    sheet((close) => {
      const grid = h('div', { class: 'gif-grid' });
      const scroll = h('div', { class: 'emoji-scroll' }, grid);
      const more = h('button', { class: 'text-button', hidden: true }, 'More');
      let query = '';
      let offset = 0;
      let run = 0;
      /** A recent GIF, playing from this device's cache. @param {import('../store.js').Gif} g */
      const recentTile = (g) => {
        const v = /** @type {HTMLVideoElement} */ (h('video', { muted: true, autoplay: true, loop: true, playsinline: true, width: g.width, height: g.height }));
        v.muted = true;
        app.engine.loadGif(g).then((url) => (v.src = url)).catch(() => {});
        return h('button', { 'aria-label': 'Send this GIF', onclick: () => (close(), sendGif(g)) }, v);
      };
      /** @param {boolean} next whether to add to the shown ones */
      const load = async (next) => {
        const mine = ++run;
        if (!next) offset = 0;
        more.hidden = true;
        // An empty search: the recent ones first, then trending ones.
        const recent = query ? [] : app.engine.recentGifs();
        if (!next) {
          grid.replaceChildren(...recent.map(recentTile));
          scroll.scrollTop = 0;
        }
        try {
          const hits = await searchGifs(query, offset);
          if (mine !== run) return;
          offset += hits.length;
          const shown = new Set(recent.map((g) => g.id));
          const items = hits
            .filter((g) => !shown.has(g.id))
            .map((g) =>
              h('button', { 'aria-label': 'Send this GIF', onclick: () => (close(), sendGif(g)) },
                h('img', { src: g.preview, alt: '', loading: 'lazy', width: g.width, height: g.height })),
            );
          grid.append(...items);
          if (!grid.childElementCount) grid.append(h('p', { class: 'muted' }, 'No GIFs found.'));
          more.hidden = hits.length < 24;
        } catch (e) {
          // Without GIPHY, the recent ones still show.
          if (mine === run && !grid.childElementCount) grid.append(h('p', { class: 'muted' }, explain(e)));
        }
      };
      more.onclick = () => load(true);
      /** @type {ReturnType<typeof setTimeout> | undefined} */
      let timer;
      const search = h('input', {
        type: 'search',
        placeholder: 'Search GIPHY',
        'aria-label': 'Search GIFs',
        oninput: () => {
          clearTimeout(timer);
          timer = setTimeout(() => {
            query = search.value.trim();
            load(false);
          }, 300);
        },
      });
      scroll.append(more);
      load(false);
      return h('div', { class: 'emoji-picker gif-picker' }, search, scroll, h('div', { class: 'giphy-mark' }, 'Powered by GIPHY'));
    }, { label: 'GIFs' });
  }

  /** @param {{ id: string, width?: number, height?: number }} gif */
  async function sendGif(gif) {
    sentSound();
    const reply = takeReply();
    try {
      await app.engine.sendGif(id, gif, '', reply);
      toBottom();
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /** Sends a contact's card, or the user's own, to this chat (§5.4). */
  function contactPicker() {
    const st = app.model.state;
    const here = app.model.conversation(id)?.peer?.profile;
    /** @type {{ title: string, card: import('../store.js').Card, photo: string | null }[]} */
    const people = [];
    if (st.relay) people.push({ title: `${st.name || 'Me'} (you)`, card: { profile: st.profile, origin: st.relay.origin, mailbox: st.relay.mailbox, name: st.name ?? undefined }, photo: st.avatar });
    for (const p of st.peers) {
      if (p.removed || p.blocked || p.pending || !p.relay || !p.mailbox || p.profile === here) continue;
      people.push({ title: p.name || 'Someone', card: { profile: p.profile, origin: p.relay, mailbox: p.mailbox, name: p.name ?? undefined }, photo: p.avatar });
    }
    people.sort((a, b) => (a.card.profile === st.profile ? -1 : b.card.profile === st.profile ? 1 : a.title.localeCompare(b.title)));
    sheet((close) => [
      h('h3', { class: 'section-title' }, 'Share a contact'),
      h(
        'div',
        { class: 'group' },
        people.map((x) =>
          h(
            'button',
            {
              class: 'row action',
              onclick: async () => {
                close();
                sentSound();
                const reply = takeReply();
                try {
                  await app.engine.sendContact(id, x.card, '', reply);
                  toBottom();
                } catch (e) {
                  app.toast(explain(e));
                }
              },
            },
            avatar(x.title, x.card.profile, x.photo),
            x.title,
          ),
        ),
      ),
    ]);
  }

  /** Asks the browser where the user is, then whether to send it. */
  function shareLocation() {
    if (!navigator.geolocation) {
      app.toast('This browser cannot tell your location.');
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (pos) => confirmLocation({ lat: pos.coords.latitude, lon: pos.coords.longitude, accuracy: pos.coords.accuracy }),
      (e) => app.toast(e.code === e.PERMISSION_DENIED ? 'qxp may not use your location. Allow it in your settings.' : 'Your location could not be found.'),
      { enableHighAccuracy: true, timeout: 20000, maximumAge: 30000 },
    );
  }

  /** @param {{ lat: number, lon: number, accuracy?: number }} place */
  function confirmLocation(place) {
    sheet(
      (close) => [
        h('h3', { class: 'section-title' }, 'Send your location?'),
        h('div', { class: 'location-preview' }, mapView(place), coords(place)),
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: close }, 'Cancel'),
          actionButton(
            app,
            'Send',
            async () => {
              close();
              sentSound();
              const reply = takeReply();
              await app.engine.sendLocation(id, place, '', reply);
              toBottom();
            },
            { class: 'button primary grow' },
          ),
        ),
      ],
      { center: true },
    );
  }

  /** Adds files to the tray, HEIC pictures as JPEG. @param {File[]} files */
  async function stage(files) {
    if (!files.length) return;
    files = /** @type {File[]} */ (await Promise.all(files.map(fromHeic)));
    const big = files.find((f) => f.size > bounds().file);
    if (big) {
      app.toast(`${big.name} is larger than 64 MB.`);
      return;
    }
    for (const file of files) staged.push({ file, url: fileKind({ type: file.type }) === 'image' ? URL.createObjectURL(file) : null });
    closePanel();
    showTray();
    if (matchMedia('(pointer: fine)').matches) input.focus({ preventScroll: true });
  }

  /** Empties the tray, returning its files. */
  function unstage() {
    for (const s of staged) if (s.url) URL.revokeObjectURL(s.url);
    const files = staged.map((s) => s.file);
    staged = [];
    showTray();
    return files;
  }

  function showTray() {
    fill(
      tray,
      staged.map((s) =>
        h(
          'div',
          { class: 'tray-item', title: s.file.name },
          s.url ? h('img', { src: s.url, alt: s.file.name }) : h('span', { class: 'tray-name' }, s.file.name),
          h(
            'button',
            {
              class: 'icon',
              'aria-label': `Remove ${s.file.name}`,
              onclick: () => {
                if (s.url) URL.revokeObjectURL(s.url);
                staged = staged.filter((x) => x !== s);
                showTray();
              },
            },
            icon('close'),
          ),
        ),
      ),
    );
    tray.hidden = !staged.length;
    showSend();
  }

  /**
   * Uploads and sends files, the composer's text as the caption of the
   * first. @param {File[]} files
   */
  async function sendFiles(files) {
    if (!files.length) return;
    sentSound();
    let caption = input.value.trim();
    if (new TextEncoder().encode(caption).length > bounds().text) caption = '';
    else if (caption) {
      input.value = '';
      autosize();
      showSend();
      clearTimeout(draftTimer);
      m.setMeta(id, { draft: '' });
    }
    let reply = takeReply();
    for (const file of files) {
      uploading++;
      showStatus();
      try {
        await app.engine.sendFile(id, file, await describe(file), caption, reply);
        toBottom();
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
      logAudio('mic on');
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
    // Speaking touches nothing, so the phone would sleep and cut the mic.
    let done = false;
    /** @type {WakeLockSentinel | null} */
    let recLock = null;
    navigator.wakeLock
      ?.request('screen')
      .then((l) => {
        if (done) l.release().catch(() => {});
        else recLock = l;
      })
      .catch(() => {});
    /** @param {boolean} keep @param {boolean} [asText] into the message box, not sent */
    const stop = (keep, asText = false) => {
      stopRecording = null;
      done = true;
      recLock?.release().catch(() => {});
      clearInterval(tick);
      recordBar.hidden = true;
      composeRow.hidden = false;
      const duration = Date.now() - started;
      if (keep && !asText && duration >= 500) sentSound();
      rec.onstop = async () => {
        for (const t of stream.getTracks()) t.stop();
        logAudio('mic off');
        if (!keep || duration < 500) return;
        const blob = new Blob(chunks, { type: rec.mimeType });
        const c = sttConfig();
        if (asText && c) {
          transcribing++;
          showStatus();
          try {
            const text = await transcribe(c, blob, rec.mimeType);
            if (!text) throw new Error('No speech found.');
            input.value = input.value.trim() ? `${input.value.trimEnd()} ${text}` : text;
            input.dispatchEvent(new Event('input'));
            input.focus();
            return;
          } catch (e) {
            if (!(await ask(`${explain(e)} Send it as a voice message instead?`, 'Send voice message'))) return;
            sentSound();
          } finally {
            transcribing--;
            showStatus();
          }
        }
        const reply = takeReply();
        uploading++;
        showStatus();
        app.engine
          .sendFile(id, blob, { type: rec.mimeType.split(';')[0], voice: true, duration }, '', reply)
          .then(toBottom)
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
      sttConfig() && h('button', { class: 'icon', 'aria-label': 'Transcribe into the message box', title: 'Transcribe', onclick: () => stop(true, true) }, icon('text')),
      h('button', { class: 'send', 'aria-label': 'Send voice message', onclick: () => stop(true) }, icon('send')),
    );
    composeRow.hidden = true;
    recordBar.hidden = false;
    stopRecording = stop;
    rec.start(1000);
  }

  async function send() {
    const text = input.value.trim();
    if (!text && !editing?.file && !staged.length) return;
    if (new TextEncoder().encode(text).length > bounds().text) {
      app.toast('That message is too long.');
      return;
    }
    if (staged.length && !editing) {
      sendFiles(unstage());
      return;
    }
    try {
      if (editing) {
        if (text !== editing.text) await app.engine.edit(id, editing.message_id, text);
        stopEditing();
        return;
      }
      sentSound();
      await app.engine.sendText(id, text, replyTo?.message_id ?? null);
      input.value = '';
      autosize();
      showSend();
      replyTo = null;
      clearTimeout(draftTimer);
      await m.setMeta(id, { draft: '' });
      toBottom();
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

  /** @param {Message[]} msgs @param {Element} anchor where it was asked */
  function forward(msgs, anchor) {
    const targets = m.conversations().filter((x) => !blockedReason(x));
    sheet((close) => [
      h('h3', { class: 'section-title' }, 'Forward to'),
      targets.length
        ? h(
            'div',
            { class: 'group' },
            targets.map((x) =>
              h('button', { class: 'row action', onclick: () => (close(), confirmForward(msgs, x)) }, avatar(x.title, x.peer?.profile ?? x.id, x.photo), x.title),
            ),
          )
        : h('p', { class: 'muted' }, 'No chat to forward to.'),
    ], { anchor });
  }

  /** Asks before passing messages on to `to`, oldest first. @param {Message[]} msgs @param {Conversation} to */
  function confirmForward(msgs, to) {
    sheet((close) => [
      h('h3', { class: 'section-title' }, `Forward to ${to.title}?`),
      h('p', { class: 'forward-preview' }, msgs.length === 1 ? summary(msgs[0]) : `${msgs.length} messages`),
      h(
        'div',
        { class: 'row' },
        h('button', { class: 'button grow', onclick: close }, 'Cancel'),
        actionButton(
          app,
          'Forward',
          async () => {
            close();
            endSelect();
            sentSound();
            for (const msg of msgs) {
              if (msg.file) await app.engine.forwardFile(to.id, msg.file, msg.text);
              else if (msg.location) await app.engine.sendLocation(to.id, msg.location, msg.text, null, true);
              else if (msg.gif) await app.engine.sendGif(to.id, msg.gif, msg.text, null, true);
              else if (msg.contact) await app.engine.sendContact(to.id, msg.contact, msg.text, null, true);
              else await app.engine.sendText(to.id, msg.text, null, true);
            }
            app.toast(`Forwarded to ${to.title}.`);
          },
          { class: 'button primary grow' },
        ),
      ),
    ], { center: true });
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

  /** ✓ delivered (to anyone), ✓✓ read (by everyone); empty but as wide before. @param {Message} msg */
  function ticks(msg) {
    const r = m.receipts(msg);
    const read = r.readers.length > 0 && r.read.length === r.readers.length;
    const got = read || r.delivered.length > 0;
    return h('span', { class: read ? 'ticks read' : 'ticks', title: read ? 'Read' : got && 'Delivered' }, read ? '✓✓' : got ? '✓' : '');
  }

  /** Who has read, and who only has, an own message. @param {Message} msg */
  function receiptRows(msg) {
    const r = m.receipts(msg);
    const got = r.readers.filter((k) => r.delivered.includes(k));
    /** @param {number | undefined} at */
    const when = (at) => (at ? ` ${full(at)}` : '');
    return (
      got.length > 0 && [
        h('h3', { class: 'section-title' }, 'Delivered and read'),
        h(
          'div',
          { class: 'group' },
          got.map((k) => {
            const t = m.receiptTimes(msg, k);
            return infoRow(
              m.name(k),
              h('span', { class: 'receipt-times' }, h('span', null, `✓${when(t.delivered)}`), r.read.includes(k) && h('span', null, `✓✓${when(t.read)}`)),
            );
          }),
        ),
      ]
    );
  }

  /** Reacts to a message; the reaction already given is taken back. @param {Message} msg @param {string} e */
  async function react(msg, e) {
    const own = msg.reactions?.[m.me]?.emoji;
    if (e !== own) {
      used(e);
      reactionSound();
    }
    await app.engine.react(id, msg.message_id, e === own ? '' : e).catch((err) => app.toast(explain(err)));
  }

  /**
   * The last used reactions and a fifth button for any emoji.
   * @param {Message} msg @param {() => void} close
   */
  function reactRow(msg, close) {
    const own = msg.reactions?.[m.me]?.emoji;
    const shown = recent();
    if (own && !shown.includes(own)) shown[shown.length - 1] = own;
    return h(
      'div',
      { class: 'react-pick' },
      shown.map((e) => tile(e, e, () => (close(), react(msg, e)), { class: e === own ? 'on' : '' })),
      tile('More reactions', icon('plus'), () => (close(), allEmoji((e) => react(msg, e))), { class: 'muted' }),
    );
  }

  /**
   * Every emoji: a search by name, the recent ones, then each group, with
   * a bar to jump to a group. @param {(e: string) => void} choose
   */
  function allEmoji(choose) {
    const groups = EMOJI.map(([name, list]) => ({ name, items: list.split(';').map((x) => x.split(/ (.*)/s, 2)) }));
    sheet((close) => {
      /** @param {string[]} list */
      const grid = (list) => h('div', { class: 'emoji-grid' }, list.map((e) => h('button', { onclick: () => (close(), choose(e)) }, e)));
      const sections = groups.map((g) => h('section', null, h('h3', { class: 'section-title' }, g.name), grid(g.items.map(([e]) => e))));
      const all = h('div', null, h('h3', { class: 'section-title' }, 'Recent'), grid(recent()), sections);
      const found = h('div', { hidden: true });
      const scroll = h('div', { class: 'emoji-scroll' }, all, found);
      const search = h('input', {
        type: 'search',
        placeholder: 'Search',
        'aria-label': 'Search emoji',
        oninput: () => {
          const words = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
          all.hidden = words.length > 0;
          found.hidden = !words.length;
          if (!words.length) return;
          const hits = groups.flatMap((g) => g.items).filter(([, n]) => words.every((w) => n.includes(w)));
          found.replaceChildren(hits.length ? grid(hits.map(([e]) => e)) : h('p', { class: 'muted' }, 'No emoji found.'));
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
    }, { label: 'Emojis' });
  }

  /** Every emoji to react with, from the hovered message's quick actions. @param {Message} msg */
  function reactPicker(msg) {
    allEmoji((e) => react(msg, e));
  }

  /** The message menu, next to the message. @param {Message} msg @param {Conversation} c @param {Element} anchor its bubble */
  function menu(msg, c, anchor) {
    const mine = msg.sender === m.me;
    const live = !msg.deleted;
    const canSend = live && !blockedReason(c);
    const peer = c.group && !mine ? m.peer(msg.sender) : null;
    sheet((close) => {
      /**
       * @param {string} label @param {Parameters<typeof icon>[0]} name
       * @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts]
       */
      const item = (label, name, action, opts) => menuItem(app, close, label, name, action, opts);
      return [
        canSend && reactRow(msg, close),
        h(
          'div',
          { class: 'group' },
          canSend && item('Reply', 'reply', () => startReply(msg)),
          live && peer && !peer.pending && !peer.blocked && item('Reply privately', 'reply', () => replyPrivately(msg, peer.conversation)),
          live && item('Forward', 'forward', () => forward([msg], anchor)),
          live && msg.text && item('Copy', 'copy', () => copy(app, msg.text)),
          live && veilable(msg) &&
            (veiled().includes(msgKey(msg)) ? item(`Show ${veilable(msg)}`, 'eye', () => veil(msg, false)) : item(`Hide ${veilable(msg)}`, 'eyeOff', () => veil(msg, true))),
          live && msg.file && item('Save file', 'download', () => save(/** @type {FileRef} */ (msg.file))),
          live && msg.location && item('Open in OpenStreetMap', 'place', () => window.open(osmUrl(/** @type {Place} */ (msg.location)), '_blank', 'noopener')),
          canSend && mine && item('Edit', 'edit', () => startEdit(msg)),
          item('Info', 'info', () => details(msg, anchor)),
          item('Select', 'check', () => select(msgKey(msg))),
        ),
        h(
          'div',
          { class: 'group' },
          item('Delete for me', 'trash', () => m.deleteMessages(id, [msg]), { danger: true, confirm: 'Delete this message on this device?' }),
          canSend &&
            mine &&
            item('Delete for everyone', 'trash', () => app.engine.deleteForEveryone(id, msg.message_id), {
              danger: true,
              confirm: 'Delete this message for everyone?',
            }),
        ),
      ];
    }, { anchor, label: 'Message' });
  }

  /** Hides a picture behind frost on this device, or shows it. @param {Message} msg @param {boolean} on */
  function veil(msg, on) {
    const key = msgKey(msg);
    const keys = veiled().filter((k) => k !== key);
    if (on) keys.push(key);
    if (keys.length) localStorage.setItem(VEILED, JSON.stringify(keys));
    else localStorage.removeItem(VEILED);
    redraw(key);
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

  // Media loads only near the screen and unloads far from it: a chat of
  // pictures, videos, and GIFs all decoding at once freezes a phone.
  /** @type {WeakMap<Element, { near: () => void, far?: () => void }>} */
  const mediaActions = new WeakMap();
  /** @type {IntersectionObserver | null} */
  let mediaObserver = null;
  /**
   * Runs `near` when `el` comes within reach of the screen, and `far` when
   * it leaves it. @template {Element} E
   * @param {E} el @param {() => void} near @param {() => void} [far] @returns {E}
   */
  function watch(el, near, far) {
    mediaActions.set(el, { near, far });
    mediaObserver ??= new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.target.isConnected) mediaObserver?.unobserve(e.target);
          else if (e.isIntersecting) mediaActions.get(e.target)?.near();
          else mediaActions.get(e.target)?.far?.();
        }
      },
      { root: scroller, rootMargin: '1000px 0px' },
    );
    mediaObserver.observe(el);
    return el;
  }
  /** A picture showing `url` only near the screen. @param {HTMLImageElement} img @param {string} url */
  const lazyImg = (img, url) =>
    watch(
      img,
      () => img.getAttribute('src') !== url && img.setAttribute('src', url),
      () => img.setAttribute('src', BLANK),
    );
  /** A video loading `url` only near the screen, playing there if `play`. @param {HTMLVideoElement} v @param {string} url @param {boolean} play */
  const lazyVideo = (v, url, play) =>
    watch(
      v,
      () => {
        if (v.getAttribute('src') !== url) v.src = url;
        if (play) v.play().catch(() => {});
      },
      () => {
        if (!v.getAttribute('src')) return;
        v.pause();
        // Without a source, the browser frees its decoder and frames.
        v.removeAttribute('src');
        v.load();
      },
    );

  /**
   * Hidden media behind frost, its shape kept, with a mark.
   * Tapped, it shows again.
   * @param {number | undefined} width @param {number | undefined} height @param {string} what
   * @param {() => void} unhide
   * @param {import('../dom.js').Child} content a picture to blur, if any
   */
  function veiledBox(width, height, what, unhide, content) {
    const box = h(
      'div',
      {
        ...shape('media veiled', width, height),
        role: 'button',
        tabindex: '0',
        title: `Show ${what}`,
        'aria-label': `Show hidden ${what}`,
        onclick: (/** @type {Event} */ e) => (e.stopPropagation(), unhide()),
        onkeydown: (/** @type {KeyboardEvent} */ e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), e.stopPropagation(), unhide()),
      },
      content,
      h('span', { class: 'veil-mark' }, icon('eyeOff')),
    );
    // A div ignores width and height attributes: its shape comes from here.
    if (width && height) box.style.aspectRatio = `${width} / ${height}`;
    return box;
  }

  /**
   * A GIF in a bubble: a silent looping video once cached, else a box of
   * its size saying how fetching goes; fetched only near the screen.
   * @param {import('../store.js').Gif} gif @param {(() => void) | null} [unhide] set if hidden: shows it again
   */
  function gifView(gif, unhide = null) {
    // Hidden: its still behind frost, never the video.
    if (unhide) {
      const img = /** @type {HTMLImageElement} */ (h('img', { alt: '', width: gif.width, height: gif.height, draggable: false }));
      return veiledBox(gif.width, gif.height, 'GIF', unhide, watch(img, () => app.engine.gifThumb(gif).then((u) => (img.src = u)).catch(() => {})));
    }
    const url = app.engine.gifUrl(gif);
    const failed = !url && app.engine.gifFailed(gif);
    const size = shape('media gif', gif.width, gif.height);
    if (url) {
      // Muted, or iOS will not play it by itself.
      const v = /** @type {HTMLVideoElement} */ (h('video', { muted: true, loop: true, playsinline: true, disablepictureinpicture: true, preload: 'none', ...size }));
      v.muted = true;
      return lazyVideo(v, url, true);
    }
    const retry =
      failed && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (e.stopPropagation(), app.engine.loadGif(gif).catch(() => {})) }, 'Retry');
    const box = h('div', { class: size.class }, h('span', { class: 'media-note' }, failed ? 'GIF unavailable' : 'Loading GIF…', retry));
    // A div ignores width and height attributes: its shape comes from here.
    if (gif.width && gif.height) box.style.aspectRatio = `${gif.width} / ${gif.height}`;
    return failed ? box : watch(box, () => app.engine.loadGif(gif).catch(() => {}));
  }

  /**
   * A file in a bubble: pictures, videos, and sound inline once fetched,
   * other files as a row to save; a hidden picture behind frost.
   * @param {FileRef} file @param {(() => void) | null} unhide set if hidden: shows it again
   * @param {boolean} [theirs] from someone else: a voice message is transcribed
   */
  function fileView(file, unhide, theirs = false) {
    const url = app.engine.fileUrl(file);
    const error = url ? null : app.engine.fileError(file);
    const kind = fileKind(file);
    const load = () => app.engine.loadFile(file).catch(() => {});
    // Pictures and videos are read only near the screen; other files at once.
    const visual = kind === 'image' || kind === 'video';
    if (!url && !error && !visual) load();
    /** A placeholder that reads the file once near the screen. @param {Element} el */
    const pending = (el) => (!url && !error && visual ? watch(el, load) : el);
    const stop = (/** @type {Event} */ e) => e.stopPropagation();
    const size = shape('media', file.width, file.height);
    const known = !!(file.width && file.height);
    if (unhide && kind === 'image' && (url || file.thumb))
      return veiledBox(
        file.width,
        file.height,
        'picture',
        unhide,
        url
          ? lazyImg(/** @type {HTMLImageElement} */ (h('img', { src: BLANK, alt: '', width: file.width, height: file.height, draggable: false })), url)
          : pending(h('img', { src: photoUrl(/** @type {string} */ (file.thumb)), alt: '', width: file.width, height: file.height, draggable: false })),
      );
    // A hidden video is never loaded: its preview, if any, behind frost.
    if (unhide && kind === 'video')
      return veiledBox(
        file.width,
        file.height,
        'video',
        unhide,
        file.thumb && h('img', { src: photoUrl(file.thumb), alt: '', width: file.width, height: file.height, draggable: false }),
      );
    if (url && kind === 'image') {
      const img = /** @type {HTMLImageElement} */ (h('img', { src: BLANK, alt: '', ...size, onclick: (/** @type {Event} */ e) => (stop(e), viewer(url)) }));
      if (!known) {
        const fit = () => img.getAttribute('src') === url && (reshape(img, img.naturalWidth, img.naturalHeight), img.removeEventListener('load', fit));
        img.addEventListener('load', fit);
      }
      return lazyImg(img, url);
    }
    if (url && kind === 'video') {
      const v = /** @type {HTMLVideoElement} */ (h('video', { controls: true, playsinline: true, preload: 'metadata', ...size, onclick: stop }));
      if (!known) v.addEventListener('loadedmetadata', () => reshape(v, v.videoWidth, v.videoHeight), { once: true });
      return lazyVideo(v, url, false);
    }
    const retry = error && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (stop(e), app.engine.loadFile(file).catch(() => {})) }, 'Retry');
    if (kind === 'audio')
      return voicePlayer(
        file,
        url,
        () => app.engine.store.getFile(file.id),
        error ? [error, ' ', retry] : file.voice ? null : file.name,
        url && theirs && file.voice && sttConfig() ? transcriptView(app, file) : null,
      );
    // The name, and under it the size and how fetching goes: never empty.
    const amount = file.duration ? clock(file.duration) : bytes(file.size);
    const note = error ?? (url ? amount : `${amount} · Loading…`);
    if (!url && file.thumb && (kind === 'image' || kind === 'video'))
      return pending(
        h(
          'div',
          shape('media pending', file.width, file.height),
          h('img', { src: photoUrl(file.thumb), alt: '', width: file.width, height: file.height }),
          h('span', { class: 'media-note' }, error ?? 'Loading…', retry),
        ),
      );
    return pending(
      h(
        'div',
        { class: 'file-row' },
        h('span', { class: 'grow' }, `📄 ${file.name || 'File'}`, h('div', { class: 'small' }, note)),
        url && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (stop(e), save(file)) }, 'Save'),
        retry,
      ),
    );
  }

  /** @param {Message} msg @param {Conversation} c */
  function bubble(msg, c) {
    const key = msgKey(msg);
    if (msg.notice) {
      revs.set(key, version(msg));
      return h('div', { class: 'group-notice', 'data-key': key }, m.notice(msg).map((line) => h('div', null, line)));
    }
    const mine = msg.sender === m.me;
    const quoted = msg.reply_to && !msg.deleted ? m.replied(id, msg.reply_to) : null;
    const emoji = msg.deleted || msg.file || msg.location || msg.gif ? 0 : emojiOnly(msg.text);
    // Pictures and videos reach the bubble's edges; a picture without a
    // caption is the whole bubble, with the time over it.
    const kind = msg.deleted || !msg.file ? null : fileKind(msg.file);
    const kindClass =
      kind === 'image' || kind === 'video' || ((msg.location || msg.gif) && !msg.deleted)
        ? msg.text || msg.reply_to || kind === 'video' || msg.location
          ? ' has-media'
          : ' has-media media-only'
        : '';
    const reactions = m.reactions(msg);
    revs.set(key, version(msg));
    const canSend = !msg.deleted && !blockedReason(c);
    // A new sender's run of messages starts with more room above.
    const all = m.messages(id);
    const prev = all[all.indexOf(msg) - 1];
    const opensRun = !prev || prev.sender !== msg.sender;
    /** @param {string} label @param {'smile' | 'reply' | 'forward'} name @param {(anchor: Element) => void} run */
    const quick = (label, name, run) =>
      h('button', { class: 'icon small', 'aria-label': label, title: label, onclick: (/** @type {Event} */ e) => run(/** @type {Element} */ (e.currentTarget)) }, icon(name));
    const node = h(
      'div',
      { class: `msg ${mine ? 'mine' : 'theirs'}${opensRun ? ' first' : ''}${focus === key ? ' focus' : ''}${selected?.has(key) ? ' selected' : ''}`, 'data-key': key },
      h(
        'div',
        { class: 'msg-body' },
        h(
          'div',
          {
            // Only emojis: big, and without a bubble unless it quotes.
            class: (emoji && !msg.reply_to ? 'bubble bare' : 'bubble') + kindClass,
            // Reached with Tab too; Enter or Space opens its menu.
            tabindex: '0',
            onclick: (/** @type {Event} */ e) => {
              // Selecting message text is not a tap. On desktop the menu is
              // on right-click only (onHold), so a click can select text.
              if (getSelection()?.toString() || matchMedia('(pointer: fine)').matches) return;
              menu(msg, /** @type {Conversation} */ (m.conversation(id)), /** @type {Element} */ (e.currentTarget));
            },
            onkeydown: (/** @type {KeyboardEvent} */ e) => {
              if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
              e.preventDefault();
              if (selected) select(key);
              else menu(msg, /** @type {Conversation} */ (m.conversation(id)), /** @type {Element} */ (e.currentTarget));
            },
          },
          c.group && !mine && h('div', { class: `sender ${hue(msg.sender)}` }, m.name(msg.sender)),
          msg.forwarded && !msg.deleted && h('div', { class: 'forwarded' }, icon('forward'), 'Forwarded'),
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
          !msg.deleted && msg.file && fileView(msg.file, veiled().includes(key) ? () => veil(msg, false) : null, msg.sender !== m.me),
          !msg.deleted && msg.location && [mapView(msg.location), coords(msg.location)],
          !msg.deleted && msg.gif && gifView(msg.gif, veiled().includes(key) ? () => veil(msg, false) : null),
          !msg.deleted && msg.contact && cardView(app, msg.contact),
          msg.deleted
            ? h('div', { class: 'text deleted' }, 'Message deleted')
            : (msg.text || !(msg.file || msg.location || msg.gif || msg.contact)) && h('div', { class: emoji ? `text emoji e${emoji}` : 'text' }, emoji ? msg.text : linkify(msg.text)),
          h(
            'div',
            { class: 'meta' },
            stampEl(msg.created_at, msg.edited_at && !msg.deleted ? 'edited · ' : ''),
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
            reactions.map((r) => h('span', { class: r.from.includes(m.me) ? 'own' : '' }, r.emoji, r.from.length > 1 && h('small', {}, ` ${r.from.length}`))),
          ),
      ),
      !msg.deleted &&
        h(
          'div',
          { class: 'msg-actions' },
          canSend && quick('React', 'smile', () => reactPicker(msg)),
          canSend && quick('Reply', 'reply', () => startReply(msg)),
          quick('Forward', 'forward', (a) => forward([msg], a)),
        ),
    );
    const bubble = /** @type {HTMLElement} */ (node.querySelector('.bubble'));
    onHold(bubble, () => (selected ? select(key) : menu(msg, /** @type {Conversation} */ (m.conversation(id)), bubble)));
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
    mediaObserver?.disconnect();
    list.replaceChildren();
    for (const msg of all.slice(start)) append(msg, c);
    if (!all.length) list.append(h('p', { class: 'empty' }, 'No messages yet.'));
  }

  /**
   * Appends new messages, or renders again if earlier ones changed.
   * Returns the appended elements, or null after rendering again.
   * @param {Conversation} c @returns {Element[] | null}
   */
  function sync(c) {
    const tail = start < 0 ? [] : m.messages(id).slice(start);
    const same = start >= 0 && rendered.length > 0 && rendered.length <= tail.length && rendered.every((k, i) => k === msgKey(tail[i]));
    if (!same) {
      renderAll(c);
      return null;
    }
    for (const msg of tail.slice(0, rendered.length)) if (version(msg) !== revs.get(msgKey(msg))) redraw(msgKey(msg));
    const count = list.children.length;
    for (const msg of tail.slice(rendered.length)) append(msg, c);
    return [...list.children].slice(count);
  }

  /**
   * New messages at the bottom grow in from nothing while they fade in;
   * keeping the bottom in place (below) slides the feed up with them. Not
   * a transform: that would change what the feed can scroll.
   * @param {Element[]} added
   */
  function rise(added) {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    for (const el of added) {
      const full = /** @type {HTMLElement} */ (el).offsetHeight;
      el.animate([{ height: '0px', opacity: 0, overflow: 'hidden' }, { height: `${full}px`, opacity: 1, overflow: 'hidden' }], { duration: 220, easing: 'ease-out' });
    }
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
      goBack('#/');
      return;
    }
    const unread = m.conversations().reduce((n, x) => (x.id === id || m.isMuted(x.id) ? n : n + x.unread), 0);
    others.hidden = !unread;
    others.textContent = unread > 99 ? '99+' : String(unread);
    const who = JSON.stringify([c.title, c.photo]);
    if (who !== shown) {
      shown = who;
      title.replaceChildren(avatar(c.title, c.peer?.profile ?? c.id, c.photo), h('span', { class: 'names' }, h('span', { class: 'name' }, c.title), typingLine));
    }
    const typing = m.typing(id);
    typingLine.textContent = typing || (c.peer?.gone ? 'Deleted account' : c.peer && sharesPresence(m.state) ? lastSeen(c.meta.presence) : '');
    typingLine.classList.toggle('accent', !!typing || typingLine.textContent === 'online');
    const reason = blockedReason(c);
    fill(
      banner,
      c.group?.status === 'pending' && c.group.listed && [
        h('span', null, `${m.name(c.group.owner)} added you to this group.`),
        actionButton(app, 'Join', () => app.engine.joinGroup(id), { class: 'button small primary' }),
        actionButton(app, 'Decline', () => app.engine.leaveGroup(id), { class: 'button small' }),
      ],
      !(c.group?.status === 'pending' && c.group.listed) && reason,
    );
    banner.hidden = !banner.childNodes.length;
    composer.hidden = !!reason || !!selected;
    selectBar.hidden = !selected;
    list.classList.toggle('selecting', !!selected);
    if (selected) {
      const msgs = picked();
      selectCount.textContent = `${msgs.length} selected`;
      forwardSelected.hidden = !msgs.some((x) => !x.deleted);
      copySelected.hidden = !msgs.some((x) => !x.deleted && x.text);
    }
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
    const added = sync(c);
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
      queueMicrotask(() => (focus ? scrollTo(focus) : toBottom()));
    } else if (atBottom) {
      toBottom();
      if (added) rise(added);
    } else scroller.scrollTop = before;
    first = false;
    if (document.visibilityState === 'visible') m.markRead(id);
  }

  const el = h(
    'div',
    { class: 'screen' },
    header('', { back: m.isArchived(id) ? '#/archived' : '#/', onTitle: () => app.go(`#/info/${id}`) }),
    banner,
    scroller,
    composer,
    selectBar,
  );
  el.querySelector('.title')?.append(title);
  // The other chats' unread messages, on the back arrow (muted ones aside).
  const others = h('span', { class: 'badge', hidden: true });
  el.querySelector('.bar a[aria-label=Back]')?.append(others);
  // Files dropped anywhere on the chat go to the tray; never opened by the
  // browser in qxp's place.
  el.addEventListener('dragover', (e) => {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = composer.hidden ? 'none' : 'copy';
  });
  el.addEventListener('drop', (e) => {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    if (!composer.hidden) stage([...e.dataTransfer.files]);
  });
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
      // Leaving the chat drops a recording and frees the microphone, and
      // its pictures, videos, and GIFs leave memory.
      stopRecording?.(false);
      closePanel();
      releaseWake();
      mediaObserver?.disconnect();
      app.engine.releaseMedia();
      clearTimeout(draftTimer);
      unstage();
      const draft = editing ? draftBefore : input.value;
      if (draft !== (m.meta(id).draft ?? '')) m.setMeta(id, { draft });
    },
  };
}

/** @param {App} app @param {string} id @returns {Screen} */
export function info(app, id) {
  const m = app.model;
  const body = h('main', { class: 'scroll pad flow' });
  const el = h('div', { class: 'screen' }, header(m.conversation(id)?.group ? 'Group info' : 'Contact info', { back: `#/chat/${id}` }), body);
  const groupPicker = h('input', { type: 'file', accept: 'image/*', hidden: true });
  groupPicker.addEventListener('change', async () => {
    const file = groupPicker.files?.[0];
    groupPicker.value = '';
    if (!file) return;
    try {
      await app.engine.setGroupAvatar(id, await shrink(file));
      app.toast('Photo updated. The members get it.');
    } catch (e) {
      app.toast(explain(e));
    }
  });

  function update() {
    const c = m.conversation(id);
    if (!c) {
      goBack('#/');
      return;
    }
    const switches = section(
      null,
      switchRow('Pin', m.isPinned(id), (on) => m.setPinned(id, on)),
      // On asks for how long, as the chat list's menu does.
      switchRow('Mute', m.isMuted(id), (on) => {
        if (!on) return m.setMuted(id, false);
        muteBox().checked = false;
        muteMenu(app, c, muteBox());
      }),
      switchRow('Archive', m.isArchived(id), (on) => m.setArchived(id, on)),
    );
    const muteBox = () => /** @type {HTMLInputElement} */ (switches.querySelectorAll('input')[1]);
    const exports = section(
      null,
      actionRow(app, 'Export chat', () => exportHistory(app, [id], false)),
      actionRow(app, 'Export and remove from this device', () => exportHistory(app, [id], true), { danger: true }),
    );
    const a = chatActions(app, c);
    const clear = actionRow(app, 'Clear chat on this device', ...a.clear);
    if (c.peer) {
      const p = c.peer;
      fill(
        body,
        h(
          'div',
          { class: 'profile' },
          avatar(c.title, p.profile, p.avatar),
          h('h2', null, c.title),
          p.bio && h('p', { class: 'muted' }, p.bio),
          sharesPresence(m.state) && c.meta.presence && h('p', { class: 'muted small' }, lastSeen(c.meta.presence)),
        ),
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
        !p.pending &&
          !p.blocked &&
          p.relay &&
          p.mailbox &&
          section(
            null,
            h(
              'button',
              {
                class: 'row action',
                onclick: (/** @type {Event} */ e) =>
                  shareContact(app, { profile: p.profile, origin: /** @type {string} */ (p.relay), mailbox: /** @type {string} */ (p.mailbox), name: p.name ?? undefined }, /** @type {Element} */ (e.currentTarget)),
              },
              'Share contact',
            ),
          ),
        section(
          null,
          p.blocked ? actionRow(app, 'Unblock', ...a.unblock) : actionRow(app, 'Block', ...a.block),
          actionRow(app, 'Remove contact', ...a.remove),
          clear,
        ),
      );
    } else if (c.group) {
      const g = c.group;
      const owner = g.owner === m.me;
      fill(
        body,
        h(
          'div',
          { class: 'profile' },
          avatar(c.title, g.id, g.avatar),
          // Only the owner sets the group's picture (§5.3).
          owner &&
            h(
              'div',
              { class: 'photo-actions' },
              h('button', { class: 'text-button', onclick: () => groupPicker.click() }, g.avatar ? 'Change photo' : 'Add photo'),
              g.avatar && actionButton(app, 'Remove', () => app.engine.setGroupAvatar(g.id, null), { class: 'text-button danger' }),
              groupPicker,
            ),
          h('h2', null, c.title),
          h('p', { class: 'muted' }, `Owner: ${m.name(g.owner)}`),
        ),
        h(
          'section',
          { class: 'section flow' },
          h('div', { class: 'section-head' }, h('h3', { class: 'section-title' }, `${g.members.length} members`), owner && linkButton(`#/members/${id}`, 'Edit', 'text-button')),
          h(
            'div',
            { class: 'group' },
            g.members.map((k) => {
              // A member who is not a contact yet can be asked (§3.4).
              const p = m.peer(k);
              const known = p && !p.removed;
              const add =
                k === m.me || p?.blocked || (known && !p.pending)
                  ? null
                  : known
                    ? h('span', { class: 'muted small' }, 'Asked')
                    : actionButton(app, 'Add', async () => {
                        await app.engine.requestMember(k);
                        app.toast(`Asked ${m.name(k)} to add you.`);
                      }, { class: 'button small' });
              return h('div', { class: 'row' }, avatar(m.name(k), k, m.photo(k)), h('span', { class: 'grow' }, m.name(k)), add);
            }),
          ),
        ),
        switches,
        exports,
        section(
          null,
          !owner &&
            (g.status === 'joined'
              ? actionRow(app, 'Leave group', ...a.leave)
              : g.listed && actionRow(app, 'Join group', () => app.engine.joinGroup(id))),
          clear,
        ),
      );
    }
  }
  update();
  return { el, update };
}
