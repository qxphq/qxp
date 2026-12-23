// The model's change events under Node (scripts/test-web.sh): a change names
// the messages and conversations it touched, so only their rows redraw.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync } from '../pkg/qxp_wasm.js';
import { MemoryStore } from '../src/store.js';
import { Model } from '../src/model.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

const ME = 'me';
const PEER = 'peer';

/** @returns {Promise<{ m: Model, send: (e: any) => void }>} */
async function setup() {
  let handler = () => {};
  const engine = {
    store: new MemoryStore(),
    state: { profile: ME, peers: [{ profile: PEER, conversation: 'chat', name: 'Peer', can_send: true }], groups: [], requests: [] },
    applyChanges: null,
    on: (fn) => (handler = fn),
    groupAvatarUrl: () => null,
    saveMeta: async () => {},
    putMessages: async () => {},
    deleteMessages: async () => {},
    opts: {},
  };
  const m = await Model.load(engine);
  return { m, send: (e) => handler(e) };
}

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
