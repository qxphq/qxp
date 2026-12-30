// Pure UI helpers under Node, without a browser (scripts/test-web.sh).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { loadLabels } from '../src/i18n.js';
import { MemoryStore } from '../src/store.js';
import { emojiOnly, explain, historyHtml, monthYear, progressLine } from '../src/ui.js';

await loadLabels(['en-US']);

test('emojiOnly recognises one emoji', () => {
  assert.equal(emojiOnly('😀'), 1);
  assert.equal(emojiOnly('😀😀'), 2);
  assert.equal(emojiOnly('hi 😀'), 0);
});

test('explain names the reason', () => {
  assert.ok(explain(new Error('NotOwner')).includes('owner'));
  assert.ok(explain(new Error('TooLarge("group members")')).includes('128 members'));
  assert.ok(explain(new Error('TooLarge("bio")')).includes('bio'));
});

test('explain never shows a relay or GIPHY HTTP status code', () => {
  for (const [message, words] of [
    ['The relay refused the file (503).', 'file'],
    ['The relay refused the upload (503).', 'file'],
    ['The relay refused to send the file (503).', 'file'],
    ['The relay refused the photo (503).', 'photo'],
    ['The relay refused the picture (503).', 'picture'],
    ['The relay refused the history (503).', 'messages'],
    ['GIPHY answered 429.', 'GIF'],
  ]) {
    const out = explain(new Error(message));
    assert.ok(out.includes(words), `${message} -> ${out}`);
    assert.ok(!/\d{3}/.test(out), `${message} kept a status code: ${out}`);
  }
});

test('progressLine shows percent and size', () => {
  const line = progressLine('Sending', { done: 50, total: 100, file: 0, files: 0 });
  assert.ok(line.startsWith('Sending… 50%'), line);
  assert.ok(progressLine('Sending', null).endsWith('…'));
});

test('historyHtml escapes foreign text', () => {
  const m = {
    name: () => '<b>Bob</b>',
    notice: () => ['changed'],
    replied: () => null,
    reactions: () => [{ emoji: '<img src=x>', from: ['b'] }],
  };
  const html = historyHtml(m, [
    {
      title: '<script>x</script>',
      messages: [
        { conversation: 'c', sender: 'b', message_id: 'm', created_at: 1, received_at: 1, text: '<i>hi</i>', reactions: [{ emoji: 'x', from: ['b'] }] },
      ],
    },
  ]);
  assert.ok(!html.includes('<script>') && !html.includes('<i>') && !html.includes('<img') && !html.includes('<b>Bob'), html);
  assert.ok(html.includes('&lt;script&gt;') && html.includes('&lt;b&gt;Bob&lt;/b&gt;'), 'the peer name is escaped too');
  // The reaction emoji as well (reactions come from a peer).
  assert.ok(!html.includes('<img src=x') && html.includes('&lt;img src=x&gt;'), html);
});

test('monthYear is a month and a year', () => {
  // 2024-03-05 UTC in a fixed month; the label carries both.
  const out = monthYear(Date.UTC(2024, 2, 5));
  assert.match(out, /2024/);
  assert.match(out, /Mar|Mär/);
});

test('MemoryStore.stats counts and dates each chat from its messages', async () => {
  const store = new MemoryStore();
  store.all.set('a/1', { conversation: 'a', sender: 'a', message_id: '1', created_at: 100, received_at: 100, text: 'x' });
  store.all.set('a/2', { conversation: 'a', sender: 'b', message_id: '2', created_at: 300, received_at: 300, text: 'y' });
  store.all.set('c/3', { conversation: 'c', sender: 'c', message_id: '3', created_at: 50, received_at: 50, text: 'z' });
  const stats = await store.stats(['a', 'b']);
  assert.deepEqual([...stats], [['a', { count: 2, since: 100 }]]);
});
