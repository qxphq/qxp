// The chat list (with group invitations and the archive) and search.

import { h, fill, icon } from '../dom.js';
import { locale, t } from '../i18n.js';
import { NOTIFY, downLabel, actionButton, avatar, blockedReason, chatActions, chatPath, explain, exportHistory, header, linkButton, menuItem, muteMenu, onHold, parseRoute, progressLine, sentSound, setNotifications, sheet, size, when } from '../ui.js';
import { summary } from '../store.js';
import { bounds } from '../engine.js';
import { msgKey } from '../model.js';
import { canRecord, record, sendVoice, toText } from '../recorder.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../model.js').Conversation} Conversation */

/** localStorage key: the storage notice was dismissed. */
const NOTICE_DISMISSED = 'qxp.storage-notice-dismissed';
/** Set once the user turned notifications on from the list, or said not now. */
const NOTIFY_ASKED = 'qxp.notify-asked';

/** A media query, safe to import where there is no DOM (tests). */
/** @param {string} q */
const query = (q) => (typeof matchMedia === 'function' ? matchMedia(q) : { matches: false, addEventListener() {}, removeEventListener() {} });

/** Phones get a grid of chats, each with a mic for a quick voice message. */
const PHONE = query('(pointer: coarse) and (max-width: 899px)');

/**
 * Puts `children` into `el` keeping the nodes already there, so a tap on
 * one in flight is not lost: nodes unchanged in place are left alone.
 * @param {HTMLElement} el @param {...any} children
 */
function place(el, ...children) {
  /** @type {Node[]} */
  const flat = [];
  /** @param {any} c */
  const add = (c) => {
    if (Array.isArray(c)) c.forEach(add);
    else if (c !== null && c !== undefined && c !== false) flat.push(c);
  };
  children.forEach(add);
  const cur = [...el.childNodes];
  if (cur.length === flat.length && cur.every((n, i) => n === flat[i])) return el;
  for (const n of cur) if (!flat.includes(n)) n.remove();
  flat.forEach((node, i) => {
    if (el.childNodes[i] !== node) el.insertBefore(node, el.childNodes[i] ?? null);
  });
  return el;
}

/** localStorage keys: the side pane's width in px, and whether it is folded to avatars. */
const SIDE_WIDTH = 'qxp.side-width';
const SIDE_FOLDED = 'qxp.side-folded';
/** Two panes from 600px; the list folds to avatars below 900px, and by choice above. */
const SPLIT = query('(min-width: 600px)');
const WIDE = query('(min-width: 900px)');
/** Dragged narrower than this, the list folds; unfolded, it is at least MIN_WIDTH wide. */
const FOLD_AT = 180;
const MIN_WIDTH = 260;
const MAX_WIDTH = 480;

/**
 * Sets the layout's `rail` class (the list folded to avatars) and the list's
 * width. @param {Element | null} layout @returns {boolean} whether folded
 */
function applySide(layout) {
  if (!layout) return false;
  const folded = WIDE.matches ? localStorage.getItem(SIDE_FOLDED) === '1' : SPLIT.matches && layout.classList.contains('detail');
  layout.classList.toggle('rail', folded);
  const width = Number(localStorage.getItem(SIDE_WIDTH));
  if (width) /** @type {HTMLElement} */ (layout).style.setProperty('--side', `${width}px`);
  return folded;
}

/** The conversation id the main pane shows, if any. */
function current() {
  const [page, id] = parseRoute(location.hash);
  return page === 'chat' || page === 'info' ? id : null;
}

/**
 * A chat's menu, held in the list: what can be done without opening it.
 * Its info screen has the rest: keys, members, joining.
 * @param {App} app @param {Conversation} c @param {Element} anchor its row
 */
