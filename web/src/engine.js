// The web adapter: runs the qxp client core (qxp-wasm), sends its requests,
// long-polls the mailbox, and stores every change through a Store.
// The WASM module must be initialized before an Engine is created, and a
// Model must set `applyChanges` before any change arrives.

import { Client, b64_decode, b64_encode, blob_url, bounds as coreBounds, fit_file_name, gif_url, history_pack, history_unpack, open_blob, push_key, retryable, seal_blob } from '../pkg/qxp_wasm.js';
import { SETTING_SW_LOG, fileKind } from './store.js';
import { measure } from './metrics.js';

/** @typedef {import('./store.js').Store} Store */
/** @typedef {import('./store.js').Message} Message */
/** @typedef {import('./store.js').FileRef} FileRef */
/** @typedef {import('./store.js').Gif} Gif */
/** @typedef {import('./store.js').Card} Card */

/**
 * @typedef {object} Peer
 * @property {string} profile
 * @property {string} conversation The direct conversation's ID.
 * @property {string | null} name
 * @property {string | null} bio
 * @property {boolean} blocked
 * @property {boolean} removed Removed by the user (§5.2): shown nowhere.
 * @property {boolean} gone Its mailbox was deleted for inactivity (§2.5).
 * @property {boolean} can_send A direct event can be sent now (§5.1).
 * @property {boolean} can_add This profile may list them in a group (§5.3).
 * @property {string | null} avatar Their picture: JPEG or WebP, base64url.
 * @property {string | null} relay Where they receive: the relay origin
 * @property {string | null} mailbox and their mailbox ID there.
 */

/**
 * @typedef {object} GroupAvatar
 * @property {string} id Its sealed blob's ID and key, base64url.
 * @property {string} key
 * @property {string} url The relay origin holding it.
 * @property {number} size Plaintext bytes.
 */

/**
 * @typedef {object} Group
 * @property {string} id The derived conversation's ID (not a state `group_id`).
 * @property {string | null} name
 * @property {string} owner
 * @property {string[]} members
 * @property {GroupAvatar | null} avatar Its picture's blob descriptor (§5.3).
 * @property {'pending' | 'joined' | 'left'} status
 * @property {boolean} listed Its current state lists this profile, so it may join.
 */

/**
 * @typedef {object} State
 * @property {string} profile
 * @property {string | null} name
 * @property {string | null} bio
 * @property {string | null} avatar This profile's picture, base64url.
 * @property {Record<string, string>} settings For the user's own devices (§5.2).
 * @property {{ origin: string, mailbox: string, ready: boolean, gone: boolean, max_blob: number, inactive_after?: number, active_at?: number } | null} relay
 *   `gone`: deleted for inactivity (§2.5); `max_blob`: the largest blob the
 *   relay accepts (§2.1); `inactive_after` and `active_at` once asked with
 *   `fetchExpiry`.
 * @property {Peer[]} peers
 * @property {Group[]} groups
 * @property {ContactRequest[]} requests Waiting for the user's answer (§3.4).
 * @property {number} queued Requests not yet accepted by a relay.
 * @property {string | null} device This device's ID in `devices`.
 * @property {Device[]} devices The profile's devices (§5.2), this one too.
 * @property {HistoryAsk[]} history_requests History requests to this
 *   device waiting for the user (§5.5).
 */

/**
 * One of the profile's devices (§5.2).
 * @typedef {{ id: string, name: string | null, removed: boolean, seen_at: number }} Device
 */

/**
 * A history request to this device (§5.5): `id` is the request's.
 * @typedef {{ id: string, from: string, since: number, at: number, accepted: boolean }} HistoryAsk
 */

/**
 * A history part (§5.5): a blob of messages.
 * @typedef {{ id: string, key: string, url: string, size: number }} HistoryPart
 */

/**
 * How far a history transfer is, in bytes and files (§5.5).
 * @typedef {{ done: number, total: number, file: number, files: number }} Progress
 */

/**
 * Someone asking to become a contact (§3.4).
 * @typedef {object} ContactRequest
 * @property {string} profile
 * @property {string} conversation The direct conversation's ID, once accepted.
 * @property {string | null} name
 * @property {string | null} bio
 * @property {string | null} avatar
 * @property {number} at
 */

/**
 * @typedef {{ id: number, method: string, url: string, authorization: string, body: string | null }} Request
 * @typedef {{ status: number, body: Uint8Array }} Response
 */

/**
 * A reaction, edit, or delete of an earlier message (§5.4). An edit or
 * delete targets the sender's own message `target`; a reaction anyone's.
 * @typedef {object} Change
 * @property {'reaction' | 'edit' | 'delete'} kind
 * @property {string} conversation
 * @property {string} sender
 * @property {string} target The message's `message_id`.
 * @property {number} created_at
 * @property {string} [emoji] reaction: empty removes it
 * @property {string} [text] edit
 * @property {string} [dropped] Set by the model: the file a delete removed.
 */

/**
 * Events for the UI. `changed` follows every stored change.
 * @typedef {{ type: 'changed' }
 *   | { type: 'message', message: Message }
 *   | { type: 'change', change: Change }
 *   | { type: 'down', down: boolean }
 *   | { type: 'receipt', conversation: string, sender: string, target: string, read: boolean, created_at: number }
 *   | { type: 'invite_ready', invite: string }
 *   | { type: 'request_failed', url: string, status: number, body: string, kind: 'mailbox' | 'invitation' | 'contact_request' | 'group' | 'peer' }
 *   | { type: 'read_failed', status: number, body: string }
 *   | { type: 'contact_request', sender: string }
 *   | { type: 'typing', conversation: string, sender: string }
 *   | { type: 'presence', sender: string, online: boolean, at: number }
 *   | { type: 'seen', sender: string, at: number }
 *   | { type: 'file', id: string }
 *   | { type: 'gif', id: string }
 *   | { type: 'history_request', request: string }
 *   | { type: 'history_answer', request: string, accepted: boolean, bytes: number, files: number }
 *   | { type: 'history', request: string, parts: HistoryPart[] }
 *   | { type: 'save_failed' }} EngineEvent
 */

/**
 * What a file to send says about itself (§5.4).
 * @typedef {object} FileInfo
 * @property {string} type
 * @property {string} [name]
 * @property {number} [width]
 * @property {number} [height]
 * @property {number} [duration] Milliseconds.
 * @property {boolean} [voice]
 * @property {Uint8Array} [thumb] JPEG or WebP, at most 16384 bytes (§0.2).
 */

/** How long a blob stays on its relay (§2.4). */
const BLOB_LIFE = 7 * 24 * 3600 * 1000;
/** Why a file whose blob has expired cannot be fetched. */
const GONE = 'This file is no longer on the relay.';
const DAMAGED = 'This file is damaged.';
/** The largest GIF fetched and cached, in bytes; a 200-pixel MP4 is far smaller. */
const MAX_GIF = 16 * 1024 * 1024;
/** How many recent GIFs the picker offers, kept on this device. */
const RECENT_GIFS = 24;
/** localStorage key of the recent GIFs. */
const RECENT_GIFS_KEY = 'qxp.recent-gifs';

/** @type {{ text: number, avatar: number, thumb: number, file: number, read: number, file_name: number, group_members: number } | null} */
let known = null;
/**
 * The bounds (§0.2) to check before calling the core, in bytes: `file` is
 * the largest file. Call once the WASM module is initialized.
 */
export const bounds = () => (known ??= JSON.parse(coreBounds()));

/**
 * The largest file this device may send, in bytes: the blob bound (§0.2),
 * or the relay's `max_blob` less the tag (§2.1, §2.4) when that is smaller.
 * @param {{ max_blob?: number } | null | undefined} relay
 */
export const fileLimit = (relay) => {
  const max = bounds().file;
  const relayMax = relay?.max_blob ? relay.max_blob - 16 : 0;
  return relayMax > 0 ? Math.min(max, relayMax) : max;
};

/**
 * @typedef {object} Options
 * @property {boolean} [plainHttp] Send https:// origins over plain http
 *   (local testing only).
 * @property {(line: string) => void} [log] Notes rare events for the
 *   app's log: the relay failing and coming back, files that fail.
 */

/** The largest history part's plaintext (§5.5): small, for steady progress. */

/** Long-poll wait, in seconds. */
const WAIT = 25;
const MIN_DELAY = 500;
const MAX_DELAY = 60_000;

/** @param {Uint8Array} a @param {Uint8Array} b */
function equal(a, b) {
  return a.length === b.length && a.every((x, i) => x === b[i]);
}

