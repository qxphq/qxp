// A conversation, and its info screen. The composer is in composer.js.
//
// Contents, top to bottom:
// - Media pieces, outside any chat: `shape`/`reshape` (layout before
//   loading), `wave` and `voicePlayer` (voice messages), `transcriptView`,
//   `cardView`/`shareContact` (contacts).
// - `chat`: selection (`select`, `deleteSelected`), forwarding, message
//   details and receipts (`details`, `ticks`), reactions, the message menu
//   (`menu`), media in a message (`watch`, `gifView`, `fileView`, `gallery`),
//   the message rows (`bubble`, `rowEl`), and rendering and scrolling
//   (`renderAll`, `append`, `older`, `sync`, `update`).
// - `info`: the contact's or group's info screen.

import { h, fill, icon, loopVideo } from '../dom.js';
import { msgKey, rows } from '../model.js';
import { fileKind, summary } from '../store.js';
import { sttConfig, transcribe } from '../stt.js';
import { clock } from '../recorder.js';
import { viewer } from '../viewer.js';
import { renderMarkdown } from '../md-dom.js';
import { composer } from './composer.js';
import { ACCENTS, actionButton, allEmoji, avatarFrom, bigAvatar, debugLog, coords, mapView, osmUrl, recent, used, blockedReason, logAudio, actionRow, avatar, chatActions, copy, field, seen as lastSeen, sharesPresence, menuItem, muteMenu, onHold, day, emojiOnly, explain, exportHistory, header, hue, linkButton, photoUrl, goBack, reactionSound, size, section, sentSound, sheet, stampEl, switchRow, tile } from '../ui.js';
import { locale, t } from '../i18n.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../store.js').Message} Message */
/** @typedef {import('../model.js').Conversation} Conversation */
/** @typedef {import('../store.js').FileRef} FileRef */
/** @typedef {import('../engine.js').FileInfo} FileInfo */
/** @typedef {import('../ui.js').Place} Place */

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

/**
 * Keeps a landscape picture's shape while it shows BLANK: the blank's own
 * 1:1 would win over `width` and `height` (portrait ones are square anyway).
 * @param {HTMLImageElement} img @param {number} [w] @param {number} [hgt]
 */
function keepShape(img, w, hgt) {
  if (w && hgt && hgt <= w) img.style.aspectRatio = `${w} / ${hgt}`;
  return img;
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
  b.setAttribute('aria-label', t('chat.playbackSpeed', { n }));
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
  const button = h('button', { class: 'play', 'aria-label': t('chat.play'), disabled: !url }, icon('play'));
  const time = h('span', null, clock(file.duration ?? 0));
  // Shown only once the sound has started, like other chat apps.
  const rate = h('button', { class: 'speed idle', disabled: !url });
  label(rate, speed());
  /** @type {number[]} */
  let peaks = Array(BARS).fill(0.15);
  const failed = h('span', { class: 'muted small', hidden: true }, t('chat.cannotPlayHere'));
  /** The file, saved to open it elsewhere: added beside the note on failure. */
  const saveButton = () =>
    h(
      'button',
      {
        class: 'text-button voice-save',
        onclick: async (/** @type {Event} */ e) => {
          stop(e);
          const blob = await read().catch(() => undefined);
          if (blob) h('a', { href: URL.createObjectURL(blob), download: file.name || (file.voice ? 'voice message' : 'file') }).click();
        },
      },
      t('common.save'),
    );
  /** @type {HTMLElement | null} */
  let rowEl = null;
  /** The sound cannot play here: say so, offer the file, drop the controls. */
  const cannotPlay = (/** @type {string} */ why) => {
    logAudio(why);
    failed.hidden = false;
    button.disabled = true;
    if (rowEl && !rowEl.querySelector('.voice-save')) rowEl.append(saveButton());
  };
  let audio = url ? players.get(file.id) : undefined;
  if (url && !audio) {
    audio = new Audio(url);
    audio.preload = 'metadata';
    audio.preservesPitch = true;
    audio.addEventListener('error', () => cannotPlay(`voice message failed to play: ${audio?.error?.code} ${file.type}`));
    players.set(file.id, audio);
  } else if (url && audio && audio.getAttribute('src') !== url) {
    audio.src = url;
    audio.load();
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

  let shown = false;
  function show() {
    if (!audio) return;
    const playing = !audio.paused && !audio.ended;
    // Only swap the icon on a change: a redraw while a click is in flight
    // detaches its target, and Chromium then never fires the click.
    if (playing !== shown) {
      shown = playing;
      button.replaceChildren(icon(playing ? 'pause' : 'play'));
      button.setAttribute('aria-label', t(playing ? 'chat.pause' : 'chat.play'));
    }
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
          navigator.mediaSession.metadata = new MediaMetadata({ title: file.voice ? t('chat.voiceMessage') : file.name, artist: 'qxp', artwork: [{ src: 'icons/icon-180.png', sizes: '180x180', type: 'image/png' }] });
        a.play()
          // iOS can play silently until a seek: nudge past the current time.
          // Seeking to the same value is a no-op in WebKit, so add a tick.
          .then(() => (a.currentTime += 0.001))
          .catch((/** @type {unknown} */ e) => cannotPlay(`voice play refused: ${e instanceof Error ? e.name : e} ${file.type}`));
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
    if (file.size <= 1_000_000) {
      wave(file.id, read).then((p) => {
        peaks = p;
        draw();
      });
    }
  }
  queueMicrotask(audio ? show : draw);
  rowEl = h('div', { class: 'voice-row' }, time, note, failed, transcript?.[0]);
  const player = h('div', { class: 'voice' }, button, h('div', { class: 'grow' }, canvas, rowEl), rate);
  return transcript ? h('div', null, player, transcript[1]) : player;
}

/**
 * A reaction's tilt in degrees, -12 to 12 and never near 0, the same on
 * every device: slapped on like a sticker.
 * @param {string} key the message ID and the emoji
 */
function tilt(key) {
  let n = 0;
  for (const c of key) n = (n * 31 + (c.codePointAt(0) ?? 0)) >>> 0;
  const deg = 4 + (n % 9);
  return n & 512 ? deg : -deg;
}

/** Transcripts shown open, by blob ID, kept across redraws. */
const opened = new Set();

/**
 * A voice message's transcript as a label that opens it under the player.
 * @param {App} app @param {FileRef} file
 * @returns {[HTMLElement, HTMLElement]} the label and the text
 */
function transcriptView(app, file) {
  const text = h('p', { class: 'transcript', hidden: !opened.has(file.id) });
  const label = h('button', { class: 'text-button', disabled: true }, t('chat.transcribing'));
  const toggle = () => {
    const open = !opened.delete(file.id);
    if (open) opened.add(file.id);
    text.hidden = !open;
    label.textContent = open ? t('chat.hideText') : t('chat.showText');
  };
  const start = () =>
    app.engine
      .transcript(file, async (data) => {
        const c = sttConfig();
        if (!c) throw new Error('Transcription is not set up.');
        return transcribe(c, data, file.type);
      })
      .then(
        (txt) => {
          text.textContent = txt || t('chat.noSpeech');
          label.disabled = false;
          label.textContent = opened.has(file.id) ? t('chat.hideText') : t('chat.showText');
          label.onclick = (e) => (e.stopPropagation(), toggle());
        },
        (e) => {
          label.disabled = false;
          label.textContent = t('chat.failedRetry');
          label.title = explain(e);
          label.onclick = (ev) => {
            ev.stopPropagation();
            label.disabled = true;
            label.textContent = t('chat.transcribing');
            label.onclick = null;
            start();
          };
        },
      );
  start();
  return [label, text];
}

/**
 * A contact card in a message (§5.4): who it is, and adding them with a
 * contact request (§3.4), or a way to their chat if they are a contact.
 * @param {App} app @param {import('../store.js').Card} card
 */
function cardView(app, card) {
  const m = app.model;
  const p = m.peer(card.profile);
  const name = p?.name || card.name || t('chat.someone');
  const known = p && !p.removed;
  const action =
    card.profile === m.me || p?.blocked
      ? null
      : known && p.can_send
        ? linkButton(`#/chat/${p.conversation}`, t('chat.message'), 'button small')
        : actionButton(
            app,
            known ? t('chat.askAgain') : t('chat.addContact'),
            async () => {
              await app.engine.sendRequest(card);
              app.toast(t('chat.askedToAdd', { name }));
            },
            { class: 'button small primary' },
          );
  return h(
    'div',
    // Its buttons are not a tap on the message.
    { class: 'contact-card', onclick: (/** @type {Event} */ e) => e.target instanceof Element && e.target.closest('button, a') && e.stopPropagation() },
    avatar(name, card.profile, m.photo(card.profile)),
    h('div', { class: 'grow' }, h('div', { class: 'name' }, name), h('div', { class: 'small' }, known && !p.can_send ? t('chat.waitingAccept') : t('chat.contact'))),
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
    h('h3', { class: 'section-title' }, t('chat.shareWith', { name })),
    targets.length
      ? h(
          'div',
          { class: 'group' },
          targets.map((x) =>
            menuItemRow(x, async () => {
              close();
              sentSound();
              await app.engine.sendContact(x.id, card);
              app.toast(t('chat.sharedWith', { name, to: x.title }));
            }),
          ),
        )
      : h('p', { class: 'muted' }, t('chat.noChatToShare')),
  ], { anchor });
}

