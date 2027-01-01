// Local storage for one profile: the core state and the messages, written
// together in one transaction after every core call (ARCHITECTURE.md), plus
// per-conversation settings that never leave the device.

import { chat_listed, chat_value } from '../pkg/qxp_wasm.js';
import { t } from './i18n.js';

/**
 * Device settings kept in IndexedDB so the service worker reads them too
 * (§6), named once here with what each is.
 */
/** The unread count when the app was last open: the icon badge's base. */
export const SETTING_UNREAD = 'unread';
/** `false` when notifications carry no message text. */
export const SETTING_NOTIFY_TEXT = 'notify-text';
/** The worker's rare-event log, merged into the app's (`ui.js debugLogs`). */
export const SETTING_SW_LOG = 'sw-log';
/** Prefix of the last notified position per relay origin: `notified:<origin>`. */
export const SETTING_NOTIFIED = 'notified:';

/**
 * @typedef {object} Message
 * @property {string} conversation
 * @property {string} sender
 * @property {string} message_id
 * @property {number} created_at Sender's clock, for ordering in a chat.
 * @property {number} received_at This device's clock, for unread and the list.
 * @property {string} text Empty once deleted.
 * @property {string | null} reply_to
 * @property {boolean} forwarded False, or passed on from another chat (§5.4).
 * @property {FileRef} [file] An attached file (§2.4); `text` is its caption.
 * @property {{ lat: number, lon: number, accuracy?: number }} [location] A
 *   place, in degrees and meters (§5.4); `text` is its caption.
 * @property {Gif} [gif] A GIPHY animation (§5.4); `text` is its caption.
 * @property {Card} [contact] A contact card (§5.4); `text` is its caption.
 * @property {number} [edited_at] `created_at` of the latest edit applied.
 * @property {boolean} [deleted] Deleted by its sender for everyone.
 * @property {Record<string, { emoji: string, at: number }>} [reactions]
 *   Latest reaction per profile; an empty emoji is a removed one.
 * @property {number} [rev] Bumped on every change, so views redraw it.
 * @property {GroupChange[]} [notice] Not a message: what the owner changed
 *   in a group (§5.3), worked out on this device. `sender` is the owner.
 */

/**
 * @typedef {{ kind: 'name', name: string | null } | { kind: 'avatar', set: boolean }
 *   | { kind: 'added' | 'joined' | 'gone', profile: string }} GroupChange
 */

/**
 * A text body's `file` (§5.4), bytes as base64url.
 * @typedef {object} FileRef
 * @property {string} url The relay origin holding the blob.
 * @property {string} id
 * @property {string} key
 * @property {number} size Plaintext bytes.
 * @property {string} type Media type, from the sender: not trusted.
 * @property {string} [name]
 * @property {number} [width]
 * @property {number} [height]
 * @property {number} [duration] Milliseconds.
 * @property {boolean} voice True for a recorded voice message.
 * @property {string} [thumb] A small JPEG or WebP preview.
 */

/**
 * A text body's `gif` (§5.4), with the address the core built from its ID.
 * @typedef {object} Gif
 * @property {string} id
 * @property {string} url Always https://media.giphy.com/media/{id}/200.mp4.
 * @property {number} [width]
 * @property {number} [height]
 */

/**
 * A contact card (§5.4): a profile and where it receives, enough for a
 * contact request (§3.4).
 * @typedef {object} Card
 * @property {string} profile
 * @property {string} origin
 * @property {string} mailbox
 * @property {string} [name]
 */

/** The most GIFs kept on a device, in bytes; the least recently shown go first. */
const GIF_CACHE = 100 * 1024 * 1024;

/**
 * Which cached GIFs to drop so the rest fit in `cap` bytes: the least
 * recently used first.
 * @param {{ id: string, size: number, used: number }[]} entries @param {number} cap
 * @returns {string[]}
 */
export function gifsToDrop(entries, cap) {
  let total = entries.reduce((a, e) => a + e.size, 0);
  const drop = [];
  for (const e of [...entries].sort((a, b) => a.used - b.used)) {
    if (total <= cap) break;
    drop.push(e.id);
    total -= e.size;
  }
  return drop;
}

/** Image, video, and audio types shown inline; every other file is only saved (§7). */
const INLINE = /^(image\/(jpeg|png|gif|webp|avif)|video\/(mp4|webm|quicktime|ogg)|audio\/(webm|ogg|mp4|mpeg|aac|wav|x-m4a))$/;

