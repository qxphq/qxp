// The model's change events under Node (scripts/test-web.sh): a change names
// the messages and conversations it touched, so only their rows redraw.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { generateKeyPairSync } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { b64_encode, initSync } from '../pkg/qxp_wasm.js';
import { bounds, fileLimit } from '../src/engine.js';
import { MemoryStore } from '../src/store.js';
import { Model } from '../src/model.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

/** A valid 32-byte profile key, as base64url. */
const profileKey = () => b64_encode(new Uint8Array(generateKeyPairSync('ed25519').publicKey.export({ format: 'der', type: 'spki' }).subarray(-32)));
/** Waits until `f()` is true, for at most `ms`. */
async function until(f, ms = 2000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((r) => setTimeout(r, 10))) if (await f()) return;
  throw new Error(`timed out: ${f}`);
}

const ME = profileKey();
const PEER = profileKey();

/** @param {Partial<any>} [extra] */
function engineFor(extra = {}) {
  /** @type {(e: any) => void} */
  let handler = () => {};
  const engine = {
    store: new MemoryStore(),
    state: { profile: ME, peers: [{ profile: PEER, conversation: 'chat', name: 'Peer', can_send: true }], groups: [], requests: [] },
    applyChanges: null,
    on: (/** @type {(e: any) => void} */ fn) => (handler = fn),
    groupAvatarUrl: () => null,
    saveMeta: async () => {},
    putMessages: async () => {},
    deleteMessages: async () => {},
    dropFiles: async () => {},
    receipt: async () => {},
    opts: {},
    ...extra,
  };
  return { engine, send: (/** @type {any} */ e) => handler(e) };
}

/** @returns {Promise<{ m: Model, send: (e: any) => void }>} */
async function setup(extra = {}) {
  const { engine, send } = engineFor(extra);
  const m = await Model.load(engine);
  return { m, send };
}

const msg = (id, at, extra = {}) => ({ conversation: 'chat', sender: PEER, message_id: id, created_at: at, received_at: at, text: id, reply_to: null, ...extra });

test('a new message names its key and chat; other changes are full redraws', async () => {
  const { m, send } = await setup();
  const seen = [];
  m.onChange((changed) => seen.push(changed));
  const msg = { conversation: 'chat', sender: ME, message_id: 'a', created_at: 1, received_at: 1, text: 'hi' };
  send({ type: 'message', message: msg });
  send({ type: 'changed' });
  assert.deepEqual(seen.at(-1), { keys: [`${ME}/a`], conversations: ['chat'] });
  send({ type: 'changed' });
  assert.equal(seen.at(-1), null);
});

test('typing names only the chat, without a message key', async () => {
  const { m, send } = await setup();
  const seen = [];
  m.onChange((changed) => seen.push(changed));
  send({ type: 'typing', conversation: 'chat', sender: PEER });
  assert.deepEqual(seen.at(-1), { keys: [], conversations: ['chat'] });
});

test('the relay going down and back redraws the screens', async () => {
  const { m, send } = await setup();
  const seen = [];
  m.onChange((changed) => seen.push(changed));
  send({ type: 'down', down: true });
  send({ type: 'down', down: false });
  assert.deepEqual(seen, [null, null]);
});

test('load reads each chat summary; opening a chat reads its messages', async () => {
  const store = new MemoryStore();
  await store.putMessages([msg('a', 10), msg('b', 20)]);
  const { engine } = engineFor({
    store,
    state: {
      profile: ME,
      peers: [
        { profile: PEER, conversation: 'chat', name: 'Peer', can_send: true },
        { profile: 'quiet', conversation: 'empty', name: 'Quiet', can_send: true },
      ],
      groups: [{ id: 'pending', status: 'pending', listed: true, owner: 'peer', members: [ME] }],
      requests: [],
    },
  });
  let reads = 0;
  const read = store.messages.bind(store);
  store.messages = async (c) => {
    reads++;
    return read(c);
  };
  store.allMessages = async () => {
    throw new Error('load read every message');
  };
  const m = await Model.load(engine);
  assert.equal(reads, 0);
  assert.equal(m.messages('chat').length, 0);
  assert.equal(m.conversation('chat')?.last?.text, 'b');
  assert.equal(m.conversation('chat')?.unread, 2);
  assert.equal(m.conversation('empty')?.last, null);
  assert.ok(m.conversations().some((c) => c.id === 'empty'), 'a can_send peer with no messages is listed');
  assert.equal(m.invitations().length, 1);
  const loaded = await m.ensure('chat');
  assert.equal(reads, 1);
  assert.deepEqual(loaded.map((x) => x.text), ['a', 'b']);
  assert.equal(await m.ensure('chat'), loaded, 'a loaded chat is not read again');
  assert.equal(reads, 1);
});

