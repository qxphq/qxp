// A chat's composer: the message box, replying and editing, the tray of
// files to send, the send panel (photos, location, contact, emoji, GIFs),
// the camera, and voice messages.

import { h, fill, icon, loopVideo } from '../dom.js';
import { locale, t } from '../i18n.js';
import { bounds, fileLimit } from '../engine.js';
import { fileKind, summary } from '../store.js';
import { giphyKey, searchGifs } from '../giphy.js';
import { canRecord, record, sendVoice, toText } from '../recorder.js';
import { actionButton, allEmoji, ask, avatar, blockedReason, coords, explain, mapView, photo, recent, sentSound, sheet, size, tile, used } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../store.js').Message} Message */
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
 * The composer of chat `id`.
 * @param {App} app @param {string} id
 */
export function composer(app, id) {
  const m = app.model;
  /** @type {Message | null} */
  let replyTo = null;
  /** The own message being edited, and the draft to restore afterwards. @type {Message | null} */
  let editing = null;
  let draftBefore = '';
  /** The pending reply's message ID, now taken. */
  const takeReply = () => {
    const reply = replyTo?.message_id ?? null;
    replyTo = null;
    showReply();
    return reply;
  };
  const replyBar = h('div', { class: 'reply-bar' });
  const input = h('textarea', { rows: 1, placeholder: t('composer.message'), 'aria-label': t('composer.message') });
  const sendButton = h('button', { class: 'send', 'aria-label': t('common.send') }, icon('send'));
  const picker = h('input', { type: 'file', multiple: true, hidden: true });
  // GIFs only where the deployment has a GIPHY key.
  let gifs = false;
  giphyKey().then((k) => (gifs = !!k));
  /** What to send, in the keyboard's place. */
  const panel = h('div', { class: 'send-panel', hidden: true });
  const attachButton = h('button', { class: 'icon attach', 'aria-label': t('composer.attach'), onclick: () => togglePanel() }, icon('plus'));
  // Keep the keyboard closed while the panel opens in its place.
  attachButton.addEventListener('mousedown', (e) => e.preventDefault());
  const micButton = h('button', { class: 'send', 'aria-label': t('composer.recordVoice'), onclick: () => recordVoice() }, icon('mic'));
  /** The files too large to send, if any. @param {File[]} files */
  const tooBig = (files) => files.find((f) => f.size > fileLimit(app.engine.state.relay));
  const sizeLimit = () => size(fileLimit(app.engine.state.relay));
  // One at a time: each photo is decoded whole, and only briefly.
  /** @param {File[]} picked */
  const photoFiles = async (picked) => {
    const out = /** @type {File[]} */ ([]);
    for (const f of picked) out.push(await photo(f));
    return out;
  };
  // On a phone, a photo straight from the camera, sent as soon as it is taken.
  const shot = h('input', { type: 'file', accept: 'image/*', capture: 'environment', hidden: true });
  shot.addEventListener('change', async () => {
    const picked = [...(shot.files ?? [])];
    shot.value = '';
    const photos = await photoFiles(picked);
    const big = tooBig(photos);
    if (big) app.toast(t('composer.photoTooLarge', { limit: sizeLimit() }));
    else sendFiles(photos);
  });
  // The button is found by its aria-label; `camera` is a test hook with no
  // CSS rule of its own.
  const cameraButton = h('button', { class: 'icon camera', 'aria-label': t('composer.takePhoto'), onclick: () => shot.click() }, icon('camera'));
  const status = h('div', { class: 'compose-status muted', hidden: true });
  const recordBar = h('div', { class: 'compose-row recording', hidden: true });
  const composeRow = h('div', { class: 'compose-row' }, attachButton, input, sendButton, cameraButton, micButton, picker, shot);
  /** Files picked, dropped, or pasted, sent with the next Send. */
  const tray = h('div', { class: 'tray', hidden: true });
  const el = h('footer', { class: 'composer' }, replyBar, status, tray, composeRow, recordBar, panel);
  /** Files being uploaded. */
  let uploading = 0;
  /** The tray's files, each with a preview URL for pictures. @type {{ file: File, url: string | null }[]} */
  let staged = [];
  /** Ends a recording in progress, sending it or not. @type {((keep: boolean) => void) | null} */
  let stopRecording = null;

  input.value = m.meta(id).draft ?? '';
  const showSend = () => {
    const empty = !input.value.trim() && !staged.length;
    sendButton.hidden = empty && !editing?.file;
    micButton.hidden = !sendButton.hidden || !!editing || !canRecord();
    cameraButton.hidden = !sendButton.hidden || !!editing || !matchMedia('(pointer: coarse)').matches;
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
  // Typing puts the keyboard back.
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

  /** The composer's height, where CSS cannot size it to its text. */
  function autosize() {
    if (CSS.supports('field-sizing', 'content')) return;
    input.style.height = 'auto';
    input.style.height = `${input.scrollHeight}px`;
  }

  /** Shows how many files are on their way. */
  function showStatus() {
    status.hidden = !uploading;
    status.textContent = uploading === 1 ? t('composer.sendingOne') : t('composer.sendingMany', { n: uploading });
  }

  /** How tall the keyboard was last, for the panel to take its place. */
  const KEYBOARD = 'qxp.keyboard-height';
  const vv = window.visualViewport;
  const noteKeyboard = () => {
    const kb = vv ? window.innerHeight - vv.height : 0;
    if (document.activeElement === input && kb > 150) localStorage.setItem(KEYBOARD, String(Math.round(kb)));
  };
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
        { anchor: attachButton, label: t('composer.attach') },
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
    attachButton.setAttribute('aria-label', t('composer.keyboard'));
    input.blur();
  }

  function closePanel() {
    if (panel.hidden) return;
    panel.hidden = true;
    panelObserver?.disconnect();
    panel.replaceChildren();
    fill(attachButton, icon('plus'));
    attachButton.setAttribute('aria-label', t('composer.attach'));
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
      return button('gif-tile', t('composer.sendGif'), send, v);
    };

    fill(
      box,
      h(
        'div',
        { class: 'send-row' },
        // Any file: on the iPhone its menu offers photos and files alike.
        named(t('composer.photos'), 'image', () => picker.click()),
        named(t('composer.location'), 'place', shareLocation),
        named(t('composer.contact'), 'person', contactPicker),
        named(t('composer.emojis'), 'smile', () => allEmoji(sendEmoji)),
        gifs && named(t('composer.gifs'), 'film', gifPicker),
      ),
      h(
        'div',
        { class: 'send-row' },
        recent(5).map((e) => tile(t('composer.sendEmoji', { emoji: e }), e, () => (close(), sendEmoji(e)))),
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
      const more = h('button', { class: 'text-button', hidden: true }, t('composer.more'));
      let query = '';
      let offset = 0;
      let run = 0;
      /** A recent GIF, playing from this device's cache. @param {import('../store.js').Gif} g */
      const recentTile = (g) => {
        const v = /** @type {HTMLVideoElement} */ (loopVideo(h('video', { muted: true, autoplay: true, playsinline: true, width: g.width, height: g.height })));
        v.muted = true;
        app.engine.loadGif(g).then((url) => (v.src = url)).catch(() => {});
        return h('button', { 'aria-label': t('composer.sendGif'), onclick: () => (close(), sendGif(g)) }, v);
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
              h('button', { 'aria-label': t('composer.sendGif'), onclick: () => (close(), sendGif(g)) },
                h('img', { src: g.preview, alt: '', loading: 'lazy', width: g.width, height: g.height })),
            );
          grid.append(...items);
          if (!grid.childElementCount) grid.append(h('p', { class: 'muted' }, t('composer.noGifs')));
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
        placeholder: t('composer.searchGiphy'),
        'aria-label': t('composer.searchGifs'),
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
      return h('div', { class: 'emoji-picker gif-picker' }, search, scroll, h('div', { class: 'giphy-mark' }, t('composer.poweredByGiphy')));
    }, { label: t('composer.gifs') });
  }

  /** @param {{ id: string, width?: number, height?: number }} gif */
  async function sendGif(gif) {
    sentSound();
    const reply = takeReply();
    try {
      await app.engine.sendGif(id, gif, '', reply);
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
    if (st.relay) people.push({ title: t('composer.contactYou', { name: st.name || t('composer.me') }), card: { profile: st.profile, origin: st.relay.origin, mailbox: st.relay.mailbox, name: st.name ?? undefined }, photo: st.avatar });
    for (const p of st.peers) {
      if (p.removed || p.blocked || !p.can_send || p.profile === here) continue;
      people.push({ title: p.name || t('main.someone'), card: { profile: p.profile, origin: /** @type {string} */ (p.relay), mailbox: /** @type {string} */ (p.mailbox), name: p.name ?? undefined }, photo: p.avatar });
    }
    people.sort((a, b) => (a.card.profile === st.profile ? -1 : b.card.profile === st.profile ? 1 : a.title.localeCompare(b.title, locale())));
    sheet((close) => [
      h('h3', { class: 'section-title' }, t('composer.shareContact')),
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
      app.toast(t('composer.noGeo'));
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (pos) => confirmLocation({ lat: pos.coords.latitude, lon: pos.coords.longitude, accuracy: pos.coords.accuracy }),
      (e) => app.toast(e.code === e.PERMISSION_DENIED ? t('composer.geoDenied') : t('composer.geoUnknown')),
      { enableHighAccuracy: true, timeout: 20000, maximumAge: 30000 },
    );
  }

  /** @param {{ lat: number, lon: number, accuracy?: number }} place */
  function confirmLocation(place) {
    sheet(
      (close) => [
        h('h3', { class: 'section-title' }, t('composer.sendLocation')),
        h('div', { class: 'location-preview' }, mapView(place), coords(place)),
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: close }, t('common.cancel')),
          actionButton(
            app,
            t('common.send'),
            async () => {
              close();
              sentSound();
              const reply = takeReply();
              await app.engine.sendLocation(id, place, '', reply);
            },
            { class: 'button primary grow' },
          ),
        ),
      ],
      { center: true },
    );
  }

  /** Adds files to the tray, photos shrunk to send. @param {File[]} picked */
  async function stage(picked) {
    if (!picked.length) return;
    const files = await photoFiles(picked);
    const big = tooBig(files);
    if (big) {
      app.toast(t('composer.fileTooLarge', { name: big.name, limit: sizeLimit() }));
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
              'aria-label': t('composer.removeFile', { name: s.file.name }),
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
   * last: pictures sent together are one gallery, and a caption on the
   * first would stand between it and the rest. @param {File[]} files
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
    for (const [i, file] of files.entries()) {
      /** @type {import('../engine.js').FileInfo | undefined} */
      let info;
      const c = i === files.length - 1 ? caption : '';
      await retrying(async () => app.engine.sendFile(id, file, (info ??= await describe(file)), c, reply));
      reply = null;
    }
  }

  /**
   * Uploads and sends, asking to try again when that fails: the file, a
   * recording say, is only in memory, and would be lost.
   * @param {() => Promise<unknown>} upload
   */
  async function retrying(upload) {
    for (;;) {
      uploading++;
      showStatus();
      /** @type {unknown} */
      let failed;
      try {
        await upload();
        return;
      } catch (e) {
        failed = e;
      } finally {
        uploading--;
        showStatus();
      }
      if (!(await ask(t('composer.retryQuestion', { error: explain(failed) }), t('composer.tryAgain')))) return;
    }
  }

  /** Records a voice message until it is sent, turned into text, or cancelled. */
  async function recordVoice() {
    try {
      stopRecording = await record(recordBar, async (r) => {
        stopRecording = null;
        const doneRecording = () => {
          recordBar.hidden = true;
          composeRow.hidden = false;
        };
        if (!r) return doneRecording();
        if (r.asText) {
          try {
            const text = await toText(r);
            doneRecording();
            input.value = input.value.trim() ? `${input.value.trimEnd()} ${text}` : text;
            input.dispatchEvent(new Event('input'));
            input.focus();
            return;
          } catch (e) {
            doneRecording();
            if (!(await ask(t('composer.voiceInstead', { error: explain(e) }), t('recorder.sendVoice')))) return;
            sentSound();
          }
        } else doneRecording();
        const reply = takeReply();
        retrying(() => sendVoice(app, id, r, reply));
      });
    } catch (e) {
      app.toast(explain(e));
      return;
    }
    composeRow.hidden = true;
    recordBar.hidden = false;
  }

  async function send() {
    const text = input.value.trim();
    if (!text && !editing?.file && !staged.length) return;
    if (new TextEncoder().encode(text).length > bounds().text) {
      app.toast(t('ui.error.textTooLong'));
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
      // Emptied before sending: what is typed meanwhile is the next message.
      const reply = replyTo;
      replyTo = null;
      input.value = '';
      autosize();
      showSend();
      showReply();
      clearTimeout(draftTimer);
      try {
        await app.engine.sendText(id, text, reply?.message_id ?? null);
      } catch (e) {
        // Not sent: back in the box, unless something else is there now.
        if (!input.value) {
          input.value = text;
          replyTo ??= reply;
          autosize();
          showSend();
          showReply();
        }
        throw e;
      }
      await m.setMeta(id, { draft: '' });
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /** @param {Message} msg */
  function startReply(msg) {
    if (editing) stopEditing();
    replyTo = msg;
    showReply();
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
    showReply();
    input.focus();
  }

  function stopEditing() {
    editing = null;
    input.value = draftBefore;
    autosize();
    showSend();
    showReply();
  }
  /** The message being replied to or edited, above the message box. */
  function showReply() {
    fill(
      replyBar,
      editing && [
        h('div', { class: 'quote grow' }, h('b', null, editing.file ? t('composer.editCaption') : t('composer.editMessage')), editing.text),
        h('button', { class: 'icon', 'aria-label': t('composer.cancelEdit'), onclick: stopEditing }, icon('close')),
      ],
      replyTo && [
        h('div', { class: 'quote grow' }, h('b', null, m.name(replyTo.sender)), summary(replyTo)),
        h(
          'button',
          {
            class: 'icon',
            'aria-label': t('composer.cancelReply'),
            onclick: () => {
              replyTo = null;
              showReply();
            },
          },
          icon('close'),
        ),
      ],
    );
    replyBar.hidden = !replyTo && !editing;
  }

  vv?.addEventListener('resize', noteKeyboard);
  queueMicrotask(autosize);
  return {
    el,
    input,
    startReply,
    startEdit,
    stage,
    closePanel,
    /** Leaving the chat drops a recording, frees the microphone, and keeps the draft. */
    dispose() {
      stopRecording?.(false);
      closePanel();
      releaseWake();
      vv?.removeEventListener('resize', noteKeyboard);
      clearTimeout(draftTimer);
      unstage();
      const draft = editing ? draftBefore : input.value;
      if (draft !== (m.meta(id).draft ?? '')) m.setMeta(id, { draft });
    },
  };
}