/**
 * How a file is shown: `image`, `video`, or `audio` inline, else `file`.
 * @param {{ type: string }} f
 * @returns {'image' | 'video' | 'audio' | 'file'}
 */
export function fileKind(f) {
  const type = f.type.split(';')[0].trim().toLowerCase();
  if (!INLINE.test(type)) return 'file';
  return /** @type {'image' | 'video' | 'audio'} */ (type.split('/')[0]);
}

/**
 * Whether a chat is in a per-chat synced setting (§5.2) now: `pinned`,
 * `muted` (for good or until a time), or `archived`. The format is the
 * core's (qxp_client_core::settings), shared with the other clients.
 * @param {Record<string, string> | undefined} settings @param {string} key @param {string} id
 */
export const listed = (settings, key, id) => chat_listed(settings?.[key] ?? '', id, Date.now());

/**
 * The value `id` is listed with in a per-chat setting whose values are data
 * (`colors`): an accent name, or undefined. The format is the core's.
 * @param {Record<string, string> | undefined} settings @param {string} key @param {string} id
 */
export const valueOf = (settings, key, id) => chat_value(settings?.[key] ?? '', id) || undefined;

/** Whether a chat is muted now. @param {Record<string, string> | undefined} settings @param {string} id */
export const isMuted = (settings, id) => listed(settings, 'muted', id);

/**
 * A message in one line, for lists and notifications.
 * @param {{ text: string, file?: FileRef, location?: object, gif?: object, contact?: Card }} m
 */
export function summary(m) {
  if (m.location) return m.text ? t('store.locationText', { text: m.text }) : t('store.location');
  if (m.gif) return m.text ? t('store.gifText', { text: m.text }) : t('store.gif');
  if (m.contact) return t('store.contact', { name: m.contact.name || t('store.someone') });
  if (!m.file) return m.text;
  const kind = fileKind(m.file);
  const label = m.file.voice
    ? t('store.voice')
    : kind === 'image'
      ? t('store.photo')
      : kind === 'video'
        ? t('store.video')
        : kind === 'audio'
          ? t('store.audio')
          : t('store.file', { name: m.file.name || t('store.unnamed') });
  return m.text ? `${label}: ${m.text}` : label;
}

/**
 * Local-only conversation settings.
 * @typedef {object} Meta
 * @property {string} [draft]
 * @property {{ online: boolean, at: number }} [presence] The contact's newest
 *   presence (§5.4), for "online" and "last seen".
 * @property {number} [last_read] `received_at` of the last message seen.
 * @property {boolean} [unread_mark] The user marked the chat unread: an
 *   empty badge on it until the chat is opened.
 * @property {Record<string, { delivered: number, read: number, log?: [number, number, number][] }>} [receipts]
 *   Per reader: how far it has the user's messages, and has read them, and
 *   when each advanced: [up to `created_at`, 0 delivered or 1 read, at].
 *   Per member: `created_at` of this profile's latest message they have, and
 *   have read (§5.4).
 * @property {Record<string, { at: number, read: boolean }>} [acked]
 *   Per author: `created_at` of their latest message this profile sent a
 *   receipt for, and whether it said read.
 */

