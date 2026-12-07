// The chat list (with group invitations and the archive) and search.

import { h, fill, icon } from '../dom.js';
import { actionButton, avatar, header, linkButton, when } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../model.js').Conversation} Conversation */

/** @param {App} app @param {Conversation} c */
function row(app, c) {
  const preview = c.last ? `${c.group && c.last.sender !== app.model.me ? app.model.name(c.last.sender) + ': ' : ''}${c.last.text}` : '';
  return h(
    'a',
    { class: 'row', href: `#/chat/${c.id}` },
    avatar(c.title),
    h(
      'div',
      { class: 'grow' },
      h('div', { class: 'line' }, h('span', { class: 'name' }, c.title), c.last && h('span', { class: 'time' }, when(c.last.received_at))),
      h(
        'div',
        { class: 'line' },
        h('span', { class: 'preview' }, c.meta.draft ? `Draft: ${c.meta.draft}` : preview),
        h(
          'span',
          { class: 'flags' },
          c.meta.pinned && h('span', { title: 'Pinned' }, '📌'),
          c.meta.muted && h('span', { title: 'Muted' }, '🔕'),
          c.unread > 0 && h('span', { class: c.meta.muted ? 'badge muted' : 'badge' }, c.unread),
        ),
      ),
    ),
  );
}

/** @param {App} app @param {boolean} archived @returns {Screen} */
export function chats(app, archived = false) {
  const list = h('div', { class: 'list' });
  const relayStatus = h('p', { class: 'notice' });
  const el = h(
    'div',
    { class: 'screen' },
    archived
      ? header('Archived', { back: '#/' })
      : header('Chats', {
          actions: [
            h('a', { class: 'icon', href: '#/search', 'aria-label': 'Search' }, icon('search')),
            h('a', { class: 'icon', href: '#/contacts', 'aria-label': 'Contacts' }, icon('people')),
            h('a', { class: 'icon', href: '#/settings', 'aria-label': 'Settings' }, icon('settings')),
          ],
        }),
    relayStatus,
    h('main', { class: 'scroll' }, list),
  );

  function update() {
    const m = app.model;
    const relay = m.state.relay;
    relayStatus.textContent = !relay?.ready
      ? 'Connecting to your relay…'
      : app.persisted
        ? ''
        : 'This browser may delete qxp data when space runs low. Add qxp to your home screen to keep it.';
    relayStatus.hidden = !relayStatus.textContent;

    const all = m.conversations();
    const shown = all.filter((c) => !!c.meta.archived === archived);
    const archivedCount = all.filter((c) => c.meta.archived).length;
    const invitations = archived ? [] : m.invitations();
    fill(
      list,
      invitations.map((g) =>
        h(
          'div',
          { class: 'row invitation' },
          avatar(g.name || 'Group'),
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'name' }, g.name || 'Group'),
            h('div', { class: 'preview' }, `${m.name(g.owner)} added you · ${g.members.length} members`),
          ),
          actionButton(app, 'Join', () => app.engine.joinGroup(g.id), { class: 'button small primary' }),
          actionButton(app, 'Decline', () => app.engine.leaveGroup(g.id), { class: 'button small' }),
        ),
      ),
      shown.map((c) => row(app, c)),
      !shown.length &&
        !invitations.length &&
        h(
          'div',
          { class: 'empty' },
          archived ? 'No archived chats.' : h('p', null, 'No chats yet. Invite someone to start.'),
          !archived && linkButton('#/invite', 'Invite someone'),
        ),
      !archived && archivedCount > 0 && h('a', { class: 'row subtle', href: '#/archived' }, `Archived (${archivedCount})`),
    );
  }
  update();
  return { el, update };
}

/** @param {App} app @returns {Screen} */
export function search(app) {
  const input = h('input', { type: 'search', placeholder: 'Search messages', autofocus: true });
  const results = h('div', { class: 'list' });
  function update() {
    const m = app.model;
    const found = m.search(input.value).slice(0, 200);
    fill(
      results,
      found.map((msg) => {
        const c = m.conversation(msg.conversation);
        return h(
          'a',
          { class: 'row', href: `#/chat/${msg.conversation}/${msg.sender}.${msg.message_id}` },
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'line' }, h('span', { class: 'name' }, c?.title ?? '?'), h('span', { class: 'time' }, when(msg.created_at))),
            h('div', { class: 'preview wrap' }, `${m.name(msg.sender)}: ${msg.text}`),
          ),
        );
      }),
      input.value.trim() && !found.length && h('p', { class: 'empty' }, 'Nothing found.'),
    );
  }
  input.addEventListener('input', update);
  const el = h('div', { class: 'screen' }, header('Search', { back: '#/' }), h('div', { class: 'pad' }, input), h('main', { class: 'scroll' }, results));
  queueMicrotask(() => input.focus());
  return { el, update };
}
