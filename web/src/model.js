// What the UI shows: the engine's state plus the stored messages and local
// conversation settings, cached in memory and kept current from engine events.

import { BackupEncoder, BackupIndex, BackupStream, backup_file_id, backup_file_path, backup_format, backup_json, chat_list_set, chat_value_set, check_backup_file, message_change, message_history } from '../pkg/qxp_wasm.js';
import { fileKind, isMuted, listed, valueOf } from './store.js';
import { t } from './i18n.js';
import { measure } from './metrics.js';

/** How long this device keeps messages, in ms; none means for good. */
export const KEEP = 'qxp.keep-messages';

/** localStorage key: '0' when read receipts are off. */
export const READ_RECEIPTS = 'qxp.read-receipts';

/** How long "typing…" shows after the last typing event, and how often one is sent (§5.4). */
const TYPING_SHOWN = 6000;
const TYPING_EVERY = 5000;

/** localStorage key: the history this device asked for (§5.5), see `Asked`. */
const ASKED = 'qxp.history-asked';

/**
 * A history transfer's state for the UI (§5.5). `asked`: what this device
 * asked another for, kept across reloads. `sending`: an upload in progress.
 * @typedef {import('./engine.js').Progress} Progress
 * @typedef {{ request: string, device: string, status: 'waiting' | 'declined' | 'accepted' | 'receiving' | 'files' | 'done' | 'failed',
 *   bytes?: number, files?: number, parts?: import('./engine.js').HistoryPart[], fileRefs?: import('./store.js').FileRef[],
 *   progress?: Progress, added?: number, error?: string }} Asked
 * @typedef {{ request: string, progress: Progress | null, error?: string }} Sending
 */

/** Receipts remembered per reader, for the times in a message's info. */
const RECEIPT_LOG = 300;

/** @typedef {import('./engine.js').Engine} Engine */
/** @typedef {import('./engine.js').Peer} Peer */
/** @typedef {import('./engine.js').Group} Group */
/** @typedef {import('./store.js').Message} Message */
/** @typedef {import('./store.js').Meta} Meta */
/** @typedef {import('./engine.js').Change} Change */

/**
 * @typedef {object} Conversation
 * @property {string} id
 * @property {string} title
 * @property {Peer | null} peer
 * @property {Group | null} group
 * @property {string | null} photo The contact's or the group's picture.
 * @property {Message | null} last
 * @property {number} unread
 * @property {boolean} marked Marked unread by the user: an empty badge.
 * @property {Meta} meta
 */

/** @param {Message} m */
const key = (m) => `${m.sender}/${m.message_id}`;
/**
 * The conversations the state knows: every contact not removed and every group.
 * @param {import('./engine.js').State} state
 */
function knownConversations(state) {
  return new Set([...state.peers.filter((p) => !p.removed).map((p) => p.conversation), ...state.groups.map((g) => g.id)]);
}

/** A short, stable label for a key nobody named. @param {string} key */
export const short = (key) => key.slice(0, 8);

export class Model {
  /** Complete messages per loaded conversation, by `created_at`. @type {Map<string, Message[]>} */
  #messages = new Map();
  /** Conversations whose full messages are loaded. @type {Set<string>} */
  #loaded = new Set();
  /** Loading conversations by ID. @type {Map<string, Promise<Message[]>>} */
  #loading = new Map();
  /** Messages of unloaded conversations, by `sender/message_id`, so none is lost across a load. @type {Map<string, Map<string, Message>>} */
  #pending = new Map();
  /** Last message and unread count of unloaded conversations. @type {Map<string, { last: Message | null, unread: number }>} */
  #summary = new Map();
  /** Conversation IDs from the last state check, to drop messages of gone chats. @type {Set<string>} */
  #known = new Set();
  /** Conversations being dropped. @type {Set<string>} */
  #deleting = new Set();
  /** Latest unconfirmed incoming message per author, for unloaded chats. @type {Map<string, Map<string, Message>>} */
  #pendingAck = new Map();
  /** Every message held, by `sender/message_id`. @type {Set<string>} */
  #keys = new Set();
  /** @type {Map<string, Meta>} */
  #meta = new Map();
  /** Messages by file ID, for a file that arrived. @type {Map<string, Message[]>} */
  #byFile = new Map();
  /** Messages by GIF ID. @type {Map<string, Message[]>} */
  #byGif = new Map();
  /** Unread counts by loaded conversation, dropped when its messages or meta change. @type {Map<string, number>} */
  #unread = new Map();
  /** Message keys changed since the last redraw. @type {Set<string>} */
  #dirtyKeys = new Set();
  /** Conversations changed since the last redraw. @type {Set<string>} */
  #dirtyConvs = new Set();
  /** @type {Set<(changed: { keys: string[], conversations: string[] } | null) => void>} */
  #listeners = new Set();
  /** Conversations with new messages to confirm as delivered. @type {Set<string>} */
  #toConfirm = new Set();
  /** Who is typing, per conversation: profile → until when. Never stored. @type {Map<string, Map<string, number>>} */
  #typing = new Map();
  /** When this profile last said it was typing, per conversation. @type {Map<string, number>} */
  #typedAt = new Map();
  /** @type {Asked | null} */
  asked = null;
  /** @type {Sending | null} */
  sending = null;

