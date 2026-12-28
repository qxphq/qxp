// The dictionaries: one loaded for the system language, the same keys and
// placeholders in each, and every key used in src present in English.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import en from '../src/lang/en.js';
import de from '../src/lang/de.js';
import ru from '../src/lang/ru.js';
import { LANGS, loadLabels, locale, pickLang, t } from '../src/i18n.js';

/** @param {string} text */
const placeholders = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

test('pickLang matches the primary subtag, else English', () => {
  assert.equal(pickLang(['de-AT', 'en']), 'de');
  assert.equal(pickLang(['ru-RU']), 'ru');
  assert.equal(pickLang(['fr-FR', 'de']), 'de');
  assert.equal(pickLang(['fr-FR']), 'en');
  assert.equal(pickLang([]), 'en');
});

test('every dictionary has the English keys and placeholders', () => {
  const keys = Object.keys(en).sort();
  for (const [code, dict] of [['de', de], ['ru', ru]]) {
    assert.deepEqual(Object.keys(dict).sort(), keys, `${code}: keys differ`);
    for (const k of keys) {
      assert.ok(/** @type {Record<string, string>} */ (dict)[k].trim(), `${code}: ${k} is empty`);
      assert.equal(
        placeholders(/** @type {Record<string, string>} */ (dict)[k]),
        placeholders(en[k]),
        `${code}: ${k} placeholders differ`,
      );
    }
  }
  assert.deepEqual(LANGS, ['en', 'de', 'ru']);
});

test('t fills placeholders and shows the key when missing', async () => {
  await loadLabels(['en-US']);
  assert.equal(locale(), 'en');
  assert.equal(t('common.cancel'), 'Cancel');
  assert.equal(t('main.wentWrong', { error: 'boom' }), 'Something went wrong: boom');
  await loadLabels(['de-DE']);
  assert.equal(locale(), 'de');
  assert.equal(t('common.cancel'), de['common.cancel']);
  await loadLabels(['en-US']);
});

test('a value is text, never a pattern or a placeholder', async () => {
  await loadLabels(['en-US']);
  assert.equal(t('ui.chat.block', { title: '$&' }), 'Block $&? They will no longer be able to send you anything.');
  assert.equal(t('ui.chat.block', { title: '{here}' }), 'Block {here}? They will no longer be able to send you anything.');
  assert.equal(t('ui.chat.block', { title: "a $' b $$ c" }), "Block a $' b $$ c? They will no longer be able to send you anything.");
});

test('every key used in src and sw.js is in the English dictionary', () => {
  const dir = new URL('../src/', import.meta.url);
  /** @type {string[]} */
  const files = [];
  for (const entry of readdirSync(dir, { recursive: true })) {
    if (String(entry).endsWith('.js')) files.push(new URL(String(entry), dir).pathname);
  }
  files.push(new URL('../sw.js', import.meta.url).pathname);
  assert.ok(files.length > 10);
  const used = new Set();
  for (const file of files) {
    for (const m of readFileSync(file, 'utf8').matchAll(/\bt\(\s*'([\w.]+)'/g)) used.add(m[1]);
  }
  assert.ok(used.size > 50);
  for (const k of used) assert.ok(k in en, `t('${k}') has no text in en.js`);
});