/** A chat to pick in a sheet. @param {Conversation} c @param {() => unknown} pick */
function menuItemRow(c, pick) {
  return h('button', { class: 'row action', onclick: pick }, avatar(c.title, c.peer?.profile ?? c.id, c.photo), c.title);
}

/** Messages rendered at first, and added per scroll to the top. */
const PAGE = 100;
/** Most rows kept in the DOM: a few pages. Older ones above the viewport drop. */
const MAX_ROWS = 3 * PAGE;

/** Pictures hidden on this device, by message key. */
const VEILED = 'qxp.hidden-pictures';
const veiled = () => {
  /** @type {string[]} */
  let keys = [];
  try {
    keys = JSON.parse(localStorage.getItem(VEILED) ?? '[]');
  } catch (e) {
    debugLog(`hidden pictures list unreadable: ${e}`);
  }
  return keys;
};
/** What of a message can be hidden on this device: 'picture', 'video', 'GIF', or ''. @param {Message} msg */
const veilable = (msg) => (msg.gif ? 'GIF' : msg.file && fileKind(msg.file) === 'image' ? 'picture' : msg.file && fileKind(msg.file) === 'video' ? 'video' : '');
/** The shown name of what a message can hide. @param {Message} msg */
const veilName = (msg) => {
  const what = veilable(msg);
  return what === 'picture' ? t('chat.picture') : what === 'video' ? t('chat.video') : what;
};






