// The markdown parser (src/markdown.js): a port of taggr's, trimmed to what
// a bot writes in chat. Cases come from taggr's markdown.test.ts; tables,
// images and <details> are not supported and stay text.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseInline, parseMarkdown } from '../src/markdown.js';

const text = (value) => ({ type: 'text', value });
const types = (md) => parseMarkdown(md).map((b) => b.type);

test('emphasis nests inside strong', () => {
  assert.deepEqual(parseInline('***x***'), [
    { type: 'strong', children: [{ type: 'em', children: [text('x')] }] },
  ]);
});

test('links carry href and parsed children', () => {
  assert.deepEqual(parseInline('[a *b*](https://e.com)'), [
    {
      type: 'link',
      href: 'https://e.com',
      children: [text('a '), { type: 'em', children: [text('b')] }],
    },
  ]);
});

test('unsafe URL stays literal text', () => {
  assert.deepEqual(parseInline('[x](javascript:alert(1))'), [text('[x](javascript:alert(1))')]);
});

test('link and text entities are decoded', () => {
  assert.deepEqual(parseInline('[x](https://e.com/?a&#38;b) &amp; y'), [
    { type: 'link', href: 'https://e.com/?a&b', children: [text('x')] },
    text(' & y'),
  ]);
});

test('block content is parsed into inline nodes', () => {
  assert.deepEqual(parseMarkdown('hello *world*'), [
    { type: 'paragraph', content: [text('hello '), { type: 'em', children: [text('world')] }] },
  ]);
});

test('underscore inside a Cyrillic word stays literal', () => {
  assert.deepEqual(parseInline('при_вет_'), [text('при_вет_')]);
});

test('underscore emphasis still works around Cyrillic', () => {
  assert.deepEqual(parseInline('_привет_'), [{ type: 'em', children: [text('привет')] }]);
});

test('unmatched brackets parse in linear time', () => {
  for (const input of ['['.repeat(99999) + ']', '[]('.repeat(33333) + ')', 'a' + ' '.repeat(99998) + 'b']) {
    const start = performance.now();
    parseMarkdown(input);
    assert.ok(performance.now() - start < 1000, `too slow: ${input[0]}`);
  }
});

test('a table is a paragraph, not a table', () => {
  assert.deepEqual(parseMarkdown('| a |\n| --- |\n| *b* |'), [
    { type: 'paragraph', content: [text('| a |\n| --- |\n| '), { type: 'em', children: [text('b')] }, text(' |')] },
  ]);
});

test('image syntax stays literal text', () => {
  assert.deepEqual(parseInline('![a](https://e.com/i.png)'), [text('![a](https://e.com/i.png)')]);
  assert.deepEqual(parseInline('![a](https://e.com/i.png "t")'), [text('![a](https://e.com/i.png "t")')]);
});

test('<details> is a paragraph, not a fold', () => {
  assert.deepEqual(parseMarkdown('<details><summary>s</summary>body</details>\n\nafter'), [
    { type: 'paragraph', content: [text('<details><summary>s</summary>body</details>')] },
    { type: 'paragraph', content: [text('after')] },
  ]);
});

test('bullet list nests under an ordered item with two spaces', () => {
  assert.deepEqual(parseMarkdown('1. a\n  - b\n2. c'), [
    {
      type: 'list',
      ordered: true,
      start: 1,
      loose: false,
      items: [
        [
          { type: 'paragraph', content: [text('a')] },
          { type: 'list', ordered: false, start: 1, loose: false, items: [[{ type: 'paragraph', content: [text('b')] }]] },
        ],
        [{ type: 'paragraph', content: [text('c')] }],
      ],
    },
  ]);
});

test('indented paragraph after a blank line continues the list item', () => {
  assert.deepEqual(parseMarkdown('- a\n\n  more\n- b'), [
    {
      type: 'list',
      ordered: false,
      start: 1,
      loose: true,
      items: [
        [
          { type: 'paragraph', content: [text('a')] },
          { type: 'paragraph', content: [text('more')] },
        ],
        [{ type: 'paragraph', content: [text('b')] }],
      ],
    },
  ]);
});

test('fenced code with a blank line stays inside the list item', () => {
  assert.deepEqual(parseMarkdown('- a\n  ```\n  x\n\n  y\n  ```\n- b'), [
    {
      type: 'list',
      ordered: false,
      start: 1,
      loose: false,
      items: [
        [
          { type: 'paragraph', content: [text('a')] },
          { type: 'code', lang: '', content: 'x\n\ny' },
        ],
        [{ type: 'paragraph', content: [text('b')] }],
      ],
    },
  ]);
});

test('different list markers start separate lists', () => {
  const blocks = parseMarkdown('- a\n1. b\n* c');
  assert.deepEqual(
    blocks.map((b) => b.type === 'list' && [b.ordered, b.items.length]),
    [
      [false, 1],
      [true, 1],
      [false, 1],
    ],
  );
});

