// Renders the markdown AST (markdown.js) to DOM nodes through h(), so text
// from other people stays text: no HTML is ever parsed.
import { h } from './dom.js';
import { parseMarkdown } from './markdown.js';

const HEADINGS = /** @type {const} */ (['h1', 'h2', 'h3', 'h4', 'h5', 'h6']);

/**
 * @param {import('./markdown.js').Inline[]} nodes
 * @returns {import('./dom.js').Child[]}
 */
const inlines = (nodes) =>
  nodes.map((n) => {
    switch (n.type) {
      case 'text':
        // A newline in a message is a line break, as it was in plain text.
        return n.value.split('\n').flatMap((line, i) => (i ? [h('br'), line] : [line]));
      case 'br':
        return h('br');
      case 'code':
        return h('code', null, n.value);
      case 'strong':
        return h('strong', null, inlines(n.children));
      case 'em':
        return h('em', null, inlines(n.children));
      case 'del':
        return h('del', null, inlines(n.children));
      case 'link':
        return h('a', { href: n.href, title: n.title, target: '_blank', rel: 'noopener noreferrer' }, inlines(n.children));
    }
  });

/**
 * @param {import('./markdown.js').Block[]} list
 * @param {boolean} [tight] no <p> around a list item's paragraphs
 * @returns {import('./dom.js').Child[]}
 */
const blocks = (list, tight = false) =>
  list.map((b) => {
    switch (b.type) {
      case 'heading':
        return h(HEADINGS[b.level - 1] ?? 'p', null, inlines(b.content));
      case 'paragraph':
        return tight ? inlines(b.content) : h('p', null, inlines(b.content));
      case 'code':
        return h('pre', null, h('code', null, b.content));
      case 'blockquote':
        return h('blockquote', null, blocks(b.blocks));
      case 'hr':
        return h('hr');
      case 'list': {
        const items = b.items.map((item) => h('li', null, blocks(item, !b.loose)));
        return b.ordered ? h('ol', b.start !== 1 ? { start: b.start } : null, items) : h('ul', null, items);
      }
    }
  });

/**
 * Message text as DOM: markdown blocks, links opening in a new tab.
 * @param {string} text @returns {import('./dom.js').Child[]}
 */
export const renderMarkdown = (text) => blocks(parseMarkdown(text));
