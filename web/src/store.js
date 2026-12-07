// Local storage for one profile: the core state and the messages, written
// together in one transaction after every core call (ARCHITECTURE.md).

/**
 * @typedef {object} Message
 * @property {string} conversation
 * @property {string} sender
 * @property {string} message_id
 * @property {number} created_at
 * @property {string} text
 * @property {string | null} reply_to
 */

/**
 * @typedef {object} Store
 * @property {() => Promise<Uint8Array | null>} load The saved core state.
 * @property {(state: Uint8Array, messages: Message[]) => Promise<void>} commit
 *   Saves the state and adds the messages in one transaction. The
 *   transaction must start before `commit` returns its promise, so commits
 *   land in call order.
 * @property {(conversation: string) => Promise<Message[]>} messages
 *   A conversation's messages, oldest first.
 */

/** @implements {Store} */
export class MemoryStore {
  /** @type {Uint8Array | null} */
  state = null;
  /** @type {Map<string, Message>} */
  all = new Map();

  async load() {
    return this.state;
  }

  /** @param {Uint8Array} state @param {Message[]} messages */
  commit(state, messages) {
    this.state = state;
    for (const m of messages) {
      const key = `${m.sender}|${m.message_id}`;
      if (!this.all.has(key)) this.all.set(key, m);
    }
    return Promise.resolve();
  }

  /** @param {string} conversation */
  async messages(conversation) {
    return [...this.all.values()]
      .filter((m) => m.conversation === conversation)
      .sort((a, b) => a.created_at - b.created_at);
  }
}

/** @param {IDBRequest | IDBTransaction} r */
function done(r) {
  return new Promise((resolve, reject) => {
    if (r instanceof IDBTransaction) {
      r.oncomplete = () => resolve(undefined);
      r.onerror = r.onabort = () => reject(r.error);
    } else {
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    }
  });
}

/** @implements {Store} */
export class IdbStore {
  /** @param {IDBDatabase} db */
  constructor(db) {
    this.db = db;
  }

  /** @param {string} name */
  static async open(name = 'qxp') {
    const req = indexedDB.open(name, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      db.createObjectStore('core');
      const messages = db.createObjectStore('messages', { keyPath: ['sender', 'message_id'] });
      messages.createIndex('conversation', ['conversation', 'created_at']);
    };
    return new IdbStore(await done(req));
  }

  async load() {
    const tx = this.db.transaction('core', 'readonly');
    const state = await done(tx.objectStore('core').get('state'));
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
    return done(tx);
  }

  /** @param {string} conversation */
  async messages(conversation) {
    const tx = this.db.transaction('messages', 'readonly');
    const range = IDBKeyRange.bound([conversation, 0], [conversation, Infinity]);
    return done(tx.objectStore('messages').index('conversation').getAll(range));
  }
}