test('a change in an unloaded chat loads it before applying', async () => {
  const chat = b64_encode(new Uint8Array(32).fill(3));
  const id = b64_encode(new Uint8Array(32).fill(4));
  const store = new MemoryStore();
  await store.putMessages([{ ...msg('a', 10), conversation: chat, message_id: id, reactions: {} }]);
  const { engine } = engineFor({
    store,
    state: { profile: ME, peers: [{ profile: PEER, conversation: chat, name: 'Peer', can_send: true }], groups: [], requests: [] },
  });
  const m = await Model.load(engine);
  assert.equal(m.messages(chat).length, 0);
  const changed = await engine.applyChanges([{ kind: 'reaction', conversation: chat, sender: ME, target: id, created_at: 20, emoji: '👍' }]);
  assert.equal(changed.length, 1);
  assert.equal(m.replied(chat, id)?.reactions?.[ME]?.emoji, '👍');
  assert.equal(m.messages(chat).length, 1);
});

test('stale edits and reactions, unknown ids and deleted messages are ignored', async () => {
  const chat = b64_encode(new Uint8Array(32).fill(6));
  const live = b64_encode(new Uint8Array(32).fill(7));
  const gone = b64_encode(new Uint8Array(32).fill(8));
  const store = new MemoryStore();
  const at = (/** @type {string} */ id, /** @type {any} */ extra) => ({ ...msg('a', 10), conversation: chat, message_id: id, ...extra });
  // The core's rule (§5.4): one copy in qxp_client_core::messages.
  await store.putMessages([
    at(live, { text: 'second', edited_at: 20, reactions: { [ME]: { emoji: '👍', at: 20 } } }),
    at(gone, { text: '', deleted: true, reactions: {} }),
  ]);
  const { engine } = engineFor({
    store,
    state: { profile: ME, peers: [{ profile: PEER, conversation: chat, name: 'Peer', can_send: true }], groups: [], requests: [] },
  });
  const m = await Model.load(engine);
  await m.ensure(chat);
  const change = (/** @type {string} */ kind, /** @type {string} */ target, /** @type {number} */ created_at, /** @type {any} */ extra) => ({
    kind,
    conversation: chat,
    sender: kind === 'reaction' ? ME : PEER,
    target,
    created_at,
    ...extra,
  });
  // Older than what the message holds: ignored, and nothing is redrawn.
  assert.deepEqual(await engine.applyChanges([change('edit', live, 10, { text: 'first' })]), []);
  assert.deepEqual(await engine.applyChanges([change('reaction', live, 10, { emoji: '👎' })]), []);
  const kept = m.messages(chat).find((x) => x.message_id === live);
  assert.equal(kept.text, 'second');
  assert.equal(kept.edited_at, 20);
  assert.deepEqual(kept.reactions, { [ME]: { emoji: '👍', at: 20 } });
  // A message that is not here changes nothing.
  assert.deepEqual(await engine.applyChanges([change('reaction', 'missing', 30, { emoji: '👍' })]), []);
  assert.deepEqual(await engine.applyChanges([change('edit', 'missing', 30, { text: 'x' })]), []);
  // A deleted message takes no edit or reaction.
  assert.deepEqual(await engine.applyChanges([change('edit', gone, 30, { text: 'back' })]), []);
  assert.deepEqual(await engine.applyChanges([change('reaction', gone, 30, { emoji: '👍' })]), []);
  const dead = m.messages(chat).find((x) => x.message_id === gone);
  assert.equal(dead.deleted, true);
  assert.equal(dead.text, '');
  assert.equal(dead.reactions[ME], undefined);
});