function chatMenu(app, c, anchor) {
  const m = app.model;
  const p = c.peer;
  const g = c.group;
  const a = chatActions(app, c);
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
        // A chat on the screen is already read: no marking it unread.
        c.unread > 0 || c.marked
          ? item(t('chats.markRead'), 'check', () => m.markRead(c.id))
          : current() !== c.id && item(t('chats.markUnread'), 'unread', () => m.setMarkedUnread(c.id, true)),
        item(m.isPinned(c.id) ? t('chats.unpin') : t('chats.pin'), 'pin', () => m.setPinned(c.id, !m.isPinned(c.id))),
        m.isMuted(c.id)
          ? item(t('chats.unmute'), 'bell', () => m.setMuted(c.id, false))
          : item(t('chats.mute'), 'muted', () => muteMenu(app, c, anchor)),
        item(m.isArchived(c.id) ? t('chats.unarchive') : t('chats.archive'), 'archive', () => m.setArchived(c.id, !m.isArchived(c.id))),
      ),
      h(
        'div',
        { class: 'group' },
        item(p ? t('chats.contactInfo') : t('chats.groupInfo'), 'info', () => app.go(`#/info/${c.id}`)),
        item(t('chats.exportChat'), 'download', () => exportHistory(app, [c.id])),
      ),
      h(
        'div',
        { class: 'group' },
        p && (p.blocked ? item(t('chats.unblock'), 'block', ...a.unblock) : item(t('chats.block'), 'block', ...a.block)),
        p && item(t('chats.removeContact'), 'trash', ...a.remove),
        g && g.owner !== m.me && g.status === 'joined' && item(t('chats.leaveGroup'), 'leave', ...a.leave),
        m.hasMessages(c.id) && item(t('chats.clearChat'), 'trash', ...a.clear),
      ),
    ];
  }, { anchor, label: c.title });
}

/** A chat's latest line: who is typing, the draft, or the last message. @param {App} app @param {Conversation} c */
function preview(app, c) {
  const m = app.model;
  const typing = m.typing(c.id);
  if (typing) return h('span', { class: 'preview typing' }, typing);
  const text = c.last?.deleted ? t('chats.messageDeleted') : c.last && summary(c.last);
  const last = c.peer?.gone ? t('chats.deletedAccount') : c.last?.notice ? m.notice(c.last).join(', ') : c.last ? `${c.group && c.last.sender !== m.me ? m.name(c.last.sender) + ': ' : ''}${text}` : '';
  return h('span', { class: 'preview' }, c.meta.draft ? t('chats.draft', { text: c.meta.draft }) : last);
}

/** Pinned and muted marks. @param {App} app @param {Conversation} c */
function marks(app, c) {
  const m = app.model;
  return [
    m.isPinned(c.id) && h('span', { title: t('chats.pinned') }, icon('pin')),
    m.isMuted(c.id) && h('span', { title: t('chats.muted') }, icon('muted')),
  ];
}

/** Pinned, muted, and the unread count. @param {App} app @param {Conversation} c */
function flags(app, c) {
  return h(
    'span',
    { class: 'flags' },
    ...marks(app, c),
    c.unread > 0 && h('span', { class: app.model.isMuted(c.id) ? 'badge muted' : 'badge' }, c.unread),
  );
}

/**
 * The chat's avatar, with an empty badge when it is marked unread (the
 * count badge takes the place of the dot once messages are unread).
 * @param {Conversation} c
 */
function chatAvatar(c) {
  const a = avatar(c.title, c.peer?.profile ?? c.id, c.photo);
  if (!c.marked || c.unread > 0) return a;
  return h('span', { class: 'avatar-wrap' }, a, h('span', { class: 'dot', role: 'img', 'aria-label': t('chats.unread') }));
}

