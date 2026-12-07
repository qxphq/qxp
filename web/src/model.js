// What the UI shows: the engine's state plus the stored messages and local
// conversation settings, cached in memory and kept current from engine events.

/** @typedef {import('./engine.js').Engine} Engine */
/** @typedef {import('./engine.js').Peer} Peer */
/** @typedef {import('./engine.js').Group} Group */
/** @typedef {import('./store.js').Message} Message */
/** @typedef {import('./store.js').Meta} Meta */

/**
 * @typedef {object} Conversation
 * @property {string} id
 * @property {string} title
 * @property {Peer | null} peer
 * @property {Group | null} group
 * @property {Message | null} last
 * @property {number} unread
 * @property {Meta} meta
 */

/** A short, stable label for a key nobody named. @param {string} key */
export const short = (key) => key.slice(0, 8);

export class Model {
  /** @type {Map<string, Message[]>} messages per conversation, by `created_at` */
  #messages = new Map();
  /** @type {Map<string, Meta>} */
  #meta = new Map();
  /** @type {Set<() => void>} */
  #listeners = new Set();

  /** @param {Engine} engine */
  constructor(engine) {
    this.engine = engine;
    this.store = engine.store;
    engine.on((e) => {
      if (e.type === 'message') this.#add(e.message);
      else if (e.type === 'changed') this.#changed();
    });
  }

  /** @param {Engine} engine */
  static async load(engine) {
    const m = new Model(engine);
    for (const msg of await m.store.allMessages()) m.#add(msg);
    m.#meta = await m.store.metas();
    return m;
  }

  /** @param {() => void} fn */
  onChange(fn) {
    this.#listeners.add(fn);
    return () => this.#listeners.delete(fn);
  }

  #changed() {
    for (const fn of this.#listeners) fn();
  }

  /** @param {Message} m */
  #add(m) {
    const list = this.#messages.get(m.conversation) ?? [];
    if (list.some((x) => x.sender === m.sender && x.message_id === m.message_id)) return;
    let i = list.length;
    while (i > 0 && list[i - 1].created_at > m.created_at) i--;
    list.splice(i, 0, m);
    this.#messages.set(m.conversation, list);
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

  /** A person's display name. @param {string} profile */
  name(profile) {
    if (profile === this.me) return 'You';
    return this.peer(profile)?.name || short(profile);
  }

  /** @param {string} id */
  conversation(id) {
    const group = this.group(id);
    const peer = group ? null : (this.state.peers.find((p) => p.conversation === id) ?? null);
    if (!group && !peer) return null;
    const meta = this.meta(id);
    const messages = this.messages(id);
    const lastRead = meta.last_read ?? 0;
    return /** @type {Conversation} */ ({
      id,
      title: group ? group.name || 'Group' : this.name(/** @type {Peer} */ (peer).profile),
      peer,
      group,
      last: messages.at(-1) ?? null,
      unread: messages.filter((m) => m.sender !== this.me && m.received_at > lastRead).length,
      meta,
    });
  }

  /** Chats for the list: pinned first, then by latest activity. */
  conversations() {
    const ids = [
      ...this.state.peers.filter((p) => !p.pending || this.messages(p.conversation).length).map((p) => p.conversation),
      ...this.state.groups.filter((g) => g.status === 'joined' || this.messages(g.id).length).map((g) => g.id),
    ];
    const list = /** @type {Conversation[]} */ (ids.map((id) => this.conversation(id)).filter(Boolean));
    const at = (/** @type {Conversation} */ c) => c.last?.received_at ?? 0;
    return list.sort((a, b) => Number(!!b.meta.pinned) - Number(!!a.meta.pinned) || at(b) - at(a));
  }

  /** Groups waiting for the user to join or decline. */
  invitations() {
    return this.state.groups.filter((g) => g.status === 'pending');
  }

  /** Unread messages outside muted chats. */
  totalUnread() {
    return this.conversations()
      .filter((c) => !c.meta.muted)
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
    await this.store.setMeta(conversation, meta);
    this.#changed();
  }

  /** @param {string} conversation */
  markRead(conversation) {
    const last = this.messages(conversation).at(-1);
    if (!last || last.received_at <= (this.meta(conversation).last_read ?? 0)) return;
    return this.setMeta(conversation, { last_read: last.received_at });
  }

  /** Deletes messages on this device only. @param {string} conversation @param {Message[]} messages */
  async deleteMessages(conversation, messages) {
    const gone = new Set(messages);
    this.#messages.set(conversation, this.messages(conversation).filter((m) => !gone.has(m)));
    await this.store.deleteMessages(messages);
    this.#changed();
  }

  /** Messages containing `query`, newest first. @param {string} query */
  search(query) {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    return [...this.#messages.values()]
      .flat()
      .filter((m) => m.text.toLowerCase().includes(q))
      .sort((a, b) => b.created_at - a.created_at);
  }
}
