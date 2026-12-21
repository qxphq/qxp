// The link an invitation is shared as, and its QR code: byte mode, error
// correction level L, versions 1-20 (up to 858 bytes). Only what the
// invitation screen needs, so no dependency and no network. The QR rules
// are ISO/IEC 18004 (its section numbers are written out, as SPEC.md uses
// `§n.n` for itself).

/**
 * The link an invitation is shared as: the app's own address, and the
 * invitation in the hash, where no HTTP request carries it (SPEC.md §0.5).
 * @param {string} origin @param {string} invite
 */
export function inviteLink(origin, invite) {
  return `${origin.replace(/\/+$/, '')}/#/join/${invite}`;
}

/** The invitation in a `#/join/<invitation>` hash, or null. @param {string} hash */
export function inviteInHash(hash) {
  return hash.match(/^#\/join\/([A-Za-z0-9_-]+)$/)?.[1] ?? null;
}

/** Error correction level L: how many error correction codewords per block,
 * then the two groups of data blocks (ISO/IEC 18004 §8.5.1, table 9).
 * Index = version - 1.
 * @type {number[][]} */
const BLOCKS = [
  [7, 1, 19, 0, 0],
  [10, 1, 34, 0, 0],
  [15, 1, 55, 0, 0],
  [20, 1, 80, 0, 0],
  [26, 1, 108, 0, 0],
  [18, 2, 68, 0, 0],
  [20, 2, 78, 0, 0],
  [24, 2, 97, 0, 0],
  [30, 2, 116, 0, 0],
  [18, 2, 68, 2, 69],
  [20, 4, 81, 0, 0],
  [24, 2, 92, 2, 93],
  [26, 4, 107, 0, 0],
  [30, 3, 115, 1, 116],
  [22, 5, 87, 1, 88],
  [24, 5, 98, 1, 99],
  [28, 1, 107, 5, 108],
  [30, 5, 120, 1, 121],
  [28, 3, 113, 4, 114],
  [28, 3, 107, 5, 108],
];

/** Alignment pattern centers per version (ISO/IEC 18004 §8.5.5).
 * Index = version - 1.
 * @type {number[][]} */
const ALIGN = [
  [],
  [6, 18],
  [6, 22],
  [6, 26],
  [6, 30],
  [6, 34],
  [6, 22, 38],
  [6, 24, 42],
  [6, 26, 46],
  [6, 28, 50],
  [6, 30, 54],
  [6, 32, 58],
  [6, 34, 62],
  [6, 26, 46, 66],
  [6, 26, 48, 70],
  [6, 26, 50, 74],
  [6, 30, 54, 78],
  [6, 30, 56, 82],
  [6, 30, 58, 86],
  [6, 34, 62, 90],
];

/** Mask patterns (ISO/IEC 18004 §8.8.1): whether module column `x`, row `y` flips. */
const MASKS = [
  (/** @type {number} */ x, /** @type {number} */ y) => (x + y) % 2 === 0,
  (/** @type {number} */ x, /** @type {number} */ y) => y % 2 === 0,
  (/** @type {number} */ x) => x % 3 === 0,
  (/** @type {number} */ x, /** @type {number} */ y) => (x + y) % 3 === 0,
  (/** @type {number} */ x, /** @type {number} */ y) => (Math.floor(y / 2) + Math.floor(x / 3)) % 2 === 0,
  (/** @type {number} */ x, /** @type {number} */ y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (/** @type {number} */ x, /** @type {number} */ y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (/** @type {number} */ x, /** @type {number} */ y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

// GF(256) with the QR polynomial x^8 + x^4 + x^3 + x^2 + 1, as logs and
// antilogs.
const EXP = new Uint8Array(512);
const LOG = new Uint8Array(256);
for (let i = 0, x = 1; i < 255; i++) {
  EXP[i] = x;
  LOG[x] = i;
  x = (x << 1) ^ (x & 0x80 ? 0x11d : 0);
}
for (let i = 255; i < 512; i++) EXP[i] = EXP[i - 255];

/** @param {number} a @param {number} b */
function mul(a, b) {
  return a && b ? EXP[LOG[a] + LOG[b]] : 0;
}

/** The generator polynomial Π (x - α^i), highest power first. @param {number} n */
function generator(n) {
  let g = [1];
  for (let i = 0; i < n; i++) {
    const next = new Array(g.length + 1).fill(0);
    for (let j = 0; j < g.length; j++) {
      next[j] ^= g[j];
      next[j + 1] ^= mul(g[j], EXP[i]);
    }
    g = next;
  }
  return g;
}

/** The error correction codewords of one block. @param {Uint8Array} data @param {number[]} g */
function correction(data, g) {
  const out = new Uint8Array(g.length - 1);
  for (const b of data) {
    const factor = b ^ out[0];
    out.copyWithin(0, 1);
    out[out.length - 1] = 0;
    for (let j = 0; j < out.length; j++) out[j] ^= mul(g[j + 1], factor);
  }
  return out;
}

/** The whole symbol's codewords: data blocks, then correction, interleaved.
 * @param {Uint8Array} bytes @param {number} version @returns {number[]} */
function codewords(bytes, version) {
  const [ec, b1, d1, b2, d2] = BLOCKS[version - 1];
  const capacity = b1 * d1 + b2 * d2;
  /** @type {number[]} */
  const bits = [];
  /** @param {number} value @param {number} n */
  const put = (value, n) => {
    for (let i = n - 1; i >= 0; i--) bits.push((value >>> i) & 1);
  };
  put(4, 4); // byte mode
  put(bytes.length, version < 10 ? 8 : 16);
  for (const b of bytes) put(b, 8);
  // Terminator, then bytes to the capacity: 0xEC 0x11 alternately
  // (ISO/IEC 18004 §8.4.9).
  for (let i = 0; i < 4 && bits.length < capacity * 8; i++) bits.push(0);
  while (bits.length % 8) bits.push(0);
  const data = new Uint8Array(capacity);
  for (let i = 0; i + 7 < bits.length; i += 8) {
    let b = 0;
    for (let j = 0; j < 8; j++) b = (b << 1) | bits[i + j];
    data[i / 8] = b;
  }
  for (let i = bits.length / 8, k = 0; i < capacity; i++, k++) data[i] = k % 2 ? 0x11 : 0xec;
  /** @type {Uint8Array[]} */
  const blocks = [];
  let at = 0;
  for (let i = 0; i < b1; i++, at += d1) blocks.push(data.subarray(at, at + d1));
  for (let i = 0; i < b2; i++, at += d2) blocks.push(data.subarray(at, at + d2));
  const g = generator(ec);
  const ecs = blocks.map((b) => correction(b, g));
  /** @type {number[]} */
  const out = [];
  for (let i = 0; i < Math.max(d1, d2); i++) for (const b of blocks) if (i < b.length) out.push(b[i]);
  for (let i = 0; i < ec; i++) for (const e of ecs) out.push(e[i]);
  return out;
}

/** The format bits (ISO/IEC 18004 §8.9): level L, `mask`, as 15 bits,
 * bit 0 at the end. @param {number} mask */
function formatBits(mask) {
  const data = (1 << 3) | mask; // level L is 01
  let rem = data;
  for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
  return ((data << 10) | rem) ^ 0x5412;
}

/** The version bits (ISO/IEC 18004 §8.10) of version 7 and up, 18 bits.
 * @param {number} version */
function versionBits(version) {
  let rem = version;
  for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
  return (version << 12) | rem;
}

/**
 * The modules of `text` as a square matrix, dark = 1. Byte mode, level L.
 * @param {string} text
 * @returns {{ size: number, modules: Uint8Array } | null} null if too long
 */
export function qrMatrix(text) {
  const bytes = new TextEncoder().encode(text);
  const version = BLOCKS.findIndex(([, b1, d1, b2, d2], v) => {
    const bits = (v < 9 ? 12 : 20) + bytes.length * 8;
    return bits <= (b1 * d1 + b2 * d2) * 8;
  }) + 1;
  if (!version) return null;
  const data = codewords(bytes, version);
  const size = version * 4 + 17;
  const modules = new Uint8Array(size * size);
  const fixed = new Uint8Array(size * size);
  /** @param {number} x @param {number} y @param {boolean | number} dark */
  const set = (x, y, dark) => {
    modules[y * size + x] = dark ? 1 : 0;
    fixed[y * size + x] = 1;
  };

  // Finder patterns with their separators.
  for (const [cx, cy] of [[0, 0], [size - 7, 0], [0, size - 7]]) {
    for (let dy = -1; dy <= 7; dy++) {
      for (let dx = -1; dx <= 7; dx++) {
        const x = cx + dx;
        const y = cy + dy;
        if (x < 0 || y < 0 || x >= size || y >= size) continue;
        const ring = Math.max(Math.abs(dx - 3), Math.abs(dy - 3));
        set(x, y, ring !== 2 && ring !== 4);
      }
    }
  }
  // Timing patterns.
  for (let i = 8; i < size - 8; i++) {
    set(i, 6, i % 2 === 0);
    set(6, i, i % 2 === 0);
  }
  // Alignment patterns, except the three under the finders.
  const centers = ALIGN[version - 1];
  for (const cy of centers) {
    for (const cx of centers) {
      if ((cx === 6 && cy === 6) || (cx === 6 && cy === size - 7) || (cx === size - 7 && cy === 6)) continue;
      for (let dy = -2; dy <= 2; dy++) {
        for (let dx = -2; dx <= 2; dx++) set(cx + dx, cy + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
      }
    }
  }
  /** @param {number} bits */
  const placeFormat = (bits) => {
    for (let i = 0; i <= 5; i++) set(8, i, (bits >>> i) & 1);
    set(8, 7, (bits >>> 6) & 1);
    set(8, 8, (bits >>> 7) & 1);
    set(7, 8, (bits >>> 8) & 1);
    for (let i = 9; i < 15; i++) set(14 - i, 8, (bits >>> i) & 1);
    for (let i = 0; i < 8; i++) set(size - 1 - i, 8, (bits >>> i) & 1);
    for (let i = 8; i < 15; i++) set(8, size - 15 + i, (bits >>> i) & 1);
    set(8, size - 8, 1); // the dark module
  };
  placeFormat(formatBits(0));
  if (version >= 7) {
    const bits = versionBits(version);
    for (let i = 0; i < 18; i++) {
      const a = size - 11 + (i % 3);
      const b = Math.floor(i / 3);
      set(a, b, (bits >>> i) & 1);
      set(b, a, (bits >>> i) & 1);
    }
  }

  // Codewords in the zigzag from the bottom right, two columns at a time,
  // skipping the vertical timing column (ISO/IEC 18004 §8.7.3).
  let at = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vert = 0; vert < size; vert++) {
      for (let j = 0; j < 2; j++) {
        const x = right - j;
        const upward = ((right + 1) & 2) === 0;
        const y = upward ? size - 1 - vert : vert;
        if (fixed[y * size + x]) continue;
        modules[y * size + x] = at < data.length * 8 ? (data[at >>> 3] >>> (7 - (at & 7))) & 1 : 0;
        at++;
      }
    }
  }

  // The mask with the lowest penalty (ISO/IEC 18004 §8.8.2).
  const plain = modules.slice();
  let best = 0;
  let lowest = Infinity;
  for (let m = 0; m < 8; m++) {
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        if (!fixed[y * size + x] && MASKS[m](x, y)) modules[y * size + x] ^= 1;
      }
    }
    placeFormat(formatBits(m));
    const penalty = score(modules, size);
    if (penalty < lowest) [best, lowest] = [m, penalty];
    modules.set(plain);
  }
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (!fixed[y * size + x] && MASKS[best](x, y)) modules[y * size + x] ^= 1;
    }
  }
  placeFormat(formatBits(best));
  return { size, modules };
}

