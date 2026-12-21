// The invitation link and the QR encoder (src/qr.js): byte mode, level L,
// versions 1-20. The matrices are pinned by shape and hash: a change that
// still draws a QR but encodes it differently looks the same on screen and
// stops scanning.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { inviteInHash, inviteLink, qrMatrix } from '../src/qr.js';

/** The size of `text`'s symbol and a short hash of its modules. @param {string} text */
function shape(text) {
  const m = qrMatrix(text);
  assert.ok(m, `${text.length} bytes fit`);
  return `${m.size} ${createHash('sha256').update(m.modules).digest('hex').slice(0, 16)}`;
}

test('small text is version 1', () => {
  assert.equal(shape('a'), '21 becbf8de70b53eef');
  assert.equal(shape('hi'), '21 127b6b5ad5abd7b4');
});

// `hi` in byte mode, level L, version 1, as the independent encoder
// qrcode-generator 1.4.4 writes it: dark `#` and light `.`. A second opinion
// on the tables, the Reed-Solomon codewords and the placement, not just on
// this encoder agreeing with itself.
test('a symbol another implementation writes', () => {
  const golden = [
    '#######..#..#.#######',
    '#.....#.#..#..#.....#',
    '#.###.#..#....#.###.#',
    '#.###.#.#..#..#.###.#',
    '#.###.#...###.#.###.#',
    '#.....#.###.#.#.....#',
    '#######.#.#.#.#######',
    '..........###........',
    '#####.####..##.#.#.#.',
    '#.#..#....#.#..#....#',
    '.#...###..##.#..####.',
    '####.#.#.......##.#..',
    '#.#.###..#.#.#..#.#.#',
    '........#.#####..#..#',
    '#######.#...#.##...#.',
    '#.....#..######..#..#',
    '#.###.#.#.#.#..#..#..',
    '#.###.#.##..#..#..#..',
    '#.###.#.#..#.#..###..',
    '#.....#.##.....##.#..',
    '#######.####.#..####.',
  ];
  const m = qrMatrix('hi');
  assert.equal(m.size, golden.length);
  const rows = [];
  for (let y = 0; y < m.size; y++) {
    let row = '';
    for (let x = 0; x < m.size; x++) row += m.modules[y * m.size + x] ? '#' : '.';
    rows.push(row);
  }
  assert.deepEqual(rows, golden);
});

test('an invitation link is version 10', () => {
  assert.equal(shape('https://qxp.chat/#/join/' + 'A'.repeat(230)), '57 ba07c1f3a56b9c44');
  assert.equal(shape('https://qxp.chat/#/join/' + 'Zm9vYmFy'.repeat(28)), '57 c0b793f763e01526');
});

test('the largest versions', () => {
  assert.equal(shape('x'.repeat(700)), '89 089e3db4f023413d');
  assert.equal(shape('x'.repeat(858)), '97 8215dd34ce23e8ff');
});

test('past version 20 is refused', () => {
  assert.equal(qrMatrix('x'.repeat(859)), null);
});

test('an invitation rides in the hash, and is read back from it', () => {
  const invite = 'A1b2-_'.repeat(40);
  const link = inviteLink('https://qxp.chat', invite);
  assert.equal(link, `https://qxp.chat/#/join/${invite}`);
  assert.equal(inviteLink('https://qxp.chat/', invite), link);
  assert.equal(inviteInHash(`#/join/${invite}`), invite);
  // A path or query never carries it (SPEC.md §0.5); a trailing slash, an
  // empty invitation and a junk hash are not one.
  assert.equal(new URL(link).search, '');
  assert.equal(new URL(link).pathname, '/');
  assert.equal(inviteInHash('#/join/'), null);
  assert.equal(inviteInHash(`#/join/${invite}/`), null);
  assert.equal(inviteInHash(`#/join/${invite}?x=1`), null);
  assert.equal(inviteInHash('#/add'), null);
  assert.equal(inviteInHash(''), null);
});