export class Engine {
  /** @type {Set<(e: EngineEvent) => void>} */
  #listeners = new Set();
  /** Sends in flight, by request ID. */
  #inflight = new Set();
  /** Blob fetches running, and those waiting for a slot (at most 2). */
  #fileActive = 0;
  /** @type {(() => void)[]} */
  #fileWait = [];
  /** @type {Set<Promise<void>>} */
  #tasks = new Set();
  /** @type {Map<number, { delay: number, at: number }>} */
  #retry = new Map();
  #closed = false;
  /** Set by `remove`. */
  #removed = false;
  /** Why a save failed, once one has: see `#persist`. @type {unknown} */
  #failed = null;
  /** Not reading while the app is in the background, so the relay pushes. */
  #away = false;
  /** Ends the wait for coming back. @type {(() => void) | null} */
  #back = null;
  /** The user is at this device: see `here`. */
  #here = false;
  /** @type {AbortController | null} */
  #read = null;
  /** @type {string | null} */
  #readOrigin = null;
  /** @type {() => void} */
  #wake = () => {};
  /** Object URLs of files this device has, by blob ID. @type {Map<string, string>} */
  #fileUrls = new Map();
  /** Files being fetched, by blob ID. @type {Map<string, Promise<string>>} */
  #fileLoads = new Map();
  /** Why a file could not be fetched, by blob ID. @type {Map<string, string>} */
  #fileErrors = new Map();
  /** Object URLs of GIFs shown since start, by GIPHY ID. @type {Map<string, string>} */
  #gifUrls = new Map();
  /** GIFs being fetched, by GIPHY ID. @type {Map<string, Promise<string>>} */
  #gifLoads = new Map();
  /** GIFs that could not be fetched, by GIPHY ID. @type {Set<string>} */
  #gifErrors = new Set();
  /** Whether the relay failed last, so the log notes changes only. */
  #down = false;
  /** The status of the last failed relay answer, 0 for none (no answer). */
  #downStatus = 0;
  /** The origin of the relay that answer (or none) came from. */
  #downOrigin = '';
  /** The core state last written to the store, to skip no-op saves. @type {Uint8Array | null} */
  #saved = null;

  /** Whether the last relay answer failed in a way worth retrying. */
  get down() {
    return this.#down;
  }
  /** The HTTP status of the last answer that set `down`; 0 when none came. */
  get downStatus() {
    return this.#downStatus;
  }
  /** The origin of the relay that last set `down`. */
  get downOrigin() {
    return this.#downOrigin;
  }
  /** GIFs' still first frames, as object URLs, by GIPHY ID. @type {Map<string, Promise<string>>} */
  #thumbs = new Map();
  /**
   * Set by `Model` before any change arrives: how a batch's changes apply to
   * its messages (§5.4), after loading any conversations a change or receipt
   * targets. May be async. Required; `#persist` throws without it.
   * @type {((changes: Change[], messages?: Message[], receipts?: string[]) => Message[] | Promise<Message[]>) | null}
   */
  applyChanges = null;

  /** @param {Client} client @param {Store} store @param {Options} opts */
  constructor(client, store, opts) {
    this.client = client;
    this.store = store;
    this.opts = opts;
    this.#saved = client.save().slice();
    /** @type {State} */
    this.state = JSON.parse(client.state());
    this.#loadAvatars();
  }

  /** The stored profile, or null if there is none. @param {Store} store @param {Options} [opts] */
  static async open(store, opts = {}) {
    const t0 = performance.now();
    const saved = await store.load();
    measure('store.load', performance.now() - t0, { b: saved?.length ?? 0 });
    if (!saved) return null;
    const t1 = performance.now();
    const e = new Engine(Client.load(saved), store, opts);
    measure('engine.load', performance.now() - t1, { b: saved.length });
    return e;
  }

  /** A new profile. @param {Store} store @param {Options} [opts] */
  static async create(store, opts = {}) {
    const e = new Engine(Client.create(), store, opts);
    await e.#persist();
    return e;
  }

  /** Restores a profile on this device (§1.2).
   * @param {Store} store @param {string} phrase @param {string} origin @param {Options} [opts] */
  static async recover(store, phrase, origin, opts = {}) {
    const e = new Engine(Client.recover(phrase, origin), store, opts);
    // A mistyped phrase can still be a valid one, of a profile that never
    // existed. The registration queued by the restore proves the mailbox:
    // an unknown one answers 401. Offline, restore anyway.
    const [first] = JSON.parse(e.client.pending());
    if (first) {
      const res = await e.#http(first);
      e.client.on_response(first.id, res.status, res.body);
      if (e.client.unregistered()) {
        throw new Error('No profile found for this phrase at this relay. Check the words and the relay address.');
      }
    }
    await e.#persist();
    return e;
  }

  /** @param {(e: EngineEvent) => void} fn @returns {() => void} unsubscribe */
  on(fn) {
    this.#listeners.add(fn);
    return () => this.#listeners.delete(fn);
  }

  /** @param {EngineEvent} e */
  #emit(e) {
    for (const fn of this.#listeners) fn(e);
  }

  recoveryPhrase() {
    return this.client.recovery_phrase();
  }

  // --- actions --------------------------------------------------------------

