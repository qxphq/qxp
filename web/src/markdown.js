// Markdown for message text. A port of taggr's framework-agnostic parser
// (taggr `src/frontend/src/markdown.ts`), trimmed to what a bot writes in
// chat: no tables, images or <details>. It builds an AST only; md-dom.js
// renders it with h(), so text from other people stays text.

// --- Types ---

/** @typedef {{ type: 'text', value: string } | { type: 'br' } | { type: 'code', value: string } | { type: 'strong', children: Inline[] } | { type: 'em', children: Inline[] } | { type: 'del', children: Inline[] } | { type: 'link', href: string, title?: string, children: Inline[] }} Inline */

/** @typedef {{ type: 'heading', level: number, content: Inline[] } | { type: 'paragraph', content: Inline[] } | { type: 'code', lang: string, content: string } | { type: 'blockquote', blocks: Block[] } | { type: 'list', ordered: boolean, start: number, loose: boolean, items: Block[][] } | { type: 'hr' }} Block */

// --- Entity Decoding ---

/** @type {Record<string, string>} */
const NAMED_ENTITIES = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  nbsp: '\u00A0',
  copy: '\u00A9',
  mdash: '\u2014',
  ndash: '\u2013',
  hellip: '\u2026',
  euro: '\u20AC',
  pound: '\u00A3',
  yen: '\u00A5',
  cent: '\u00A2',
  trade: '\u2122',
  reg: '\u00AE',
  deg: '\u00B0',
  plusmn: '\u00B1',
  times: '\u00D7',
  divide: '\u00F7',
  minus: '\u2212',
  ne: '\u2260',
  le: '\u2264',
  ge: '\u2265',
  asymp: '\u2248',
  infin: '\u221E',
  frac12: '\u00BD',
  frac14: '\u00BC',
  frac34: '\u00BE',
  sup2: '\u00B2',
  sup3: '\u00B3',
  micro: '\u00B5',
  para: '\u00B6',
  sect: '\u00A7',
  permil: '\u2030',
  prime: '\u2032',
  Prime: '\u2033',
  dagger: '\u2020',
  Dagger: '\u2021',
  larr: '\u2190',
  uarr: '\u2191',
  rarr: '\u2192',
  darr: '\u2193',
  harr: '\u2194',
  lArr: '\u21D0',
  rArr: '\u21D2',
  hArr: '\u21D4',
  lsquo: '\u2018',
  rsquo: '\u2019',
  sbquo: '\u201A',
  ldquo: '\u201C',
  rdquo: '\u201D',
  bdquo: '\u201E',
  lsaquo: '\u2039',
  rsaquo: '\u203A',
  iexcl: '\u00A1',
  iquest: '\u00BF',
  shy: '\u00AD',
  ensp: '\u2002',
  emsp: '\u2003',
  thinsp: '\u2009',
  zwnj: '\u200C',
  zwj: '\u200D',
  hearts: '\u2665',
  spades: '\u2660',
  clubs: '\u2663',
  diams: '\u2666',
  check: '\u2713',
  star: '\u2606',
  alpha: '\u03B1',
  beta: '\u03B2',
  gamma: '\u03B3',
  delta: '\u03B4',
  pi: '\u03C0',
  sigma: '\u03C3',
  mu: '\u03BC',
  lambda: '\u03BB',
  omega: '\u03C9',
  Delta: '\u0394',
  Sigma: '\u03A3',
  Omega: '\u03A9',
  middot: '\u00B7',
  bull: '\u2022',
  laquo: '\u00AB',
  raquo: '\u00BB',
};

const MAX_NESTING_DEPTH = 10;
const MAX_LIST_ITEMS = 1000;

const SAFE_PROTOCOLS = new Set(['https:', 'http:', 'mailto:']);

/** @param {string} url */
const isSafeUrl = (url) => {
  const cleaned = url.trim().replace(/[\t\n\r]/g, '');
  if (cleaned.startsWith('//')) return false;
  try {
    return SAFE_PROTOCOLS.has(new URL(cleaned, 'https://x.invalid').protocol);
  } catch {
    return false;
  }
};