/** @param {App} app @param {Conversation} c @param {string | null} open @param {boolean} folded */
function row(app, c, open, folded) {
  const m = app.model;
  const name = h('span', { class: 'name' }, c.title);
  const time = h('span', { class: 'time' }, c.last ? when(c.last.received_at) : '');
  let previewEl = preview(app, c);
  let flagsEl = flags(app, c);
  /** The photo and the mark, as drawn. */
  let avatarKey = JSON.stringify([c.photo ?? null, c.marked && !c.unread]);
  let avatarEl = chatAvatar(c);
  const el = h(
    'a',
    { class: 'row', href: `#/chat/${c.id}`, 'aria-current': c.id === open && 'page', title: folded && c.title },
    avatarEl,
    h('div', { class: 'grow' }, h('div', { class: 'line' }, name, time), h('div', { class: 'line' }, previewEl)),
    flagsEl,
  );
  // The row's menu reads its conversation as last updated, not as built.
  let current = c;
  onHold(el, () => chatMenu(app, current, el));
  /**
   * Updates the row in place, so a tap in flight is not lost.
   * @param {Conversation} c @param {string | null} open @param {boolean} folded
   */
  /** @type {any} */ (el).update = (/** @type {Conversation} */ c, /** @type {string | null} */ open, /** @type {boolean} */ folded) => {
    current = c;
    name.textContent = c.title;
    time.textContent = c.last ? when(c.last.received_at) : '';
    if (c.id === open) el.setAttribute('aria-current', 'page');
    else el.removeAttribute('aria-current');
    el.title = folded ? c.title : '';
    const nextPreview = preview(app, c);
    if (previewEl.className !== nextPreview.className || previewEl.textContent !== nextPreview.textContent) previewEl.replaceWith((previewEl = nextPreview));
    const nextFlags = flags(app, c);
    if (flagsEl.innerHTML !== nextFlags.innerHTML) flagsEl.replaceWith((flagsEl = nextFlags));
    const nextAvatar = JSON.stringify([c.photo ?? null, c.marked && !c.unread]);
    if (avatarKey !== nextAvatar) {
      avatarKey = nextAvatar;
      avatarEl.replaceWith((avatarEl = chatAvatar(c)));
    }
  };
  return el;
}

/** A chat on a phone: a tile that opens it, with a mic for a quick voice message. @param {App} app @param {Conversation} c */
function tile(app, c) {
  // The link covers the tile; taps on the caption go through to it, but the mic's.
  let current = c;
  /** The picture and the name, as drawn. */
  let avatarKey = JSON.stringify([c.title, c.peer?.profile ?? c.id, c.photo ?? null]);
  let avatarEl = avatar(c.title, c.peer?.profile ?? c.id, c.photo);
  const link = h('a', { href: `#/chat/${c.id}`, 'aria-label': c.title }, avatarEl);
  /** Everything after the picture, rebuilt from the chat as last updated. */
  const others = () => {
    const c = current;
    const pinMute = marks(app, c).filter(Boolean);
    return [
      // Pinned and muted top left, opposite the unread count.
      pinMute.length > 0 && h('span', { class: 'tile-marks' }, ...pinMute),
      c.unread > 0 ? h('span', { class: 'tile-badge' }, c.unread) : c.marked && h('span', { class: 'dot', role: 'img', 'aria-label': t('chats.unread') }),
      h(
        'div',
        { class: 'caption' },
        h(
          'div',
          { class: 'line' },
          h('span', { class: 'label' }, h('span', { class: 'name' }, c.title)),
          canRecord() && !blockedReason(c) && h('button', { class: 'send', 'aria-label': t('chats.voiceTo', { to: c.title }), onclick: () => quickVoice(app, c) }, icon('mic')),
        ),
        preview(app, c),
        c.last && h('span', { class: 'time' }, when(c.last.received_at)),
      ),
    ];
  };
  const el = h('div', { class: 'chat-tile' }, link);
  place(el, link, ...others());
  onHold(el, () => chatMenu(app, current, el));
  /** Updates the tile in place, so the picture is not decoded again. @param {Conversation} c */
  /** @type {any} */ (el).update = (/** @type {Conversation} */ c) => {
    current = c;
    link.setAttribute('aria-label', c.title);
    const nextAvatar = JSON.stringify([c.title, c.peer?.profile ?? c.id, c.photo ?? null]);
    if (avatarKey !== nextAvatar) {
      avatarKey = nextAvatar;
      avatarEl.replaceWith((avatarEl = avatar(c.title, c.peer?.profile ?? c.id, c.photo)));
    }
    place(el, link, ...others());
  };
  return el;
}

