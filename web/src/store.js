// Local storage for one profile: the core state and the messages, written
// together in one transaction after every core call (ARCHITECTURE.md), plus
// per-conversation settings that never leave the device.

/**
 * @typedef {object} Message
 * @property {string} conversation
 * @property {string} sender
 * @property {string} message_id
 * @property {number} created_at Sender's clock, for ordering in a chat.
 * @property {number} received_at This device's clock, for unread and the list.
 * @property {string} text Empty once deleted.
 * @property {string | null} reply_to
 * @property {number} [edited_at] `created_at` of the latest edit applied.
 * @property {boolean} [deleted] Deleted by its sender for everyone.
 * @property {Record<string, { emoji: string, at: number }>} [reactions]
 *   Latest reaction per profile; an empty emoji is a removed one.
 * @property {number} [rev] Bumped on every change, so views redraw it.
 */

/**
 * Local-only conversation settings.
 * @typedef {object} Meta
 * @property {boolean} [pinned]
 * @property {boolean} [muted]
 * @property {boolean} [archived]
 * @property {string} [draft]
 * @property {number} [last_read] `received_at` of the last message seen.
 * @property {Record<string, { delivered: number, read: number }>} [receipts]
 *   Per member: `created_at` of this profile's latest message they have, and
 *   have read (§5.4).
 * @property {Record<string, { at: number, read: boolean }>} [acked]
 *   Per author: `created_at` of their latest message this profile sent a
 *   receipt for, and whether it said read.
 */

/**
 * @typedef {object} Store
 * @property {() => Promise<Uint8Array | null>} load The saved core state.
 * @property {(state: Uint8Array, messages: Message[]) => Promise<void>} commit
 *   Saves the state and adds the messages in one transaction. The
 *   transaction must start before `commit` returns its promise, so commits
 *   land in call order.
 * @property {() => Promise<void>} [destroy] Deletes everything stored.
 * @property {(name: string, value: unknown) => Promise<void>} [setSetting]
 *   Keeps a device setting where the service worker can read it.
 * @property {(conversation: string) => Promise<Message[]>} messages
 *   A conversation's messages, oldest first.
 * @property {() => Promise<Message[]>} allMessages
 * @property {(messages: Message[]) => Promise<void>} deleteMessages
 * @property {(messages: Message[]) => Promise<void>} putMessages
 *   Saves changed messages over the stored ones.
 * @property {() => Promise<Map<string, Meta>>} metas
 * @property {(conversation: string, meta: Meta) => Promise<void>} setMeta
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

  async load() {
    return this.state;
  }

  /** @param {Uint8Array} state @param {Message[]} messages */
  commit(state, messages) {
    this.state = state;
    for (const m of messages) if (!this.all.has(key(m))) this.all.set(key(m), m);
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
    tx.onerror = tx.onabort = () => reject(tx.error);
  });
}

/** @implements {Store} */
export class IdbStore {
  /** @param {IDBDatabase} db @param {string} name */
  constructor(db, name) {
    this.db = db;
    this.name = name;
  }

  /** Closes the database and deletes it. */
  async destroy() {
    this.db.close();
    await result(indexedDB.deleteDatabase(this.name));
  }

  /** @param {string} name */
  static async open(name = 'qxp') {
    const req = indexedDB.open(name, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      db.createObjectStore('core');
      db.createObjectStore('meta');
      const messages = db.createObjectStore('messages', { keyPath: ['sender', 'message_id'] });
      messages.createIndex('conversation', ['conversation', 'created_at']);
    };
    return new IdbStore(await result(req), name);
  }

  async load() {
    const state = await result(this.db.transaction('core').objectStore('core').get('state'));
    return state ? new Uint8Array(state) : null;
  }

  /** @param {Uint8Array} state @param {Message[]} messages */
  commit(state, messages) {
    const tx = this.db.transaction(['core', 'messages'], 'readwrite');
    tx.objectStore('core').put(state, 'state');
    const store = tx.objectStore('messages');
    // `add` fails on a duplicate key; ignore that without aborting.
    for (const m of messages) {
      store.add(m).onerror = (e) => {
        e.preventDefault();
        e.stopPropagation();
      };
    }
    return complete(tx);
  }

  /** @param {string} conversation */
  async messages(conversation) {
    const range = IDBKeyRange.bound([conversation, -Infinity], [conversation, Infinity]);
    return result(this.db.transaction('messages').objectStore('messages').index('conversation').getAll(range));
  }

  async allMessages() {
    return result(this.db.transaction('messages').objectStore('messages').getAll());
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
  setSetting(name, value) {
    const tx = this.db.transaction('core', 'readwrite');
    tx.objectStore('core').put(value, `setting:${name}`);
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
}