/**
 * @typedef {object} Store
 * @property {(name: string) => Promise<unknown>} setting Reads a worker setting.
 * @property {(name: string, value: number) => Promise<number>} raiseSetting Raises a numeric setting.
 * @property {(name: string, line: string, cap: number) => Promise<void>} appendLine Appends to the worker log.
 * @property {() => Promise<Uint8Array | null>} load The saved core state.
 * @property {(state: Uint8Array, messages: Message[], changed?: Message[]) => Promise<void>} commit
 *   Saves the state, adds the new messages, and replaces the changed ones
 *   in one transaction. The
 *   transaction must start before `commit` returns its promise, so commits
 *   land in call order. Once one fails, those after it must not land: each
 *   holds the state of the one before, without its messages.
 * @property {() => Promise<void>} [destroy] Deletes everything stored.
 * @property {(name: string, value: unknown) => Promise<void>} [setDeviceSetting]
 *   Keeps a device setting in the store where the service worker can read it.
 * @property {(conversation: string) => Promise<Message[]>} messages
 *   A conversation's messages, oldest first.
 * @property {() => Promise<Message[]>} allMessages
 * @property {(conversations: string[]) => Promise<Map<string, { count: number, since: number }>>} stats
 *   Each conversation's message count and its oldest message's time, from
 *   the index keys alone.
 * @property {() => Promise<string[]>} conversations
 *   The IDs of conversations that have messages.
 * @property {(conversations: string[], me: string, lastRead: (conversation: string) => number) => Promise<Map<string, { last: Message | null, unread: number }>>} summaries
 *   Each conversation's last message and unread count, without reading its
 *   other messages.
 * @property {(since: number) => Promise<Message[]>} messagesSince
 *   Messages with `created_at` at or after `since`.
 * @property {(before: number) => Promise<Message[]>} oldMessages
 *   Messages with `received_at` before `before`.
 * @property {(id: string) => Promise<boolean>} fileUsed
 *   Whether any message still refers to this file.
 * @property {(messages: Message[]) => Promise<void>} deleteMessages
 * @property {(messages: Message[]) => Promise<void>} putMessages
 *   Saves changed messages over the stored ones.
 * @property {() => Promise<Map<string, Meta>>} metas
 * @property {(conversation: string, meta: Meta) => Promise<void>} setMeta
 * @property {(id: string) => Promise<Blob | undefined>} getFile
 *   A file's contents, by blob ID, if this device has it.
 * @property {(id: string, data: Blob) => Promise<void>} putFile
 * @property {(ids: string[]) => Promise<void>} deleteFiles
 *   Deletes files and their transcripts.
 * @property {(id: string) => Promise<string | undefined>} getTranscript
 *   A voice message's transcript (§7), by blob ID, if made on this device.
 * @property {(id: string, text: string) => Promise<void>} putTranscript
 *   Stores a transcript only while its file is kept: one made after the
 *   file was deleted would outlive it.
 * @property {(id: string) => Promise<Blob | undefined>} getGif
 *   A GIF's MP4, by GIPHY ID, if cached; marks it as just used.
 * @property {(id: string, data: Blob, cap?: number) => Promise<void>} putGif
 *   Caches a GIF, dropping the least recently used beyond `cap` bytes.
 * @property {() => Promise<string[]>} gifIds
 *   The cached GIFs' IDs, the most recently used first.
 * @property {(id: string) => Promise<Blob | undefined>} getGifThumb
 *   A cached GIF's still first frame, if kept.
 * @property {(id: string, data: Blob) => Promise<void>} putGifThumb
 *   Keeps a cached GIF's first frame; it goes with the GIF.
 * @property {() => Promise<void>} clearGifs
 *   Empties the GIF cache, stills included.
 */

/** @param {Message} m */
const key = (m) => `${m.sender}|${m.message_id}`;

/** @implements {Store} */
export class MemoryStore {
  /** @type {Uint8Array | null} */
  state = null;
  /** @type {Map<string, Message>} */
  all = new Map();
  /** @type {Map<string, Meta>} */
  meta = new Map();
  /** @type {Map<string, Blob>} */
  files = new Map();
  /** @type {Map<string, { data: Blob, size: number, used: number }>} */
  gifs = new Map();
  /** @type {Map<string, Blob>} */
  thumbs = new Map();
  /** @type {Map<string, string>} */
  transcripts = new Map();

  /** @type {Map<string, unknown>} */
  settings = new Map();

  async load() {
    return this.state;
  }

  /** @param {string} name */
  async setting(name) {
    return this.settings.get(name);
  }

  /** @param {string} name @param {unknown} value */
  async setDeviceSetting(name, value) {
    this.settings.set(name, value);
  }

  /** @param {string} name @param {number} value */
  async raiseSetting(name, value) {
    const old = Number(this.settings.get(name) ?? 0);
    if (value > old) this.settings.set(name, value);
    return old;
  }

  /** @param {string} name @param {string} line @param {number} cap */
  async appendLine(name, line, cap) {
    let text = `${typeof this.settings.get(name) === 'string' ? this.settings.get(name) : ''}${line}\n`;
    while (text.length > cap) text = text.slice(text.indexOf('\n') + 1);
    this.settings.set(name, text);
  }

  /** @param {Uint8Array} state @param {Message[]} messages @param {Message[]} [changed] */
  commit(state, messages, changed = []) {
    this.state = state;
    for (const m of messages) if (!this.all.has(key(m))) this.all.set(key(m), m);
    for (const m of changed) this.all.set(key(m), m);
    return Promise.resolve();
  }

  /** @param {string} conversation */
  async messages(conversation) {
    return [...this.all.values()]
      .filter((m) => m.conversation === conversation)
      .sort((a, b) => a.created_at - b.created_at);
  }