/**
 * A voice message without opening the chat: records at once in a sheet,
 * then sends it, or shows its transcript to edit and send as text.
 * @param {App} app @param {Conversation} c
 */
async function quickVoice(app, c) {
  const bar = h('div', { class: 'compose-row recording' });
  const body = h('div', { class: 'flow' }, bar);
  /** Ends the recording, if one is running. @type {((keep: boolean) => void) | null} */
  let stop = null;
  const close = sheet(() => [h('h3', null, t('chats.voiceToTitle', { to: c.title })), body], { label: t('chats.voiceTo', { to: c.title }), onClose: () => stop?.(false) });
  /** Shows a line in the sheet while waiting. @param {string} what */
  const wait = (what) => fill(body, h('p', { class: 'muted' }, what));
  /** @param {import('../recorder.js').Recording} r */
  const voice = (r) => {
    wait(t('chats.sending'));
    sendVoice(app, c.id, r)
      .then(close)
      .catch((e) => (app.toast(explain(e)), close()));
  };
  try {
    stop = await record(bar, async (r) => {
      stop = null;
      if (!r) return close();
      if (!r.asText) return voice(r);
      wait(t('recorder.transcribing'));
      /** @type {string} */
      let text;
      try {
        text = await toText(r);
      } catch (e) {
        fill(
          body,
          h('p', null, t('chats.voiceInstead', { error: explain(e) })),
          h('div', { class: 'row' }, h('button', { class: 'button grow', onclick: close }, t('common.cancel')), h('button', { class: 'button grow primary', onclick: () => (sentSound(), voice(r)) }, t('recorder.sendVoice'))),
        );
        return;
      }
      const box = h('textarea', { rows: 4, 'aria-label': t('chats.message') }, text);
      fill(
        body,
        box,
        h(
          'div',
          { class: 'row' },
          h('button', { class: 'button grow', onclick: close }, t('common.cancel')),
          actionButton(
            app,
            t('common.send'),
            async () => {
              const text = box.value.trim();
              if (!text) return;
              if (new TextEncoder().encode(text).length > bounds().text) throw new Error(t('ui.error.textTooLong'));
              await app.engine.sendText(c.id, text, null);
              sentSound();
              close();
            },
            { class: 'button grow primary' },
          ),
        ),
      );
    });
  } catch (e) {
    close();
    app.toast(explain(e));
  }
}