/** @param {number} cp @returns {string | null} */
const safeFromCodePoint = (cp) => (cp > 0 && cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff) ? String.fromCodePoint(cp) : null);

/** @param {string} text */
const decodeEntities = (text) =>
  text.replace(/&(?:#(\d+)|#x([0-9a-fA-F]+)|(\w+));/g, (match, dec, hex, named) => {
    if (dec) return safeFromCodePoint(parseInt(dec)) || match;
    if (hex) return safeFromCodePoint(parseInt(hex, 16)) || match;
    if (named) return NAMED_ENTITIES[named] || match;
    return match;
  });

// --- Inline Parsing Helpers ---

/** @param {string | undefined} char */
const isWhitespace = (char) => char === undefined || /\s/.test(char);

/** @param {string | undefined} char */
const isWordChar = (char) => char !== undefined && /[\p{L}\p{N}\p{M}]/u.test(char);

// Trailing characters dropped from bare URLs (as in GFM extended autolinks).
const AUTOLINK_TRAILING = ".,;:!?'\"*_~}";

const ASCII_PUNCTUATION = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";

// Removes backslash escapes, as in link destinations and titles.
/** @param {string} s */
const unescapePunctuation = (s) => s.replace(/\\([!-\/:-@[-`{-~])/g, '$1');

// Splits a link destination into its URL and optional title:
// `url`, `url "title"`, `url 'title'` or `url (title)`.
/** @param {string} raw @returns {{ url: string, title?: string }} */
const splitDestination = (raw) => {
  const m = raw.trim().match(/^(\S*)\s+(?:"([^"]*)"|'([^']*)'|\(([^)]*)\))$/);
  if (!m) return { url: raw.trim() };
  return { url: m[1], title: m[2] ?? m[3] ?? m[4] };
};

// --- Inline Parser ---

// Inside link text (`inLink`), links and bare URLs are not recognised, so
// anchors never nest.
/**
 * @param {string} text
 * @param {number} [depth]
 * @param {boolean} [inLink]
 * @returns {Inline[]}
 */
export const parseInline = (text, depth = 0, inLink = false) => {
  if (!text) return [];
  if (depth > MAX_NESTING_DEPTH) return [{ type: 'text', value: text }];
  const n = text.length;

  // Match brackets and parens once up front, so link detection stays
  // linear even on input full of unmatched `[` or `(`.
  const bracketPair = new Int32Array(n).fill(-1);
  const parenPair = new Int32Array(n).fill(-1);
  /** @type {number[]} */
  const brackets = [];
  /** @type {number[]} */
  const parens = [];
  for (let k = 0; k < n; k++) {
    const c = text[k];
    if (c === '\\') k++;
    else if (c === '[') brackets.push(k);
    else if (c === '(') parens.push(k);
    else if (c === ']') {
      const open = brackets.pop();
      if (open !== undefined) bracketPair[open] = k;
    } else if (c === ')') {
      const open = parens.pop();
      if (open !== undefined) parenPair[open] = k;
    }
  }

  // Start offsets of maximal backtick runs, grouped by run length.
  /** @type {Map<number, number[]>} */
  const tickRuns = new Map();
  for (let k = 0; k < n; k++) {
    if (text[k] !== '`') continue;
    let e = k;
    while (e < n && text[e] === '`') e++;
    const runs = tickRuns.get(e - k);
    if (runs) runs.push(k);
    else tickRuns.set(e - k, [k]);
    k = e;
  }

  // Length of the backtick run at `i` and the start of the closing run of
  // the same length, or -1 when the code span is unclosed.
  /** @param {number} i @returns {[number, number]} */
  const codeSpanAt = (i) => {
    let len = 0;
    while (text[i + len] === '`') len++;
    const runs = tickRuns.get(len);
    if (!runs) return [len, -1];
    let lo = 0;
    let hi = runs.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (runs[mid] < i + len) lo = mid + 1;
      else hi = mid;
    }
    return [len, lo < runs.length ? runs[lo] : -1];
  };

  // End (exclusive) of `[text](dest)` whose `[` is at `open`, or -1.
  /** @param {number} open */
  const linkEnd = (open) => {
    const close = bracketPair[open];
    if (close === -1 || text[close + 1] !== '(') return -1;
    const end = parenPair[close + 1];
    return end === -1 ? -1 : end + 1;
  };

  // An autolink at `i`: `<url>`, `<email>`, or a bare URL or email at the
  // start of a word. Bare URLs lose trailing punctuation and unbalanced
  // closing parens.
  const angleRe = /<((?:https?:\/\/|mailto:)[^\s<>]+|[\w.+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+)>/iy;
  const emailRe = /[\w.+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+/y;
  const urlRe = /(?:https?:\/\/|www\.)[^\s<>\[\]]+/iy;
  /** @param {number} i @returns {{ end: number, label: string, href: string } | null} */
  const autolinkAt = (i) => {
    if (text[i] === '<') {
      angleRe.lastIndex = i;
      const m = angleRe.exec(text);
      if (!m) return null;
      const label = m[1];
      const href = /^(?:https?:|mailto:)/i.test(label) ? label : 'mailto:' + label;
      return { end: i + m[0].length, label, href };
    }
    if (i > 0 && !' \t\n('.includes(text[i - 1])) return null;
    const head = text.slice(i, i + 8).toLowerCase();
    const prefix = head.startsWith('https://') ? 8 : head.startsWith('http://') ? 7 : head.startsWith('www.') ? 4 : 0;
    if (!prefix) {
      if (!/[\w.+-]/.test(text[i] ?? '')) return null;
      emailRe.lastIndex = i;
      const m = emailRe.exec(text);
      if (!m) return null;
      const label = m[0];
      return { end: i + label.length, label, href: 'mailto:' + label };
    }
    urlRe.lastIndex = i;
    const m = urlRe.exec(text);
    if (!m) return null;
    const url = m[0];
    let opens = 0;
    let closes = 0;
    for (const c of url) {
      if (c === '(') opens++;
      else if (c === ')') closes++;
    }
    let end = url.length;
    while (end > prefix) {
      const c = url[end - 1];
      if (AUTOLINK_TRAILING.includes(c)) end--;
      else if (c === ')' && closes > opens) {
        end--;
        closes--;
      } else break;
    }
    if (end <= prefix) return null;
    const label = url.slice(0, end);
    const href = prefix === 4 ? 'https://' + label : label;
    return { end: i + end, label, href };
  };

  // End (exclusive) of the code span, link or bare URL at `i`, or -1.
  // Emphasis closers are never searched for inside these. An unclosed
  // backtick run is skipped as a whole, just as the main loop does.
  /** @param {number} i */
  const skipAt = (i) => {
    const c = text[i];
    if (c === '`') {
      const [len, close] = codeSpanAt(i);
      return close === -1 ? i + len : close + len;
    }
    if (c === '[') return linkEnd(i);
    const autolink = autolinkAt(i);
    return autolink ? autolink.end : -1;
  };

  // A closing delimiter follows a non-space; single ones must not touch the
  // same character, and `_` ones must not be followed by a word character.
  /** @param {number} k @param {string} delim */
  const isCloser = (k, delim) => {
    const c = delim[0];
    if (isWhitespace(text[k - 1])) return false;
    if (delim.length === 1 && (text[k - 1] === c || text[k + 1] === c)) return false;
    return c !== '_' || !isWordChar(text[k + delim.length]);
  };

  // Failed closer searches are cached: if none was found from X, none
  // exists from any Y >= X either, which keeps the scan linear.
  /** @type {Map<string, number>} */
  const noCloser = new Map();
  /** @param {number} start @param {string} delim */
  const findCloser = (start, delim) => {
    const failedFrom = noCloser.get(delim);
    if (failedFrom !== undefined && start >= failedFrom) return -1;
    for (let k = start; k < n; k++) {
      if (text[k] === '\\') {
        k++;
        continue;
      }
      if (k > start && text.startsWith(delim, k) && isCloser(k, delim)) return k;
      const end = skipAt(k);
      if (end !== -1) k = end - 1;
    }
    noCloser.set(delim, failedFrom === undefined ? start : Math.min(start, failedFrom));
    return -1;
  };

  // An opening delimiter must be followed by a non-space.
  /** @param {number} i @param {number} len */
  const opens = (i, len) => !isWhitespace(text[i + len]);

  /** @param {'strong' | 'em' | 'del'} type @param {number} from @param {number} to @returns {Inline} */
  const wrap = (type, from, to) => ({
    type,
    children: parseInline(text.slice(from, to), depth + 1, inLink),
  });

  // `*` or `_` emphasis at `i`: the node and the index past it, or null.
  /** @param {number} i @param {string} ch @returns {[Inline, number] | null} */
  const emphasisAt = (i, ch) => {
    const double = ch + ch;
    const triple = double + ch;
    if (text.startsWith(triple, i)) {
      if (!opens(i, 3)) return null;
      const end = findCloser(i + 3, triple);
      if (end !== -1) return [{ type: 'strong', children: [wrap('em', i + 3, end)] }, end + 3];
      // `***a** b*` or `***a* b**`: the inner delimiter closes first.
      const em = findCloser(i + 3, ch);
      const strong = findCloser(i + 3, double);
      if (em === -1 || strong === -1) return null;
      return strong < em ? [wrap('em', i + 1, em), em + 1] : [wrap('strong', i + 2, strong), strong + 2];
    }
    if (text.startsWith(double, i)) {
      if (!opens(i, 2)) return null;
      const end = findCloser(i + 2, double);
      return end === -1 ? null : [wrap('strong', i + 2, end), end + 2];
    }
    if (!opens(i, 1)) return null;
    const end = findCloser(i + 1, ch);
    return end === -1 ? null : [wrap('em', i + 1, end), end + 1];
  };

  /** @type {Inline[]} */
  const result = [];
  let buf = '';
  let i = 0;

  const flush = () => {
    if (buf) {
      result.push({ type: 'text', value: buf.includes('&') ? decodeEntities(buf) : buf });
      buf = '';
    }
  };

  while (i < n) {
    const ch = text[i];

    // Backslash before a newline: hard line break
    if (ch === '\\' && text[i + 1] === '\n') {
      flush();
      result.push({ type: 'br' });
      i += 2;
      continue;
    }

    // Escape: any ASCII punctuation. The escaped character gets its own
    // text node, so an escaped `&` can't start an entity.
    if (ch === '\\' && i + 1 < n && ASCII_PUNCTUATION.includes(text[i + 1])) {
      flush();
      result.push({ type: 'text', value: text[i + 1] });
      i += 2;
      continue;
    }

    // Hard line break: two+ spaces before newline
    if (ch === ' ' && text[i + 1] === ' ') {
      let j = i + 2;
      while (j < n && text[j] === ' ') j++;
      if (text[j] === '\n') {
        flush();
        result.push({ type: 'br' });
        i = j + 1;
      } else {
        buf += text.slice(i, j);
        i = j;
      }
      continue;
    }

    // HTML <br>
    if (ch === '<') {
      const brMatch = /^<br\s*\/?\s*>/i.exec(text.slice(i, i + 16));
      if (brMatch) {
        flush();
        result.push({ type: 'br' });
        i += brMatch[0].length;
        continue;
      }
    }

    // Image syntax is not supported: it stays literal text.
    if (ch === '!' && text[i + 1] === '[') {
      const end = linkEnd(i + 1);
      if (end !== -1) {
        buf += text.slice(i, end);
        i = end;
        continue;
      }
    }

    // Link [text](url)
    if (ch === '[' && !inLink) {
      const end = linkEnd(i);
      if (end !== -1) {
        const close = bracketPair[i];
        const dest = splitDestination(text.slice(close + 2, end - 1));
        // Decode entities and escapes before the safety check, so
        // `&#106;avascript:` can't slip past as a relative URL.
        const url = unescapePunctuation(decodeEntities(dest.url));
        /** @type {{ title?: string }} */
        const title = dest.title === undefined ? {} : { title: unescapePunctuation(decodeEntities(dest.title)) };
        if (isSafeUrl(url)) {
          flush();
          const label = text.slice(i + 1, close);
          result.push({
            type: 'link',
            href: url,
            ...title,
            children: parseInline(label, depth + 1, true),
          });
        } else {
          buf += text.slice(i, end);
        }
        i = end;
        continue;
      }
    }

    // Autolink: <url>, <email>, bare URLs and emails
    const autolink = inLink ? null : autolinkAt(i);
    if (autolink) {
      flush();
      result.push({
        type: 'link',
        href: decodeEntities(autolink.href),
        children: [{ type: 'text', value: autolink.label }],
      });
      i = autolink.end;
      continue;
    }

    // Code span
    if (ch === '`') {
      const [len, close] = codeSpanAt(i);
      if (close === -1) {
        // No matching closer: emit the backticks as literal text
        buf += text.slice(i, i + len);
        i += len;
        continue;
      }
      flush();
      let code = text.slice(i + len, close);
      if (code.trim() !== '' && code[0] === ' ' && code[code.length - 1] === ' ') code = code.slice(1, -1);
      result.push({ type: 'code', value: code });
      i = close + len;
      continue;
    }

    // Underscores inside a word stay literal
    if (ch === '_' && isWordChar(text[i - 1])) {
      let j = i;
      while (text[j] === '_') j++;
      buf += text.slice(i, j);
      i = j;
      continue;
    }

    // Emphasis: *em*, **strong**, ***both*** (also with `_`)
    if (ch === '*' || ch === '_') {
      const em = emphasisAt(i, ch);
      if (em) {
        flush();
        result.push(em[0]);
        i = em[1];
        continue;
      }
    }

    // Strikethrough: ~~text~~ or ~text~
    if (ch === '~') {
      const delim = text.startsWith('~~', i) ? '~~' : '~';
      if (opens(i, delim.length)) {
        const end = findCloser(i + delim.length, delim);
        if (end !== -1) {
          flush();
          result.push(wrap('del', i + delim.length, end));
          i = end + delim.length;
          continue;
        }
      }
    }

    buf += ch;
    i++;
  }

  flush();
  return result;
};

// --- Block Parsing Helpers ---

// A backtick fence's info string may not contain backticks.
const FENCE_RE = /^(?:(`{3,})([^`]*)|(~{3,})(.*))$/;

const HR_RE = /^(?:[-*_]\s*){3,}$/;

const LIST_ITEM_RE = /^([ \t]*)([-*+]|\d{1,9}[.)])([ \t]+)(.*)$/;

// Items of one list share a bullet character or an ordered delimiter.
/** @param {string} marker */
const listKind = (marker) => (/\d/.test(marker) ? marker[marker.length - 1] : marker);

// Width of the leading whitespace from column `from`, with tab stops every
// 4 columns.
/** @param {string} line @param {number} [from] */
const indentWidth = (line, from = 0) => {
  let col = from;
  for (const c of line) {
    if (c === '\t') col += 4 - (col % 4);
    else if (c === ' ') col++;
    else break;
  }
  return col - from;
};

// Removes up to `cols` columns of leading whitespace, splitting a tab if
// needed.
/** @param {string} line @param {number} cols */
const dropColumns = (line, cols) => {
  let col = 0;
  let k = 0;
  while (k < line.length && col < cols) {
    if (line[k] === ' ') col++;
    else if (line[k] === '\t') {
      const width = 4 - (col % 4);
      if (col + width > cols) return ' '.repeat(col + width - cols) + line.slice(k + 1);
      col += width;
    } else break;
    k++;
  }
  return line.slice(k);
};

// Tracks whether a fenced code block is open across a sequence of lines.
const fenceTracker = () => {
  /** @type {string | null} */
  let fence = null;
  return {
    /** @param {string} line */
    push(line) {
      const t = line.trim();
      if (fence) {
        if (t.length >= fence.length && t === fence[0].repeat(t.length)) fence = null;
      } else {
        const m = t.match(FENCE_RE);
        if (m) fence = m[1] ?? m[3];
      }
    },
    get open() {
      return fence !== null;
    },
  };
};

const SETEXT_RE = /^ {0,3}(=+|-+)[ \t]*$/;

// Whether `line` interrupts a paragraph. Only lists starting at 1 may.
/** @param {string} line */
const isBlockStart = (line) => {
  const t = line.trim();
  if (/^#{1,6}\s/.test(t)) return true;
  if (HR_RE.test(t)) return true;
  if (FENCE_RE.test(t)) return true;
  if (t.startsWith('>')) return true;
  if (/^[-*+] /.test(t)) return true;
  if (/^1[.)] /.test(t)) return true;
  return false;
};

// --- Block Parser ---

// A line lacking its container's `>` or indent still continues a paragraph
// left open by the previous line ("lazy continuation").
/** @param {string | undefined} prev @param {boolean} fenceOpen @param {string} line */
const continuesLazily = (prev, fenceOpen, line) => {
  if (fenceOpen || prev === undefined || line.trim() === '') return false;
  const p = prev.trim();
  if (p === '' || /^#{1,6}(?:\s|$)/.test(p) || HR_RE.test(p)) return false;
  if (FENCE_RE.test(p) || SETEXT_RE.test(prev)) return false;
  return !isBlockStart(line);
};

// Parses blocks and reports whether blank lines separate any of them.
/** @param {string} input @param {number} depth @returns {{ blocks: Block[], gap: boolean }} */
const parseContainer = (input, depth) => {
  if (depth > MAX_NESTING_DEPTH)
    return {
      blocks: input ? [{ type: 'paragraph', content: parseInline(input) }] : [],
      gap: false,
    };
  const lines = input.split('\n');
  /** @type {Block[]} */
  const blocks = [];
  let i = 0;
  let sawBlank = false;
  let gap = false;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    // Empty line
    if (trimmed === '') {
      if (blocks.length) sawBlank = true;
      i++;
      continue;
    }
    if (sawBlank) gap = true;

    // Fenced code block
    const fenceMatch = trimmed.match(FENCE_RE);
    if (fenceMatch) {
      const fence = fenceMatch[1] ?? fenceMatch[3];
      const lang = (fenceMatch[2] ?? fenceMatch[4]).trim();
      /** @type {string[]} */
      const codeLines = [];
      i++;
      const fenceCloseRe = fence[0] === '`' ? new RegExp(`^\`{${fence.length},}$`) : new RegExp(`^~{${fence.length},}$`);
      while (i < lines.length) {
        if (fenceCloseRe.test(lines[i].trim())) {
          i++;
          break;
        }
        codeLines.push(lines[i]);
        i++;
      }
      blocks.push({ type: 'code', lang, content: codeLines.join('\n') });
      continue;
    }

    // ATX heading
    const headingMatch = trimmed.match(/^(#{1,6})\s+(.*?)(?:\s+#+\s*)?$/);
    if (headingMatch) {
      blocks.push({
        type: 'heading',
        level: headingMatch[1].length,
        content: parseInline(headingMatch[2]),
      });
      i++;
      continue;
    }

    // Horizontal rule
    if (HR_RE.test(trimmed)) {
      blocks.push({ type: 'hr' });
      i++;
      continue;
    }

    // Blockquote (trailing spaces are kept for hard line breaks)
    if (trimmed.startsWith('>')) {
      /** @type {string[]} */
      const quoteLines = [];
      const fence = fenceTracker();
      while (i < lines.length) {
        const t = lines[i].trimStart();
        /** @type {string} */
        let content;
        if (t.startsWith('> ')) content = t.slice(2);
        else if (t.startsWith('>')) content = t.slice(1);
        else if (continuesLazily(quoteLines[quoteLines.length - 1], fence.open, lines[i])) content = lines[i];
        else break;
        quoteLines.push(content);
        fence.push(content);
        i++;
      }
      blocks.push({
        type: 'blockquote',
        blocks: parseBlocks(quoteLines.join('\n'), depth + 1),
      });
      continue;
    }

    // List
    const listMatch = line.match(LIST_ITEM_RE);
    if (listMatch) {
      const baseIndent = indentWidth(listMatch[1]);
      const kind = listKind(listMatch[2]);
      const ordered = kind === '.' || kind === ')';
      /** @param {string} l */
      const sibling = (l) => {
        const m = l.match(LIST_ITEM_RE);
        return m && indentWidth(m[1]) === baseIndent && listKind(m[2]) === kind ? m : null;
      };
      // Item content is indented past the marker; a nested list item
      // only needs two more spaces than its parent's marker.
      let contentIndent = 0;
      /** @param {string} l */
      const belongs = (l) => {
        const indent = indentWidth(l);
        return indent >= contentIndent || (indent >= baseIndent + 2 && LIST_ITEM_RE.test(l));
      };
      /** @type {string[][]} */
      const items = [];
      /** @type {string[] | null} */
      let current = null;
      let fence = fenceTracker();
      /** @param {string} l */
      const add = (l) => {
        current?.push(l);
        fence.push(l);
      };

      while (i < lines.length) {
        const li = lines[i];
        const m = sibling(li);
        if (m) {
          if (current) items.push(current);
          current = null;
          if (items.length >= MAX_LIST_ITEMS) break;
          // Content starts after 1-4 columns of padding; more means
          // the padding is part of the content.
          const markerEnd = baseIndent + m[2].length;
          const padWidth = indentWidth(m[3], markerEnd);
          const padding = padWidth > 4 || !m[4] ? 1 : padWidth;
          contentIndent = markerEnd + padding;
          current = [];
          fence = fenceTracker();
          add(' '.repeat(padWidth - padding) + m[4]);
          i++;
        } else if (li.trim() === '') {
          // Blank lines stay in the list only if it goes on after them.
          let j = i + 1;
          while (j < lines.length && lines[j].trim() === '') j++;
          if (j === lines.length || !(sibling(lines[j]) || belongs(lines[j]))) break;
          for (; i < j; i++) current?.push('');
        } else if (belongs(li) || continuesLazily(current?.[current.length - 1], fence.open, li)) {
          add(dropColumns(li, contentIndent));
          i++;
        } else {
          break;
        }
      }
      if (current) items.push(current);
      // Loose if blank lines separate items or blocks inside an item.
      let loose = false;
      const parsed = items.map((ls, k) => {
        if (k < items.length - 1 && ls[ls.length - 1] === '') loose = true;
        const item = parseContainer(ls.join('\n'), depth + 1);
        if (item.gap) loose = true;
        return item.blocks;
      });
      blocks.push({
        type: 'list',
        ordered,
        start: ordered ? parseInt(listMatch[2]) : 1,
        loose,
        items: parsed,
      });
      continue;
    }

    // Paragraph: always takes its first line, so no line is ever dropped.
    // A `===` or `---` underline turns it into a heading.
    const paraLines = [line];
    let level = 0;
    i++;
    while (i < lines.length && lines[i].trim() !== '') {
      const underline = lines[i].match(SETEXT_RE);
      if (underline) {
        level = underline[1][0] === '=' ? 1 : 2;
        i++;
        break;
      }
      if (isBlockStart(lines[i])) break;
      paraLines.push(lines[i]);
      i++;
    }
    const content = parseInline(paraLines.join('\n'));
    blocks.push(level ? { type: 'heading', level, content } : { type: 'paragraph', content });
  }

  return { blocks, gap };
};

/** @param {string} input @param {number} [depth] @returns {Block[]} */
const parseBlocks = (input, depth = 0) => parseContainer(input, depth).blocks;

/** @param {string} md @returns {Block[]} */
export const parseMarkdown = (md) => parseBlocks(md);