test('backtick fence info string may not contain backticks', () => {
  assert.deepEqual(parseMarkdown('```a``` b\n\nnext'), [
    { type: 'paragraph', content: [{ type: 'code', value: 'a' }, text(' b')] },
    { type: 'paragraph', content: [text('next')] },
  ]);
});

test('list items past the limit start a new list', () => {
  const md = Array.from({ length: 1002 }, (_, k) => `- i${k}`).join('\n');
  const blocks = parseMarkdown(md);
  assert.deepEqual(
    blocks.map((b) => b.type === 'list' && b.items.length),
    [1000, 2],
  );
});

test('spaced asterisks are not emphasis', () => {
  assert.deepEqual(parseInline('5 * 3 * 2'), [text('5 * 3 * 2')]);
  assert.deepEqual(parseInline('2 ** 3 ** 4'), [text('2 ** 3 ** 4')]);
});

test('tildes need flanking text to strike through', () => {
  assert.deepEqual(parseInline('~5 km to ~10 km'), [text('~5 km to ~10 km')]);
  assert.deepEqual(parseInline('~gone~'), [{ type: 'del', children: [text('gone')] }]);
});

test('emphasis closers are not taken from inside URLs', () => {
  assert.deepEqual(parseInline('~5 users https://x.com/~bob'), [
    text('~5 users '),
    { type: 'link', href: 'https://x.com/~bob', children: [text('https://x.com/~bob')] },
  ]);
});

test('emphasis closers are not taken from inside links', () => {
  assert.deepEqual(parseInline('*a [b*](https://e.com)'), [
    text('*a '),
    { type: 'link', href: 'https://e.com', children: [text('b*')] },
  ]);
});

test('emphasis around a bare URL', () => {
  assert.deepEqual(parseInline('*see https://x.com*'), [
    {
      type: 'em',
      children: [text('see '), { type: 'link', href: 'https://x.com', children: [text('https://x.com')] }],
    },
  ]);
});

test('triple asterisks split by the delimiter that closes first', () => {
  const strongA = { type: 'strong', children: [text('a')] };
  const emA = { type: 'em', children: [text('a')] };
  assert.deepEqual(parseInline('***a** b*'), [{ type: 'em', children: [strongA, text(' b')] }]);
  assert.deepEqual(parseInline('***a* b**'), [{ type: 'strong', children: [emA, text(' b')] }]);
  assert.deepEqual(parseInline('***a**'), [text('*'), strongA]);
});

test('double underscores make strong text', () => {
  assert.deepEqual(parseInline('__bold__'), [{ type: 'strong', children: [text('bold')] }]);
  assert.deepEqual(parseInline('foo__bar__'), [text('foo__bar__')]);
});

test('bare URL keeps balanced closing parens', () => {
  const url = 'https://en.wikipedia.org/wiki/Foo_(bar)';
  const link = { type: 'link', href: url, children: [text(url)] };
  assert.deepEqual(parseInline(url), [link]);
  assert.deepEqual(parseInline(`(see ${url}).`), [text('(see '), link, text(').')]);
});

test('hard line break inside a blockquote', () => {
  assert.deepEqual(parseMarkdown('> a  \n> b'), [
    { type: 'blockquote', blocks: [{ type: 'paragraph', content: [text('a'), { type: 'br' }, text('b')] }] },
  ]);
});

test('only ordered lists starting at 1 interrupt a paragraph', () => {
  assert.deepEqual(types('In\n2020. was a year'), ['paragraph']);
  assert.deepEqual(types('In\n1. first'), ['paragraph', 'list']);
});

test('underscore closer is found past an intraword underscore', () => {
  assert.deepEqual(parseInline('_a_b c_'), [{ type: 'em', children: [text('a_b c')] }]);
});

test('link titles', () => {
  assert.deepEqual(parseInline('[x](https://e.com "t")'), [
    { type: 'link', href: 'https://e.com', title: 't', children: [text('x')] },
  ]);
});

test('link text never contains links or bare URLs', () => {
  assert.deepEqual(parseInline('[see https://x.com](https://y.com)'), [
    { type: 'link', href: 'https://y.com', children: [text('see https://x.com')] },
  ]);
  assert.deepEqual(parseInline('[a [b](https://x.com)](https://y.com)'), [
    { type: 'link', href: 'https://y.com', children: [text('a [b](https://x.com)')] },
  ]);
});

test('any ASCII punctuation can be escaped', () => {
  assert.deepEqual(parseMarkdown('\\- not a list'), [{ type: 'paragraph', content: [text('-'), text(' not a list')] }]);
  assert.deepEqual(parseMarkdown('\\# not a heading'), [
    { type: 'paragraph', content: [text('#'), text(' not a heading')] },
  ]);
  assert.deepEqual(parseInline('\\( \\<'), [text('('), text(' '), text('<')]);
  assert.deepEqual(parseInline('a \\&amp; b'), [text('a '), text('&'), text('amp; b')]);
});