/** @param {App} app @param {boolean} archived @returns {Screen} */
export function chats(app, archived = false) {
  const list = h('div', { class: 'list' });
  const notice = h('p', { class: 'notice', role: 'status' });
  const fab = h(
    'button',
    {
      class: 'fab',
      'aria-label': t('chats.new'),
      onclick: () =>
        sheet((close) => {
          /** @param {string} label @param {Parameters<typeof icon>[0]} name @param {string} path */
          const item = (label, name, path) => menuItem(app, close, label, name, () => app.go(path));
          return h(
            'div',
            { class: 'group' },
            item(t('chats.inviteSomeone'), 'personAdd', '#/invite'),
            item(t('chats.addFromInvitation'), 'paste', '#/add'),
            item(t('chats.newGroup'), 'group', '#/new-group'),
          );
        }, { anchor: fab, label: t('chats.new') }),
    },
    icon('plus'),
  );

  // Folds the list to avatars and back; shown from 900px (style.css).
  const fold = h('button', {
    class: 'icon side-toggle',
    onclick: () => {
      if (localStorage.getItem(SIDE_FOLDED) === '1') localStorage.removeItem(SIDE_FOLDED);
      else localStorage.setItem(SIDE_FOLDED, '1');
      update();
    },
  }, icon('sidebar'));
  // The list's right edge, dragged to resize it or fold it (from 900px).
  const resizer = h('div', { class: 'resizer', 'aria-hidden': 'true' });
  resizer.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    resizer.setPointerCapture(e.pointerId);
    const left = el.getBoundingClientRect().left;
    const layout = el.closest('.layout');
    let folded = layout?.classList.contains('rail') ?? false;
    /** @param {PointerEvent} ev */
    resizer.onpointermove = (ev) => {
      const x = ev.clientX - left;
      if (x < FOLD_AT) localStorage.setItem(SIDE_FOLDED, '1');
      else {
        localStorage.removeItem(SIDE_FOLDED);
        localStorage.setItem(SIDE_WIDTH, String(Math.round(Math.min(Math.max(x, MIN_WIDTH), MAX_WIDTH))));
      }
      // Only a fold or unfold changes the rows.
      if (applySide(layout) !== folded) (folded = !folded, update());
    };
    resizer.onpointerup = resizer.onpointercancel = () => (resizer.onpointermove = resizer.onpointerup = resizer.onpointercancel = null);
  });

  const el = h(
    'div',
    { class: 'screen' },
    archived
      ? header(t('chats.archived'), { back: '#/' })
      : header(t('chats.title'), {
          actions: [
            fold,
            h('a', { class: 'icon', href: '#/contacts', 'aria-label': t('chats.contacts') }, icon('person')),
            h('a', { class: 'icon', href: '#/search', 'aria-label': t('chats.search') }, icon('search')),
            h('a', { class: 'icon', href: '#/settings', 'aria-label': t('chats.settings') }, icon('settings')),
          ],
        }),
    !archived && notice,
    h('main', { class: 'scroll' }, list),
    !archived && fab,
    !archived && resizer,
  );

  // Rows keep their nodes across updates, so a tap in flight is not lost.
  /** @type {Map<string, HTMLElement & { update?: (c: Conversation, open: string | null, folded: boolean) => void }>} */
  const kept = new Map();
  // The phone grid and its tiles, kept the same way, so a picture is not
  // decoded again on every update.
  const grid = h('div', { class: 'chat-grid' });
  /** @type {Map<string, HTMLElement & { update?: (c: Conversation) => void }>} */
  const tiles = new Map();
  /** @param {{ keys: string[], conversations: string[] } | null} [arg] */
  function update(arg = null) {
    const changed = arg && Array.isArray(arg.keys) ? arg : null;
    const folded = !archived && applySide(el.closest('.layout'));
    fold.setAttribute('aria-label', folded ? t('chats.expandList') : t('chats.foldList'));
    fold.title = fold.getAttribute('aria-label') ?? '';
    const m = app.model;
    const relay = m.state.relay;
    const storage = !app.persisted && !localStorage.getItem(NOTICE_DISMISSED);
    // Asked here, as browsers ask for permission only after a tap. Safari on
    // iPhone notifies only from the home screen.
    const ask = !localStorage.getItem(NOTIFY_ASKED) && localStorage.getItem(NOTIFY) !== '1';
    const notNow = h('button', { class: 'text-button', onclick: () => (localStorage.setItem(NOTIFY_ASKED, '1'), update()) }, t('chats.notNow'));
    const turnOn = h('button', { class: 'button small primary', onclick: async () => (await setNotifications(app, true)) && (localStorage.setItem(NOTIFY_ASKED, '1'), update()) }, t('chats.turnOn'));
    const homeScreen = 'standalone' in navigator && !navigator.standalone;
    const history = relay?.ready && historyNotice(app, update);
    if (!changed)
    fill(
      notice,
      relay?.gone
        ? h('span', { class: 'grow' }, t('chats.accountGone'))
        : app.engine.down
        ? h('span', { class: 'grow' }, downLabel(app, 'chats.offline'))
        : !relay?.ready
        ? h('span', { class: 'grow' }, t('chats.connecting'))
        : history
        ? history
        : ask && 'Notification' in window
        ? [h('span', { class: 'grow' }, t('chats.notifyAsk')), notNow, turnOn]
        : ask && homeScreen
        ? [h('span', { class: 'grow' }, t('chats.notifyHomeScreen')), notNow]
        : storage && [
            h('span', { class: 'grow' }, t('chats.storageNotice')),
            h(
              'button',
              {
                class: 'icon small',
                'aria-label': t('chats.dismiss'),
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
    const shown = all.filter((c) => m.isArchived(c.id) === archived);
    // Nodes of chats that left the list do not stay referenced.
    const shownIds = new Set(shown.map((c) => c.id));
    for (const k of kept.keys()) if (!shownIds.has(k)) kept.delete(k);
    for (const k of tiles.keys()) if (!shownIds.has(k)) tiles.delete(k);
    const archivedCount = all.filter((c) => m.isArchived(c.id)).length;
    const invitations = archived ? [] : m.invitations();
    const requests = archived ? [] : m.requests();
    /** @param {Conversation} c */
    const chatRow = (c) => {
      const old = kept.get(c.id);
      const node = old ?? row(app, c, open, folded);
      kept.set(c.id, node);
      if (old?.update) old.update(c, open, folded);
      return node;
    };
    /** @param {Conversation} c */
    const chatTile = (c) => {
      const old = tiles.get(c.id);
      const node = old ?? tile(app, c);
      tiles.set(c.id, node);
      old?.update?.(c);
      return node;
    };
    place(
      list,
      // `invitation` has no CSS rule: the browser test selects it (test hook).
      requests.map((r) =>
        h(
          'div',
          { class: 'row invitation' },
          avatar(r.name || t('main.someone'), r.profile, r.avatar),
          h('div', { class: 'grow' }, h('div', { class: 'name' }, r.name || t('main.someone')), h('div', { class: 'preview' }, t('chats.wantsToAdd'))),
          actionButton(app, t('chats.accept'), () => app.engine.answerRequest(r.profile, true), { class: 'button small primary' }),
          actionButton(app, t('chats.decline'), () => app.engine.answerRequest(r.profile, false), { class: 'button small' }),
        ),
      ),
      invitations.map((g) =>
        h(
          'div',
          { class: 'row invitation' },
          avatar(g.name || t('chats.group'), g.id),
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'name' }, g.name || t('chats.group')),
            h('div', { class: 'preview' }, t('chats.addedYou', { name: m.name(g.owner) })),
          ),
          actionButton(app, t('chats.join'), () => app.engine.joinGroup(g.id), { class: 'button small primary' }),
          actionButton(app, t('chats.decline'), () => app.engine.leaveGroup(g.id), { class: 'button small' }),
        ),
      ),
      PHONE.matches && !folded ? shown.length > 0 && place(grid, shown.map(chatTile)) : shown.map(chatRow),
      !shown.length &&
        !invitations.length &&
        !requests.length &&
        h(
          'div',
          { class: 'empty' },
          h('p', null, archived ? t('chats.noArchived') : t('chats.noChats')),
          !archived && linkButton('#/invite', t('chats.inviteSomeone'), 'button primary'),
        ),
      !archived && archivedCount > 0 && h('a', { class: 'row subtle', href: '#/archived' }, t('chats.archivedCount', { n: archivedCount })),
    );
  }
  update();
  // A phone turned, or a window resized past the split view or the fold.
  const media = [PHONE, SPLIT, WIDE];
  const redraw = () => update();
  for (const q of media) q.addEventListener('change', redraw);
  return { el, update, dispose: () => media.forEach((q) => q.removeEventListener('change', redraw)) };
}