/**
 * The penalty score of a symbol (ISO/IEC 18004 §8.8.2): runs of one colour,
 * blocks of one
 * colour, finder-like patterns, and how near half dark it is.
 * @param {Uint8Array} modules @param {number} size
 */
function score(modules, size) {
  let total = 0;
  // Runs of one colour along a line.
  /** @param {number[]} line */
  const runs = (line) => {
    let sum = 0;
    let run = 1;
    for (let i = 1; i <= line.length; i++) {
      if (i < line.length && line[i] === line[i - 1]) run++;
      else {
        if (run >= 5) sum += 3 + run - 5;
        run = 1;
      }
    }
    return sum;
  };
  const LOOK = [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0];
  /** @param {number[]} line */
  const finders = (line) => {
    let sum = 0;
    for (let i = 0; i + LOOK.length <= line.length; i++) {
      let forward = true;
      let backward = true;
      for (let j = 0; j < LOOK.length; j++) {
        if (line[i + j] !== LOOK[j]) forward = false;
        if (line[i + j] !== LOOK[LOOK.length - 1 - j]) backward = false;
      }
      if (forward || backward) sum += 40;
    }
    return sum;
  };
  for (let y = 0; y < size; y++) {
    const row = [];
    for (let x = 0; x < size; x++) row.push(/** @type {number} */ (modules[y * size + x]));
    total += runs(row) + finders(row);
  }
  for (let x = 0; x < size; x++) {
    const col = [];
    for (let y = 0; y < size; y++) col.push(/** @type {number} */ (modules[y * size + x]));
    total += runs(col) + finders(col);
  }
  let dark = 0;
  for (let y = 0; y < size - 1; y++) {
    for (let x = 0; x < size - 1; x++) {
      const c = /** @type {number} */ (modules[y * size + x]);
      if (c === modules[y * size + x + 1] && c === modules[(y + 1) * size + x] && c === modules[(y + 1) * size + x + 1]) total += 3;
    }
  }
  for (const m of modules) dark += m;
  const percent = (dark * 100) / (size * size);
  total += 10 * Math.floor(Math.abs(percent - 50) / 5);
  return total;
}

/**
 * `text` as an inline SVG QR code, or null if too long. Always dark on white,
 * whatever the theme: a scanner needs the contrast.
 * @param {string} text @param {string} label What the code is, for a reader
 */
export function qrSvg(text, label) {
  const matrix = qrMatrix(text);
  if (!matrix) return null;
  const { size, modules } = matrix;
  const ns = 'http://www.w3.org/2000/svg';
  const n = size + 8; // the 4-module quiet zone
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', `0 0 ${n} ${n}`);
  svg.setAttribute('class', 'qr');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', label);
  const bg = document.createElementNS(ns, 'rect');
  bg.setAttribute('width', String(n));
  bg.setAttribute('height', String(n));
  bg.setAttribute('fill', '#fff');
  svg.append(bg);
  let d = '';
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (!modules[y * size + x]) continue;
      let run = 1;
      while (x + run < size && modules[y * size + x + run]) run++;
      d += `M${x + 4} ${y + 4}h${run}v1h-${run}z`;
      x += run - 1;
    }
  }
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', d);
  path.setAttribute('fill', '#000');
  svg.append(path);
  return svg;
}
