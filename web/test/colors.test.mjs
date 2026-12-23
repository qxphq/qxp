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

const css = readFileSync(new URL('../style.css', import.meta.url), 'utf8');
const vars = (block) => Object.fromEntries([...block.matchAll(/--([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const darkStart = css.indexOf('@media (prefers-color-scheme: dark)');
const lightVars = vars(css.slice(0, darkStart));
const darkCss = css.slice(darkStart);
const darkVars = vars(darkCss);
const lum = (hex) => {
  const c = hex.trim().replace('#', '').match(/../g).map((x) => parseInt(x, 16) / 255);
  const f = (v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
};
const contrast = (a, b) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};
const hsl = (h, s, l) => {
  const sa = s / 100;
  const la = l / 100;
  const k = (n) => (n + h / 30) % 12;
  const a = sa * Math.min(la, 1 - la);
  const f = (n) => la - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [0, 8, 4].map((n) => Math.round(255 * f(n)).toString(16).padStart(2, '0')).join('');
};

test('every sender hue stays at 4.5:1 on the bubble in the light theme', () => {
  const hues = [...css.matchAll(/\.c\d\s*\{\s*--h:\s*(\d+);/g)].map((m) => Number(m[1]));
  assert.equal(hues.length, 8);
  const l = parseFloat(lightVars['sender-l']);
  for (const h of hues) {
    const ratio = contrast(hsl(h, 50, l), lightVars.fill);
    assert.ok(ratio >= 4.5, `hue ${h} is ${ratio.toFixed(2)}:1`);
  }
});

test('the muted badge text stays at 4.5:1 on its fill in both themes', () => {
  for (const [theme, vars] of [['light', lightVars], ['dark', darkVars]]) {
    const color = vars['badge-muted'];
    assert.match(color ?? '', /^#[0-9a-f]{6}$/i, `no ${theme} --badge-muted color`);
    const ratio = contrast(color, vars['fill-2']);
    assert.ok(ratio >= 4.5, `${theme} badge.muted is ${ratio.toFixed(2)}:1`);
  }
});