/** @param {App} app @returns {Screen} */
export function search(app) {
  const input = h('input', { type: 'search', placeholder: t('chats.searchMessages'), 'aria-label': t('chats.searchMessages') });
  const results = h('div', { class: 'list' });
  let run = 0;
  async function update() {
    const m = app.model;
    const q = input.value;
    const mine = ++run;
    const found = (await m.search(q)).slice(0, 200);
    // A newer keystroke or redraw won.
    if (mine !== run || input.value !== q) return;
    fill(
      results,
      found.map((msg) => {
        const c = m.conversation(msg.conversation);
        return h(
          'a',
          { class: 'row', href: chatPath(msg.conversation, msgKey(msg)) },
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'line' }, h('span', { class: 'name' }, c?.title ?? '?'), h('span', { class: 'time' }, when(msg.created_at))),
            h('div', { class: 'preview' }, `${m.name(msg.sender)}: ${summary(msg)}`),
          ),
        );
      }),
      q.trim() && !found.length && h('p', { class: 'empty' }, t('chats.nothingFound')),
    );
  }
  /** Runs 150 ms after the last keystroke: search reads every message. */
  let timer = 0;
  input.addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(update, 150);
  });
  const el = h('div', { class: 'screen' }, header(t('chats.searchTitle'), { back: '#/' }), h('div', { class: 'pad-x' }, input), h('main', { class: 'scroll' }, results));
  queueMicrotask(() => input.focus());
  return { el, update };
}