  async allMessages() {
    return [...this.all.values()];
  }

  /** @param {string[]} conversations @returns {Promise<Map<string, { count: number, since: number }>>} */
  async stats(conversations) {
    const want = new Set(conversations);
    /** @type {Map<string, { count: number, since: number }>} */
    const out = new Map();
    for (const m of this.all.values()) {
      if (!want.has(m.conversation)) continue;
      const s = out.get(m.conversation);
      if (s) {
        s.count++;
        if (m.created_at < s.since) s.since = m.created_at;
      } else out.set(m.conversation, { count: 1, since: m.created_at });
    }
    return out;
  }

  async conversations() {
    return [...new Set([...this.all.values()].map((m) => m.conversation))];
  }

  /**
   * @param {string[]} conversations @param {string} me
   * @param {(conversation: string) => number} lastRead
   */
  async summaries(conversations, me, lastRead) {
    /** @type {Map<string, { last: Message | null, unread: number }>} */
    const out = new Map(conversations.map((id) => [id, { last: null, unread: 0 }]));
    const reads = new Map(conversations.map((id) => [id, lastRead(id) ?? 0]));
    for (const m of this.all.values()) {
      const s = out.get(m.conversation);
      if (!s) continue;
      if (!s.last || m.created_at >= s.last.created_at) s.last = m;
      if (m.sender !== me && !m.notice && m.received_at > /** @type {number} */ (reads.get(m.conversation))) s.unread++;
    }
    return out;
  }

  /** @param {number} since */
  async messagesSince(since) {
    return [...this.all.values()].filter((m) => m.created_at >= since);
  }

  /** @param {number} before */
  async oldMessages(before) {
    return [...this.all.values()].filter((m) => m.received_at < before);
  }

  /** @param {string} id */
  async fileUsed(id) {
    return [...this.all.values()].some((m) => m.file?.id === id);
  }

  /** @param {Message[]} messages */
  async deleteMessages(messages) {
    for (const m of messages) this.all.delete(key(m));
  }

  /** @param {Message[]} messages */
  async putMessages(messages) {
    for (const m of messages) this.all.set(key(m), m);
  }

  async metas() {
    return new Map(this.meta);
  }

  /** @param {string} conversation @param {Meta} meta */
  async setMeta(conversation, meta) {
    this.meta.set(conversation, meta);
  }

  /** @param {string} id */
  async getFile(id) {
    return this.files.get(id);
  }

  /** @param {string} id @param {Blob} data */
  async putFile(id, data) {
    this.files.set(id, data);
  }

  /** @param {string[]} ids */
  async deleteFiles(ids) {
    for (const id of ids) {
      this.files.delete(id);
      this.transcripts.delete(id);
    }
  }

  /** @param {string} id */
  async getTranscript(id) {
    return this.transcripts.get(id);
  }

  /** @param {string} id @param {string} text */
  async putTranscript(id, text) {
    if (this.files.has(id)) this.transcripts.set(id, text);
  }

  /** @param {string} id */
  async getGif(id) {
    const g = this.gifs.get(id);
    if (g) g.used = Date.now();
    return g?.data;
  }

  /** @param {string} id @param {Blob} data @param {number} [cap] */
  async putGif(id, data, cap = GIF_CACHE) {
    this.gifs.set(id, { data, size: data.size, used: Date.now() });
    const entries = [...this.gifs].map(([id, g]) => ({ id, size: g.size, used: g.used }));
    for (const drop of gifsToDrop(entries, cap)) {
      this.gifs.delete(drop);
      this.thumbs.delete(drop);
    }
  }

  /** @param {string} id */
  async getGifThumb(id) {
    return this.thumbs.get(id);
  }

  async clearGifs() {
    this.gifs.clear();
    this.thumbs.clear();
  }

  /** @param {string} id @param {Blob} data */
  async putGifThumb(id, data) {
    if (this.gifs.has(id)) this.thumbs.set(id, data);
  }

  async gifIds() {
    return [...this.gifs].sort((a, b) => b[1].used - a[1].used).map(([id]) => id);
  }
}

/**
 * @template T
 * @param {IDBRequest<T>} r
 * @returns {Promise<T>}
 */
function result(r) {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

/** @param {IDBTransaction} tx @returns {Promise<void>} */
function complete(tx) {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = tx.onabort = () => reject(tx.error ?? new Error('Could not save on this device.'));
  });
}

