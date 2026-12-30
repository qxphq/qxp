// Galleries: pictures one person sent one after another within a minute,
// shown as one bubble of tiles (chat.js). The grouping is pure (model.js).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync } from '../pkg/qxp_wasm.js';
import { GALLERY_GAP, msgKey, rows } from '../src/model.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

/** A message as the store keeps it. */
const msg = (id, at, extra = {}) => ({ conversation: 'c', sender: 'alice', message_id: id, created_at: at, received_at: at, text: '', ...extra });
/** A picture on its own in a message. */
const photo = (id, at, extra = {}) => msg(id, at, { file: { id: `f${id}`, type: 'image/jpeg', size: 10 }, ...extra });

/** The rows as `[key, how many messages]`. */
const shape = (msgs, hidden) => rows(msgs, hidden).map((r) => [r.key, r.msgs.length]);

test('pictures sent within a minute are one gallery', () => {
  const msgs = [photo('a', 1000), photo('b', 1000 + 30_000), photo('c', 1000 + 60_000)];
  assert.deepEqual(shape(msgs), [['alice.a', 3]]);
});

test('a minute is measured from the picture before', () => {
  const msgs = [photo('a', 0), photo('b', GALLERY_GAP), photo('c', GALLERY_GAP * 2)];
  assert.deepEqual(shape(msgs), [['alice.a', 3]]);
  const apart = [photo('a', 0), photo('b', GALLERY_GAP + 1), photo('c', GALLERY_GAP * 2 + 2)];
  assert.deepEqual(shape(apart), [
    ['alice.a', 1],
    ['alice.b', 1],
    ['alice.c', 1],
  ]);
});

test('one picture is no gallery', () => {
  assert.deepEqual(shape([photo('a', 0)]), [['alice.a', 1]]);
});

test('anything in between breaks the run', () => {
  const text = msg('t', 1000, { text: 'look' });
  const other = photo('x', 1000, { sender: 'bob' });
  const video = msg('v', 1000, { file: { id: 'fv', type: 'video/mp4', size: 10 } });
  const file = msg('f', 1000, { file: { id: 'ff', type: 'application/pdf', size: 10 } });
  const reply = photo('r', 1000, { reply_to: 'a' });
  const forwarded = photo('w', 1000, { forwarded: true });
  const gif = photo('g', 1000, { gif: { id: 'g1', width: 1, height: 1 } });
  const reacted = photo('e', 1000, { reactions: { bob: { emoji: '❤️', at: 1000 } } });
  const deleted = photo('d', 1000, { deleted: true });
  for (const mid of [text, other, video, file, reply, forwarded, gif, reacted, deleted]) {
    assert.deepEqual(
      shape([photo('a', 0), mid, photo('b', 2000)]).map(([, n]) => n),
      [1, 1, 1],
      `${mid.message_id} should break the run`,
    );
  }
});

test('a caption ends the run: the picture carrying it is the last tile', () => {
  const caption = photo('c', 1000, { text: 'look' });
  assert.deepEqual(shape([photo('a', 0), photo('b', 500), caption]), [['alice.a', 3]]);
  // On a picture in the middle it closes the run there and opens the next.
  assert.deepEqual(shape([photo('a', 0), caption, photo('b', 1500)]), [
    ['alice.a', 2],
    ['alice.b', 1],
  ]);
  // A caption stops a later picture joining; the run starts afresh.
  assert.deepEqual(shape([caption, photo('b', 1500)]), [
    ['alice.c', 1],
    ['alice.b', 1],
  ]);
});

test('a picture hidden on this device breaks the run instead of showing', () => {
  const msgs = [photo('a', 0), photo('b', 1000), photo('c', 2000)];
  const hidden = (m) => m.message_id === 'b';
  assert.deepEqual(shape(msgs, hidden), [
    ['alice.a', 1],
    ['alice.b', 1],
    ['alice.c', 1],
  ]);
});

test('a gallery is keyed by its first message', () => {
  const msgs = [photo('a', 0), photo('b', 1000)];
  assert.equal(rows(msgs)[0].key, msgKey(msgs[0]));
});
