// The chat list (with group invitations and the archive) and search.

import { h, fill, icon } from '../dom.js';
import { actionButton, avatar, exportHistory, header, linkButton, menuItem, onHold, sheet, when } from '../ui.js';
import { isMuted, summary } from '../store.js';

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

/** How long a chat can be muted for. */
const MUTE = /** @type {const} */ ([
  ['1 hour', 3600e3],
  ['4 hours', 4 * 3600e3],
  ['8 hours', 8 * 3600e3],
  ['1 day', 24 * 3600e3],
  ['1 week', 7 * 24 * 3600e3],
  ['Always', 0],
]);

/**
 * A chat's menu, held in the list: what can be done without opening it.
 * Its info screen has the rest: keys, members, joining.
 * @param {App} app @param {Conversation} c @param {Element} anchor its row
 */
function chatMenu(app, c, anchor) {
  const m = app.model;
  const meta = c.meta;
  const p = c.peer;
  const g = c.group;
  sheet((close) => {
    /**
     * @param {string} label @param {Parameters<typeof icon>[0]} name
     * @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts]
     */
    const item = (label, name, action, opts) => menuItem(app, close, label, name, action, opts);
    return [
      h(
        'div',
        { class: 'group' },
        c.unread > 0 && item('Mark as read', 'check', () => m.markRead(c.id)),
        item(meta.pinned ? 'Unpin' : 'Pin', 'pin', () => m.setMeta(c.id, { pinned: !meta.pinned })),
        isMuted(meta)
          ? item('Unmute', 'bell', () => m.setMeta(c.id, { muted: false }))
          : item('Mute…', 'muted', () => muteMenu(app, c, anchor)),
        item(meta.archived ? 'Unarchive' : 'Archive', 'archive', () => m.setMeta(c.id, { archived: !meta.archived })),
      ),
      h(
        'div',
        { class: 'group' },
        item(p ? 'Contact info' : 'Group info', 'info', () => app.go(`#/info/${c.id}`)),
        item('Export chat', 'download', () => exportHistory(app, [c.id], false)),
      ),
      h(
        'div',
        { class: 'group' },
        p &&
          (p.blocked
            ? item('Unblock', 'block', () => app.engine.setBlocked(p.profile, false))
            : item('Block', 'block', () => app.engine.setBlocked(p.profile, true), {
                danger: true,
                confirm: `Block ${c.title}? They will no longer be able to send you anything.`,
              })),
        p &&
          item('Remove contact', 'trash', () => app.engine.removePeer(p.profile), {
            danger: true,
            confirm: `Remove ${c.title}? They disappear from your contacts and chats on all your devices, and can no longer send you anything. You can add them again with a new invitation.`,
          }),
        g &&
          g.owner !== m.me &&
          g.status === 'joined' &&
          item('Leave group', 'leave', () => app.engine.leaveGroup(c.id), { danger: true, confirm: `Leave ${c.title}?` }),
        m.messages(c.id).length > 0 &&
          item('Clear chat', 'trash', () => m.deleteMessages(c.id, [...m.messages(c.id)]), {
            danger: true,
            confirm: 'Delete all messages in this chat on this device?',
          }),
      ),
    ];
  }, { anchor });
}

/** For how long to mute a chat. @param {App} app @param {Conversation} c @param {Element} anchor */
function muteMenu(app, c, anchor) {
  sheet((close) => [
    h('h3', { class: 'section-title' }, `Mute ${c.title}`),
    h(
      'div',
      { class: 'group' },
      MUTE.map(([label, ms]) => menuItem(app, close, label, 'muted', () => app.model.setMeta(c.id, { muted: ms ? Date.now() + ms : true }))),
    ),
  ], { anchor });
}

/** @param {App} app @param {Conversation} c @param {string | null} open */
function row(app, c, open) {
  const m = app.model;
  const text = c.last?.deleted ? 'Message deleted' : c.last && summary(c.last);
  const typing = m.typing(c.id);
  const preview = c.peer?.gone ? 'Deleted account' : c.last ? `${c.group && c.last.sender !== m.me ? m.name(c.last.sender) + ': ' : ''}${text}` : '';
  const el = h(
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
        typing ? h('span', { class: 'preview typing' }, typing) : h('span', { class: 'preview' }, c.meta.draft ? `Draft: ${c.meta.draft}` : preview),
        h(
          'span',
          { class: 'flags' },
          c.meta.pinned && h('span', { title: 'Pinned' }, icon('pin')),
          isMuted(c.meta) && h('span', { title: 'Muted' }, icon('muted')),
          c.unread > 0 && h('span', { class: isMuted(c.meta) ? 'badge muted' : 'badge' }, c.unread),
        ),
      ),
    ),
  );
  onHold(el, () => chatMenu(app, c, el));
  return el;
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
      relay?.gone
        ? h('span', { class: 'grow' }, 'Your account was deleted after going unused, with its messages. Your contacts can no longer reach it. Create a new profile to use qxp again.')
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