/** @implements {Store} */
/**
 * Encrypts the saved state and decrypts it, synchronously (a commit's
 * transaction starts before it returns): the desktop app's, with its key
 * from the system keyring.
 * @typedef {{ seal: (state: Uint8Array) => Uint8Array, open: (sealed: Uint8Array) => Uint8Array }} StateCrypt
 */

/** Why a saved state does not open: it is encrypted, and the key is missing. */
export const LOCKED = 'qxp saved this profile encrypted with a key from the system keyring, and that key is not available. Unlock the keyring (or start its service) and open qxp again.';

/**
 * One line for the app's log and the service worker's: UTC time, an
 * optional source tag, and the text capped.
 * @param {string} what @param {string} [source]
 */
export function logLine(what, source = '') {
  const stamp = new Date().toISOString().slice(5, 23).replace('T', ' ');
  return `${stamp}${source ? ` ${source}` : ''} ${what.slice(0, 300).replace(/\n/g, ' ')}`;
}

export class IdbStore {
  /** Commits not finished yet, in call order. @type {Set<IDBTransaction>} */
  #commits = new Set();

  /** @param {IDBDatabase} db @param {string} name @param {StateCrypt | null} crypt */
  constructor(db, name, crypt) {
    this.db = db;
    this.name = name;
    this.crypt = crypt;
    // A newer version of the app (another tab, the service worker) waits on
    // this connection to upgrade the database: let it, and reload into it.
    db.onversionchange = () => {
      db.close();
      globalThis.location?.reload?.();
    };
  }

  /** Closes the database and deletes it. */
  async destroy() {
    // A transaction that has not finished yet (a read's success comes before
    // its completion, a commit's abort is queued) keeps the connection open,
    // and the delete request blocked: an empty readwrite transaction on every
    // store runs after all of them, and completes once they are done.
    await complete(this.db.transaction([...this.db.objectStoreNames], 'readwrite'));
    this.db.close();
    await IdbStore.destroy(this.name);
  }

  /** Deletes the database `name`; rejects while another tab or the worker still has it open. @param {string} name */
  static destroy(name) {
    return new Promise((resolve, reject) => {
      const r = indexedDB.deleteDatabase(name);
      r.onsuccess = () => resolve(undefined);
      r.onerror = () => reject(r.error);
      // Another tab or the service worker still has it open: say so rather
      // than hang. It is deleted once that connection closes.
      r.onblocked = () => reject(new Error('Close qxp in your other tabs and try again.'));
    });
  }

  /**
   * @param {string} [name]
   * @param {StateCrypt | null} [crypt] set: the state is saved encrypted,
   *   and a plain one (saved before) is read and then saved encrypted
   */
  static async open(name = 'qxp', crypt = null) {
    const req = indexedDB.open(name, 9);
    req.onupgradeneeded = (e) => {
      const db = req.result;
      if (e.oldVersion < 1) {
        db.createObjectStore('core');
        db.createObjectStore('meta');
        const messages = db.createObjectStore('messages', { keyPath: ['sender', 'message_id'] });
        messages.createIndex('conversation', ['conversation', 'created_at']);
      }
      // Version 2: file contents by blob ID (§2.4).
      if (e.oldVersion < 2) db.createObjectStore('files');
      // Version 3: GIFs by GIPHY ID, `{ data, size, used }` (§5.4); `data`
      // is the MP4's bytes (a Blob in the first ones kept).
      if (e.oldVersion < 3) db.createObjectStore('gifs');
      // Version 4: GIFs by when last used, to list them without their bytes.
      if (e.oldVersion < 4) /** @type {IDBTransaction} */ (req.transaction).objectStore('gifs').createIndex('used', 'used');
      // Version 5: each cached GIF's still first frame, its bytes, by GIPHY ID.
      if (e.oldVersion < 5) db.createObjectStore('gif-thumbs');
      // Version 7: voice message transcripts by blob ID (§7).
      if (e.oldVersion < 7) db.createObjectStore('transcripts');
      // Version 8: unread and old messages by `received_at`, files by ID.
      if (e.oldVersion < 8) {
        const messages = /** @type {IDBTransaction} */ (req.transaction).objectStore('messages');
        messages.createIndex('recent', ['conversation', 'received_at']);
        messages.createIndex('file', 'file.id');
      }
      // Version 9: permanent performance metrics (`metrics.js`).
      if (e.oldVersion < 9) {
        db.createObjectStore('metrics', { autoIncrement: true });
        db.createObjectStore('metrics-agg');
        db.createObjectStore('metrics-start', { autoIncrement: true });
      }
    };
    return new IdbStore(await result(req), name, crypt);
  }