  /** @param {Engine} engine */
  constructor(engine) {
    this.engine = engine;
    this.store = engine.store;
    engine.applyChanges = async (changes, messages = [], receipts = []) => {
      // A change or receipt needs the whole conversation in memory first.
      const convs = new Set([...changes.map((c) => c.conversation), ...receipts]);
      for (const id of convs) await this.ensure(id);
      // A change may target a message of the same batch: add the messages
      // first, as the events that do it are emitted only after saving.
      for (const m of messages) this.#add(m);
      return changes.flatMap((c) => this.#apply(c) ?? []);
    };
    engine.on((e) => {
      if (e.type === 'message') {
        this.#typing.get(e.message.conversation)?.delete(e.message.sender);
        this.#add(e.message);
        if (e.message.sender !== this.me) this.#confirmSoon(e.message);
      } else if (e.type === 'down') this.#changed();
      else if (e.type === 'change') this.#dropUnused([e.change.dropped]).catch(() => {});
      else if (e.type === 'receipt') this.#receipt(e);
      else if (e.type === 'file') this.#fileReady(e.id);
      else if (e.type === 'gif') this.#gifReady(e.id);
      else if (e.type === 'typing') this.#typingSeen(e.conversation, e.sender);
      else if (e.type === 'presence') this.#presenceSeen(e.sender, e.online, e.at);
      else if (e.type === 'seen') this.#seen(e.sender, e.at);
      else if (e.type === 'history_answer') this.#answered(e);
      else if (e.type === 'history') this.#historyArrived(e.request, e.parts);
      else if (e.type === 'changed') {
        this.#dropRemoved();
        this.#changed(true);
      }
    });
  }

  /** @param {Engine} engine */
  static async load(engine) {
    const t0 = performance.now();
    const m = new Model(engine);
    m.#meta = await m.store.metas();
    const state = m.state;
    const known = knownConversations(state);
    m.#known = new Set(known);
    const stored = new Set(await m.store.conversations());
    const summaries = await m.store.summaries([...known], m.me, (id) => m.meta(id).last_read ?? 0);
    for (const [id, s] of summaries) if (s.last || s.unread) m.#summary.set(id, s);
    m.#dropRemoved(stored);
    try {
      m.asked = JSON.parse(localStorage.getItem(ASKED) ?? 'null');
    } catch {
      m.asked = null;
    }
    // Cut short by a reload: fetch again; the parts last 7 days.
    if (m.asked?.status === 'receiving' || m.asked?.status === 'files') m.#receive();
    measure('model.load', performance.now() - t0, { c: m.#summary.size });
    return m;
  }

  /** Whether a conversation's full messages are in memory. @param {string} conversation */
  isLoaded(conversation) {
    return this.#loaded.has(conversation);
  }

  /**
   * Loads a conversation's full messages if they are not in memory yet.
   * @param {string} conversation @returns {Promise<Message[]>}
   */
  ensure(conversation) {
    if (this.#loaded.has(conversation)) return Promise.resolve(this.messages(conversation));
    let loading = this.#loading.get(conversation);
    if (!loading) {
      loading = (async () => {
        const t0 = performance.now();
        const stored = await this.store.messages(conversation);
        /** @type {Map<string, Message>} */
        const byKey = new Map();
        for (const m of stored) byKey.set(key(m), m);
        for (const [k, m] of this.#pending.get(conversation) ?? []) byKey.set(k, m);
        const list = [...byKey.values()].sort((a, b) => a.created_at - b.created_at);
        this.#pending.delete(conversation);
        this.#messages.set(conversation, list);
        this.#loaded.add(conversation);
        this.#summary.delete(conversation);
        this.#pendingAck.delete(conversation);
        for (const m of list) {
          const k = key(m);
          if (!this.#keys.has(k)) {
            this.#keys.add(k);
            this.#index(m);
          }
        }
        this.#touchConv(conversation);
        measure('model.ensure', performance.now() - t0, { c: list.length });
        return list;
      })().finally(() => this.#loading.delete(conversation));
      this.#loading.set(conversation, loading);
    }
    return loading;
  }

  // --- history (§5.5) -----------------------------------------------------

  /** When progress last redrew the UI. */
  #drawnAt = 0;
  /** The redraw queued for a burst of media, once one is. @type {ReturnType<typeof setTimeout> | null} */
  #soon = null;

  /** Redraws for progress at most every 250 ms. */
  #progressed() {
    const now = Date.now();
    if (now - this.#drawnAt < 250) return;
    this.#drawnAt = now;
    this.#changed();
  }

  /** @param {Asked | null} asked */
  #setAsked(asked) {
    this.asked = asked;
    if (asked) localStorage.setItem(ASKED, JSON.stringify({ ...asked, progress: undefined }));
    else localStorage.removeItem(ASKED);
    this.#changed();
  }

  /**
   * Asks device `device` for the messages this device would keep: all, or
   * those within its deletion period. @param {string} device
   */
  async askHistory(device) {
    const keep = Number(localStorage.getItem(KEEP)) || 0;
    const request = await this.engine.requestHistory(device, keep ? Date.now() - keep : 0);
    this.#setAsked({ request, device, status: 'waiting' });
  }

  /** Forgets the request asked, done or not. */
  clearAsked() {
    this.#setAsked(null);
  }

  /** @param {{ request: string, accepted: boolean, bytes: number, files: number }} e */
  #answered(e) {
    if (this.asked?.request !== e.request || this.asked.status !== 'waiting') return;
    this.#setAsked(e.accepted ? { ...this.asked, status: 'accepted', bytes: e.bytes, files: e.files } : { ...this.asked, status: 'declined' });
  }

  /** @param {string} request @param {import('./engine.js').HistoryPart[]} parts */
  #historyArrived(request, parts) {
    if (this.asked?.request !== request || !['waiting', 'accepted'].includes(this.asked.status)) return;
    this.#setAsked({ ...this.asked, status: 'receiving', parts });
    this.#receive();
  }

  /** Fetches the history asked for, merges it, then fetches its files. */
  async #receive() {
    const asked = this.asked;
    if (!asked?.parts) return;
    const progress = (/** @type {Progress} */ p) => {
      if (this.asked?.request === asked.request) {
        this.asked = { ...this.asked, progress: p };
        this.#progressed();
      }
    };
    try {
      let added = asked.added ?? 0;
      let refs = asked.fileRefs ?? [];
      if (asked.status === 'receiving') {
        const messages = await this.engine.fetchHistory(asked.parts, progress);
        added = await this.importHistory(messages);
        const files = new Map(messages.flatMap((m) => (m.file && !m.deleted ? [[m.file.id, m.file]] : [])));
        refs = [...files.values()];
        this.#setAsked({ ...asked, status: 'files', added, fileRefs: refs });
      }
      // Their blobs expire like any other (§2.4): fetch them now.
      const missing = [];
      for (const f of refs) if (!(await this.store.getFile(f.id))) missing.push(f);
      await this.engine.fetchFiles(missing, progress);
      this.#setAsked({ .../** @type {Asked} */ (this.asked), status: 'done', added, parts: undefined, fileRefs: undefined, progress: undefined });
    } catch (e) {
      this.#setAsked({ .../** @type {Asked} */ (this.asked), status: 'failed', error: e instanceof Error ? e.message : String(e), progress: undefined });
    }
  }

  /** Tries a failed transfer again. */
  retryAsked() {
    if (this.asked?.status !== 'failed' || !this.asked.parts) return;
    this.#setAsked({ ...this.asked, status: this.asked.added === undefined ? 'receiving' : 'files', error: undefined });
    this.#receive();
  }

  /**
   * Merges messages from another device's history (§5.5) by sender and
   * ID: new ones are added as read and without notifying, known ones take
   * a newer edit, a delete, and newer reactions. Returns how many were new.
   * @param {Message[]} messages
   */
  async importHistory(messages) {
    // Merging reads the stored messages it may replace.
    for (const c of new Set(messages.map((m) => m.conversation))) await this.ensure(c);
    const now = Date.now();
    /** @type {Message[]} */
    const added = [];
    /** @type {Message[]} */
    const changed = [];
    /** @type {string[]} */
    const dropped = [];
    /** @type {Map<string, number>} */
    const newest = new Map();
    for (const h of messages) {
      const m = this.message(h.conversation, h.sender, h.message_id);
      if (!m) {
        const msg = { ...h, received_at: Math.min(h.received_at, now), reactions: h.reactions ?? {} };
        this.#add(msg);
        added.push(msg);
        newest.set(msg.conversation, Math.max(newest.get(msg.conversation) ?? 0, msg.received_at));
        continue;
      }
      // The rule is the core's (qxp_client_core::messages, §5.5).
      const raw = message_history(JSON.stringify(m), JSON.stringify(h));
      if (!raw) continue;
      const fields = JSON.parse(raw);
      if (fields.deleted) {
        if (m.file) dropped.push(m.file.id);
        if (m.file) this.#unindex(m, 'file');
        if (m.gif) this.#unindex(m, 'gif');
        delete m.file;
        delete m.location;
        delete m.gif;
        delete m.contact;
      }
      Object.assign(m, fields);
      m.rev = (m.rev ?? 0) + 1;
      this.#touch(m);
      changed.push(m);
    }
    await this.engine.putMessages([...added, ...changed]);
    await this.#dropUnused(dropped);
    // History is not new: nothing it adds is unread.
    for (const [conversation, at] of newest) {
      if ((this.meta(conversation).last_read ?? 0) < at) await this.setMeta(conversation, { last_read: at });
    }
    this.#changed(true);
    return added.length;
  }

  /**
   * Sends this device's history for a request to it, with progress.
   * @param {string} request
   */
  async sendHistory(request) {
    if (this.sending && !this.sending.error) return;
    this.sending = { request, progress: null };
    this.#changed();
    try {
      await this.engine.sendHistory(request, (p) => {
        if (this.sending?.request === request) this.sending = { request, progress: p };
        this.#progressed();
      });
      this.sending = null;
    } catch (e) {
      this.sending = { request, progress: null, error: e instanceof Error ? e.message : String(e) };
    }
    this.#changed();
  }

  /** @param {(changed: { keys: string[], conversations: string[] } | null) => void} fn */
  onChange(fn) {
    this.#listeners.add(fn);
    return () => this.#listeners.delete(fn);
  }

  /**
   * Tells the listeners something changed. With `target`, the changed message
   * keys and conversations, so only those rows redraw; otherwise null, for a
   * full redraw. @param {boolean} [target]
   */
  #changed(target = false) {
    const changed =
      target && (this.#dirtyKeys.size || this.#dirtyConvs.size)
        ? { keys: [...this.#dirtyKeys], conversations: [...this.#dirtyConvs] }
        : null;
    this.#dirtyKeys.clear();
    this.#dirtyConvs.clear();
    for (const fn of this.#listeners) fn(changed);
  }

  /** @param {Message} m */
  #index(m) {
    if (m.file) this.#byFile.set(m.file.id, [...(this.#byFile.get(m.file.id) ?? []), m]);
    if (m.gif) this.#byGif.set(m.gif.id, [...(this.#byGif.get(m.gif.id) ?? []), m]);
  }

  /** Removes a message from a file or GIF index. @param {Message} m @param {'file' | 'gif'} what */
  #unindex(m, what) {
    const ref = what === 'file' ? m.file : m.gif;
    if (!ref) return;
    const map = what === 'file' ? this.#byFile : this.#byGif;
    const list = map.get(ref.id);
    if (!list) return;
    const rest = list.filter((x) => key(x) !== key(m));
    if (rest.length) map.set(ref.id, rest);
    else map.delete(ref.id);
  }

  /** @param {string} conversation */
  #touchConv(conversation) {
    this.#dirtyConvs.add(conversation);
    this.#unread.delete(conversation);
  }

  /** Records that `m` changed, for a redraw of its row alone. @param {Message} m */
  #touch(m) {
    this.#dirtyKeys.add(key(m));
    this.#touchConv(m.conversation);
  }

  /** @param {Message} m */
  #add(m) {
    if (this.#keys.has(key(m))) return;
    this.#keys.add(key(m));
    this.#index(m);
    if (!this.#loaded.has(m.conversation)) {
      const list = this.#pending.get(m.conversation) ?? new Map();
      list.set(key(m), m);
      this.#pending.set(m.conversation, list);
      const s = this.#summary.get(m.conversation) ?? { last: null, unread: 0 };
      if (!s.last || m.created_at >= s.last.created_at) s.last = m;
      if (m.sender !== this.me && !m.notice && m.received_at > (this.meta(m.conversation).last_read ?? 0)) s.unread++;
      this.#summary.set(m.conversation, s);
      this.#touch(m);
      return;
    }
    const list = this.#messages.get(m.conversation) ?? [];
    let i = list.length;
    while (i > 0 && list[i - 1].created_at > m.created_at) i--;
    list.splice(i, 0, m);
    this.#messages.set(m.conversation, list);
    this.#touch(m);
  }

  /** Redraws the messages showing a file that arrived or failed. @param {string} id */
  #fileReady(id) {
    let changed = false;
    for (const m of this.#byFile.get(id) ?? []) {
      m.rev = (m.rev ?? 0) + 1;
      this.#touch(m);
      changed = true;
    }
    for (const g of this.state.groups) {
      if (g.avatar?.id === id) {
        this.#touchConv(g.id);
        changed = true;
      }
    }
    if (changed) this.#changedSoon();
  }

