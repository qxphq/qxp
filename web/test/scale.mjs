// Times the model with many messages: node web/test/scale.mjs [counts...]
// Not a test: it prints how long loading, a change and search take, to
// decide where large chats need work. The store's own read is not in it.

import { readFileSync } from 'node:fs';
import { initSync } from '../pkg/qxp_wasm.js';
import { Model } from '../src/model.js';
import { MemoryStore } from '../src/store.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

const CHATS = 20;
const peers = Array.from({ length: CHATS }, (_, i) => ({ profile: `peer${i}`, conversation: `chat${i}`, name: `Peer ${i}` }));

/** N messages: half in one chat, the rest spread; in key order, as IndexedDB returns them. @param {number} n */
function messages(n) {
  const now = Date.now();
  const all = Array.from({ length: n }, (_, i) => {
    const chat = i % 2 ? 0 : 1 + (i % (CHATS - 1));
    const sender = i % 3 ? `peer${chat}` : 'me';
    const at = now - (n - i) * 60000;
    return {
      conversation: `chat${chat}`,
      sender,
      message_id: `m${String(i).padStart(8, '0')}${Math.random().toString(36).slice(2, 8)}`,
      created_at: at,
      received_at: at,
      text: `message ${i} about lunch, the weather and a link to something`,
      reply_to: null,
    };
  });
  return all.sort((a, b) => (a.sender + a.message_id < b.sender + b.message_id ? -1 : 1));
}

/** @param {() => unknown} fn */
async function time(fn, runs = 1) {
  const t = performance.now();
  for (let i = 0; i < runs; i++) await fn();
  return (performance.now() - t) / runs;
}

const counts = process.argv.slice(2).map(Number);
console.log('Run with node --expose-gc for the heap.\nmessages   load ms   change ms   search ms   heap MB');
for (const n of counts.length ? counts : [10_000, 50_000, 100_000]) {
  globalThis.gc?.();
  const before = process.memoryUsage().heapUsed;
  const store = new MemoryStore();
  for (const m of messages(n)) store.all.set(`${m.sender}/${m.message_id}`, m);
  const engine = { store, state: { profile: 'me', peers, groups: [] }, on: () => () => {} };
  /** @type {Model} */
  let model = /** @type {any} */ (null);
  const load = await time(async () => (model = await Model.load(/** @type {any} */ (engine))));
  // What every change costs: the chat list and the unread total.
  const change = await time(() => model.totalUnread(), 20);
  const search = await time(() => model.search('weather 12'), 5);
  globalThis.gc?.();
  const heap = (process.memoryUsage().heapUsed - before) / 1e6;
  const f = (/** @type {number} */ x, w = 10) => x.toFixed(1).padStart(w);
  console.log(`${String(n).padStart(8)} ${f(load)} ${f(change, 11)} ${f(search, 11)} ${f(heap, 9)}`);
}