  async load() {
    const state = await result(this.db.transaction('core').objectStore('core').get('state'));
    if (!state) return null;
    // Encrypted: `{ sealed }`; else the state's bytes.
    if (!state.sealed) return new Uint8Array(state);
    if (!this.crypt) throw new Error(LOCKED);
    return this.crypt.open(new Uint8Array(state.sealed));
  }

  /** Whether a profile is saved here: the state's key alone, not its bytes. */
  async hasState() {
    return (await result(this.db.transaction('core').objectStore('core').getKey('state'))) !== undefined;
  }

  /**
   * Stores the state with new messages and changed ones in one transaction,
   * so nothing read is lost if the page dies (§4).
   * @param {Uint8Array} state @param {Message[]} messages @param {Message[]} [changed]
   */
  commit(state, messages, changed = []) {
    const tx = this.db.transaction(['core', 'messages'], 'readwrite');
    tx.objectStore('core').put(this.crypt ? { sealed: this.crypt.seal(state) } : state, 'state');
    const store = tx.objectStore('messages');
    // `add` fails on a duplicate key; ignore that without aborting.
    for (const m of messages) {
      store.add(m).onerror = (e) => {
        const req = /** @type {IDBRequest} */ (e.target);
        if (req.error?.name === 'ConstraintError') {
          e.preventDefault();
          e.stopPropagation();
        }
      };
    }
    for (const m of changed) store.put(m);
    this.#commits.add(tx);
    const done = complete(tx);
    tx.addEventListener('complete', () => this.#commits.delete(tx));
    // At once, in the event: the ones queued behind have not run yet.
    const stop = () => {
      this.#commits.delete(tx);
      for (const t of this.#commits) {
        try {
          t.abort();
        } catch {
          // Finished already.
        }
      }
      this.#commits.clear();
    };
    tx.addEventListener('abort', stop);
    tx.addEventListener('error', stop);
    return done;
  }

  /** @param {string} conversation */
  async messages(conversation) {
    const range = IDBKeyRange.bound([conversation, -Infinity], [conversation, Infinity]);
    return result(this.db.transaction('messages').objectStore('messages').index('conversation').getAll(range));
  }

  async allMessages() {
    return result(this.db.transaction('messages').objectStore('messages').getAll());
  }

  /**
   * Each chat's message count and oldest message's time, read from the
   * conversation index's keys: nothing else is loaded.
   * @param {string[]} conversations @returns {Promise<Map<string, { count: number, since: number }>>}
   */
  async stats(conversations) {
    /** @type {Map<string, { count: number, since: number }>} */
    const out = new Map();
    await Promise.all(
      conversations.map((id) => {
        const index = this.db.transaction('messages').objectStore('messages').index('conversation');
        const range = IDBKeyRange.bound([id, -Infinity], [id, Infinity]);
        /** @type {Promise<number>} */
        const count = result(index.count(range));
        /** @type {Promise<number>} */
        const first = new Promise((resolve, reject) => {
          const req = index.openKeyCursor(range);
          req.onerror = () => reject(req.error);
          // The first key of the range: the oldest message's `created_at`.
          req.onsuccess = () => {
            const cur = req.result;
            resolve(cur ? /** @type {[string, number]} */ (cur.key)[1] : NaN);
          };
        });
        return Promise.all([count, first]).then(([n, since]) => {
          if (n) out.set(id, { count: n, since });
        });
      }),
    );
    return out;
  }

  /** The distinct conversation IDs with messages: one index key per chat. */
  #conversationIds() {
    const index = this.db.transaction('messages').objectStore('messages').index('conversation');
    return new Promise((resolve, reject) => {
      /** @type {string[]} */
      const out = [];
      const req = index.openKeyCursor();
      req.onerror = () => reject(req.error);
      req.onsuccess = () => {
        const cur = req.result;
        if (!cur) {
          resolve(out);
          return;
        }
        const id = /** @type {[string, number]} */ (cur.key)[0];
        out.push(id);
        // Past every message of this conversation.
        cur.continue([id, []]);
      };
    });
  }

  async conversations() {
    return this.#conversationIds();
  }