  /**
   * Runs a core call, stores the result, and sends what it queued.
   * @template T
   * @param {(c: Client) => T} f
   * @returns {Promise<T>}
   */
  async #act(f) {
    const out = f(this.client);
    await this.#persist();
    this.#pump();
    return out;
  }

  /**
   * A provisioning record or an invitation (base64url); moves the relay if
   * one is set. For an invitation, resolves with the inviter's key: accept
   * the invitation once the relay is ready.
   * @param {string} record
   * @returns {Promise<string | undefined>}
   */
  provision(record) {
    return this.#act((c) => c.provision(record.trim()));
  }

  /**
   * Moves the profile to another relay from a provisioning record or an
   * invitation (§3.3). For an invitation, resolve with the inviter's key.
   * @param {string} record
   * @returns {Promise<string | undefined>}
   */
  moveRelay(record) {
    return this.#act((c) => c.move_relay(record.trim()));
  }

  /**
   * Sets name, bio, and picture; null clears one. Without `avatar`, the
   * current picture stays.
   * @param {string | null} name
   * @param {string | null} bio
   * @param {Uint8Array | null} [avatar] JPEG or WebP, at most 49152 bytes (§0.2)
   */
  setProfile(name, bio, avatar) {
    const keep = avatar === undefined ? (this.state.avatar ? b64_decode(this.state.avatar) : null) : avatar;
    return this.#act((c) => c.set_profile(name ?? undefined, bio ?? undefined, keep ?? undefined));
  }

  /** The invitation arrives as an `invite_ready` event. */
  createInvite() {
    return this.#act((c) => c.create_invite());
  }

  /** @param {string} invite @returns {Promise<string>} the inviter's profile key */
  acceptInvite(invite) {
    return this.#act((c) => c.accept_invite(invite.trim()));
  }

  /** Sets a setting on all the user's devices; null removes it. @param {string} key @param {string | null} value */
  setSetting(key, value) {
    return this.#act((c) => c.set_setting(key, value));
  }

  /** Asks the relay how long the mailbox may go unused (§2.5). */
  fetchExpiry() {
    return this.#act((c) => c.fetch_expiry());
  }

  /** Sets how long the mailbox may go unused, in milliseconds (§2.5). @param {number} ms */
  setExpiry(ms) {
    return this.#act((c) => c.set_expiry(BigInt(ms)));
  }

  /** Removes a contact on all of this profile's devices (§5.2). @param {string} peer */
  removePeer(peer) {
    return this.#act((c) => c.remove_peer(peer));
  }

  /** @param {string} peer @param {boolean} blocked */
  setBlocked(peer, blocked) {
    return this.#act((c) => c.set_blocked(peer, blocked));
  }

  /**
   * @param {string} conversation @param {string} text @param {string | null} [replyTo]
   * @param {boolean} [forwarded] passed on from another chat (§5.4)
   */
  sendText(conversation, text, replyTo = null, forwarded = false) {
    return this.#act((c) => c.send_text(conversation, text, replyTo ?? undefined, forwarded));
  }

  /**
   * Sends a contact card (§5.4) with `caption`.
   * @param {string} conversation @param {Card} card @param {string} [caption]
   * @param {string | null} [replyTo] @param {boolean} [forwarded]
   */
  sendContact(conversation, card, caption = '', replyTo = null, forwarded = false) {
    return this.#act((c) => c.send_contact(conversation, card.profile, card.origin, card.mailbox, card.name ?? undefined, caption, replyTo ?? undefined, forwarded));
  }

  /** Asks the profile on a contact card to become a contact (§3.4). @param {Card} card */
  sendRequest(card) {
    return this.#act((c) => c.send_request(card.profile, card.origin, card.mailbox, card.name ?? undefined));
  }

  /**
   * Owner: sets or removes a group's picture (§5.3). The picture is sealed
   * and uploaded to this profile's relay first, and kept on this device.
   * @param {string} id @param {Uint8Array | null} avatar
   */
  async setGroupAvatar(id, avatar) {
    if (!avatar) return this.#act((c) => c.set_group_avatar(id, undefined));
    if (avatar.length > bounds().avatar) throw new Error('TooLarge("avatar")');
    const type = photoType(avatar);
    if (!type) throw new Error('That picture is not a JPEG or WebP image.');
    const sealed = await sealBlob(new Uint8Array(avatar));
    /** @type {{ method: string, url: string, authorization: string, origin: string }} */
    const up = JSON.parse(this.client.blob_upload(sealed.id));
    const res = await fetch(this.#url(up.url), {
      method: up.method,
      headers: { authorization: up.authorization, 'content-type': 'application/octet-stream' },
      body: /** @type {Uint8Array<ArrayBuffer>} */ (sealed.ciphertext),
    }).catch(() => null);
    if (!res?.ok) throw new Error(res ? `The relay refused the photo (${res.status}).` : "Couldn't reach the relay.");
    const data = new Blob([/** @type {Uint8Array<ArrayBuffer>} */ (avatar)], { type });
    await this.store.putFile(sealed.id, data);
    this.#showFile({ id: sealed.id }, data);
    const ref = { url: up.origin, id: sealed.id, key: sealed.key, size: avatar.length };
    return this.#act((c) => c.set_group_avatar(id, JSON.stringify(ref)));
  }

  /** Asks a fellow group member to become a contact (§3.4). @param {string} profile */
  requestMember(profile) {
    return this.#act((c) => c.request_member(profile));
  }

  /** Accepts or declines a contact request (§3.4). @param {string} profile @param {boolean} accept */
  answerRequest(profile, accept) {
    return this.#act((c) => c.answer_request(profile, accept));
  }

  /**
   * Encrypts a file, uploads it to this profile's relay, and sends it with
   * `caption` (§2.4). Keeps the file on this device.
   * @param {string} conversation @param {Blob} data @param {FileInfo} info
   * @param {string} [caption] @param {string | null} [replyTo]
   * @param {boolean} [forwarded] passed on from another chat (§5.4)
   */
  async sendFile(conversation, data, info, caption = '', replyTo = null, forwarded = false) {
    if (data.size > fileLimit(this.state.relay)) throw new Error('This file is too large for the relay.');
    // Cut before the upload: the core refuses a longer name only after it.
    if (info.name) info = { ...info, name: fit_file_name(info.name) };
    const sealed = await sealBlob(new Uint8Array(await data.arrayBuffer()));
    const id = sealed.id;
    /** @type {{ method: string, url: string, authorization: string, origin: string }} */
    const up = JSON.parse(this.client.blob_upload(id));
    const res = await fetch(this.#url(up.url), {
      method: up.method,
      headers: { authorization: up.authorization, 'content-type': 'application/octet-stream' },
      body: /** @type {Uint8Array<ArrayBuffer>} */ (sealed.ciphertext),
    }).catch(() => null);
    if (!res?.ok) throw new Error(res ? `The relay refused the file (${res.status}).` : "Couldn't reach the relay.");
    /** @type {FileRef} */
    const file = { url: up.origin, id, key: sealed.key, size: data.size, type: info.type, voice: !!info.voice };
    if (info.name) file.name = info.name;
    if (info.width) file.width = Math.round(info.width);
    if (info.height) file.height = Math.round(info.height);
    if (info.duration) file.duration = Math.round(info.duration);
    if (info.thumb) file.thumb = b64_encode(info.thumb);
    await this.#keepFile(file, data);
    return this.#sendRef(conversation, file, caption, replyTo, forwarded);
  }

  /**
   * Sends a place, in degrees and meters, with `caption` (§5.4).
   * @param {string} conversation @param {{ lat: number, lon: number, accuracy?: number }} place
   * @param {string} [caption] @param {string | null} [replyTo] @param {boolean} [forwarded]
   */
  sendLocation(conversation, place, caption = '', replyTo = null, forwarded = false) {
    const accuracy = place.accuracy === undefined ? undefined : Math.min(Math.round(place.accuracy), 20_000_000);
    return this.#act((c) => c.send_location(conversation, caption, replyTo ?? undefined, place.lat, place.lon, accuracy, forwarded));
  }

  /**
   * Sends a GIPHY animation with `caption` (§5.4), and caches it so it
   * shows at once. @param {string} conversation
   * @param {{ id: string, width?: number, height?: number }} gif
   * @param {string} [caption] @param {string | null} [replyTo] @param {boolean} [forwarded]
   */
  async sendGif(conversation, gif, caption = '', replyTo = null, forwarded = false) {
    /** @param {number | undefined} n */
    const px = (n) => (n && n > 0 ? Math.round(n) : undefined);
    const sent = await this.#act((c) => c.send_gif(conversation, caption, replyTo ?? undefined, gif.id, px(gif.width), px(gif.height), forwarded));
    // First in the recent ones on this device.
    const rest = this.recentGifs().filter((g) => g.id !== gif.id);
    const list = [{ ...gif, width: px(gif.width), height: px(gif.height) }, ...rest].slice(0, RECENT_GIFS);
    localStorage.setItem(RECENT_GIFS_KEY, list.map((g) => [g.id, g.width ?? 0, g.height ?? 0].join(':')).join(' '));
    return sent;
  }

  /**
   * The GIFs sent lately from this device, the latest first: `id:width:height`
   * separated by spaces, in localStorage.
   * @returns {Gif[]}
   */
  recentGifs() {
    const text = localStorage.getItem(RECENT_GIFS_KEY);
    if (!text) return [];
    return text.split(' ').flatMap((entry) => {
      const [id, w, hgt] = entry.split(':');
      try {
        return [{ id, url: gif_url(id), width: Number(w) || undefined, height: Number(hgt) || undefined }];
      } catch {
        return [];
      }
    });
  }

  /**
   * The GIFs cached on this device, the most recently used first, sized
   * where the recent ones say. @returns {Promise<Gif[]>}
   */
  async cachedGifs() {
    const sizes = new Map(this.recentGifs().map((g) => [g.id, g]));
    return (await this.store.gifIds()).flatMap((id) => {
      try {
        return [sizes.get(id) ?? { id, url: gif_url(id) }];
      } catch {
        return [];
      }
    });
  }

  /** An object URL for a GIF shown before, or null. @param {Gif} gif */
  gifUrl(gif) {
    return this.#gifUrls.get(gif.id) ?? null;
  }

  /**
   * An object URL for a GIF's still first frame: kept with the cached GIF,
   * else fetched from GIPHY on its own. Never reads or plays the video.
   * @param {Gif} gif @returns {Promise<string>}
   */
  gifThumb(gif) {
    let thumb = this.#thumbs.get(gif.id);
    if (!thumb) {
      thumb = (async () => {
        const still = (await this.store.getGifThumb(gif.id).catch(() => undefined)) ?? (await this.#fetchStill(gif));
        return URL.createObjectURL(still);
      })();
      thumb.catch(() => this.#thumbs.delete(gif.id));
      this.#thumbs.set(gif.id, thumb);
    }
    return thumb;
  }

  /**
   * Fetches a GIF's still first frame from GIPHY's fixed address for it
   * (§5.4) and keeps it with the GIF, if cached. @param {Gif} gif
   */
  async #fetchStill(gif) {
    // From `url`, which the core built from the ID alone.
    const res = await fetch(gif.url.replace(/\/200\.mp4$/, '/100_s.gif'));
    if (!res.ok) throw new Error(`GIPHY answered ${res.status}.`);
    const still = new Blob([/** @type {Uint8Array<ArrayBuffer>} */ (await readBounded(res, MAX_GIF))], { type: 'image/gif' });
    if (still.size > MAX_GIF) throw new Error('Still too large.');
    await this.store.putGifThumb(gif.id, still).catch(() => {});
    return still;
  }

  /** Empties this device's GIF cache; GIFs are fetched again when shown. */
  async clearGifs() {
    await this.store.clearGifs();
    for (const url of this.#gifUrls.values()) URL.revokeObjectURL(url);
    this.#gifUrls.clear();
    for (const thumb of this.#thumbs.values()) thumb.then((url) => URL.revokeObjectURL(url), () => {});
    this.#thumbs.clear();
  }

  /** Whether fetching a GIF failed. @param {Gif} gif */
  gifFailed(gif) {
    return this.#gifErrors.has(gif.id);
  }

  /**
   * An object URL for a GIF: from this device's cache, else fetched from
   * GIPHY and cached (§5.4). A `gif` event follows when it becomes
   * available or fails.
   * @param {Gif} gif
   * @returns {Promise<string>}
   */
  loadGif(gif) {
    const known = this.#gifUrls.get(gif.id);
    if (known) return Promise.resolve(known);
    let load = this.#gifLoads.get(gif.id);
    if (load) return load;
    this.#gifErrors.delete(gif.id);
    load = (async () => {
      // A cached copy iOS cannot read any more counts as none: fetched
      // again, it replaces it.
      let data = await this.store.getGif(gif.id).catch(() => undefined);
      if (!data) {
        // `url` is built by the core from the ID alone, never the sender's.
        const res = await fetch(gif.url);
        if (!res.ok) throw new Error(`GIPHY answered ${res.status}.`);
        data = new Blob([/** @type {Uint8Array<ArrayBuffer>} */ (await readBounded(res, MAX_GIF))], { type: 'video/mp4' });
        if (data.size > MAX_GIF) throw new Error('GIF too large.');
        await this.store.putGif(gif.id, data).catch(() => {});
        // Its still, for the + panel, which shows no videos.
        this.#fetchStill(gif).catch(() => {});
      }
      const url = URL.createObjectURL(data);
      this.#gifUrls.set(gif.id, url);
      return url;
    })();
    this.#gifLoads.set(gif.id, load);
    load
      .catch((/** @type {unknown} */ e) => {
        this.#gifErrors.add(gif.id);
        this.opts.log?.(`GIF failed: ${e instanceof Error ? e.message : String(e)}`);
      })
      .finally(() => {
        this.#gifLoads.delete(gif.id);
        this.#emit({ type: 'gif', id: gif.id });
      });
    return load;
  }

  /**
   * Forwards a file with `caption`. Uploaded again from this device's copy,
   * as the original blob expires (§2.4); without a copy, its `file` value
   * is reused, which works until then.
   * @param {string} conversation @param {FileRef} file @param {string} [caption]
   */
  async forwardFile(conversation, file, caption = '') {
    const kept = await this.store.getFile(file.id);
    if (!kept) return this.#sendRef(conversation, file, caption, null, true);
    /** @type {FileInfo} */
    const info = { type: file.type, voice: file.voice, name: file.name, width: file.width, height: file.height, duration: file.duration };
    if (file.thumb) info.thumb = b64_decode(file.thumb);
    return this.sendFile(conversation, kept, info, caption, null, true);
  }

  /**
   * Sends a file that is already uploaded.
   * @param {string} conversation @param {FileRef} file @param {string} caption @param {string | null} replyTo
   * @param {boolean} forwarded
   */
  #sendRef(conversation, file, caption, replyTo, forwarded) {
    return this.#act((c) => c.send_file(conversation, caption, replyTo ?? undefined, JSON.stringify(file), forwarded));
  }

  /**
   * Fetches received files this device does not have yet while their blobs
   * may still be on the relay: a fetch on arrival can fail, and the chat
   * may not be opened before the blob expires (§2.4).
   */
  async fetchMissingFiles() {
    const since = Date.now() - BLOB_LIFE;
    for (const m of await this.store.messagesSince(since)) {
      if (!m.file || m.deleted) continue;
      // Gone or damaged is final: fetching again gets the same.
      const failed = this.#fileErrors.get(m.file.id);
      if (this.#fileUrls.has(m.file.id) || failed === GONE || failed === DAMAGED) continue;
      if (!(await this.store.getFile(m.file.id))) this.loadFile(m.file).catch(() => {});
    }
  }

  /** An object URL for a file this device has, or null. @param {FileRef} file */
  fileUrl(file) {
    return this.#fileUrls.get(file.id) ?? null;
  }

  /** A file's kept contents (a waveform, say), or none. @param {FileRef} file */
  fileData(file) {
    return this.store.getFile(file.id);
  }

  /** Saves new or changed messages to this device's store. @param {Message[]} messages */
  async putMessages(messages) {
    if (this.#failed) throw this.#failed;
    await this.store.putMessages(messages);
  }

  /** Deletes messages from this device's store. @param {Message[]} messages */
  async deleteMessages(messages) {
    if (this.#failed) throw this.#failed;
    await this.store.deleteMessages(messages);
  }

  /** Saves a conversation's local settings. @param {string} conversation @param {import('./store.js').Meta} meta */
  async saveMeta(conversation, meta) {
    if (this.#failed) throw this.#failed;
    await this.store.setMeta(conversation, meta);
  }

  /** The service worker's log lines, oldest first. */
  async swLog() {
    return (await this.store.setting(SETTING_SW_LOG)) ?? '';
  }

  /** A device setting the service worker reads too. @param {string} name @param {unknown} value */
  async setDeviceSetting(name, value) {
    await this.store.setDeviceSetting?.(name, value);
  }

  /** An object URL for a group's picture, or null. @param {GroupAvatar} avatar */
  groupAvatarUrl(avatar) {
    return this.#fileUrls.get(avatar.id) ?? null;
  }

  /** Fetches group pictures this device does not have yet (§5.3). */
  #loadAvatars() {
    for (const g of this.state.groups ?? []) if (g.avatar && !this.#fileUrls.has(g.avatar.id)) this.loadAvatar(g.avatar).catch(() => {});
  }

  /**
   * Fetches a group's picture from its relay, keeps it, and returns its
   * object URL (§5.3). A `file` event follows when it arrives or fails.
   * @param {GroupAvatar} avatar @returns {Promise<string>}
   */
  loadAvatar(avatar) {
    const cached = this.#fileUrls.get(avatar.id);
    if (cached) return Promise.resolve(cached);
    let load = this.#fileLoads.get(avatar.id);
    if (load) return load;
    // Gone or damaged is final: fetching again gets the same.
    const failed = this.#fileErrors.get(avatar.id);
    if (failed === GONE || failed === DAMAGED) return Promise.reject(new Error(failed));
    this.#fileErrors.delete(avatar.id);
    load = this.#withFileSlot(async () => {
      const kept = await this.store.getFile(avatar.id);
      if (kept) return this.#showFile({ id: avatar.id }, kept);
      const res = await fetch(this.#url(blob_url(avatar.url, avatar.id))).catch(() => null);
      if (!res) throw new Error("Couldn't reach the relay.");
      if (res.status === 404) throw new Error(GONE);
      if (!res.ok) throw new Error(`The relay refused the picture (${res.status}).`);
      const sealed = await readBounded(res, avatar.size + 16).catch(() => null);
      if (!sealed) throw new Error("Couldn't reach the relay.");
      const plain = await openBlob(new Uint8Array(sealed), avatar.key, avatar.size).catch(() => {
        throw new Error(DAMAGED);
      });
      // §3.2: the picture is a JPEG or WebP image.
      const type = photoType(plain);
      if (!type) throw new Error(DAMAGED);
      const data = new Blob([/** @type {Uint8Array<ArrayBuffer>} */ (plain)], { type });
      await this.store.putFile(avatar.id, data);
      return this.#showFile({ id: avatar.id }, data);
    });
    this.#fileLoads.set(avatar.id, load);
    load
      .catch((/** @type {unknown} */ e) => {
        const why = e instanceof Error ? e.message : String(e);
        this.#fileErrors.set(avatar.id, why);
        this.opts.log?.(`picture failed: ${why}`);
      })
      .finally(() => {
        this.#fileLoads.delete(avatar.id);
        this.#emit({ type: 'file', id: avatar.id });
      });
    return load;
  }

  /** Why fetching a file failed, or null. @param {FileRef} file */
  fileError(file) {
    return this.#fileErrors.get(file.id) ?? null;
  }

  /**
   * Runs `fn` with at most two blob fetches in flight.
   * @param {() => Promise<string>} fn
   * @returns {Promise<string>}
   */
  async #withFileSlot(fn) {
    if (this.#fileActive >= 2) await new Promise((r) => this.#fileWait.push(() => r(undefined)));
    this.#fileActive++;
    try {
      return await fn();
    } finally {
      this.#fileActive--;
      this.#fileWait.shift()?.();
    }
  }

  /**
   * An object URL for a file: from this device, else fetched from the
   * relay, decrypted, and kept (§2.4). A `file` event follows when it
   * becomes available or fails.
   * @param {FileRef} file
   * @returns {Promise<string>}
   */
  loadFile(file) {
    const known = this.#fileUrls.get(file.id);
    if (known) return Promise.resolve(known);
    let load = this.#fileLoads.get(file.id);
    if (load) return load;
    this.#fileErrors.delete(file.id);
    load = this.#withFileSlot(async () => {
      const kept = await this.store.getFile(file.id);
      if (kept) return this.#showFile(file, kept);
      const res = await fetch(this.#url(blob_url(file.url, file.id))).catch(() => null);
      if (!res) throw new Error("Couldn't reach the sender's relay.");
      if (res.status === 404) throw new Error(GONE);
      if (!res.ok) throw new Error(`The relay refused to send the file (${res.status}).`);
      // A transfer cut short (the relay restarting) is not a damaged file.
      const sealed = await readBounded(res, file.size + 16).catch(() => null);
      if (!sealed) throw new Error("Couldn't reach the sender's relay.");
      /** @type {Blob} */
      let data;
      try {
        // open_blob checks the length, then decrypts.
        const plain = await openBlob(new Uint8Array(sealed), file.key, file.size);
        data = new Blob([/** @type {Uint8Array<ArrayBuffer>} */ (plain)], { type: safeType(file) });
      } catch {
        throw new Error(DAMAGED);
      }
      return this.#keepFile(file, data);
    });
    this.#fileLoads.set(file.id, load);
    load
      .catch((/** @type {unknown} */ e) => {
        const why = e instanceof Error ? e.message : String(e);
        this.#fileErrors.set(file.id, why);
        this.opts.log?.(`file failed: ${why}`);
      })
      .finally(() => {
        this.#fileLoads.delete(file.id);
        this.#emit({ type: 'file', id: file.id });
      });
    return load;
  }

  /** Stores a file's contents and returns its object URL. @param {FileRef} file @param {Blob} data */
  async #keepFile(file, data) {
    const typed = data.type === safeType(file) ? data : new Blob([data], { type: safeType(file) });
    await this.store.putFile(file.id, typed);
    return this.#showFile(file, typed);
  }

  /** @param {{ id: string }} file @param {Blob} data */
  #showFile(file, data) {
    let url = this.#fileUrls.get(file.id);
    if (!url) {
      url = URL.createObjectURL(data);
      this.#fileUrls.set(file.id, url);
    }
    return url;
  }

  /**
   * Frees the files and GIFs shown so far (a chat was left): they are
   * read from this device's store again when shown. Group pictures stay:
   * the list and the next chat's header show them at once.
   */
  releaseMedia() {
    const avatars = new Set((this.state.groups ?? []).map((g) => g.avatar?.id));
    for (const [id, url] of this.#fileUrls) {
      if (avatars.has(id)) continue;
      URL.revokeObjectURL(url);
      this.#fileUrls.delete(id);
    }
    for (const url of this.#gifUrls.values()) URL.revokeObjectURL(url);
    for (const thumb of this.#thumbs.values()) thumb.then((url) => URL.revokeObjectURL(url), () => {});
    this.#gifUrls.clear();
    this.#thumbs.clear();
  }

  /** Forgets files no message uses any more, and their transcripts. @param {string[]} ids */
  async dropFiles(ids) {
    for (const id of ids) {
      const url = this.#fileUrls.get(id);
      if (url) URL.revokeObjectURL(url);
      this.#fileUrls.delete(id);
      this.#transcripts.delete(id);
    }
    await this.store.deleteFiles(ids);
  }

  /** Transcripts by blob ID, read or being made; a failed one is dropped. @type {Map<string, Promise<string>>} */
  #transcripts = new Map();
  /** The end of the queue: one transcription at a time. @type {Promise<unknown>} */
  #transcribing = Promise.resolve();

  /**
   * A kept voice message's transcript (§7): stored on this device, else
   * made by `transcribe`, after those already queued.
   * @param {FileRef} file @param {(audio: Blob) => Promise<string>} transcribe
   * @returns {Promise<string>}
   */
  transcript(file, transcribe) {
    let t = this.#transcripts.get(file.id);
    if (!t) {
      t = this.store.getTranscript(file.id).then((kept) => {
        if (kept !== undefined) return kept;
        const run = this.#transcribing.then(async () => {
          const data = await this.store.getFile(file.id);
          if (!data) throw new Error('This file is no longer on this device.');
          const text = await transcribe(data);
          await this.store.putTranscript(file.id, text);
          return text;
        });
        this.#transcribing = run.catch(() => {});
        return run;
      });
      t.catch(() => this.#transcripts.delete(file.id));
      this.#transcripts.set(file.id, t);
    }
    return t;
  }

  /** Tells every contact this device came to the foreground or left it (§5.4). @param {boolean} online */
  presence(online) {
    const out = this.client.presence(online);
    // Leaving: a phone freezes the page right away, so send before storing,
    // as requests that outlive the page.
    if (!online) this.#pump(true);
    return this.#persist().then(() => (this.#pump(), out));
  }

  /** Tells the chat's other members this profile is typing (§5.4). @param {string} conversation */
  typing(conversation) {
    return this.#act((c) => c.typing(conversation));
  }

  /** Reacts to a message; an empty emoji removes the reaction. @param {string} conversation @param {string} target @param {string} emoji */
  react(conversation, target, emoji) {
    return this.#act((c) => c.react(conversation, target, emoji));
  }

  /**
   * Subscribes this device to Web Push with the relay's key and registers
   * it on the mailbox (§6), replacing a subscription made for another key.
   * @param {ServiceWorkerRegistration} reg
   */
  async pushOn(reg) {
    const origin = this.state.relay?.origin;
    if (!origin) throw new Error('NoRelay');
    const base = this.opts.plainHttp ? origin.replace(/^https:/, 'http:') : origin;
    const res = await fetch(`${base}/v0/push-key`);
    if (!res.ok) throw new Error("Your relay can't send notifications yet.");
    const body = await readBounded(res, 65536).catch(() => {
      throw new Error("Your relay can't send notifications yet.");
    });
    const key = /** @type {Uint8Array<ArrayBuffer>} */ (b64_decode(push_key(body)));
    let sub = await reg.pushManager.getSubscription();
    const old = sub?.options.applicationServerKey;
    if (sub && (!old || !equal(new Uint8Array(old), key))) {
      await sub.unsubscribe();
      sub = null;
    }
    // The browser's own reason ("no push service", say) means nothing to the user.
    sub ??= await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key }).catch((e) => {
      this.opts.log?.(`push subscribe failed: ${e}`);
      throw new Error("This browser can't deliver notifications while qxp is closed.");
    });
    const endpoint = sub.endpoint;
    return this.#act((c) => c.set_push(pushDevice(), endpoint));
  }

  /** Stops pushes to this device. @param {ServiceWorkerRegistration | undefined} reg */
  async pushOff(reg) {
    await (await reg?.pushManager.getSubscription())?.unsubscribe();
    return this.#act((c) => c.set_push(pushDevice(), undefined));
  }

  /**
   * Tells `author` this profile has their messages up to `target`, and has
   * read them when `read` (§5.4).
   * @param {string} conversation @param {string} author @param {string} target @param {boolean} read
   */
  receipt(conversation, author, target, read) {
    return this.#act((c) => c.receipt(conversation, author, target, read));
  }

  /** Replaces the text of an own message. @param {string} conversation @param {string} target @param {string} text */
  edit(conversation, target, text) {
    return this.#act((c) => c.edit(conversation, target, text));
  }

  /** Deletes an own message for everyone. @param {string} conversation @param {string} target */
  deleteForEveryone(conversation, target) {
    return this.#act((c) => c.delete(conversation, target));
  }

  /** @param {string | null} name @param {string[]} members @returns {Promise<string>} group ID */
  createGroup(name, members) {
    return this.#act((c) => c.create_group(name ?? undefined, members));
  }

  /** @param {string} group @param {string[]} members */
  setGroupMembers(group, members) {
    return this.#act((c) => c.set_group_members(group, members));
  }

  /** Owner: renames a group; an empty `name` clears it (§5.3). @param {string} group @param {string | null} name */
  setGroupName(group, name) {
    return this.#act((c) => c.set_group_name(group, name || undefined));
  }

  /** @param {string} group */
  joinGroup(group) {
    return this.#act((c) => c.join_group(group));
  }

  /** @param {string} group */
  leaveGroup(group) {
    return this.#act((c) => c.leave_group(group));
  }

  // --- storage --------------------------------------------------------------

  /** Commits run one after another, in call order. @type {Promise<unknown>} */
  #persisting = Promise.resolve();

  /** Stores the state with the new messages; then tells the UI. */
  #persist() {
    // Removed: the store is gone; work still in flight has nothing to save.
    if (this.#removed) return Promise.resolve();
    // The core in memory is past the failed save: saving it now would skip
    // what that one held, for good. A reload starts from the last good one.
    if (this.#failed) return Promise.reject(this.#failed);
    const now = Date.now();
    /** @type {EngineEvent[]} */
    const events = JSON.parse(this.client.take_effects()).map((/** @type {any} */ e) => {
      const { type, ...rest } = e;
      if (type === 'message') return { type, message: { ...rest, received_at: now } };
      if (type === 'group_notice') {
        const { changes, ...m } = rest;
        return { type: 'message', message: { ...m, text: '', reply_to: null, notice: changes, received_at: now } };
      }
      if (type === 'reaction' || type === 'edit' || type === 'delete') return { type: 'change', change: { kind: type, ...rest } };
      return e;
    });
    const messages = events.flatMap((e) => (e.type === 'message' ? [e.message] : []));
    const changes = events.flatMap((e) => (e.type === 'change' ? [e.change] : []));
    const receipts = events.flatMap((e) => (e.type === 'receipt' ? [e.conversation] : []));
    const state = this.client.save();
    // An idle read (the 25 s heartbeat) changes nothing: write nothing and
    // redraw nothing.
    if (!events.length && this.#saved && this.#saved.length === state.length && this.#saved.every((b, i) => b === state[i])) {
      return Promise.resolve();
    }
    const parsedState = JSON.parse(this.client.state());
    if (!this.applyChanges && changes.length) throw new Error('Engine.applyChanges is not set');
    const apply = this.applyChanges;
    const queued = performance.now();
    const run = async () => {
      const start = performance.now();
      measure('persist.wait', start - queued);
      if (this.#removed) return;
      if (this.#failed) throw this.#failed;
      const applyAt = performance.now();
      const changed = apply ? await apply(changes, messages, receipts) : [];
      measure('persist.apply', performance.now() - applyAt, { c: changes.length, m: messages.length });
      if (this.#removed) return;
      if (this.#failed) throw this.#failed;
      const commitAt = performance.now();
      const saved = this.store.commit(state, messages, changed);
      this.#saved = state.slice();
      this.state = parsedState;
      this.#loadAvatars();
      if (this.#readOrigin && this.client.origin() !== this.#readOrigin) this.#read?.abort();
      return saved.then(() => {
        if (this.#failed) throw this.#failed;
        measure('persist.commit', performance.now() - commitAt, { m: messages.length, c: changed.length, b: state.length });
        measure('persist.total', performance.now() - queued, { m: messages.length, c: changed.length });
        // Blobs expire like packets: fetch received files now (§2.4).
        for (const m of messages) if (m.file) this.loadFile(m.file).catch(() => {});
        // GIFs too, so they show offline; the sender's own go into its cache.
        for (const m of messages) if (m.gif) this.loadGif(m.gif).catch(() => {});
        for (const e of events) this.#emit(e);
        this.#emit({ type: 'changed' });
        this.#wake();
      }, (e) => {
        if (!this.#failed) {
          this.#failed = e;
          this.opts.log?.(`save failed: ${e}`);
          this.close();
          this.#emit({ type: 'save_failed' });
        }
        throw e;
      });
    };
    const out = this.#persisting.then(run, run);
    this.#persisting = out.then(
      () => undefined,
      () => undefined,
    );
    return out;
  }

  // --- network --------------------------------------------------------------

  /** A relay URL as this client reaches it. @param {string} url */
  #url(url) {
    return this.opts.plainHttp ? url.replace(/^https:/, 'http:') : url;
  }

  /** @param {Request} req @param {AbortSignal} [signal] @param {boolean} [keepalive] @returns {Promise<Response>} */
  async #http(req, signal, keepalive = false) {
    const url = this.#url(req.url);
    const parsed = new URL(url);
    const path = `/${parsed.pathname.split('/')[1] ?? ''}`;
    // A long-poll waits on the server by design: not a slow request.
    const poll = req.method === 'GET' && parsed.searchParams.has('wait');
    const t0 = performance.now();
    let status = 0;
    let size = 0;
    try {
      const res = await fetch(url, {
        method: req.method,
        headers: { ...(req.authorization ? { authorization: req.authorization } : {}), ...(req.body ? { 'content-type': 'application/cbor' } : {}) },
        body: req.body ? /** @type {Uint8Array<ArrayBuffer>} */ (b64_decode(req.body)) : undefined,
        signal,
        keepalive,
      });
      this.#note(res.status, url);
      status = res.status;
      const read = req.method === 'GET' && /\/packets(\?|$)/.test(new URL(url).pathname + new URL(url).search);
      const body = await readBounded(res, read ? bounds().read : 65536);
      size = body.length;
      return { status: res.status, body };
    } catch (e) {
      // An answer over the read bound is no proof the relay is down.
      if (!signal?.aborted && !/** @type {any} */ (e)?.tooLarge) this.#note(0, url);
      return { status: 0, body: new Uint8Array() };
    } finally {
      const name = signal?.aborted ? 'http.abort' : poll ? 'http.poll' : `http.${req.method.toLowerCase()}`;
      measure(name, performance.now() - t0, { p: path, s: status, b: size });
    }
  }

  /** Logs the relay going down or coming back. @param {number} status @param {string} url */
  #note(status, url) {
    const down = retryable(status);
    const origin = new URL(url).origin;
    if (down === this.#down && (!down || (status === this.#downStatus && origin === this.#downOrigin))) return;
    const was = this.#downOrigin;
    this.#down = down;
    this.#downStatus = down ? status : 0;
    this.#downOrigin = down ? origin : '';
    this.#emit({ type: 'down', down });
    this.opts.log?.(down ? `relay down: ${status || 'no answer'} from ${origin} on /${new URL(url).pathname.split('/')[1]}` : `relay back: ${was}`);
  }

  /**
   * Sends each lane's head request that is not in flight or waiting to
   * retry; with `keepalive`, small ones outlive the page (browsers cap
   * those at 64 KiB in all). @param {boolean} [keepalive]
   */
  #pump(keepalive = false) {
    if (this.#closed) return;
    /** @type {Request[]} */
    const reqs = JSON.parse(this.client.pending());
    for (const req of reqs) {
      if (this.#inflight.has(req.id) || (this.#retry.get(req.id)?.at ?? 0) > Date.now()) continue;
      this.#inflight.add(req.id);
      const task = this.#http(req, undefined, keepalive && (req.body?.length ?? 0) < 16384).then(async (res) => {
        this.#inflight.delete(req.id);
        if (retryable(res.status)) {
          const delay = Math.min((this.#retry.get(req.id)?.delay ?? MIN_DELAY / 2) * 2, MAX_DELAY);
          this.#retry.set(req.id, { delay, at: Date.now() + delay });
          setTimeout(() => this.#pump(), delay);
        } else {
          this.#retry.delete(req.id);
        }
        this.client.on_response(req.id, res.status, res.body);
        await this.#persist();
        this.#pump();
      });
      this.#tasks.add(task);
      task.finally(() => this.#tasks.delete(task));
    }
  }

  /** Waits until no send is in flight (retries waiting on a timer excluded). */
  async flush() {
    while (this.#tasks.size) await Promise.all([...this.#tasks]);
  }

  /**
   * One mailbox read. Returns null before the mailbox exists, else whether
   * the relay answered with success.
   * @param {number} wait seconds
   */
  async #readOnce(wait) {
    const json = this.client.read_request(wait, this.#here ? pushDevice() : undefined);
    const origin = this.client.origin();
    if (!json || !origin) return null;
    this.#read = new AbortController();
    this.#readOrigin = origin;
    const res = await this.#http(JSON.parse(json), this.#read.signal);
    this.#readOrigin = null;
    this.client.on_read(origin, res.status, res.body);
    await this.#persist();
    this.#pump();
    return res.status >= 200 && res.status < 300;
  }

  /** Sends and reads until a round changes nothing; for tests and refresh. */
  async sync() {
    for (let round = 0; round < 1000; round++) {
      const before = this.client.save();
      this.#pump();
      await this.flush();
      await this.#readOnce(0);
      await this.flush();
      if (equal(before, this.client.save())) return;
    }
  }

  /** Waits for `ms`, or less if `kick()` or a stored change comes first. @param {number} ms */
  #sleep(ms) {
    return new Promise((resolve) => {
      const t = setTimeout(done, ms);
      function done() {
        clearTimeout(t);
        resolve(undefined);
      }
      this.#wake = done;
    });
  }

  // --- devices and history (§5.2, §5.5) --------------------------------------

  /** Names this device once, as the browser and system it runs in. */
  startDevice() {
    return this.#act((c) => c.start_device(deviceName()));
  }

  /** @param {string} id @param {string} name */
  renameDevice(id, name) {
    return this.#act((c) => c.rename_device(id, name));
  }

  /** @param {string} id */
  removeDevice(id) {
    return this.#act((c) => c.remove_device(id));
  }

  /**
   * Asks device `to` for its messages from `since` on; returns the request's ID.
   * @param {string} to @param {number} since
   */
  requestHistory(to, since) {
    return this.#act((c) => c.request_history(to, since));
  }

  /** Declines a history request to this device. @param {string} request */
  declineHistory(request) {
    return this.#act((c) => c.answer_history(request, false, 0, 0));
  }

  /** Files uploaded again for history this session, so a retry skips them. @type {Set<string>} */
  #uploaded = new Set();

  /**
   * Answers a history request with yes and sends the history (§5.5): the
   * messages from `since` on in parts, and the files this device still
   * has, uploaded again to its relay. Reports progress as it uploads.
   * @param {string} request @param {(p: Progress) => void} onProgress
   */
  async sendHistory(request, onProgress) {
    const ask = this.state.history_requests.find((a) => a.id === request);
    const origin = this.state.relay?.origin;
    if (!ask || !origin) throw new Error('This request is gone.');
    const messages = (await this.store.allMessages()).filter((m) => !m.notice && m.created_at >= ask.since).sort((a, b) => a.created_at - b.created_at);
    // Only files this relay takes: a larger one would be refused (413) and
    // the whole transfer would stop half-way (§2.1).
    const limit = fileLimit(this.state.relay);
    /** @type {Map<string, { file: FileRef, data: Blob }>} */
    const files = new Map();
    for (const m of messages) {
      if (!m.file || m.deleted || files.has(m.file.id)) continue;
      if (m.file.size + 16 > limit) continue;
      const data = await this.store.getFile(m.file.id);
      if (data) files.set(m.file.id, { file: m.file, data });
    }
    const parts = /** @type {Uint8Array[]} */ (history_pack(JSON.stringify(messages), [...files.keys()], origin, limit));
    const sizes = [...files.values()].map((f) => f.file.size + 16);
    const total = parts.reduce((n, p) => n + p.length + 16, 0) + sizes.reduce((n, s) => n + s, 0);
    await this.#act((c) => c.answer_history(request, true, total, files.size));
    let done = 0;
    let file = 0;
    const report = (/** @type {number} */ partial) => onProgress({ done: done + partial, total, file, files: files.size });
    report(0);
    for (const { file: f, data } of files.values()) {
      if (!this.#uploaded.has(f.id)) {
        // The same key gives the same blob (§2.4), so the message's file stays valid.
        const sealed = await sealBlob(new Uint8Array(await data.arrayBuffer()), f.key);
        if (sealed.id === f.id) await this.#upload(sealed.id, sealed.ciphertext, report);
        this.#uploaded.add(f.id);
      }
      done += f.size + 16;
      file++;
      report(0);
    }
    /** @type {HistoryPart[]} */
    const out = [];
    for (const p of parts) {
      const size = p.length;
      const sealed = await sealBlob(p);
      await this.#upload(sealed.id, sealed.ciphertext, report);
      out.push({ id: sealed.id, key: sealed.key, url: origin, size });
      done += size + 16;
      report(0);
    }
    await this.#act((c) => c.send_history(request, JSON.stringify(out)));
  }

  /**
   * Uploads a sealed blob to this profile's relay, reporting the bytes sent.
   * @param {string} id @param {Uint8Array} ciphertext @param {(sent: number) => void} onProgress
   */
  async #upload(id, ciphertext, onProgress) {
    /** @type {{ method: string, url: string, authorization: string }} */
    const up = JSON.parse(this.client.blob_upload(id));
    const url = this.#url(up.url);
    // fetch cannot report upload progress; XMLHttpRequest can.
    if (typeof XMLHttpRequest === 'undefined') {
      const res = await fetch(url, { method: up.method, headers: { authorization: up.authorization, 'content-type': 'application/octet-stream' }, body: /** @type {Uint8Array<ArrayBuffer>} */ (ciphertext) }).catch(() => null);
      if (!res?.ok) throw new Error(res ? `The relay refused the upload (${res.status}).` : "Couldn't reach the relay.");
      return;
    }
    await new Promise((resolve, reject) => {
      const x = new XMLHttpRequest();
      x.open(up.method, url);
      x.setRequestHeader('authorization', up.authorization);
      x.setRequestHeader('content-type', 'application/octet-stream');
      x.upload.onprogress = (e) => onProgress(e.loaded);
      x.onload = () => (x.status >= 200 && x.status < 300 ? resolve(undefined) : reject(new Error(`The relay refused the upload (${x.status}).`)));
      x.onerror = () => reject(new Error("Couldn't reach the relay."));
      x.send(/** @type {Uint8Array<ArrayBuffer>} */ (ciphertext));
    });
  }

  /**
   * Fetches and opens history parts (§5.5), reporting the bytes received.
   * Fails on a part that is gone or not valid.
   * @param {HistoryPart[]} parts @param {(p: Progress) => void} onProgress
   * @returns {Promise<Message[]>} the messages, `received_at` as sent
   */
  async fetchHistory(parts, onProgress) {
    const total = parts.reduce((n, p) => n + p.size + 16, 0);
    let done = 0;
    /** @type {Message[]} */
    const out = [];
    for (const p of parts) {
      const res = await fetch(this.#url(blob_url(p.url, p.id))).catch(() => null);
      if (!res) throw new Error("Couldn't reach the relay.");
      if (res.status === 404) throw new Error('The history is no longer on the relay.');
      if (!res.ok || !res.body) throw new Error(`The relay refused the history (${res.status}).`);
      const sealed = new Uint8Array(p.size + 16);
      let at = 0;
      const reader = res.body.getReader();
      for (;;) {
        const { done: end, value } = await reader.read();
        if (end) break;
        if (at + value.length > sealed.length) throw new Error('The history is damaged.');
        sealed.set(value, at);
        at += value.length;
        onProgress({ done: done + at, total, file: 0, files: 0 });
      }
      const plain = await openBlob(sealed.subarray(0, at), p.key, p.size).catch(() => {
        throw new Error('The history is damaged.');
      });
      out.push(...JSON.parse(history_unpack(plain)));
      done += p.size + 16;
    }
    return out;
  }

  /** Keeps a file's contents on this device, as fetching it would. @param {FileRef} file @param {Blob} data */
  async storeFile(file, data) {
    await this.store.putFile(file.id, new Blob([data], { type: safeType(file) }));
  }

  /**
   * Fetches files this device does not have yet, one by one, reporting
   * how many are done; one that fails is skipped.
   * @param {FileRef[]} files @param {(p: Progress) => void} onProgress
   */
  async fetchFiles(files, onProgress) {
    const total = files.reduce((n, f) => n + f.size, 0);
    let done = 0;
    for (const [i, f] of files.entries()) {
      onProgress({ done, total, file: i, files: files.length });
      await this.loadFile(f).catch(() => {});
      done += f.size;
    }
    onProgress({ done, total, file: files.length, files: files.length });
  }

  /** Runs the send and long-poll loops until `close()`. */
  async start() {
    this.fetchMissingFiles().catch(() => {});
    this.#pump();
    let delay = MIN_DELAY;
    while (!this.#closed) {
      if (this.#away) {
        await new Promise((resolve) => (this.#back = () => resolve(undefined)));
        continue;
      }
      // A failed save closes the engine (#persist): it ends the loop here.
      const ok = await this.#readOnce(WAIT).catch(() => false);
      if (this.#closed) break;
      if (ok === null) {
        await this.#sleep(MAX_DELAY);
      } else if (ok) {
        delay = MIN_DELAY;
      } else {
        await this.#sleep(delay);
        delay = Math.min(delay * 2, MAX_DELAY);
      }
    }
  }

  /**
   * Stops reading until `back`: in the background, pushes notify, and the
   * app cannot show what it reads.
   */
  away() {
    this.#away = true;
    this.#read?.abort();
  }

  /**
   * Whether the user is at this device. While so, reads name it, and the
   * relay pushes none of this profile's devices (§6). A change restarts
   * the read, as that is what tells the relay.
   * @param {boolean} on
   */
  here(on) {
    if (on === this.#here) return;
    this.#here = on;
    this.#read?.abort();
  }

  /** Reads again after `away`. */
  back() {
    this.#away = false;
    this.#back?.();
    this.#back = null;
  }

  /** Retries now, e.g. when the page becomes visible or the network returns. */
  kick() {
    this.fetchMissingFiles().catch(() => {});
    this.#retry.clear();
    this.#read?.abort();
    this.#wake();
    this.#pump();
  }

  close() {
    this.#closed = true;
    this.#read?.abort();
    this.#wake();
  }

  /**
   * Stops and deletes this device's copy of the profile: its state, its
   * messages, and the app's local settings (localStorage `qxp.*`). The
   * profile lives on in its other devices and its recovery phrase.
   */
  async remove() {
    this.#removed = true;
    this.close();
    await this.store.destroy?.();
    for (const k of Object.keys(localStorage)) if (k.startsWith('qxp.')) localStorage.removeItem(k);
  }
}

/** This device's push ID (§6): 32 random bytes, base64url, kept per device, pushes on or not. */
function pushDevice() {
  const KEY = 'qxp.push-device';
  let id = localStorage.getItem(KEY);
  if (!id) {
    id = b64_encode(crypto.getRandomValues(new Uint8Array(32)));
    localStorage.setItem(KEY, id);
  }
  return id;
}

/**
 * The blob worker (blob-worker.js), started with the first file, and the
 * replies it owes, by call number.
 * @type {Worker | null}
 */
let worker = null;
let calls = 0;
/** @typedef {{ n: number, error?: string, id?: string, key?: string, ciphertext?: Uint8Array, plain?: Uint8Array }} Reply */
/** @type {Map<number, { resolve: (r: Reply) => void, reject: (e: Error) => void }>} */
const owed = new Map();

/** Hands blob work to the worker, its buffers moved, not copied. @param {object} msg @param {ArrayBuffer[]} transfer @returns {Promise<Reply>} */
function toWorker(msg, transfer) {
  if (!worker) {
    const w = new Worker(new URL('./blob-worker.js', import.meta.url), { type: 'module' });
    w.onmessage = (/** @type {MessageEvent<Reply>} */ e) => {
      const p = owed.get(e.data.n);
      owed.delete(e.data.n);
      if (e.data.error) p?.reject(new Error(e.data.error));
      else p?.resolve(e.data);
    };
    // A worker that cannot start fails what it owes; the next file tries again.
    w.onerror = () => {
      for (const p of owed.values()) p.reject(new Error('Could not process the file.'));
      owed.clear();
      worker = null;
    };
    worker = w;
  }
  const n = ++calls;
  const w = worker;
  return new Promise((resolve, reject) => {
    owed.set(n, { resolve, reject });
    w.postMessage({ ...msg, n }, transfer);
  });
}

/**
 * Reads a response body, refusing more than `max` bytes instead of buffering
 * it (§0.2 bounds).
 * @param {globalThis.Response} res @param {number} max @returns {Promise<Uint8Array>}
 */
async function readBounded(res, max) {
  /** @param {string} why */
  const tooLarge = (why) => Object.assign(new Error(why), { tooLarge: true });
  const len = Number(res.headers?.get('content-length') ?? '');
  if (Number.isFinite(len) && len > max) {
    res.body?.cancel?.();
    throw tooLarge('too large');
  }
  const out = new Uint8Array(max);
  let at = 0;
  if (!res.body) {
    const b = new Uint8Array(await res.arrayBuffer());
    if (b.length > max) throw tooLarge('too large');
    return b;
  }
  const reader = res.body.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (at + value.length > max) {
      reader.cancel().catch(() => {});
      throw tooLarge('too large');
    }
    out.set(value, at);
    at += value.length;
  }
  return out.subarray(0, at);
}

/**
 * Seals a file (§2.4): in the worker, so a large one does not freeze the
 * page; in place where there are no workers (the Node tests). With `key`,
 * under the file's own key again, for the same blob.
 * @param {Uint8Array} plain moved, not usable after @param {string} [key]
 * @returns {Promise<{ id: string, key: string, ciphertext: Uint8Array }>}
 */
async function sealBlob(plain, key) {
  if (typeof Worker === 'undefined') {
    const s = seal_blob(plain, key);
    const out = { id: s.id, key: s.key, ciphertext: s.take_ciphertext() };
    s.free();
    return out;
  }
  const r = await toWorker({ op: 'seal', plain, key }, [/** @type {ArrayBuffer} */ (plain.buffer)]);
  return { id: /** @type {string} */ (r.id), key: /** @type {string} */ (r.key), ciphertext: /** @type {Uint8Array} */ (r.ciphertext) };
}

/**
 * Opens a received file (§2.4), checking its length; like `sealBlob`.
 * @param {Uint8Array} sealed moved, not usable after @param {string} key @param {number} size
 * @returns {Promise<Uint8Array>}
 */
async function openBlob(sealed, key, size) {
  if (typeof Worker === 'undefined') return open_blob(sealed, key, size);
  return /** @type {Uint8Array} */ ((await toWorker({ op: 'open', sealed, key, size }, [/** @type {ArrayBuffer} */ (sealed.buffer)])).plain);
}

/** This device's default name (§5.2): its browser and system, as "Firefox · Linux". */
export function deviceName() {
  const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent;
  const app = /** @type {{ qxpApp?: boolean }} */ (globalThis).qxpApp ? 'qxp app' : /Edg\//.test(ua) ? 'Edge' : /Firefox\//.test(ua) ? 'Firefox' : /Chrome\//.test(ua) ? 'Chrome' : /Safari\//.test(ua) ? 'Safari' : 'Browser';
  const os = /iPhone/.test(ua) ? 'iPhone' : /iPad/.test(ua) ? 'iPad' : /Android/.test(ua) ? 'Android' : /Mac OS X/.test(ua) ? 'Mac' : /Windows/.test(ua) ? 'Windows' : /Linux/.test(ua) ? 'Linux' : '';
  return os ? `${app} · ${os}` : app;
}


/**
 * The type a file is kept and shown under: its own for inline media,
 * else a download, so a received file never opens as a page (§7).
 * @param {FileRef} file
 */
/** JPEG or WebP media type of picture bytes, or null (§3.2). @param {Uint8Array} b */
function photoType(b) {
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'image/jpeg';
  if (b.length >= 12 && b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 && b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50) return 'image/webp';
  return null;
}

/** @param {FileRef} file */
function safeType(file) {
  return fileKind(file) === 'file' ? 'application/octet-stream' : file.type.split(';')[0].trim().toLowerCase();
}

/** Local-storage fallback for {@link holdLock} where Web Locks are missing (§6). */
const TAB_LOCK_PREFIX = 'qxp.tab.';

/**
 * Makes this tab the only one running the profile. Resolves false if
 * another tab holds it. The lock lasts as long as the page.
 * @param {string} name
 * @returns {Promise<boolean>}
 */
export function holdLock(name = 'qxp') {
  if (!navigator.locks) {
    const key = TAB_LOCK_PREFIX + name;
    if (localStorage.getItem(key)) return Promise.resolve(false);
    localStorage.setItem(key, String(Date.now()));
    addEventListener('pagehide', () => localStorage.removeItem(key));
    console.warn('Web Locks unavailable: do not open qxp in two tabs');
    return Promise.resolve(true);
  }
  return new Promise((resolve) => {
    navigator.locks.request(name, { ifAvailable: true }, (lock) => {
      resolve(lock !== null);
      return lock ? new Promise(() => {}) : undefined;
    });
  });
}

/**
 * Asks the browser not to evict the stored data. Resolves whether it agreed.
 * @returns {Promise<boolean>}
 */
export async function persistStorage() {
  if (!navigator.storage?.persist) return false;
  try {
    return (await navigator.storage.persisted()) || (await navigator.storage.persist());
  } catch {
    return false;
  }
}