/** Date and time, to the second. @param {number} ms */
const full = (ms) => new Date(ms).toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'medium' });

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
  let first = true;
  /** Index in `m.messages(id)` of the first rendered message, or -1. */
  let start = -1;
  /** Keys of the rendered rows, in order. @type {string[]} */
  let rendered = [];
  /** Each rendered row's message count and day, for dropping it above the viewport. @type {Map<string, { n: number, day: string }>} */
  const rowInfo = new Map();
  /** The pictures hidden on this device as last laid out. */
  let hiddenShown = '';
  /**
   * Each rendered message's `rev`, and for a contact card whether that
   * person is a contact yet, to redraw its row when either changes.
   * @type {Map<string, string>}
   */
  const revs = new Map();
  /** @param {Message} msg */
  const version = (msg) => {
    const p = msg.contact && m.peer(msg.contact.profile);
    // The user's own bubble color here is in it: a change redraws the rows.
    const color = msg.sender === m.me ? m.color(id) ?? '' : '';
    return `${msg.rev ?? 0}${p ? `:${p.can_send}:${p.blocked}:${p.removed}` : ''}:${color}`;
  };
  /** The chat's rows now, split at the pictures hidden on this device. @param {Message[]} all */
  const allRows = (all) => {
    const hidden = new Set(veiled());
    return rows(all, (msg) => hidden.has(msgKey(msg)));
  };
  /**
   * The rows holding the messages from `from` to `to`, whole: a page never
   * cuts a gallery in two.
   * @param {Message[]} all @param {number} from @param {number} [to]
   */
  function rowSlice(all, from, to = all.length) {
    /** @type {import('../model.js').Row[]} */
    const out = [];
    let at = 0;
    for (const r of allRows(all)) {
      if (at >= to) break;
      if (at + r.msgs.length > from) out.push(r);
      at += r.msgs.length;
    }
    return out;
  }
  /**
   * The last `PAGE` rows before message index `to`, whole: a page never
   * cuts a gallery in two.
   * @param {Message[]} all @param {number} to @returns {{ start: number, rows: import('../model.js').Row[] }}
   */
  function pageBefore(all, to) {
    /** @type {import('../model.js').Row[]} */
    const page = [];
    let at = 0;
    for (const r of allRows(all)) {
      if (at >= to) break;
      page.push(r);
      at += r.msgs.length;
      if (page.length > PAGE) page.shift();
    }
    return { start: at - page.reduce((n, r) => n + r.msgs.length, 0), rows: page };
  }
  /** The index of the first message of the row holding `all[i]`. @param {Message[]} all @param {number} i */
  function rowStart(all, i) {
    let at = 0;
    for (const r of allRows(all)) {
      if (at + r.msgs.length > i) return at;
      at += r.msgs.length;
    }
    return i;
  }
  /** The key of the row showing the message with `key`. @param {string} key */
  const rowKey = (key) => allRows(m.messages(id)).find((r) => r.msgs.some((msg) => msgKey(msg) === key))?.key ?? key;
  /** @type {string | null} */
  let lastDay = null;

  // The header shows who the chat is with: their photo (or initial) and name.
  const title = h('span', { class: 'who' });
  const typingLine = h('span', { class: 'status' });
  let shown = '';
  const banner = h('div', { class: 'banner' });
  const list = h('div', { class: 'messages', role: 'log', 'aria-live': 'polite' });
  // Someone typing: a bubble of pulsing dots under the last message.
  const typingBubble = h('div', { class: 'typing-msg', hidden: true, 'aria-live': 'polite' });
  const scroller = h('main', { class: 'scroll chat' }, h('div', { class: 'thread' }, list, typingBubble));
  // Resets what the resize observer keeps below too: the composer can
  // change height in the same frame, after a send say, and restore it.
  const toBottom = () => {
    below = 0;
    scroller.scrollTop = scroller.scrollHeight;
  };
  const compose = composer(app, id);
  // A tap on the chat puts the keyboard back.
  scroller.addEventListener('click', () => compose.closePanel());
  // Select mode: taps pick messages to forward, copy, or delete together.
  /** The picked messages' keys; null outside select mode. @type {Set<string> | null} */
  let selected = null;
  const selectCount = h('span', { class: 'grow' });
  const selectButton = (/** @type {string} */ label, /** @type {Parameters<typeof icon>[0]} */ name, /** @type {(anchor: Element) => void} */ run) =>
    h('button', { class: 'icon', 'aria-label': label, title: label, onclick: (/** @type {Event} */ e) => run(/** @type {Element} */ (e.currentTarget)) }, icon(name));
  const forwardSelected = selectButton(t('chat.forward'), 'forward', (a) => forward(picked().filter((x) => !x.deleted), a));
  const copySelected = selectButton(t('common.copy'), 'copy', () => {
    copy(app, picked().filter((x) => !x.deleted && x.text).map((x) => x.text).join('\n\n'));
    endSelect();
  });
  const selectBar = h(
    'footer',
    { class: 'composer', hidden: true },
    h('div', { class: 'compose-row select-row' }, selectButton(t('common.cancel'), 'close', () => endSelect()), selectCount, copySelected, forwardSelected, selectButton(t('common.delete'), 'trash', (a) => deleteSelected(a))),
  );
  /** The picked messages, oldest first. */
  const picked = () => allRows(m.messages(id)).filter((r) => selected?.has(r.key)).flatMap((r) => r.msgs);
  /** Picks a message or unpicks it; the first pick starts select mode, the last unpick ends it. @param {string} key */
  function select(key) {
    selected ??= new Set();
    if (!selected.delete(key)) selected.add(key);
    list.querySelector(`[data-key="${CSS.escape(key)}"]`)?.classList.toggle('selected', selected.has(key));
    if (!selected.size) selected = null;
    if (selected) compose.closePanel();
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
    const one = msgs.length === 1;
    const everyone = !blockedReason(c) && msgs.every((x) => x.sender === m.me && !x.deleted);
    sheet((close) => [
      h(
        'div',
        { class: 'group' },
        menuItem(app, close, t('chat.deleteForMe'), 'trash', () => (endSelect(), m.deleteMessages(id, msgs)), { danger: true, confirm: t(one ? 'chat.deleteOnDeviceOne' : 'chat.deleteOnDeviceMany', { n: msgs.length }) }),
        everyone &&
          menuItem(app, close, t('chat.deleteForEveryone'), 'trash', async () => {
            endSelect();
            for (const x of msgs) await app.engine.deleteForEveryone(id, x.message_id);
          }, { danger: true, confirm: t(one ? 'chat.deleteForEveryoneOne' : 'chat.deleteForEveryoneMany', { n: msgs.length }) }),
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
  // When the feed itself gets shorter or taller (the keyboard opens, the
  // composer grows a line, the window resizes), what is at its bottom
  // stays in place instead of what is at its top. At the bottom, it stays
  // there while its content grows, such as a picture or video loading.
  let below = 0;
  let height = 0;
  /** The content's height as the observer last saw it. */
  let seen = 0;
  /** Own rows growing in (rise) now: the feed stays at the bottom meanwhile. */
  let rising = 0;
  const keep = new ResizeObserver(() => {
    if (rising) scroller.scrollTop = scroller.scrollHeight;
    else if (scroller.clientHeight !== height || below < 2) scroller.scrollTop = scroller.scrollHeight - scroller.clientHeight - below;
    height = scroller.clientHeight;
    seen = scroller.scrollHeight;
  });
  keep.observe(scroller);
  keep.observe(list);
  scroller.addEventListener('scroll', () => {
    // Measured against the content the observer has handled: a scroll event
    // can see content that grew before the observer has kept the bottom.
    // While a new row grows in from nothing the content shrinks and grows
    // again: the scroll it causes says nothing of where the reader is.
    if (!rising && scroller.clientHeight === height) below = seen - scroller.scrollTop - scroller.clientHeight;
    if (scroller.scrollTop <= 40 && start > 0) {
      const fromBottom = scroller.scrollHeight - scroller.scrollTop;
      older(/** @type {Conversation} */ (m.conversation(id)));
      scroller.scrollTop = scroller.scrollHeight - fromBottom;
    }
    prune();
  });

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
      h('h3', { class: 'section-title' }, t('chat.forwardTo')),
      targets.length
        ? h(
            'div',
            { class: 'group' },
            targets.map((x) =>
              h('button', { class: 'row action', onclick: () => (close(), confirmForward(msgs, x)) }, avatar(x.title, x.peer?.profile ?? x.id, x.photo), x.title),
            ),
          )
        : h('p', { class: 'muted' }, t('chat.noChatToForward')),
    ], { anchor });
  }

  /** Asks before passing messages on to `to`, oldest first. @param {Message[]} msgs @param {Conversation} to */
  function confirmForward(msgs, to) {
    sheet((close) => [
      h('h3', { class: 'section-title' }, t('chat.forwardToTitle', { to: to.title })),
      h('p', { class: 'forward-preview' }, msgs.length === 1 ? summary(msgs[0]) : t('chat.messageCount', { n: msgs.length })),
      h(
        'div',
        { class: 'row' },
        h('button', { class: 'button grow', onclick: close }, t('common.cancel')),
        actionButton(
          app,
          t('chat.forward'),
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
            app.toast(t('chat.forwardedTo', { to: to.title }));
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
      h('h3', { class: 'section-title' }, t('chat.message')),
      h(
        'div',
        { class: 'group' },
        infoRow(t('chat.from'), m.name(msg.sender)),
        infoRow(t('chat.sent'), full(msg.created_at)),
        infoRow(t('chat.received'), full(msg.received_at)),
        msg.edited_at && !msg.deleted && infoRow(t('chat.edited'), full(msg.edited_at)),
        msg.deleted && infoRow(t('chat.status'), t('chat.deleted')),
      ),
      msg.sender === m.me && !msg.deleted && receiptRows(msg),
      reactions.length > 0 && [
        h('h3', { class: 'section-title' }, t('chat.reactions')),
        h('div', { class: 'group' }, reactions.map(([who, r]) => infoRow(m.name(who), r.emoji))),
      ],
    ], { anchor });
  }

  /** ✓ delivered (to anyone), ✓✓ read (by everyone); empty but as wide before. @param {Message} msg */
  function ticks(msg) {
    const r = m.receipts(msg);
    const read = r.readers.length > 0 && r.read.length === r.readers.length;
    const got = read || r.delivered.length > 0;
    return h('span', { class: read ? 'ticks read' : 'ticks', title: read ? t('chat.read') : got && t('chat.delivered') }, read ? '✓✓' : got ? '✓' : '');
  }

  /** Who has read, and who only has, an own message. @param {Message} msg */
  function receiptRows(msg) {
    const r = m.receipts(msg);
    const got = r.readers.filter((k) => r.delivered.includes(k));
    /** @param {number | undefined} at */
    const when = (at) => (at ? ` ${full(at)}` : '');
    return (
      got.length > 0 && [
        h('h3', { class: 'section-title' }, t('chat.deliveredAndRead')),
        h(
          'div',
          { class: 'group' },
          got.map((k) => {
            const times = m.receiptTimes(msg, k);
            return infoRow(
              m.name(k),
              h('span', { class: 'receipt-times' }, h('span', null, `✓${when(times.delivered)}`), r.read.includes(k) && h('span', null, `✓✓${when(times.read)}`)),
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
      tile(t('chat.moreReactions'), icon('plus'), () => (close(), allEmoji((e) => react(msg, e))), { class: 'muted' }),
    );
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
          canSend && item(t('chat.reply'), 'reply', () => compose.startReply(msg)),
          live && peer && peer.can_send && !peer.blocked && item(t('chat.replyPrivately'), 'reply', () => replyPrivately(msg, peer.conversation)),
          live && item(t('chat.forward'), 'forward', () => forward([msg], anchor)),
          live && msg.text && item(t('common.copy'), 'copy', () => copy(app, msg.text)),
          live && veilable(msg) &&
            (veiled().includes(msgKey(msg)) ? item(t('chat.showWhat', { what: veilName(msg) }), 'eye', () => veil(msg, false)) : item(t('chat.hideWhat', { what: veilName(msg) }), 'eyeOff', () => veil(msg, true))),
          live && msg.file && item(t('chat.saveFile'), 'download', () => save(/** @type {FileRef} */ (msg.file))),
          live && msg.location && item(t('chat.openInOsm'), 'place', () => window.open(osmUrl(/** @type {Place} */ (msg.location)), '_blank', 'noopener')),
          canSend && mine && item(t('chat.edit'), 'edit', () => compose.startEdit(msg)),
          item(t('chat.info'), 'info', () => details(msg, anchor)),
          item(t('chat.select'), 'check', () => select(rowKey(msgKey(msg)))),
        ),
        h(
          'div',
          { class: 'group' },
          item(t('chat.deleteForMe'), 'trash', () => m.deleteMessages(id, [msg]), { danger: true, confirm: t('chat.deleteOnDeviceOne') }),
          canSend &&
            mine &&
            item(t('chat.deleteForEveryone'), 'trash', () => app.engine.deleteForEveryone(id, msg.message_id), {
              danger: true,
              confirm: t('chat.deleteForEveryoneOne'),
            }),
        ),
      ];
    }, { anchor, label: t('chat.message') });
  }

  /** Hides a picture behind frost on this device, or shows it. @param {Message} msg @param {boolean} on */
  function veil(msg, on) {
    const key = msgKey(msg);
    const keys = veiled().filter((k) => k !== key);
    if (on) keys.push(key);
    if (keys.length) localStorage.setItem(VEILED, JSON.stringify(keys));
    else localStorage.removeItem(VEILED);
    update();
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
        title: t('chat.showWhat', { what }),
        'aria-label': t('chat.showHidden', { what }),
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
    const attrs = shape('media gif', gif.width, gif.height);
    if (url) {
      // Muted, or iOS will not play it by itself.
      const v = /** @type {HTMLVideoElement} */ (h('video', { muted: true, playsinline: true, disablepictureinpicture: true, preload: 'none', ...attrs, 'data-gif': gif.id }));
      v.muted = true;
      return lazyVideo(loopVideo(v), url, true);
    }
    const retry =
      failed && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (e.stopPropagation(), app.engine.loadGif(gif).catch(() => {})) }, t('common.retry'));
    const box = h('div', { class: attrs.class }, h('span', { class: 'media-note' }, failed ? t('chat.gifUnavailable') : t('chat.loadingGif'), retry));
    // A div ignores width and height attributes: its shape comes from here.
    if (gif.width && gif.height) box.style.aspectRatio = `${gif.width} / ${gif.height}`;
    return failed ? box : watch(box, () => app.engine.loadGif(gif).catch(() => {}));
  }

  /**
   * A picture's element: its own shape, loaded near the screen, and a tap
   * on it runs `open` (the viewer).
   * @param {FileRef} file @param {string} url @param {string} cls @param {((e: Event) => void) | null} open
   */
  function picture(file, url, cls, open) {
    const img = keepShape(
      /** @type {HTMLImageElement} */ (h('img', { src: BLANK, alt: '', ...shape(cls, file.width, file.height), 'data-file': file.id, draggable: false, onclick: open })),
      file.width,
      file.height,
    );
    if (!(file.width && file.height)) {
      const fit = () => img.getAttribute('src') === url && (reshape(img, img.naturalWidth, img.naturalHeight), img.removeEventListener('load', fit));
      img.addEventListener('load', fit);
    }
    return lazyImg(img, url);
  }

  /**
   * A file in a bubble: pictures, videos, and sound inline once fetched,
   * other files as a row to save; a hidden picture behind frost.
   * @param {FileRef} file @param {(() => void) | null} unhide set if hidden: shows it again
   */
  function fileView(file, unhide) {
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
    const media = shape('media', file.width, file.height);
    const known = !!(file.width && file.height);
    if (unhide && kind === 'image' && (url || file.thumb))
      return veiledBox(
        file.width,
        file.height,
        t('chat.picture'),
        unhide,
        url
          ? lazyImg(keepShape(/** @type {HTMLImageElement} */ (h('img', { src: BLANK, alt: '', width: file.width, height: file.height, draggable: false })), file.width, file.height), url)
          : pending(h('img', { src: photoUrl(/** @type {string} */ (file.thumb)), alt: '', width: file.width, height: file.height, draggable: false })),
      );
    // A hidden video is never loaded: its preview, if any, behind frost.
    if (unhide && kind === 'video')
      return veiledBox(
        file.width,
        file.height,
        t('chat.video'),
        unhide,
        file.thumb && h('img', { src: photoUrl(file.thumb), alt: '', width: file.width, height: file.height, draggable: false }),
      );
    if (url && kind === 'image') return picture(file, url, 'media', (/** @type {Event} */ e) => (stop(e), viewer([{ url, save: () => save(file) }])));
    if (url && kind === 'video') {
      const v = /** @type {HTMLVideoElement} */ (h('video', { controls: true, playsinline: true, preload: 'metadata', ...media, 'data-file': file.id, onclick: stop }));
      if (!known) v.addEventListener('loadedmetadata', () => reshape(v, v.videoWidth, v.videoHeight), { once: true });
      return lazyVideo(v, url, false);
    }
    const retry = error && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (stop(e), app.engine.loadFile(file).catch(() => {})) }, t('common.retry'));
    if (kind === 'audio')
      return voicePlayer(
        file,
        url,
        () => app.engine.fileData(file),
        error ? [error, ' ', retry] : file.voice ? null : file.name,
        url && file.voice && sttConfig() ? transcriptView(app, file) : null,
      );
    // The name, and under it the size and how fetching goes: never empty.
    const amount = file.duration ? clock(file.duration) : size(file.size);
    const note = error ?? (url ? amount : t('chat.amountLoading', { amount }));
    if (!url && file.thumb && (kind === 'image' || kind === 'video'))
      return pending(
        h(
          'div',
          shape('media pending', file.width, file.height),
          h('img', { src: photoUrl(file.thumb), alt: '', width: file.width, height: file.height }),
          h('span', { class: 'media-note' }, error ?? t('chat.loading'), retry),
        ),
      );
    return pending(
      h(
        'div',
        { class: 'file-row' },
        h('span', { class: 'grow' }, `📄 ${file.name || t('chat.file')}`, h('div', { class: 'small' }, note)),
        url && h('button', { class: 'text-button', onclick: (/** @type {Event} */ e) => (stop(e), save(file)) }, t('common.save')),
        retry,
      ),
    );
  }

  /**
   * A row's wrapper: whose side it is on, whether it opens a run, focus,
   * and selection.
   * @param {Message} first @param {Conversation} c @param {import('../dom.js').Child[]} children
   */
  function rowNode(first, c, children) {
    const key = msgKey(first);
    const all = m.messages(id);
    const prev = all[all.indexOf(first) - 1];
    const mine = first.sender === m.me;
    // The user's own bubble color in this chat (§5.2 `colors`), picked on
    // the contact's profile; the chat screen carries it as its accent
    // (see update). A bare bubble (emoji only) has no fill, so it is not
    // `colored`: itself a test hook, with no CSS rule.
    const emoji = first.deleted || first.file || first.location || first.gif ? 0 : emojiOnly(first.text);
    const bare = emoji && !first.reply_to;
    const colored = mine && !bare && !!m.color(id);
    // A new sender's run of messages starts with more room above.
    const opensRun = !prev || prev.sender !== first.sender;
    const el = h(
      'div',
      { class: `msg ${mine ? 'mine' : 'theirs'}${colored ? ' colored' : ''}${opensRun ? ' first' : ''}${focus === key ? ' focus' : ''}${selected?.has(key) ? ' selected' : ''}`, 'data-key': key },
      children,
    );
    return el;
  }

  /**
   * The buttons beside a message: react, reply, forward.
   * @param {Message} msg @param {Conversation} c
   */
  function actions(msg, c) {
    if (msg.deleted) return null;
    const canSend = !blockedReason(c);
    /** @param {string} label @param {'smile' | 'reply' | 'forward'} name @param {(anchor: Element) => void} run */
    const quick = (label, name, run) =>
      h('button', { class: 'icon small', 'aria-label': label, title: label, onclick: (/** @type {Event} */ e) => run(/** @type {Element} */ (e.currentTarget)) }, icon(name));
    return h(
      'div',
      { class: 'msg-actions' },
      canSend && quick(t('chat.react'), 'smile', () => reactPicker(msg)),
      canSend && quick(t('chat.reply'), 'reply', () => compose.startReply(msg)),
      quick(t('chat.forward'), 'forward', (a) => forward([msg], a)),
    );
  }

  /**
   * Pictures sent one after another: one bubble of tiles. A tap opens the
   * first in the viewer; a hold on a tile gives that picture's menu.
   * @param {Message[]} msgs @param {Conversation} c
   */
  function gallery(msgs, c) {
    const first = msgs[0];
    const key = msgKey(first);
    const mine = first.sender === m.me;
    for (const msg of msgs) revs.set(msgKey(msg), version(msg));
    const files = msgs.map((msg) => /** @type {FileRef} */ (msg.file));
    // Any tile opens the gallery: every picture of the row, read or not
    // yet (the viewer reads the ones still missing).
    const open = () =>
      viewer(files.map((f) => ({ url: app.engine.fileUrl(f), load: () => app.engine.loadFile(f).catch(() => null), save: () => save(f) })));
    /** @param {Message} msg */
    const tile = (msg) => {
      const file = /** @type {FileRef} */ (msg.file);
      const url = app.engine.fileUrl(file);
      const box = h(
        'div',
        {
          class: 'shot',
          role: 'button',
          tabindex: '0',
          'aria-label': t('chat.pictureLabel'),
          onclick: open,
          onkeydown: (/** @type {KeyboardEvent} */ e) => {
            if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
            e.preventDefault();
            if (selected) select(key);
            else open();
          },
        },
        url ? picture(file, url, '', null) : h('img', { src: file.thumb ? photoUrl(file.thumb) : BLANK, alt: '', draggable: false }),
      );
      if (!url) watch(box, () => app.engine.loadFile(file).catch(() => {}));
      onHold(box, () => (selected ? select(key) : menu(msg, c, box)));
      return box;
    };
    return rowNode(first, c, [
      h(
        'div',
        { class: 'msg-body' },
        h(
          'div',
          { class: `bubble has-media media-only gallery g${Math.min(msgs.length, 5)}` },
          c.group && !mine && h('div', { class: `sender ${hue(first.sender)}` }, m.name(first.sender)),
          h('div', { class: 'shots' }, msgs.map(tile)),
          // `when` has no CSS rule: the browser test selects it (test hook).
          h('div', { class: 'meta' }, h('span', { class: 'when' }, stampEl(first.created_at), mine && ticks(first))),
        ),
      ),
      actions(first, c),
    ]);
  }

  /**
   * One rendered row: a message, or the gallery of pictures sent together.
   * @param {import('../model.js').Row} r @param {Conversation} c
   */
  const rowEl = (r, c) => (r.msgs.length === 1 ? bubble(r.msgs[0], c) : gallery(r.msgs, c));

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
    const bubble = /** @type {HTMLElement} */ (
      h(
        'div',
        {
          // Only emojis: big, and without a bubble unless it quotes.
          class: (emoji && !msg.reply_to ? 'bubble bare' : 'bubble') + kindClass,
          // Reached with Tab too; Enter or Space opens its menu.
          tabindex: '0',
          onkeydown: (/** @type {KeyboardEvent} */ e) => {
            if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
            e.preventDefault();
            if (selected) select(key);
            else menu(msg, /** @type {Conversation} */ (m.conversation(id)), /** @type {Element} */ (e.currentTarget));
          },
        },
        c.group && !mine && h('div', { class: `sender ${hue(msg.sender)}` }, m.name(msg.sender)),
        msg.forwarded && !msg.deleted && h('div', { class: 'forwarded' }, icon('forward'), t('chat.forwarded')),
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
            quoted ? [h('b', null, m.name(quoted.sender)), h('span', { class: 'quoted' }, summary(quoted))] : t('chat.earlierMessage'),
          ),
        !msg.deleted && msg.file && fileView(msg.file, veiled().includes(key) ? () => veil(msg, false) : null),
        !msg.deleted && msg.location && [mapView(msg.location), coords(msg.location)],
        !msg.deleted && msg.gif && gifView(msg.gif, veiled().includes(key) ? () => veil(msg, false) : null),
        !msg.deleted && msg.contact && cardView(app, msg.contact),
        msg.deleted
          ? h('div', { class: 'text deleted' }, t('chat.messageDeleted'))
          : (msg.text || !(msg.file || msg.location || msg.gif || msg.contact)) && h('div', { class: emoji ? `text emoji e${emoji}` : 'text md' }, emoji ? msg.text : renderMarkdown(msg.text)),
        h(
          'div',
          { class: 'meta' },
          // As wide as the reactions over this row: the time goes up a
          // line only when the two would meet (style.css .room).
          reactions.length > 0 && h('span', { class: 'room', 'aria-hidden': 'true' }, reactions.map((r) => h('span', null, r.emoji, r.from.length > 1 && h('small', {}, ` ${r.from.length}`)))),
          // `when` has no CSS rule: the browser test selects it (test hook).
          h('span', { class: 'when' }, stampEl(msg.created_at, msg.edited_at && !msg.deleted ? `${t('chat.editedPrefix')} ` : ''), mine && !msg.deleted && ticks(msg)),
        ),
      )
    );
    const node = rowNode(msg, c, [
      h(
        'div',
        { class: 'msg-body' },
        bubble,
        reactions.length > 0 &&
          h(
            'button',
            {
              class: 'reactions',
              'aria-label': t('chat.reactions'),
              onclick: (/** @type {Event} */ e) => details(msg, /** @type {Element} */ (e.currentTarget)),
            },
            reactions.map((r) => {
              const e = h('span', { class: r.from.includes(m.me) ? 'own' : '', 'data-emoji': r.emoji, 'data-count': r.from.length }, r.emoji, r.from.length > 1 && h('small', {}, ` ${r.from.length}`));
              e.style.setProperty('--tilt', `${tilt(msg.message_id + r.emoji)}deg`);
              return e;
            }),
          ),
      ),
      actions(msg, c),
    ]);
    onHold(bubble, () => (selected ? select(key) : menu(msg, /** @type {Conversation} */ (m.conversation(id)), bubble)));
    return node;
  }

  /** Re-renders one row in place. @param {string} key */
  function redraw(key, r = allRows(m.messages(id)).find((x) => x.key === key)) {
    const c = m.conversation(id);
    const old = list.querySelector(`[data-key="${CSS.escape(key)}"]`);
    if (!c || !old || !r) return;
    const fresh = rowEl(r, c);
    // A reaction new here, or given by one more, grows in (style.css .pop).
    const before = new Map([...old.querySelectorAll('.reactions [data-emoji]')].map((e) => [/** @type {HTMLElement} */ (e).dataset.emoji, Number(/** @type {HTMLElement} */ (e).dataset.count)]));
    for (const e of /** @type {NodeListOf<HTMLElement>} */ (fresh.querySelectorAll('.reactions [data-emoji]')))
      if (Number(e.dataset.count) > (before.get(e.dataset.emoji) ?? 0)) e.classList.add('pop');
    // The same picture, video, or GIF already shown is kept, so it neither
    // goes blank nor restarts; a newly read one replaces its placeholder
    // once it can be shown.
    /** @type {Map<string, string>} */
    const urls = new Map();
    for (const msg of r.msgs) {
      const url = msg.file ? app.engine.fileUrl(msg.file) : msg.gif ? app.engine.gifUrl(msg.gif) : null;
      const fid = msg.file?.id ?? msg.gif?.id;
      if (url && fid) urls.set(fid, url);
    }
    const was = new Map([...old.querySelectorAll('[data-file], [data-gif]')].map((e) => [/** @type {HTMLElement} */ (e).dataset.file ?? /** @type {HTMLElement} */ (e).dataset.gif, e]));
    /** @type {Promise<unknown>[]} */
    const loading = [];
    for (const now of /** @type {NodeListOf<HTMLImageElement | HTMLVideoElement>} */ (fresh.querySelectorAll('[data-file], [data-gif]'))) {
      const fid = /** @type {HTMLElement} */ (now).dataset.file ?? /** @type {HTMLElement} */ (now).dataset.gif;
      const had = fid ? was.get(fid) : undefined;
      if (had?.tagName === now.tagName) now.replaceWith(had);
      else if (fid && urls.has(fid)) loading.push(showable(now, /** @type {string} */ (urls.get(fid))));
    }
    if (!loading.length) return old.replaceWith(fresh);
    Promise.all(loading).then(() => {
      if (!old.isConnected) return;
      old.replaceWith(fresh);
      // Watched while detached, the observer dropped them: watched again,
      // now in the document, their near runs (a GIF's play, a far unload).
      for (const el of fresh.querySelectorAll('[data-file], [data-gif]')) mediaObserver?.observe(el);
    });
  }

  /**
   * Gives a picture or video its source, resolving once it can be shown
   * (or after a second, or on failure: then shown as it is).
   * @param {HTMLImageElement | HTMLVideoElement} el @param {string} url @returns {Promise<unknown>}
   */
  function showable(el, url) {
    el.src = url;
    if (el instanceof HTMLImageElement) return el.decode().catch(() => {});
    // A GIF plays from its near, once in the document: WebKit ignores play()
    // on a detached video. No wait for its first frame either: with preload
    // none, a detached one never comes.
    if (el.dataset.gif !== undefined) return Promise.resolve();
    return new Promise((done) => {
      el.addEventListener('loadeddata', done, { once: true });
      el.addEventListener('error', done, { once: true });
      setTimeout(done, 1000);
    });
  }

  /** Appends one row, with a day divider when the day changes. @param {import('../model.js').Row} r @param {Conversation} c */
  function append(r, c) {
    const d = day(r.msgs[0].created_at);
    if (d !== lastDay) list.append(h('div', { class: 'day' }, d));
    lastDay = d;
    list.append(rowEl(r, c));
    rendered.push(r.key);
    rowInfo.set(r.key, { n: r.msgs.length, day: d });
  }

  /** Renders the rows from `start` on, from scratch. @param {Conversation} c */
  function renderAll(c) {
    const all = m.messages(id);
    const latest = pageBefore(all, all.length).start;
    start = start < 0 ? latest : Math.min(start, latest);
    rendered = [];
    rowInfo.clear();
    revs.clear();
    lastDay = null;
    mediaObserver?.disconnect();
    list.replaceChildren();
    for (const r of rowSlice(all, start)) append(r, c);
    if (!all.length) list.append(h('p', { class: 'empty' }, t('chat.noMessages')));
  }

  /**
   * Renders the rows before `start` above the rendered ones, leaving
   * those as they are. @param {Conversation} c
   */
  function older(c) {
    const page = pageBefore(m.messages(id), start);
    /** @type {Element[]} */
    const els = [];
    /** @type {string | null} */
    let last = null;
    for (const r of page.rows) {
      const d = day(r.msgs[0].created_at);
      if (d !== last) els.push(h('div', { class: 'day' }, d));
      last = d;
      els.push(rowEl(r, c));
      rowInfo.set(r.key, { n: r.msgs.length, day: d });
    }
    // The divider above the rendered ones goes if the page ends on its day.
    const top = list.firstElementChild;
    if (top?.classList.contains('day') && top.textContent === last) top.remove();
    list.prepend(...els);
    rendered = [...page.rows.map((r) => r.key), ...rendered];
    start = page.start;
  }

  /**
   * Drops rows far above the viewport once more than a few pages are
   * rendered, keeping the scroll position on what is in view.
   */
  function prune() {
    if (rendered.length <= MAX_ROWS) return;
    const view = scroller.getBoundingClientRect().top;
    const before = scroller.scrollHeight;
    let dropped = 0;
    let msgs = 0;
    /** @type {string | null} */
    let lastDayDropped = null;
    while (rendered.length - dropped > MAX_ROWS) {
      const first = list.firstElementChild;
      const rowNow = /** @type {HTMLElement | null} */ (first?.classList.contains('day') ? first.nextElementSibling : first);
      if (!rowNow || rowNow.dataset.key !== rendered[dropped]) break;
      // Leave a little above the viewport: a page just scrolled into is not lost.
      if (rowNow.getBoundingClientRect().bottom >= view - 200) break;
      const info = rowInfo.get(rendered[dropped]);
      if (first?.classList.contains('day')) first.remove();
      rowNow.remove();
      lastDayDropped = info?.day ?? lastDayDropped;
      msgs += info?.n ?? 0;
      dropped++;
    }
    if (!dropped) return;
    for (let i = 0; i < dropped; i++) rowInfo.delete(rendered[i]);
    rendered.splice(0, dropped);
    start += msgs;
    const next = rowInfo.get(rendered[0]);
    if (next && next.day === lastDayDropped && !list.firstElementChild?.classList.contains('day'))
      list.prepend(h('div', { class: 'day' }, next.day));
    scroller.scrollTop -= before - scroller.scrollHeight;
  }

  /** Whether the latest sync appended a message of this profile's. */
  let sent = false;
  /**
   * Appends new messages, or renders again if earlier ones changed.
   * Returns the appended elements, or null after rendering again.
   * @param {Conversation} c @returns {Element[] | null}
   */
  function sync(c) {
    sent = false;
    const tail = start < 0 ? [] : rowSlice(m.messages(id), start);
    const same = start >= 0 && rendered.length > 0 && rendered.length <= tail.length && rendered.every((k, i) => k === tail[i].key);
    if (!same) {
      renderAll(c);
      return null;
    }
    for (const r of tail.slice(0, rendered.length)) {
      // A picture sent within a minute of the last joins its gallery: the
      // row is drawn again, and one's own brings the feed down to it.
      if (r.msgs.some((msg) => !revs.has(msgKey(msg)))) sent ||= r.msgs.some((msg) => msg.sender === m.me && !msg.notice && !revs.has(msgKey(msg)));
      if (r.msgs.some((msg) => version(msg) !== revs.get(msgKey(msg)))) redraw(r.key);
    }
    const count = list.children.length;
    for (const r of tail.slice(rendered.length)) {
      sent ||= r.msgs.some((msg) => msg.sender === m.me && !msg.notice);
      append(r, c);
    }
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
      rising++;
      const anim = el.animate([{ height: '0px', opacity: 0, overflow: 'hidden' }, { height: `${full}px`, opacity: 1, overflow: 'hidden' }], { duration: 220, easing: 'ease-out' });
      const done = () => {
        if (rising > 0) rising--;
        if (!rising) {
          below = 0;
          scroller.scrollTop = scroller.scrollHeight;
        }
      };
      anim.onfinish = done;
      anim.oncancel = done;
    }
  }

  /** Shows the typing bubble while someone types. @param {Conversation} c */
  function showTyping(c) {
    const who = m.typers(id);
    const label = m.typing(id);
    if (typingBubble.dataset.label === label) return;
    typingBubble.dataset.label = label;
    typingBubble.hidden = !who.length;
    fill(
      typingBubble,
      who.length > 0 &&
        h(
          'div',
          { class: 'msg-body' },
          h(
            'div',
            { class: 'bubble', 'aria-label': label },
            c.group && h('div', { class: `sender ${hue(who[0])}` }, who.map((k) => m.name(k)).join(', ')),
            h('span', { class: 'dots', 'aria-hidden': 'true' }, h('span'), h('span'), h('span')),
          ),
        ),
    );
  }

  /** Scrolls to the row showing the message with `key`. @param {string} key */
  function scrollTo(key) {
    const el = list.querySelector(`[data-key="${CSS.escape(rowKey(key))}"]`);
    el?.scrollIntoView({ block: 'center' });
    el?.classList.add('focus');
    setTimeout(() => el?.classList.remove('focus'), 1500);
  }

  /** @param {{ keys: string[], conversations: string[] } | null} [arg] */
  function update(arg = null) {
    const changed = arg && Array.isArray(arg.keys) ? arg : null;
    const c = m.conversation(id);
    if (!c) {
      goBack('#/');
      return;
    }
    // Messages are read from the store when the chat is opened.
    if (!m.isLoaded(id)) return;
    const unread = m.conversations().reduce((n, x) => (x.id === id || m.isMuted(x.id) ? n : n + x.unread), 0);
    others.hidden = !unread;
    others.textContent = unread > 99 ? '99+' : String(unread);
    // The chat's own color (§5.2 `colors`, picked on its info screen) is
    // the screen's accent: the send button, the field's ring, the online
    // line, the user's own bubbles. None means the app's accent.
    const name = m.color(id) ?? null;
    const accent = name && Object.hasOwn(ACCENTS, name) ? /** @type {Record<string, readonly string[]>} */ (ACCENTS)[name] : null;
    if (accent) {
      el.style.setProperty('--accent', accent[0]);
      el.style.setProperty('--on-accent', accent[1]);
      el.style.setProperty('--accent-text', matchMedia('(prefers-color-scheme: dark)').matches ? accent[3] : accent[2]);
    } else {
      for (const p of ['--accent', '--on-accent', '--accent-text']) el.style.removeProperty(p);
    }
    const who = JSON.stringify([c.title, c.photo]);
    if (who !== shown) {
      shown = who;
      title.replaceChildren(avatar(c.title, c.peer?.profile ?? c.id, c.photo), h('span', { class: 'names' }, h('span', { class: 'name' }, c.title), typingLine));
    }
    typingLine.textContent = c.peer?.gone ? t('chat.deletedAccount') : c.peer && sharesPresence(m.state) ? lastSeen(c.meta.presence) : '';
    typingLine.classList.toggle('accent', typingLine.textContent === t('ui.seen.online'));
    const pending = c.group?.status === 'pending' && c.group.listed ? c.group : null;
    const reason = blockedReason(c);
    fill(
      banner,
      pending && [
        h('span', null, t('chat.addedToGroup', { name: m.name(pending.owner) })),
        actionButton(app, t('chat.join'), () => app.engine.joinGroup(id), { class: 'button small primary' }),
        actionButton(app, t('chat.decline'), () => app.engine.leaveGroup(id), { class: 'button small' }),
      ],
      !pending && reason,
      !pending && !reason && app.engine.down && h('span', null, t('chat.notConnected')),
    );
    banner.hidden = !banner.childNodes.length;
    compose.el.hidden = !!reason || !!selected;
    selectBar.hidden = !selected;
    list.classList.toggle('selecting', !!selected);
    if (selected) {
      const msgs = picked();
      selectCount.textContent = t('chat.selectedCount', { n: msgs.length });
      forwardSelected.hidden = !msgs.some((x) => !x.deleted);
      copySelected.hidden = !msgs.some((x) => !x.deleted && x.text);
    }

    // Another chat changed: only the count in the header above moved.
    if (changed && !changed.conversations.includes(id)) return;
    if (changed && !changed.keys.length) {
      const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
      showTyping(c);
      // A meta change (a read mark, a draft) after a send: the feed stays
      // at the bottom it was at, not where a growing row left the counter.
      if (atBottom) toBottom();
      first = false;
      if (document.visibilityState === 'visible') m.markRead(id);
      return;
    }
    const keys = changed ? changed.keys.map((k) => k.replace('/', '.')) : null;
    // Every changed message is already rendered, and the rows on the page
    // are still the rows of the model: redraw only their rows. A change
    // that re-groups rows (a gallery split or joined) lays them out again.
    if (keys && keys.every((k) => revs.has(k))) {
      const listRows = allRows(m.messages(id));
      const tail = listRows.slice(listRows.length - rendered.length);
      if (rendered.length && tail.length === rendered.length && tail.every((r, i) => r.key === rendered[i])) {
        const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
        for (const k of keys) {
          const r = listRows.find((x) => x.msgs.some((msg) => msgKey(msg) === k));
          if (r) redraw(r.key, r);
        }
        // A reaction or an edit on the last rows must not leave them under
        // the composer when the reader was at the bottom.
        if (atBottom) toBottom();
        showTyping(c);
        first = false;
        if (document.visibilityState === 'visible') m.markRead(id);
        return;
      }
    }
    // A picture hidden or shown on this device changes what groups with
    // what: the list is laid out again.
    const hidden = veiled().join(' ');
    if (hidden !== hiddenShown) {
      hiddenShown = hidden;
      rendered = [];
    }
    const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
    const before = scroller.scrollTop;
    const added = sync(c);
    showTyping(c);
    if (first) {
      if (focus) {
        const all = m.messages(id);
        const i = all.findIndex((x) => msgKey(x) === focus);
        if (i >= 0 && i < start) {
          start = rowStart(all, i);
          renderAll(c);
        }
      }
      // The first render happens before the screen is on the page, where
      // nothing can scroll yet: place it once it is shown (main.js).
      queueMicrotask(() => (focus ? scrollTo(focus) : toBottom()));
    } else if (atBottom || sent) {
      // A message of one's own, of any kind, brings the feed to it.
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
    compose.el,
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
    e.dataTransfer.dropEffect = compose.el.hidden ? 'none' : 'copy';
  });
  el.addEventListener('drop', (e) => {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    if (!compose.el.hidden) compose.stage([...e.dataTransfer.files]);
  });
  let disposed = false;
  function begin() {
    update();
    queueMicrotask(() => {
      // On desktop, typing goes straight to the composer. Not on touch, where
      // focus would pop up the keyboard.
      if (!compose.el.hidden && matchMedia('(pointer: fine)').matches) compose.input.focus({ preventScroll: true });
    });
  }
  if (m.isLoaded(id)) begin();
  else
    m.ensure(id).then(
      () => {
        if (!disposed && m.conversation(id)) begin();
      },
      (e) => app.toast(explain(e)),
    );
  return {
    el,
    update,
    dispose: () => {
      disposed = true;
      // Leaving the chat: its pictures, videos, and GIFs leave memory.
      compose.dispose();
      mediaObserver?.disconnect();
      players.clear();
      waves.clear();
      app.engine.releaseMedia();
    },
  };
}