  /** Redraws once after a burst of media arrives, not once per file. */
  #changedSoon() {
    if (this.#soon) return;
    // Each file comes back in its own task (a fetch or a decrypt), so a
    // microtask would split a burst into one render per file; a short timer
    // collects it. A single file waits this long, which nobody sees.
    this.#soon = setTimeout(() => {
      this.#soon = null;
      this.#changed(true);
    }, 50);
  }

  /** Redraws the messages showing a GIF that arrived or failed. @param {string} id */
  #gifReady(id) {
    let changed = false;
    for (const m of this.#byGif.get(id) ?? []) {
      m.rev = (m.rev ?? 0) + 1;
      this.#touch(m);
      changed = true;
    }
    if (changed) this.#changedSoon();
  }

  /** Deletes the kept contents of files no message shows any more. @param {(string | undefined)[]} ids */
  async #dropUnused(ids) {
    const unique = [...new Set(ids.filter((/** @type {string | undefined} */ id) => id))];
    if (!unique.length) return;
    /** @type {string[]} */
    const gone = [];
    for (const id of unique) if (!(await this.store.fileUsed(/** @type {string} */ (id)))) gone.push(/** @type {string} */ (id));
    if (gone.length) await this.engine.dropFiles(gone).catch(() => {});
  }

  /**
   * Applies a reaction, edit, or delete (§5.4) to the message in memory and
   * returns it, for the engine to store with the state. Changes to unknown
   * or deleted messages, and changes older than the sender's latest of the
   * same kind, are ignored. A deleted file's ID goes on `c.dropped`.
   * @param {Change} c @returns {Message | undefined}
   */
  #apply(c) {
    const m = c.kind === 'reaction' ? this.replied(c.conversation, c.target) : this.message(c.conversation, c.sender, c.target);
    if (!m) return;
    // The rule is the core's (qxp_client_core::messages, §5.4).
    const raw = message_change(JSON.stringify(m), JSON.stringify(c));
    if (!raw) return;
    const fields = JSON.parse(raw);
    if (fields.deleted) {
      c.dropped = m.file?.id;
      if (m.file) this.#unindex(m, 'file');
      if (m.gif) this.#unindex(m, 'gif');
      delete m.file;
      delete m.location;
      delete m.gif;
      delete m.contact;
    }
    Object.assign(m, fields);
    m.rev = (m.rev ?? 0) + 1;
    this.#touch(m);
    return m;
  }

  /**
   * Stores a receipt (§5.4). From a member: how far they have this
   * profile's messages, never moving back. From this profile's other
   * device: what it read there.
   * @param {{ conversation: string, sender: string, target: string, read: boolean, created_at: number }} r
   */
  #receipt(r) {
    const meta = this.meta(r.conversation);
    if (r.sender === this.me) {
      const t = this.replied(r.conversation, r.target);
      if (!t || !r.read) return;
      const acked = { ...meta.acked, [t.sender]: { at: Math.max(meta.acked?.[t.sender]?.at ?? 0, t.created_at), read: true } };
      this.setMeta(r.conversation, { acked, last_read: Math.max(meta.last_read ?? 0, t.received_at) });
      return;
    }
    const t = this.message(r.conversation, this.me, r.target);
    if (!t) return;
    const prev = meta.receipts?.[r.sender] ?? { delivered: 0, read: 0 };
    const next = { delivered: Math.max(prev.delivered, t.created_at), read: r.read ? Math.max(prev.read, t.created_at) : prev.read, log: prev.log ?? [] };
    if (next.delivered === prev.delivered && next.read === prev.read) return;
    // When it got this far, for the message info; the latest few hundred.
    next.log = [...next.log, /** @type {[number, number, number]} */ ([t.created_at, r.read ? 1 : 0, r.created_at])].slice(-RECEIPT_LOG);
    // Redraw own messages whose ticks may change.
    for (const x of this.messages(r.conversation)) if (x.sender === this.me && x.created_at > prev.read && x.created_at <= next.delivered) (x.rev = (x.rev ?? 0) + 1), this.#touch(x);
    this.setMeta(r.conversation, { receipts: { ...meta.receipts, [r.sender]: next } });
  }

  /**
   * Who has, and who has read, an own message: the peer, or the group's
   * other members.
   * @param {Message} msg
   * @returns {{ readers: string[], delivered: string[], read: string[] }}
   */
  receipts(msg) {
    const c = this.conversation(msg.conversation);
    const readers = c?.peer ? [c.peer.profile] : (c?.group?.members ?? []).filter((k) => k !== this.me);
    const got = this.meta(msg.conversation).receipts ?? {};
    return {
      readers,
      delivered: readers.filter((k) => (got[k]?.delivered ?? 0) >= msg.created_at),
      read: readers.filter((k) => (got[k]?.read ?? 0) >= msg.created_at),
    };
  }

  /**
   * When `reader` got an own message, and read it, if known: the first
   * receipt that reached it (older ones fall out of the log).
   * @param {Message} msg @param {string} reader
   */
  receiptTimes(msg, reader) {
    const log = this.meta(msg.conversation).receipts?.[reader]?.log ?? [];
    const first = (/** @type {boolean} */ read) => log.find(([upTo, r]) => upTo >= msg.created_at && (!read || r === 1))?.[2];
    return { delivered: first(false), read: first(true) };
  }

  /** Confirms new messages as delivered, once per burst. @param {Message} message */
  #confirmSoon(message) {
    const conversation = message.conversation;
    if (!this.#toConfirm.size) setTimeout(() => {
      for (const id of this.#toConfirm) this.#ack(id, false);
      this.#toConfirm.clear();
    }, 1000);
    this.#toConfirm.add(conversation);
    if (!this.#loaded.has(conversation) && !message.notice) {
      const latest = this.#pendingAck.get(conversation) ?? new Map();
      const prev = latest.get(message.sender);
      if (!prev || message.created_at >= prev.created_at) latest.set(message.sender, message);
      this.#pendingAck.set(conversation, latest);
    }
  }

  /**
   * Sends each author in a conversation one receipt for their latest
   * message, unless one already covers it. Failures (blocked, left) are
   * ignored: receipts are a courtesy.
   * @param {string} conversation @param {boolean} read
   */
  #ack(conversation, read) {
    if (read && localStorage.getItem(READ_RECEIPTS) === '0') read = false;
    /** @type {Map<string, Message>} */
    const latest = new Map();
    if (this.#loaded.has(conversation)) {
      for (const x of this.messages(conversation)) if (x.sender !== this.me && !x.notice) latest.set(x.sender, x);
    } else {
      for (const x of this.#pendingAck.get(conversation)?.values() ?? []) latest.set(x.sender, x);
      const last = this.#summary.get(conversation)?.last;
      if (last && last.sender !== this.me && !last.notice) {
        const prev = latest.get(last.sender);
        if (!prev || last.created_at >= prev.created_at) latest.set(last.sender, last);
      }
      this.#pendingAck.delete(conversation);
    }
    const acked = { ...this.meta(conversation).acked };
    let sent = false;
    for (const [author, x] of latest) {
      const done = acked[author];
      if (done && done.at >= x.created_at && (done.read || !read)) continue;
      this.engine.receipt(conversation, author, x.message_id, read).catch(() => {});
      acked[author] = { at: x.created_at, read };
      sent = true;
    }
    if (sent) this.setMeta(conversation, { acked });
  }

  /**
   * A message's reactions, most given first: emoji, who gave it.
   * @param {Message} m
   * @returns {{ emoji: string, from: string[] }[]}
   */
  reactions(m) {
    /** @type {Map<string, string[]>} */
    const by = new Map();
    for (const [who, r] of Object.entries(m.reactions ?? {})) if (r.emoji) by.set(r.emoji, [...(by.get(r.emoji) ?? []), who]);
    return [...by].map(([emoji, from]) => ({ emoji, from })).sort((a, b) => b.from.length - a.from.length);
  }

  get state() {
    return this.engine.state;
  }

  get me() {
    return this.state.profile;
  }

  /** @param {string} profile */
  peer(profile) {
    return this.state.peers.find((p) => p.profile === profile) ?? null;
  }

  /** @param {string} id */
  group(id) {
    return this.state.groups.find((g) => g.id === id) ?? null;
  }

  /** A person's picture (base64url), if they set one. @param {string} profile */
  photo(profile) {
    return profile === this.me ? this.state.avatar : (this.peer(profile)?.avatar ?? null);
  }

  /** A person's display name. @param {string} profile */
  name(profile) {
    if (profile === this.me) return t('model.you');
    return this.peer(profile)?.name || short(profile);
  }

  /** A group notice's lines (§5.3), one per change. @param {Message} msg */
  notice(msg) {
    const by = this.name(msg.sender);
    return (msg.notice ?? []).map((c) => {
      if (c.kind === 'name') return c.name ? t('model.renamed', { by, name: c.name }) : t('model.unnamed', { by });
      if (c.kind === 'avatar') return c.set ? t('model.photoSet', { by }) : t('model.photoRemoved', { by });
      const who = this.name(c.profile);
      if (c.kind === 'added') return t('model.added', { by, who });
      if (c.kind === 'joined') return t('model.joined', { who });
      return c.profile === this.me ? t('model.youLeft') : t('model.left', { who });
    });
  }

  /** @param {string} id */
  conversation(id) {
    const group = this.group(id);
    const peer = group ? null : (this.state.peers.find((p) => p.conversation === id && !p.removed) ?? null);
    if (!group && !peer) return null;
    const meta = this.meta(id);
    let last;
    let unread;
    if (this.#loaded.has(id)) {
      const messages = this.messages(id);
      last = messages.at(-1) ?? null;
      unread = this.#unread.get(id);
      if (unread === undefined) {
        const lastRead = meta.last_read ?? 0;
        unread = messages.filter((m) => m.sender !== this.me && !m.notice && m.received_at > lastRead).length;
        this.#unread.set(id, unread);
      }
    } else {
      const s = this.#summary.get(id);
      last = s?.last ?? null;
      unread = s?.unread ?? 0;
    }
    return /** @type {Conversation} */ ({
      id,
      title: group ? group.name || 'Group' : this.name(/** @type {Peer} */ (peer).profile),
      peer,
      group,
      photo: (group ? (group.avatar ? this.engine?.groupAvatarUrl(group.avatar) : null) : peer?.avatar) ?? null,
      last,
      unread,
      marked: !!meta.unread_mark,
      meta,
    });
  }

  /** Whether a conversation has any messages. @param {string} conversation */
  hasMessages(conversation) {
    if (this.#loaded.has(conversation)) return this.messages(conversation).length > 0;
    return (this.#summary.get(conversation)?.last ?? null) !== null;
  }

  /** Chats for the list: pinned first, then by latest activity. */
  conversations() {
    const ids = [
      ...this.state.peers.filter((p) => !p.removed && (p.can_send || this.hasMessages(p.conversation))).map((p) => p.conversation),
      ...this.state.groups.filter((g) => g.status === 'joined' || this.hasMessages(g.id)).map((g) => g.id),
    ];
    const list = /** @type {Conversation[]} */ (ids.map((id) => this.conversation(id)).filter(Boolean));
    const at = (/** @type {Conversation} */ c) => c.last?.received_at ?? 0;
    const pinned = new Set(list.filter((c) => this.isPinned(c.id)).map((c) => c.id));
    return list.sort((a, b) => Number(pinned.has(b.id)) - Number(pinned.has(a.id)) || at(b) - at(a));
  }

  // Pinned, muted, and archived chats are the same on all the user's
  // devices: per-chat synced settings (§5.2).

  /** @param {string} id */
  isPinned(id) {
    return listed(this.state.settings, 'pinned', id);
  }

  /** @param {string} id @param {boolean} on */
  setPinned(id, on) {
    return this.#list('pinned', id, on ? '' : null);
  }

  /** @param {string} id */
  isMuted(id) {
    return isMuted(this.state.settings, id);
  }

  /** Mutes a chat for good (true), until a time (ms), or not (false). @param {string} id @param {boolean | number} until */
  setMuted(id, until) {
    return this.#list('muted', id, until === false ? null : until === true ? '' : String(until));
  }

  /** @param {string} id */
  isArchived(id) {
    return listed(this.state.settings, 'archived', id);
  }

  /** @param {string} id @param {boolean} on */
  setArchived(id, on) {
    return this.#list('archived', id, on ? '' : null);
  }

  /**
   * Lists a chat in a per-chat setting with `value`, or unlists it (null);
   * drops mutes that ended. @param {string} key @param {string} id @param {string | null} value
   */
  #list(key, id, value) {
    return this.engine.setSetting(key, chat_list_set(this.state.settings?.[key] ?? '', id, value ?? undefined, Date.now()) ?? null);
  }

  // The user's own bubble color in a chat is synced too (§5.2 `colors`).

  /** @param {string} id conversation */
  color(id) {
    return valueOf(this.state.settings, 'colors', id);
  }

  /** @param {string} id conversation @param {string | null} name an accent name, or null for none */
  setColor(id, name) {
    return this.engine.setSetting('colors', chat_value_set(this.state.settings?.colors ?? '', id, name ?? undefined) ?? null);
  }

  /** Groups waiting for the user to join or decline: pending and listing them. */
  invitations() {
    return this.state.groups.filter((g) => g.status === 'pending' && g.listed);
  }

  /** People asking to become contacts (§3.4). */
  requests() {
    return this.state.requests ?? [];
  }

  /** Unread messages outside muted chats. */
  totalUnread() {
    return this.conversations()
      .filter((c) => !this.isMuted(c.id))
      .reduce((n, c) => n + c.unread, 0);
  }

  /** @param {string} conversation */
  messages(conversation) {
    return this.#messages.get(conversation) ?? [];
  }

  /** @param {string} conversation @param {string} sender @param {string} id */
  message(conversation, sender, id) {
    return this.messages(conversation).find((m) => m.sender === sender && m.message_id === id) ?? null;
  }

  /** The message a reply points to, by ID alone. @param {string} conversation @param {string} id */
  replied(conversation, id) {
    return this.messages(conversation).find((m) => m.message_id === id) ?? null;
  }

  /** @param {string} conversation @returns {Meta} */
  meta(conversation) {
    return this.#meta.get(conversation) ?? {};
  }

  /** @param {string} conversation @param {Meta} patch */
  async setMeta(conversation, patch) {
    const meta = { ...this.meta(conversation), ...patch };
    this.#meta.set(conversation, meta);
    await this.engine.saveMeta(conversation, meta);
    this.#touchConv(conversation);
    this.#changed(true);
  }

  /**
   * The chat was opened: its unread messages and its unread mark are
   * cleared. @param {string} conversation
   */
  markRead(conversation) {
    const meta = this.meta(conversation);
    const last = this.#loaded.has(conversation) ? this.messages(conversation).at(-1) : this.#summary.get(conversation)?.last;
    const fresh = !!last && last.received_at > (meta.last_read ?? 0);
    if (!fresh && !meta.unread_mark) return;
    if (fresh && last) {
      this.#ack(conversation, true);
      if (!this.#loaded.has(conversation)) {
        const s = this.#summary.get(conversation);
        if (s) {
          s.unread = 0;
          this.#summary.set(conversation, s);
        }
      }
    }
    return this.setMeta(conversation, { unread_mark: undefined, ...(fresh && last ? { last_read: last.received_at } : {}) });
  }

  /**
   * Marks a chat unread (true), for an empty badge until it is opened.
   * @param {string} id conversation @param {boolean} on
   */
  setMarkedUnread(id, on) {
    return this.setMeta(id, { unread_mark: on ? true : undefined });
  }

  /**
   * Messages that arrived on this device more than `ms` ago, by chat: by
   * arrival, so a message that waited on the relay does not go at once.
   * @param {number} ms @returns {Promise<[string, Message[]][]>}
   */
  async older(ms) {
    const cutoff = Date.now() - ms;
    /** @type {Map<string, Message[]>} */
    const by = new Map();
    for (const m of await this.store.oldMessages(cutoff)) by.set(m.conversation, [...(by.get(m.conversation) ?? []), m]);
    return [...by];
  }

  /** Deletes messages older than this device keeps them (KEEP), if set. */
  async prune() {
    const t0 = performance.now();
    const ms = Number(localStorage.getItem(KEEP));
    if (!(ms > 0)) return;
    const old = await this.older(ms);
    for (const [c, list] of old) await this.deleteMessages(c, list);
    const count = old.reduce((n, [, l]) => n + l.length, 0);
    measure('model.prune', performance.now() - t0, { c: count });
    if (old.length) this.engine.opts.log?.(`deleted ${count} old messages`);
  }

  /** Deletes messages on this device only. @param {string} conversation @param {Message[]} messages */
  async deleteMessages(conversation, messages) {
    const gone = new Set(messages.map(key));
    for (const m of messages) {
      this.#keys.delete(key(m));
      if (m.file) this.#unindex(m, 'file');
      if (m.gif) this.#unindex(m, 'gif');
    }
    if (this.#loaded.has(conversation)) {
      this.#messages.set(conversation, this.messages(conversation).filter((m) => !gone.has(key(m))));
    } else {
      const pending = this.#pending.get(conversation);
      if (pending) {
        for (const k of gone) pending.delete(k);
        if (!pending.size) this.#pending.delete(conversation);
      }
    }
    this.#touchConv(conversation);
    await this.engine.deleteMessages(messages);
    if (!this.#loaded.has(conversation)) await this.#refreshSummary(conversation);
    await this.#dropUnused(messages.map((m) => m.file?.id));
    this.#changed();
  }

  /** Re-reads an unloaded conversation's last message and unread count. @param {string} conversation */
  async #refreshSummary(conversation) {
    const summaries = await this.store.summaries([conversation], this.me, (id) => this.meta(id).last_read ?? 0);
    const s = summaries.get(conversation);
    if (s && (s.last || s.unread)) this.#summary.set(conversation, s);
    else this.#summary.delete(conversation);
  }

  /** Keeps a contact's newest presence (§5.4). @param {string} sender @param {boolean} online @param {number} at */
  #presenceSeen(sender, online, at) {
    const conv = this.peer(sender)?.conversation;
    if (!conv || (this.meta(conv).presence?.at ?? 0) >= at) return;
    this.setMeta(conv, { presence: { online, at } }).catch(() => {});
  }

  /** Moves a contact's last seen forward to an event it sent `at`, keeping whether it is online (§5.4). @param {string} sender @param {number} at */
  #seen(sender, at) {
    const conv = this.peer(sender)?.conversation;
    if (!conv) return;
    const p = this.meta(conv).presence;
    if ((p?.at ?? 0) >= at) return;
    this.setMeta(conv, { presence: { online: p?.online ?? false, at } }).catch(() => {});
  }

  /** @param {string} conversation @param {string} sender */
  #typingSeen(conversation, sender) {
    const now = Date.now();
    const who = this.#typing.get(conversation) ?? new Map();
    who.set(sender, now + TYPING_SHOWN);
    this.#typing.set(conversation, who);
    this.#touchConv(conversation);
    this.#changed(true);
    // Gone again unless another arrives.
    setTimeout(() => {
      if ((who.get(sender) ?? 0) <= Date.now()) {
        who.delete(sender);
        this.#touchConv(conversation);
        this.#changed(true);
      }
    }, TYPING_SHOWN + 50);
  }

  /** Who is typing in a chat now: their profile keys. @param {string} conversation */
  typers(conversation) {
    const now = Date.now();
    return [...(this.#typing.get(conversation) ?? new Map())].filter(([, until]) => until > now).map(([k]) => k);
  }

  /**
   * Who is typing in a chat now, as a short line, or '' for nobody.
   * @param {string} conversation
   */
  typing(conversation) {
    const who = this.typers(conversation);
    if (!who.length) return '';
    if (!this.group(conversation)) return t('model.typing');
    if (who.length === 1) return t('model.typingOne', { name: this.name(who[0]) });
    if (who.length === 2) return t('model.typingTwo', { name: this.name(who[0]), other: this.name(who[1]) });
    return t('model.typingMany');
  }

  /**
   * Says this profile is typing in a chat, at most every few seconds; not
   * when read receipts are off (§5.4). @param {string} conversation
   */
  sendTyping(conversation) {
    if (localStorage.getItem(READ_RECEIPTS) === '0') return;
    const now = Date.now();
    if (now - (this.#typedAt.get(conversation) ?? 0) < TYPING_EVERY) return;
    this.#typedAt.set(conversation, now);
    this.engine.typing(conversation).catch(() => {});
  }

  /**
   * Drops messages of removed contacts and chats the state no longer knows.
   * With `stored`, the conversation IDs the store held at load, to find old
   * orphans without reading every message.
   * @param {Set<string> | null} [stored]
   */
  #dropRemoved(stored = null) {
    const state = this.state;
    const known = knownConversations(state);
    const gone = new Set();
    for (const id of this.#known) if (!known.has(id)) gone.add(id);
    for (const p of state.peers) if (p.removed) gone.add(p.conversation);
    if (stored) for (const id of stored) if (!known.has(id)) gone.add(id);
    this.#known = known;
    for (const id of gone) {
      if (!this.#loaded.has(id) && !this.#summary.has(id) && !this.#pending.has(id) && !(stored?.has(id) ?? false)) continue;
      this.#deleteConversation(id).catch(() => {});
    }
  }

  /** Deletes every message of a conversation on this device. @param {string} conversation */
  async #deleteConversation(conversation) {
    if (this.#deleting.has(conversation)) return;
    this.#deleting.add(conversation);
    try {
      let messages;
      if (this.#loaded.has(conversation)) messages = [...this.messages(conversation)];
      else {
        /** @type {Map<string, Message>} */
        const byKey = new Map((await this.store.messages(conversation)).map((m) => [key(m), m]));
        for (const [k, m] of this.#pending.get(conversation) ?? []) byKey.set(k, m);
        messages = [...byKey.values()];
      }
      if (!messages.length) {
        this.#summary.delete(conversation);
        return;
      }
      await this.deleteMessages(conversation, messages);
    } finally {
      this.#deleting.delete(conversation);
    }
  }

  /**
   * An encrypted backup of every message and file on this device (Settings,
   * desktop app). Files not here yet are fetched first, while their blobs may
   * still be on the relay (§2.4). The passphrase is required; names and contents
   * are encrypted, and version 1 plaintext tars are not readable.
   * @param {string} passphrase @param {(p: Progress) => void} onProgress @returns {Promise<Blob>}
   */
  async backup(passphrase, onProgress) {
    const format = backupFormat();
    const random = crypto.getRandomValues(new Uint8Array(28));
    const encoder = new BackupEncoder(passphrase, random.slice(0, 16), random.slice(16));
    const parts = /** @type {BlobPart[]} */ ([encoder.header]);
    const add = (/** @type {Uint8Array} */ bytes) => {
      if (bytes.length) parts.push(/** @type {Uint8Array<ArrayBuffer>} */ (bytes));
    };
    const entry = async (/** @type {string} */ name, /** @type {Blob} */ data) => {
      add(encoder.entry(name, data.size));
      for (let at = 0; at < data.size; at += format.dataChunk) {
        const bytes = new Uint8Array(await data.slice(at, Math.min(at + format.dataChunk, data.size)).arrayBuffer());
        add(encoder.data(bytes));
      }
    };
    try {
      const messages = (await this.store.allMessages()).filter((m) => !m.notice).sort((a, b) => a.created_at - b.created_at);
      const refs = new Map(messages.flatMap((m) => (m.file && !m.deleted ? [[m.file.id, m.file]] : [])));
      const missing = [];
      for (const f of refs.values()) if (!(await this.store.getFile(f.id))) missing.push(f);
      await this.engine.fetchFiles(missing, onProgress);
      const chats = [...new Set(messages.map((m) => m.conversation))].map((id) => ({ id, title: this.conversation(id)?.title ?? '' }));
      const doc = backup_json(JSON.stringify(messages), JSON.stringify(chats), Date.now());
      await entry('messages.json', new Blob([doc]));
      for (const f of refs.values()) {
        const data = await this.store.getFile(f.id);
        if (data) await entry(backup_file_path(f.id, f.name ?? undefined), data);
      }
      add(encoder.finish());
      return new Blob(parts, { type: 'application/octet-stream' });
    } finally {
      encoder.free();
    }
  }

  /**
   * Restores an encrypted backup (backup()): its messages merge like history
   * from another device (§5.5), and its files this device does not have are
   * kept locally. The whole stream is authenticated before messages merge.
   * Returns how many messages were new. Plaintext version 1 tars are refused.
   * @param {Blob} tar @param {string} passphrase @param {(p: Progress) => void} onProgress
   */
  async restore(tar, passphrase, onProgress) {
    const format = backupFormat();
    if (tar.size < format.header + 4 + format.tag + 1) throw new Error('This is not an encrypted qxp backup.');
    const fail = () => new Error('This is not an encrypted qxp backup or the passphrase is wrong.');
    /** @type {Map<string, import('./store.js').FileRef>} */
    const refs = new Map();
    let total = 0;
    let done = 0;
    let file = 0;
    let filesTotal = 0;

    // Pass one authenticates everything and reads only the messages document
    // and file metadata. Pass two keeps at most one decrypted file in memory.
    // Nothing is written locally until the first pass has reached the end.
    const scan = async (/** @type {boolean} */ writeFiles) => {
      const stream = new BackupStream(passphrase);
      const index = new BackupIndex();
      let cursor = 0;
      /** @type {Message[] | null} */
      let messages = null;
      /** @type {Set<string>} */
      const seen = new Set();
      /** @type {{ name: string, size: number, done: number, id: string | null, parts: Uint8Array<ArrayBuffer>[] } | null} */
      let current = null;
      let gotMessages = false;
      const nextRecord = async () => {
        for (;;) {
          let value;
          try {
            value = stream.take();
          } catch {
            throw fail();
          }
          if (value !== undefined) return value;
          if (cursor >= tar.size) {
            try {
              stream.finish();
            } catch {
              throw fail();
            }
            return null;
          }
          const size = Math.min(format.chunk, tar.size - cursor);
          const bytes = new Uint8Array(await tar.slice(cursor, cursor + size).arrayBuffer());
          cursor += size;
          try {
            stream.feed(bytes);
          } catch {
            throw fail();
          }
        }
      };
      const finishEntry = async () => {
        if (!current || current.done !== current.size) throw fail();
        const messagesEntry = current.name === 'messages.json';
        const keep = messagesEntry || writeFiles;
        const data = keep ? new Blob(current.parts) : null;
        if (messagesEntry) {
          if (gotMessages) throw fail();
          gotMessages = true;
          try {
            const parsed = JSON.parse(index.messages(await /** @type {Blob} */ (data).text()));
            if (!writeFiles) {
              messages = parsed;
              for (const m of /** @type {Message[]} */ (parsed)) if (m.file && !m.deleted) refs.set(m.file.id, m.file);
            }
          } catch {
            throw fail();
          }
        } else {
          const id = current.id;
          const ref = id && refs.get(id);
          if (!gotMessages || !id || !ref || seen.has(id)) throw fail();
          seen.add(id);
          if (writeFiles) {
            try {
              check_backup_file(id, ref.key, new Uint8Array(await /** @type {Blob} */ (data).arrayBuffer()));
            } catch {
              throw fail();
            }
            if (!(await this.store.getFile(id))) await this.engine.storeFile(ref, /** @type {Blob} */ (data));
            done += current.size;
            file += 1;
            onProgress({ done, total, file: Math.max(0, file - 1), files: filesTotal });
          }
        }
        current = null;
      };
      try {
        for (;;) {
          const value = await nextRecord();
          if (value === null) {
            try {
              stream.finish();
            } catch {
              throw fail();
            }
            if (cursor !== tar.size || current || !gotMessages) throw fail();
            break;
          }
          if (value.name !== undefined) {
            if (current) await finishEntry();
            if (value.size > Number.MAX_SAFE_INTEGER) throw fail();
            let role;
            try {
              role = index.entry(value.name, value.size);
            } catch {
              throw fail();
            }
            current = { name: value.name, size: value.size, done: 0, id: role === 'messages' ? null : role, parts: [] };
            if (current.size === 0) await finishEntry();
          } else if (value.data instanceof Uint8Array) {
            if (!current || current.done + value.data.length > current.size) throw fail();
            if (writeFiles || current.name === 'messages.json') {
              current.parts.push(/** @type {Uint8Array<ArrayBuffer>} */ (value.data));
            }
            current.done += value.data.length;
            if (current.done === current.size) await finishEntry();
          } else throw fail();
        }
        const present = [...refs.keys()].filter((id) => index.seen(id));
        return { messages, present };
      } finally {
        stream.free();
        index.free();
      }
    };

    const first = await scan(false);
    if (!first.messages) throw fail();
    const present = new Set(first.present);
    filesTotal = present.size;
    total = [...refs.values()].filter((f) => present.has(f.id)).reduce((n, f) => n + f.size, 0);
    await scan(true);
    onProgress({ done, total, file: filesTotal, files: filesTotal });
    return await this.importHistory(/** @type {Message[]} */ (first.messages));
  }

  /**
   * Messages containing `query`, newest first, read from the store so chats
   * not opened on this start are found too. @param {string} query
   * @returns {Promise<Message[]>}
   */
  async search(query) {
    const t0 = performance.now();
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const found = (await this.store.allMessages())
      .filter((m) => !m.deleted && !m.notice && m.text.toLowerCase().includes(q))
      .sort((a, b) => b.created_at - a.created_at);
    measure('model.search', performance.now() - t0, { c: found.length });
    return found;
  }
}

/**
 * A message's key: its sender and ID. @param {Message} m
 */
export const msgKey = (m) => `${m.sender}.${m.message_id}`;

/** Photos sent this close together are one gallery, in ms. */
export const GALLERY_GAP = 60_000;

/**
 * Whether a message is a picture a gallery can hold: a picture with nothing
 * else on it — no reply, forward, reaction, or the like. A caption may sit
 * on the last picture of the run, and on no other (`rows`).
 * @param {Message} msg
 */
const galleryPhoto = (msg) =>
  !msg.notice &&
  !msg.deleted &&
  !!msg.file &&
  fileKind(msg.file) === 'image' &&
  !msg.reply_to &&
  !msg.forwarded &&
  !msg.contact &&
  !msg.location &&
  !msg.gif &&
  !Object.values(msg.reactions ?? {}).some((r) => r.emoji);

/** A row to show: one message, or the pictures of a gallery. @typedef {{ key: string, msgs: Message[] }} Row */

/**
 * A chat's messages as the rows to show: a message, or the pictures one
 * person sent one after another within a minute, as one gallery. A caption
 * ends the run, so only the last picture may have one. `hidden` marks
 * pictures kept behind frost; they break a run instead of showing.
 * @param {Message[]} msgs @param {(msg: Message) => boolean} [hidden]
 * @returns {Row[]}
 */
export function rows(msgs, hidden = () => false) {
  /** @type {Row[]} */
  const out = [];
  for (const msg of msgs) {
    const last = out[out.length - 1];
    const prev = last?.msgs[last.msgs.length - 1];
    if (
      prev &&
      prev.sender === msg.sender &&
      msg.created_at - prev.created_at <= GALLERY_GAP &&
      galleryPhoto(prev) &&
      !prev.text &&
      galleryPhoto(msg) &&
      !hidden(prev) &&
      !hidden(msg)
    )
      last.msgs.push(msg);
    else out.push({ key: msgKey(msg), msgs: [msg] });
  }
  return out;
}

/** The shared encrypted-backup framing, read lazily after WASM is initialized. */
let backupFormatCache;
function backupFormat() {
  return (backupFormatCache ??= JSON.parse(backup_format()));
}