  /**
   * @param {string[]} conversations @param {string} me
   * @param {(conversation: string) => number} lastRead
   */
  summaries(conversations, me, lastRead) {
    const object = this.db.transaction('messages').objectStore('messages');
    const convIndex = object.index('conversation');
    const recentIndex = object.index('recent');
    /** @type {Map<string, { last: Message | null, unread: number }>} */
    const out = new Map();
    return Promise.all(
      conversations.map((id) => {
        /** @type {Promise<Message | null>} */
        const last = new Promise((resolve, reject) => {
          const req = convIndex.openCursor(IDBKeyRange.bound([id, -Infinity], [id, Infinity]), 'prev');
          req.onerror = () => reject(req.error);
          req.onsuccess = () => resolve(req.result ? req.result.value : null);
        });
        const lr = lastRead(id) ?? 0;
        /** @type {Promise<number>} */
        const unread = new Promise((resolve, reject) => {
          let n = 0;
          const req = recentIndex.openCursor(IDBKeyRange.bound([id, lr], [id, []], true, false));
          req.onerror = () => reject(req.error);
          req.onsuccess = () => {
            const cur = req.result;
            if (!cur) {
              resolve(n);
              return;
            }
            const m = /** @type {Message} */ (cur.value);
            if (m.sender !== me && !m.notice) n++;
            cur.continue();
          };
        });
        return Promise.all([last, unread]).then(([l, u]) => out.set(id, { last: l, unread: u }));
      }),
    ).then(() => out);
  }

  /** @param {number} since */
  async messagesSince(since) {
    /** @type {Message[]} */
    const out = [];
    for (const c of await this.#conversationIds()) {
      const range = IDBKeyRange.bound([c, since], [c, []]);
      out.push(...(await result(this.db.transaction('messages').objectStore('messages').index('conversation').getAll(range))));
    }
    return out;
  }

  /** @param {number} before */
  async oldMessages(before) {
    /** @type {Message[]} */
    const out = [];
    for (const c of await this.#conversationIds()) {
      const range = IDBKeyRange.bound([c, -Infinity], [c, before], false, true);
      out.push(...(await result(this.db.transaction('messages').objectStore('messages').index('recent').getAll(range))));
    }
    return out;
  }

  /** @param {string} id */
  async fileUsed(id) {
    return (await result(this.db.transaction('messages').objectStore('messages').index('file').count(id))) > 0;
  }

  /** @param {Message[]} messages */
  deleteMessages(messages) {
    const tx = this.db.transaction('messages', 'readwrite');
    for (const m of messages) tx.objectStore('messages').delete([m.sender, m.message_id]);
    return complete(tx);
  }

  /** @param {Message[]} messages */
  putMessages(messages) {
    const tx = this.db.transaction('messages', 'readwrite');
    for (const m of messages) tx.objectStore('messages').put(m);
    return complete(tx);
  }

  /**
   * A device setting the service worker needs too (it has no
   * localStorage), kept next to the core state.
   * @param {string} name
   */
  async setting(name) {
    return result(this.db.transaction('core').objectStore('core').get(`setting:${name}`));
  }

  /** @param {string} name @param {unknown} value */
  setDeviceSetting(name, value) {
    const tx = this.db.transaction('core', 'readwrite');
    tx.objectStore('core').put(value, `setting:${name}`);
    return complete(tx);
  }

  /**
   * Raises a number setting to `value` in one transaction and returns what
   * it was before: two callers at once never both get the same old value.
   * @param {string} name @param {number} value @returns {Promise<number>}
   */
  raiseSetting(name, value) {
    const tx = this.db.transaction('core', 'readwrite');
    const store = tx.objectStore('core');
    const key = `setting:${name}`;
    const get = store.get(key);
    let old = 0;
    get.onsuccess = () => {
      old = Number(get.result ?? 0);
      if (value > old) store.put(value, key);
    };
    return complete(tx).then(() => old);
  }

  /**
   * Adds a line to a text setting in one transaction, dropping its oldest
   * lines beyond `cap` characters: for the service worker's log.
   * @param {string} name @param {string} line @param {number} cap
   */
  appendLine(name, line, cap) {
    const tx = this.db.transaction('core', 'readwrite');
    const store = tx.objectStore('core');
    const key = `setting:${name}`;
    const get = store.get(key);
    get.onsuccess = () => {
      let text = `${typeof get.result === 'string' ? get.result : ''}${line}\n`;
      while (text.length > cap) text = text.slice(text.indexOf('\n') + 1);
      store.put(text, key);
    };
    return complete(tx);
  }

