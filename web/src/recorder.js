// Recording a voice message, shared by the chat and the quick message from
// the chat list: the controls, sending it, and turning it into text (§7).

import { h, fill, icon } from './dom.js';
import { sentSound } from './ui.js';
import { sttConfig, transcribe } from './stt.js';
import { t } from './i18n.js';

/** @typedef {import('./ui.js').App} App */

/**
 * A finished recording; `asText` when the user asked for its transcript.
 * @typedef {{ blob: Blob, type: string, duration: number, asText: boolean }} Recording
 */

/** Recordings shorter than this are dropped as slips. */
const SHORTEST = 500;

/** Whether this browser can record. */
export const canRecord = () => !!navigator.mediaDevices?.getUserMedia && typeof MediaRecorder !== 'undefined';

/** `m:ss` for a duration in milliseconds. @param {number} ms */
export const clock = (ms) => {
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
};

/**
 * A recorder for `stream`, or null if this platform has no encoder it can
 * use. WebKit lists types its pipeline then refuses: try each.
 * @param {MediaStream} stream
 * @returns {MediaRecorder | null}
 */
function makeRecorder(stream) {
  for (const mimeType of ['audio/webm;codecs=opus', 'audio/mp4', 'audio/ogg;codecs=opus']) {
    if (!MediaRecorder.isTypeSupported(mimeType)) continue;
    try {
      return new MediaRecorder(stream, { mimeType });
    } catch {
      // Supported by the list, but not by this platform's pipeline.
    }
  }
  return null;
}

/**
 * Records from the microphone, with its controls in `bar`: cancel, the
 * time, transcribe (when set up), and send. Throws if the microphone is
 * refused.
 * @param {HTMLElement} bar
 * @param {(r: Recording | null) => void} done null when cancelled or too short
 * @returns {Promise<(keep: boolean) => void>} ends it: sends it, or not
 */
export async function record(bar, done) {
  /** @type {MediaStream} */
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio: true });
  } catch {
    throw new Error(t('recorder.micRefused'));
  }
  const rec = makeRecorder(stream);
  if (!rec) {
    for (const t of stream.getTracks()) t.stop();
    throw new Error(t('recorder.noSupport'));
  }
  /** @type {Blob[]} */
  const chunks = [];
  rec.ondataavailable = (e) => e.data.size && chunks.push(e.data);
  const started = Date.now();
  const elapsed = h('span', { class: 'grow' }, '● 0:00');
  const tick = setInterval(() => (elapsed.textContent = `● ${clock(Date.now() - started)}`), 500);
  // Speaking touches nothing, so the phone would sleep and cut the mic.
  let over = false;
  /** @type {WakeLockSentinel | null} */
  let lock = null;
  navigator.wakeLock
    ?.request('screen')
    .then((l) => {
      if (over) l.release().catch(() => {});
      else lock = l;
    })
    .catch(() => {});
  /** @param {boolean} keep @param {boolean} [asText] */
  const stop = (keep, asText = false) => {
    if (over) return;
    over = true;
    lock?.release().catch(() => {});
    clearInterval(tick);
    const duration = Date.now() - started;
    const kept = keep && duration >= SHORTEST;
    if (kept && !asText) sentSound();
    if (kept && asText) {
      elapsed.textContent = t('recorder.transcribing');
      for (const b of bar.querySelectorAll('button')) b.disabled = true;
    }
    rec.onstop = () => {
      for (const t of stream.getTracks()) t.stop();
      done(kept ? { blob: new Blob(chunks, { type: rec.mimeType }), type: rec.mimeType, duration, asText } : null);
    };
    rec.stop();
  };
  fill(
    bar,
    h('button', { class: 'icon', 'aria-label': t('recorder.cancelRecording'), onclick: () => stop(false) }, icon('close')),
    elapsed,
    sttConfig() && h('button', { class: 'icon', 'aria-label': t('recorder.transcribe'), title: t('recorder.transcribe'), onclick: () => stop(true, true) }, icon('text')),
    h('button', { class: 'send', 'aria-label': t('recorder.sendVoice'), onclick: () => stop(true) }, icon('send')),
  );
  rec.start(1000);
  return stop;
}

/**
 * Sends a recording as a voice message.
 * @param {App} app @param {string} conversation @param {Recording} r @param {string | null} [reply]
 */
export function sendVoice(app, conversation, r, reply = null) {
  return app.engine.sendFile(conversation, r.blob, { type: r.type.split(';')[0], voice: true, duration: r.duration }, '', reply);
}

/** A recording's transcript; throws if there is none. @param {Recording} r */
export async function toText(r) {
  const c = sttConfig();
  if (!c) throw new Error(t('recorder.notSetUp'));
  const text = await transcribe(c, r.blob, r.type);
  if (!text) throw new Error(t('recorder.noSpeech'));
  return text;
}
