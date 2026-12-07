// The chat list (with group invitations and the archive) and search.

import { h, fill, icon } from '../dom.js';
import { actionButton, avatar, header, linkButton, when } from '../ui.js';
import { summary } from '../store.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../model.js').Conversation} Conversation */

/** localStorage key: the storage notice was dismissed. */
const NOTICE_DISMISSED = 'qxp.storage-notice-dismissed';

/** The conversation id the main pane shows, if any. */
function current() {
  const [page, id] = location.hash.replace(/^#\/?/, '').split('/');
  return page === 'chat' || page === 'info' ? id : null;
}

/** @param {App} app @param {Conversation} c @param {string | null} open */
function row(app, c, open) {
  const m = app.model;
  const text = c.last?.deleted ? 'Message deleted' : c.last && summary(c.last);
  const preview = c.last ? `${c.group && c.last.sender !== m.me ? m.name(c.last.sender) + ': ' : ''}${text}` : '';
  return h(
    'a',
    { class: 'row', href: `#/chat/${c.id}`, 'aria-current': c.id === open && 'page' },
    avatar(c.title, c.peer?.profile ?? c.id, c.peer?.avatar),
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
          c.meta.pinned && h('span', { title: 'Pinned' }, icon('pin')),
          c.meta.muted && h('span', { title: 'Muted' }, icon('muted')),
          c.unread > 0 && h('span', { class: c.meta.muted ? 'badge muted' : 'badge' }, c.unread),
        ),
      ),
    ),
  );
}

/** @param {App} app @param {boolean} archived @returns {Screen} */
export function chats(app, archived = false) {
  const list = h('div', { class: 'list' });
  const notice = h('p', { class: 'notice' });
  const menu = h(
    'nav',
    { class: 'menu', hidden: true },
    h('a', { href: '#/invite' }, 'Invite someone'),
    h('a', { href: '#/add' }, 'Add from invitation'),
    h('a', { href: '#/new-group' }, 'New group'),
    h('a', { href: '#/contacts' }, 'Contacts'),
  );
  const fab = h(
    'button',
    {
      class: 'fab',
      'aria-label': 'New',
      onclick: (/** @type {Event} */ e) => {
        e.stopPropagation();
        menu.hidden = !menu.hidden;
      },
    },
    icon('plus'),
  );
  if (!archived) document.addEventListener('click', () => (menu.hidden = true));

  const el = h(
    'div',
    { class: 'screen' },
    archived
      ? header('Archived', { back: '#/' })
      : header('Chats', {
          actions: [
            h('a', { class: 'icon', href: '#/search', 'aria-label': 'Search' }, icon('search')),
            h('a', { class: 'icon', href: '#/settings', 'aria-label': 'Settings' }, icon('settings')),
          ],
        }),
    !archived && notice,
    h('main', { class: 'scroll' }, list),
    !archived && [menu, fab],
  );

  function update() {
    const m = app.model;
    const relay = m.state.relay;
    const storage = !app.persisted && !localStorage.getItem(NOTICE_DISMISSED);
    fill(
      notice,
      app.updateReady
        ? [
            h('span', { class: 'grow' }, 'A new version of qxp is available.'),
            h('button', { class: 'button small primary', onclick: () => location.reload() }, 'Reload'),
          ]
        : !relay?.ready
        ? h('span', { class: 'grow' }, 'Connecting to your relay…')
        : storage && [
            h('span', { class: 'grow' }, 'This browser may delete qxp data when space runs low. Add qxp to your home screen to keep it.'),
            h(
              'button',
              {
                class: 'icon small',
                'aria-label': 'Dismiss',
                onclick: () => {
                  localStorage.setItem(NOTICE_DISMISSED, '1');
                  update();
                },
              },
              icon('close'),
            ),
          ],
    );
    notice.hidden = !notice.childNodes.length;

    const open = current();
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
          avatar(g.name || 'Group', g.id),
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'name' }, g.name || 'Group'),
            h('div', { class: 'preview' }, `${m.name(g.owner)} added you`),
          ),
          actionButton(app, 'Join', () => app.engine.joinGroup(g.id), { class: 'button small primary' }),
          actionButton(app, 'Decline', () => app.engine.leaveGroup(g.id), { class: 'button small' }),
        ),
      ),
      shown.map((c) => row(app, c, open)),
      !shown.length &&
        !invitations.length &&
        h(
          'div',
          { class: 'empty' },
          h('p', null, archived ? 'No archived chats.' : 'No chats yet.'),
          !archived && linkButton('#/invite', 'Invite someone', 'button primary'),
        ),
      !archived && archivedCount > 0 && h('a', { class: 'row subtle', href: '#/archived' }, `Archived (${archivedCount})`),
    );
  }
  update();
  return { el, update };
}

/** @param {App} app @returns {Screen} */
export function search(app) {
  const input = h('input', { type: 'search', placeholder: 'Search messages', 'aria-label': 'Search messages' });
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
            h('div', { class: 'preview wrap' }, `${m.name(msg.sender)}: ${summary(msg)}`),
          ),
        );
      }),
      input.value.trim() && !found.length && h('p', { class: 'empty' }, 'Nothing found.'),
    );
  }
  input.addEventListener('input', update);
  const el = h('div', { class: 'screen' }, header('Search', { back: '#/' }), h('div', { class: 'pad-x' }, input), h('main', { class: 'scroll' }, results));
  queueMicrotask(() => input.focus());
  return { el, update };
}