/**
 * The user's own bubble color in this chat (§5.2 `colors`): a swatch per
 * accent, and the default.
 * @param {App} app @param {import('../model.js').Model} m @param {string} conversation
 */
function colorSection(app, m, conversation) {
  const current = m.color(conversation) ?? null;
  const swatch = (/** @type {string | null} */ name) => {
    const label = name ? t(/** @type {import('../i18n.js').Key} */ (`settings.accent.${name}`)) : t('chat.default');
    const b = actionButton(app, '', () => m.setColor(conversation, name), { class: name === current ? 'swatch on' : 'swatch' });
    b.style.background = name ? /** @type {Record<string, readonly string[]>} */ (ACCENTS)[name][0] : 'var(--fill)';
    b.title = label;
    b.setAttribute('aria-label', label);
    b.setAttribute('aria-pressed', String(name === current));
    return b;
  };
  return section(
    t('chat.bubbleColor'),
    h('div', { class: 'swatches', role: 'group', 'aria-label': t('chat.bubbleColor') }, swatch(null), Object.keys(ACCENTS).map(swatch)),
  );
}

/** @param {App} app @param {string} id @returns {Screen} */
export function info(app, id) {
  const m = app.model;
  const body = h('main', { class: 'scroll pad flow' });
  const el = h('div', { class: 'screen' }, header(m.conversation(id)?.group ? t('chat.groupInfo') : t('chat.contactInfo'), { back: `#/chat/${id}` }), body);
  const groupPicker = h('input', { type: 'file', accept: 'image/*', hidden: true });
  groupPicker.addEventListener('change', async () => {
    const file = groupPicker.files?.[0];
    groupPicker.value = '';
    if (!file) return;
    try {
      const photo = await avatarFrom(file);
      if (!photo) return;
      await app.engine.setGroupAvatar(id, photo);
      app.toast(t('chat.photoUpdated'));
    } catch (e) {
      app.toast(explain(e));
    }
  });

  const inner = (/** @type {HTMLElement} */ s) => /** @type {HTMLElement} */ (s.querySelector('.group'));

  const profileEl = h('div', { class: 'profile' });
  const noticeEl = h('p', { class: 'notice', hidden: true }, t('chat.waitingInvite'));
  // The switches stay put while the chat changes, so a control under a Tab
  // key or a screen reader is not replaced.
  const switchesEl = section(
    null,
    switchRow(t('chat.pin'), false, (on) => m.setPinned(id, on)),
    // On asks for how long, as the chat list's menu does.
    switchRow(t('chat.mute'), false, (on) => {
      if (!on) return m.setMuted(id, false);
      const cur = m.conversation(id);
      if (!cur) return;
      const box = /** @type {HTMLInputElement} */ (switchesEl.querySelectorAll('input')[1]);
      box.checked = false;
      muteMenu(app, cur, box);
    }),
    switchRow(t('chat.archive'), false, (on) => m.setArchived(id, on)),
  );
  const switchBoxes = /** @type {HTMLInputElement[]} */ ([...switchesEl.querySelectorAll('input')]);
  const colorSwatches = h('div', { class: 'swatches', role: 'group', 'aria-label': t('chat.bubbleColor') });
  const colorEl = section(t('chat.bubbleColor'), colorSwatches);
  /** @type {Map<string, HTMLButtonElement>} */
  const swatchButtons = new Map();
  /** @param {string | null} current */
  function drawColor(current) {
    if (!swatchButtons.size) {
      for (const name of [null, ...Object.keys(ACCENTS)]) {
        const label = name ? t(/** @type {import('../i18n.js').Key} */ (`settings.accent.${name}`)) : t('chat.default');
        const b = actionButton(app, '', () => m.setColor(id, name), { class: 'swatch' });
        b.style.background = name ? /** @type {Record<string, readonly string[]>} */ (ACCENTS)[name][0] : 'var(--fill)';
        b.title = label;
        b.setAttribute('aria-label', label);
        swatchButtons.set(name ?? '', b);
        colorSwatches.append(b);
      }
    }
    for (const [name, b] of swatchButtons) {
      const on = name === (current ?? '');
      b.className = on ? 'swatch on' : 'swatch';
      b.setAttribute('aria-pressed', String(on));
    }
  }
  const exportsEl = section(null, actionRow(app, t('chat.exportChat'), () => exportHistory(app, [id])));
  const keyEl = section(t('chat.profileKey'));
  const mailboxEl = section(t('chat.mailbox'));
  const shareButton = h(
    'button',
    {
      class: 'row action',
      onclick: (/** @type {Event} */ e) => {
        const p = m.conversation(id)?.peer;
        if (!p) return;
        const { relay: origin, mailbox } = p;
        if (!origin || !mailbox) return;
        shareContact(app, { profile: p.profile, origin, mailbox, name: p.name ?? undefined }, /** @type {Element} */ (e.currentTarget));
      },
    },
    t('chat.shareContact'),
  );
  const shareEl = section(null, shareButton);
  const actionsEl = section(null);
  const memberTitle = h('h3', { class: 'section-title' });
  const memberEdit = linkButton(`#/members/${id}`, t('chat.edit'), 'text-button');
  const memberList = h('div', { class: 'group' });
  const membersEl = h('section', { class: 'section flow' }, h('div', { class: 'section-head' }, memberTitle, memberEdit), memberList);
  // The owner renames the group (§5.3). The field is filled when the group's
  // title changes, so a rename from another device replaces what is typed.
  const nameInput = h('input', { type: 'text', value: '', maxlength: 64 });

  let built = '';
  let lastProfile = '';
  let lastMembers = '';
  let lastKey = '';
  let lastMailbox = '';
  let lastActions = '';
  /** @type {string | null | undefined} */
  let lastColor;
  function update() {
    const c = m.conversation(id);
    if (!c) {
      goBack('#/');
      return;
    }
    const g = c.group;
    const p = c.peer;
    const type = g ? 'group' : p ? 'contact' : '';
    if (!type) return;
    if (type !== built) {
      built = type;
      lastProfile = lastMembers = lastKey = lastMailbox = lastActions = '';
      lastColor = undefined;
      fill(body, type === 'contact' ? [profileEl, noticeEl, switchesEl, colorEl, exportsEl, keyEl, mailboxEl, shareEl, actionsEl] : [profileEl, membersEl, switchesEl, exportsEl, actionsEl]);
    }
    switchBoxes[0].checked = m.isPinned(id);
    switchBoxes[1].checked = m.isMuted(id);
    switchBoxes[2].checked = m.isArchived(id);
    if (p) {
      const profileKey = JSON.stringify([c.title, p.profile, p.bio, p.avatar, sharesPresence(m.state) ? c.meta.presence : null]);
      if (profileKey !== lastProfile) {
        lastProfile = profileKey;
        fill(
          profileEl,
          bigAvatar(avatar(c.title, p.profile, p.avatar), p.avatar),
          h('h2', null, c.title),
          p.bio && h('p', { class: 'muted' }, p.bio),
          sharesPresence(m.state) && c.meta.presence && h('p', { class: 'muted small' }, lastSeen(c.meta.presence)),
        );
      }
      noticeEl.hidden = p.can_send;
      const current = m.color(id) ?? null;
      if (current !== lastColor) {
        lastColor = current;
        drawColor(current);
      }
      if (lastKey !== p.profile) {
        lastKey = p.profile;
        fill(
          inner(keyEl),
          h('div', { class: 'row' }, h('code', { class: 'grow key' }, p.profile), h('button', { class: 'text-button', onclick: () => copy(app, p.profile) }, t('common.copy'))),
        );
      }
      const mailboxKey = JSON.stringify([p.mailbox, p.relay]);
      if (mailboxKey !== lastMailbox) {
        lastMailbox = mailboxKey;
        fill(
          inner(mailboxEl),
          p.mailbox &&
            h(
              'div',
              { class: 'row' },
              h('div', { class: 'grow' }, h('code', { class: 'key' }, p.mailbox), h('div', { class: 'muted small' }, p.relay)),
              h('button', { class: 'text-button', onclick: () => copy(app, p.mailbox ?? '') }, t('common.copy')),
            ),
        );
      }
      mailboxEl.hidden = !p.mailbox;
      shareEl.hidden = !(p.can_send && !p.blocked && p.relay && p.mailbox);
      const actionsKey = JSON.stringify([p.blocked, c.title]);
      if (actionsKey !== lastActions) {
        lastActions = actionsKey;
        const a = chatActions(app, c);
        fill(
          inner(actionsEl),
          p.blocked ? actionRow(app, t('chat.unblock'), ...a.unblock) : actionRow(app, t('chat.block'), ...a.block),
          actionRow(app, t('chat.removeContact'), ...a.remove),
          actionRow(app, t('chat.clearChat'), ...a.clear),
        );
      }
    } else if (g) {
      const owner = g.owner === m.me;
      const profileKey = JSON.stringify([c.title, c.photo, g.id, g.owner, owner, g.avatar?.id ?? null, m.name(g.owner)]);
      if (profileKey !== lastProfile) {
        lastProfile = profileKey;
        nameInput.value = g.name ?? '';
        fill(
          profileEl,
          bigAvatar(avatar(c.title, g.id, c.photo), c.photo),
          // Only the owner sets the group's picture (§5.3).
          owner &&
            h(
              'div',
              { class: 'photo-actions' },
              h('button', { class: 'text-button', onclick: () => groupPicker.click() }, g.avatar ? t('chat.changePhoto') : t('chat.addPhoto')),
              g.avatar && actionButton(app, t('chat.remove'), () => app.engine.setGroupAvatar(g.id, null), { class: 'text-button danger' }),
              groupPicker,
            ),
          h('h2', null, c.title),
          // Only the owner renames the group (§5.3).
          owner &&
            h(
              'div',
              { class: 'row' },
              field(t('chat.nameLabel'), nameInput),
              actionButton(app, t('common.save'), async () => {
                await app.engine.setGroupName(g.id, nameInput.value.trim());
              }, { class: 'button small' }),
            ),
          h('p', { class: 'muted' }, t('chat.owner', { name: m.name(g.owner) })),
        );
      }
      const membersKey = JSON.stringify([g.members, g.owner, m.state.name, g.members.map((k) => [k, m.name(k), m.photo(k), m.peer(k)])]);
      if (membersKey !== lastMembers) {
        lastMembers = membersKey;
        memberTitle.textContent = t('chat.memberCount', { n: g.members.length });
        memberEdit.hidden = !owner;
        fill(
          memberList,
          g.members.map((k) => {
            // A member who is not a contact yet can be asked (§3.4).
            const peer = m.peer(k);
            const known = !!peer && !peer.removed;
            const add =
              k === m.me || peer?.blocked || (known && peer?.can_send)
                ? null
                : known
                  ? h('span', { class: 'muted small' }, t('chat.asked'))
                  : actionButton(app, t('chat.add'), async () => {
                      await app.engine.requestMember(k);
                      app.toast(t('chat.askedToAdd', { name: m.name(k) }));
                    }, { class: 'button small' });
            return h('div', { class: 'row' }, avatar(k === m.me ? m.state.name || t('chat.you') : m.name(k), k, m.photo(k)), h('span', { class: 'grow' }, m.name(k)), add);
          }),
        );
      }
      const actionsKey = JSON.stringify([owner, g.status, g.listed, c.title]);
      if (actionsKey !== lastActions) {
        lastActions = actionsKey;
        const a = chatActions(app, c);
        fill(
          inner(actionsEl),
          !owner && (g.status === 'joined' ? actionRow(app, t('chat.leaveGroup'), ...a.leave) : g.listed && actionRow(app, t('chat.joinGroup'), () => app.engine.joinGroup(id))),
          actionRow(app, t('chat.clearChat'), ...a.clear),
        );
      }
    }
  }
  update();
  return { el, update };
}
