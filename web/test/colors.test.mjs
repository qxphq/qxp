// A contact's bubble color (§5.2 `colors`): a per-chat list whose values are
// data, not times, keyed by profile key (qxp_client_core::settings).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { chat_value_set, initSync } from '../pkg/qxp_wasm.js';
import { valueOf } from '../src/store.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

const settings = (text) => ({ colors: text });

test('a profile key reads back its accent name', () => {
  assert.equal(valueOf(settings('alice:mint bob:blue'), 'colors', 'bob'), 'blue');
  assert.equal(valueOf(settings('alice:mint'), 'colors', 'carol'), undefined);
  assert.equal(valueOf(undefined, 'colors', 'alice'), undefined);
  assert.equal(valueOf(settings(''), 'colors', 'alice'), undefined);
});

test('setting a color keeps the others, and clearing the last empties the key', () => {
  assert.equal(chat_value_set('alice:mint', 'bob', 'blue'), 'alice:mint bob:blue');
  assert.equal(chat_value_set('alice:mint bob:blue', 'alice', 'red'), 'bob:blue alice:red');
  assert.equal(chat_value_set('alice:mint bob:blue', 'alice', undefined), 'bob:blue');
  assert.equal(chat_value_set('alice:mint', 'alice', undefined), undefined);
  // A value is data: unlike `muted`, it is never dropped for not being a time.
  assert.equal(chat_value_set('alice:x', 'bob', 'mint'), 'alice:x bob:mint');
});