test('a receipt for an unloaded chat loads it too', async () => {
  const store = new MemoryStore();
  await store.putMessages([msg('a', 10, { sender: ME, received_at: 10 })]);
  const { engine } = engineFor({ store });
  const m = await Model.load(engine);
  assert.equal(m.messages('chat').length, 0);
  await engine.applyChanges([], [], ['chat']);
  assert.equal(m.messages('chat').length, 1);
});

test('search reads the store, so unopened chats are found without loading them', async () => {
  const store = new MemoryStore();
  await store.putMessages([msg('a', 10, { text: 'needle in chat' }), { ...msg('b', 20, { text: 'needle elsewhere' }), conversation: 'other' }]);
  const { engine, send } = engineFor({
    store,
    state: {
      profile: ME,
      peers: [
        { profile: PEER, conversation: 'chat', name: 'Peer', can_send: true },
        { profile: 'other', conversation: 'other', name: 'Other', can_send: true },
      ],
      groups: [],
      requests: [],
    },
  });
  const m = await Model.load(engine);
  const found = await m.search('needle');
  assert.deepEqual(found.map((x) => x.text), ['needle elsewhere', 'needle in chat']);
  assert.equal(m.messages('other').length, 0);
  // A new message in an unloaded chat updates only its summary.
  send({ type: 'message', message: { ...msg('c', 30), conversation: 'other', text: 'hi' } });
  assert.equal(m.conversation('other')?.last?.text, 'hi');
  assert.equal(m.conversation('other')?.unread, 2);
  assert.equal(m.messages('other').length, 0);
});

test('a message arriving while a chat loads is kept', async () => {
  const store = new MemoryStore();
  await store.putMessages([msg('a', 10)]);
  const { engine, send } = engineFor({ store });
  const m = await Model.load(engine);
  const reading = m.ensure('chat');
  send({ type: 'message', message: msg('b', 20) });
  assert.deepEqual((await reading).map((x) => x.text), ['a', 'b']);
});

test('a burst of media redraws once, not once per file', async () => {
  const store = new MemoryStore();
  /** @param {string} id */
  const file = (id) => ({ id, key: 'k', url: 'https://relay.one', size: 1, type: 'image/jpeg' });
  await store.putMessages([msg('a', 10, { file: file('f1') }), msg('b', 10, { file: file('f2') })]);
  const { m, send } = await setup({ store });
  await m.ensure('chat');
  let redraws = 0;
  m.onChange(() => redraws++);
  // The two files come back in separate tasks, as two fetches would.
  send({ type: 'file', id: 'f1' });
  send({ type: 'file', id: 'f2' });
  assert.equal(redraws, 0, 'nothing is drawn before the burst settles');
  await until(() => redraws > 0);
  // One more tick, to see whether a second redraw follows.
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(redraws, 1, 'one redraw for the burst');
});

test('a group picture arriving repaints its chat', async () => {
  const gid = b64_encode(new Uint8Array(32).fill(7));
  const state = { profile: ME, peers: [], groups: [{ id: gid, name: 'G', avatar: { id: 'f1', url: 'https://relay.one', key: 'k', size: 1 } }], requests: [] };
  const { m, send } = await setup({ state });
  const seen = [];
  m.onChange((changed) => seen.push(changed));
  send({ type: 'file', id: 'f1' });
  await until(() => seen.at(-1)?.conversations.includes(gid));
});

test('fileLimit follows the relay max_blob, else the blob bound', () => {
  assert.equal(fileLimit(null), bounds().file);
  assert.equal(fileLimit({}), bounds().file);
  assert.equal(fileLimit({ max_blob: 49_168 }), 49_152);
  assert.equal(fileLimit({ max_blob: bounds().file + 16 }), bounds().file);
});