/**
 * The notice bar's history line (§5.5), most urgent first: this device
 * sending, a request to it waiting for the user, then what it asked for.
 * @param {App} app @param {() => void} redraw
 */
function historyNotice(app, redraw) {
  const m = app.model;
  const name = (/** @type {string} */ id) => `“${m.state.devices.find((d) => d.id === id)?.name || t('main.anotherDevice')}”`;
  const close = (/** @type {() => void} */ f) => h('button', { class: 'icon small', 'aria-label': t('chats.dismiss'), onclick: () => (f(), redraw()) }, icon('close'));
  const ask = m.state.history_requests[0];
  const sending = m.sending;
  if (sending && !sending.error) return h('span', { class: 'grow' }, progressLine(t('chats.sendingMessages'), sending.progress));
  if (ask) {
    const days = ask.since ? Math.max(1, Math.round((ask.at - ask.since) / 86_400_000)) : 0;
    const what = days ? t(days === 1 ? 'chats.fromLastDay' : 'chats.fromLastDays', { n: days }) : t('chats.allMessages');
    const send = actionButton(app, sending?.error || ask.accepted ? t('common.retry') : t('common.send'), () => m.sendHistory(ask.id), { class: 'button small primary' });
    const decline = actionButton(app, t('chats.decline'), () => app.engine.declineHistory(ask.id), { class: 'text-button' });
    const text = sending?.error
      ? t('chats.sendStoppedError', { device: name(ask.from), error: sending.error })
      : ask.accepted
        ? t('chats.sendStopped', { device: name(ask.from) })
        : t('chats.asksFor', { device: name(ask.from), what });
    return [h('span', { class: 'grow' }, text), decline, send];
  }
  const a = m.asked;
  if (!a) return null;
  const from = name(a.device);
  switch (a.status) {
    case 'waiting':
      return [h('span', { class: 'grow' }, t('chats.waitingFor', { device: from })), h('button', { class: 'text-button', onclick: () => (m.clearAsked(), redraw()) }, t('common.cancel'))];
    case 'accepted':
      return h('span', { class: 'grow' }, t(a.files === 1 ? 'chats.sendingOneFile' : 'chats.sendingFiles', { device: from, size: size(a.bytes ?? 0), n: a.files ?? 0 }));
    case 'receiving':
      return h('span', { class: 'grow' }, progressLine(t('chats.receivingMessages'), a.progress));
    case 'files':
      return h('span', { class: 'grow' }, progressLine(t('settings.backup.fetching'), a.progress));
    case 'declined':
      return [h('span', { class: 'grow' }, t('chats.declined', { device: from })), close(() => m.clearAsked())];
    case 'failed':
      return [
        h('span', { class: 'grow' }, t('chats.syncFailed', { error: a.error ?? '' })),
        h('button', { class: 'text-button', onclick: () => m.clearAsked() }, t('chats.dismiss')),
        a.parts ? h('button', { class: 'button small primary', onclick: () => m.retryAsked() }, t('common.retry')) : null,
      ];
    case 'done':
      return [h('span', { class: 'grow' }, t('chats.synced', { device: from, n: (a.added ?? 0).toLocaleString(locale()) })), close(() => m.clearAsked())];
  }
  return null;
}