test('escapes are removed from link destinations before the safety check', () => {
  assert.deepEqual(parseInline('[x](https://e.com/a\\)b)'), [
    { type: 'link', href: 'https://e.com/a)b', children: [text('x')] },
  ]);
  assert.deepEqual(parseInline('[x](javascript\\:alert(1))'), [text('[x](javascript\\:alert(1))')]);
});

test('lazy continuation lines stay in the list item', () => {
  assert.deepEqual(parseMarkdown('- a\nb'), [
    {
      type: 'list',
      ordered: false,
      start: 1,
      loose: false,
      items: [[{ type: 'paragraph', content: [text('a\nb')] }]],
    },
  ]);
});

test('lazy continuation lines stay in the blockquote', () => {
  assert.deepEqual(parseMarkdown('> a\nb\n\nc'), [
    { type: 'blockquote', blocks: [{ type: 'paragraph', content: [text('a\nb')] }] },
    { type: 'paragraph', content: [text('c')] },
  ]);
});

test('lazy continuation stops at block starts and open fences', () => {
  assert.deepEqual(types('> a\n# h'), ['blockquote', 'heading']);
  assert.deepEqual(types('> ```\n> x\ny'), ['blockquote', 'paragraph']);
  assert.deepEqual(types('- a\n- b\n\nc'), ['list', 'paragraph']);
});

test('underlined headings', () => {
  assert.deepEqual(parseMarkdown('Title\n===\n\nSub\n---'), [
    { type: 'heading', level: 1, content: [text('Title')] },
    { type: 'heading', level: 2, content: [text('Sub')] },
  ]);
  assert.deepEqual(types('Para\n\n---'), ['paragraph', 'hr']);
});

test('backslash before a newline is a hard line break', () => {
  assert.deepEqual(parseInline('a\\\nb'), [text('a'), { type: 'br' }, text('b')]);
});

test('single-backtick code spans strip one padding space', () => {
  assert.deepEqual(parseInline('` a `'), [{ type: 'code', value: 'a' }]);
  assert.deepEqual(parseInline('`  `'), [{ type: 'code', value: '  ' }]);
});

test('autolinks: uppercase URLs, emails and angle brackets', () => {
  const link = (href, label) => ({ type: 'link', href, children: [text(label)] });
  assert.deepEqual(parseInline('HTTPS://x.com'), [link('HTTPS://x.com', 'HTTPS://x.com')]);
  assert.deepEqual(parseInline('WWW.x.com'), [link('https://WWW.x.com', 'WWW.x.com')]);
  assert.deepEqual(parseInline('mail foo.bar@x.com.'), [text('mail '), link('mailto:foo.bar@x.com', 'foo.bar@x.com'), text('.')]);
  assert.deepEqual(parseInline('<https://x.com/a b>'), [text('<https://x.com/a b>')]);
  assert.deepEqual(parseInline('<https://x.com/a_b_>'), [link('https://x.com/a_b_', 'https://x.com/a_b_')]);
  assert.deepEqual(parseInline('<me@x.com>'), [link('mailto:me@x.com', 'me@x.com')]);
  assert.deepEqual(parseInline('hi @alice'), [text('hi @alice')]);
});

test('blank lines make a list loose', () => {
  const loose = (md) => parseMarkdown(md).map((b) => b.type === 'list' && b.loose);
  assert.deepEqual(loose('- a\n- b'), [false]);
  assert.deepEqual(loose('- a\n\n- b'), [true]);
  assert.deepEqual(loose('- a\n  - b\n\n  - c'), [false]);
  assert.deepEqual(loose('- a\n  ```\n  x\n\n  y\n  ```'), [false]);
});

test('more named entities are decoded', () => {
  assert.deepEqual(parseInline('&euro; &trade; &rarr; &unknown;'), [text('€ ™ → &unknown;')]);
});

test('tab indentation nests list items', () => {
  const blocks = parseMarkdown('- a\n\t- b');
  assert.equal(blocks.length, 1);
  const item = blocks[0].type === 'list' ? blocks[0].items[0] : [];
  assert.deepEqual(
    item.map((b) => b.type),
    ['paragraph', 'list'],
  );
});

test('tab after a list marker', () => {
  assert.deepEqual(parseMarkdown('-\tfoo'), [
    {
      type: 'list',
      ordered: false,
      start: 1,
      loose: false,
      items: [[{ type: 'paragraph', content: [text('foo')] }]],
    },
  ]);
});

test('ordered list numbers have at most 9 digits', () => {
  assert.deepEqual(types('1234567890. no'), ['paragraph']);
  assert.deepEqual(types('123456789. yes'), ['list']);
});
