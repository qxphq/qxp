// The GIF cache (§5.4): the least recently used go first, down to the cap.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MemoryStore, gifsToDrop } from '../src/store.js';

test('drops the least recently used until the rest fit', () => {
  const entries = [
    { id: 'new', size: 40, used: 3 },
    { id: 'old', size: 40, used: 1 },
    { id: 'mid', size: 40, used: 2 },
  ];
  assert.deepEqual(gifsToDrop(entries, 200), []);
  assert.deepEqual(gifsToDrop(entries, 100), ['old']);
  assert.deepEqual(gifsToDrop(entries, 50), ['old', 'mid']);
  assert.deepEqual(gifsToDrop(entries, 0), ['old', 'mid', 'new']);
});

test('a GIF shown again outlives one not shown since', async () => {
  const store = new MemoryStore();
  const gif = (n) => new Blob([new Uint8Array(n)]);
  let now = 1000;
  const real = Date.now;
  Date.now = () => now++;
  try {
    await store.putGif('a', gif(40), 100);
    await store.putGif('b', gif(40), 100);
    assert.ok(await store.getGif('a'));
    await store.putGif('c', gif(40), 100);
    assert.ok(await store.getGif('a'));
    assert.equal(await store.getGif('b'), undefined);
    // Listed the most recently used first.
    assert.deepEqual(await store.gifIds(), ['a', 'c']);
    // A first frame is kept while its GIF is, and goes with it.
    await store.putGifThumb('a', gif(1));
    await store.putGifThumb('b', gif(1));
    assert.ok(await store.getGifThumb('a'));
    assert.equal(await store.getGifThumb('b'), undefined, 'not kept: its GIF is gone');
    assert.ok(await store.getGif('c'));
    await store.putGif('d', gif(40), 100);
    await store.putGif('e', gif(40), 100);
    assert.equal(await store.getGifThumb('a'), undefined, 'dropped with its GIF');
    // Clearing empties both.
    await store.putGifThumb('e', gif(1));
    await store.clearGifs();
    assert.deepEqual(await store.gifIds(), []);
    assert.equal(await store.getGifThumb('e'), undefined);
  } finally {
    Date.now = real;
  }
});