  async metas() {
    const tx = this.db.transaction('meta');
    const [keys, values] = await Promise.all([
      result(tx.objectStore('meta').getAllKeys()),
      result(tx.objectStore('meta').getAll()),
    ]);
    return new Map(keys.map((k, i) => [String(k), values[i]]));
  }

  /** @param {string} conversation @param {Meta} meta */
  setMeta(conversation, meta) {
    const tx = this.db.transaction('meta', 'readwrite');
    tx.objectStore('meta').put(meta, conversation);
    return complete(tx);
  }

  /** @param {string} id @returns {Promise<Blob | undefined>} */
  getFile(id) {
    return result(this.db.transaction('files').objectStore('files').get(id));
  }

  /** @param {string} id @param {Blob} data */
  putFile(id, data) {
    const tx = this.db.transaction('files', 'readwrite');
    tx.objectStore('files').put(data, id);
    return complete(tx);
  }

  /** @param {string[]} ids */
  deleteFiles(ids) {
    const tx = this.db.transaction(['files', 'transcripts'], 'readwrite');
    for (const id of ids) {
      tx.objectStore('files').delete(id);
      tx.objectStore('transcripts').delete(id);
    }
    return complete(tx);
  }

  /** @param {string} id @returns {Promise<string | undefined>} */
  getTranscript(id) {
    return result(this.db.transaction('transcripts').objectStore('transcripts').get(id));
  }

  /** @param {string} id @param {string} text */
  putTranscript(id, text) {
    const tx = this.db.transaction(['files', 'transcripts'], 'readwrite');
    const kept = tx.objectStore('files').count(id);
    kept.onsuccess = () => {
      if (kept.result) tx.objectStore('transcripts').put(text, id);
    };
    return complete(tx);
  }

  /** @param {string} id @returns {Promise<Blob | undefined>} */
  async getGif(id) {
    const tx = this.db.transaction('gifs', 'readwrite');
    const store = tx.objectStore('gifs');
    const get = store.get(id);
    /** @type {{ data: ArrayBuffer | Blob, size: number, used: number } | undefined} */
    let g;
    get.onsuccess = () => {
      g = get.result;
      if (g) store.put({ ...g, used: Date.now() }, id);
    };
    await complete(tx);
    if (!g) return undefined;
    // iOS does not play a video from a Blob read back from IndexedDB, but
    // does from one made in memory: so the bytes are kept, not the Blob.
    const bytes = g.data instanceof Blob ? await g.data.arrayBuffer() : g.data;
    return new Blob([bytes], { type: 'video/mp4' });
  }

  /** @param {string} id @param {Blob} data @param {number} [cap] */
  async putGif(id, data, cap = GIF_CACHE) {
    const bytes = await data.arrayBuffer();
    const tx = this.db.transaction(['gifs', 'gif-thumbs'], 'readwrite');
    const store = tx.objectStore('gifs');
    store.put({ data: bytes, size: data.size, used: Date.now() }, id);
    const keys = store.getAllKeys();
    const values = store.getAll();
    values.onsuccess = () => {
      const entries = values.result.map((g, i) => ({ id: String(keys.result[i]), size: g.size, used: g.used }));
      for (const drop of gifsToDrop(entries, cap)) {
        store.delete(drop);
        tx.objectStore('gif-thumbs').delete(drop);
      }
    };
    return complete(tx);
  }

  async gifIds() {
    const keys = await result(this.db.transaction('gifs').objectStore('gifs').index('used').getAllKeys());
    return keys.map(String).reverse();
  }

  /** @param {string} id @returns {Promise<Blob | undefined>} */
  async getGifThumb(id) {
    /** @type {ArrayBuffer | undefined} */
    const bytes = await result(this.db.transaction('gif-thumbs').objectStore('gif-thumbs').get(id));
    return bytes && new Blob([bytes], { type: 'image/gif' });
  }

  clearGifs() {
    const tx = this.db.transaction(['gifs', 'gif-thumbs'], 'readwrite');
    tx.objectStore('gifs').clear();
    tx.objectStore('gif-thumbs').clear();
    return complete(tx);
  }

  /** Kept only while its GIF is. @param {string} id @param {Blob} data */
  async putGifThumb(id, data) {
    const bytes = await data.arrayBuffer();
    const tx = this.db.transaction(['gifs', 'gif-thumbs'], 'readwrite');
    const has = tx.objectStore('gifs').getKey(id);
    has.onsuccess = () => {
      if (has.result !== undefined) tx.objectStore('gif-thumbs').put(bytes, id);
    };
    return complete(tx);
  }
}
