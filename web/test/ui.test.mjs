// Pure UI helpers under Node, without a browser (scripts/test-web.sh).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { emojiOnly, explain, historyHtml, progressLine } from '../src/ui.js';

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
  assert.ok(!html.includes('<script>') && !html.includes('<i>') && !html.includes('<img'), html);
  assert.ok(html.includes('&lt;script&gt;'), html);
});
