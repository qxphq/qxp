// Speech to text through an OpenAI-compatible endpoint the user sets up,
// usually a local one (§7). Per device: the address and key may differ.

const URL_KEY = 'qxp.stt-url';
const API_KEY = 'qxp.stt-key';
const MODEL_KEY = 'qxp.stt-model';

/** How long one request may take; local models can be slow. */
const TIMEOUT = 120_000;

/** @typedef {{ url: string, key: string, model: string }} SttConfig */

/** The saved setup, or null when there is none. @returns {SttConfig | null} */
export function sttConfig() {
  const url = localStorage.getItem(URL_KEY) ?? '';
  const model = localStorage.getItem(MODEL_KEY) ?? '';
  return url && model ? { url, key: localStorage.getItem(API_KEY) ?? '', model } : null;
}

/** What is saved, possibly incomplete, for the settings form. */
export function sttSaved() {
  return { url: localStorage.getItem(URL_KEY) ?? '', key: localStorage.getItem(API_KEY) ?? '', model: localStorage.getItem(MODEL_KEY) ?? '' };
}

/** Saves the setup; empty values are removed. @param {SttConfig} c */
export function setSttConfig(c) {
  for (const [k, v] of /** @type {const} */ ([[URL_KEY, c.url], [API_KEY, c.key], [MODEL_KEY, c.model]])) {
    if (v) localStorage.setItem(k, v);
    else localStorage.removeItem(k);
  }
}

/** Hosts a browser lets an HTTPS page reach over plain HTTP. */
const LOCAL = /^(localhost|127\.0\.0\.1)$/i;

/**
 * The base URL: HTTPS unless given, HTTP for localhost, no trailing slash,
 * `/v1` added if missing. Throws for plain HTTP elsewhere, which browsers
 * block from an HTTPS page.
 * @param {string} url
 */
function base(url) {
  let u = url.trim().replace(/\/+$/, '');
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(u)) u = `${LOCAL.test(u.split(/[:/]/)[0]) ? 'http' : 'https'}://${u}`;
  /** @type {URL} */
  let parsed;
  try {
    parsed = new URL(u);
  } catch {
    throw new Error('That server address is not valid.');
  }
  if (parsed.protocol === 'http:' && !LOCAL.test(parsed.hostname))
    throw new Error('Use HTTPS: browsers block plain HTTP from this site except for localhost.');
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') throw new Error('That server address is not valid.');
  return /\/v\d+$/.test(u) ? u : `${u}/v1`;
}

/**
 * A request to the endpoint, with the key if any; throws a readable error.
 * @param {{ url: string, key: string }} c @param {string} path @param {RequestInit} [init]
 */
async function call(c, path, init = {}) {
  const url = base(c.url) + path;
  /** @type {Response} */
  let r;
  try {
    r = await fetch(url, {
      ...init,
      headers: c.key ? { Authorization: `Bearer ${c.key}` } : {},
      signal: AbortSignal.timeout(TIMEOUT),
    });
  } catch (e) {
    if (e instanceof DOMException && e.name === 'TimeoutError') throw new Error('Transcription timed out.');
    // CORS, mixed content, a bad certificate, or nothing listening look alike.
    throw new Error("Can't reach the transcription server. Check the address, HTTPS, and that it allows this site (CORS).");
  }
  if (!r.ok) throw new Error(`Transcription server answered ${r.status}.`);
  return r.json();
}

/** The endpoint's model IDs, sorted. @param {{ url: string, key: string }} c @returns {Promise<string[]>} */
export async function listModels(c) {
  /** @type {{ data?: { id?: unknown }[] }} */
  const body = await call(c, '/models');
  return (body.data ?? []).map((m) => m.id).filter((id) => typeof id === 'string').sort();
}

/** File extensions servers use to tell the format. */
const EXT = /** @type {Record<string, string>} */ ({ 'audio/webm': 'webm', 'audio/ogg': 'ogg', 'audio/mp4': 'm4a', 'audio/x-m4a': 'm4a', 'audio/mpeg': 'mp3', 'audio/aac': 'aac', 'audio/wav': 'wav' });

/**
 * The text spoken in `audio`, trimmed.
 * @param {SttConfig} c @param {Blob} audio @param {string} type its media type
 * @returns {Promise<string>}
 */
export async function transcribe(c, audio, type) {
  const form = new FormData();
  form.append('file', new Blob([audio], { type }), `audio.${EXT[type.split(';')[0]] ?? 'webm'}`);
  form.append('model', c.model);
  /** @type {{ text?: unknown }} */
  const body = await call(c, '/audio/transcriptions', { method: 'POST', body: form });
  return typeof body.text === 'string' ? body.text.trim() : '';
}
