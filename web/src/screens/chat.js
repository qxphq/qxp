// A conversation, and its info screen.

import { h, fill, icon } from '../dom.js';
import { actionButton, avatar, copy, day, emojiOnly, explain, exportHistory, header, hue, linkButton, section, sheet, stamp, switchRow, time } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../store.js').Message} Message */
/** @typedef {import('../model.js').Conversation} Conversation */

/** `text` bodies are at most 8192 bytes (§5.4). */
const MAX_TEXT = 8192;

/** Why the user cannot send here, or null. @param {Conversation} c */
function blockedReason(c) {
  if (c.group) {
    if (c.group.status === 'pending') return 'Join the group to send messages.';
    if (c.group.status === 'left') return 'You left this group.';
    return null;
  }
  if (c.peer?.blocked) return 'You blocked this contact.';
  if (c.peer?.pending) return 'Waiting for them to accept your invitation.';
  return null;
}

/** @param {Message} m */
const msgKey = (m) => `${m.sender}.${m.message_id}`;

/** Messages rendered at first, and added per scroll to the top. */
const PAGE = 100;

/** The reactions the message menu offers. */
const REACTIONS = ['👍', '❤️', '😂', '😮', '😢', '🙏'];

/** Date and time, to the second. @param {number} ms */
const full = (ms) => new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

/** A label and a value on one row. @param {string} label @param {import('../dom.js').Child} value */
const infoRow = (label, value) => h('div', { class: 'row' }, h('span', { class: 'grow muted' }, label), h('span', null, value));

/**
 * @param {App} app
 * @param {string} id
 * @param {string} [focus] `sender.message_id` to scroll to
 * @returns {Screen}
 */
export function chat(app, id, focus) {
  const m = app.model;
  /** @type {Message | null} */
  let replyTo = null;
  /** The own message being edited, and the draft to restore afterwards. */
  /** @type {Message | null} */
  let editing = null;
  let draftBefore = '';
  let first = true;
  /** Index in `m.messages(id)` of the first rendered message, or -1. */
  let start = -1;
  /** Keys of the rendered messages, in order. */
  /** @type {string[]} */
  let rendered = [];
  /** Each rendered message's `rev`, to redraw it when it changes. */
  /** @type {Map<string, number>} */
  const revs = new Map();
  /** @type {string | null} */
  let lastDay = null;

  const title = h('span');
  const banner = h('div', { class: 'banner' });
  const list = h('div', { class: 'messages' });
  const scroller = h('main', { class: 'scroll chat' }, list);
  const replyBar = h('div', { class: 'reply-bar' });
  const input = h('textarea', { rows: 1, placeholder: 'Message', 'aria-label': 'Message' });
  const sendButton = h('button', { class: 'send', 'aria-label': 'Send' }, icon('send'));
  const composer = h('footer', { class: 'composer' }, replyBar, h('div', { class: 'compose-row' }, input, sendButton));

  input.value = m.meta(id).draft ?? '';
  const showSend = () => (sendButton.hidden = !input.value.trim());
  showSend();
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let draftTimer;
  input.addEventListener('input', () => {
    autosize();
    showSend();
    clearTimeout(draftTimer);
    if (!editing) draftTimer = setTimeout(() => m.setMeta(id, { draft: input.value }), 400);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && matchMedia('(pointer: fine)').matches) {
      e.preventDefault();
      send();
    }
    // Up in an empty composer edits the latest own message.
    if (e.key === 'ArrowUp' && !input.value && !editing && !e.isComposing) {
      const c = m.conversation(id);
      const last = c && !blockedReason(c) && m.messages(id).findLast((x) => x.sender === m.me && !x.deleted);
      if (last) {
        e.preventDefault();
        startEdit(last);
      }
    }
  });
  // Keep focus in the composer: a tap would move it to the button, and on
  // iOS losing focus closes the keyboard after every message.
  sendButton.addEventListener('mousedown', (e) => e.preventDefault());
  sendButton.addEventListener('click', send);
  scroller.addEventListener('scroll', () => {
    if (scroller.scrollTop > 40 || start <= 0) return;
    const fromBottom = scroller.scrollHeight - scroller.scrollTop;
    start = Math.max(0, start - PAGE);
    renderAll(/** @type {Conversation} */ (m.conversation(id)));
    scroller.scrollTop = scroller.scrollHeight - fromBottom;
  });

  function autosize() {
    input.style.height = 'auto';
    input.style.height = `${Math.min(input.scrollHeight, 160)}px`;
    input.style.overflowY = input.scrollHeight > 160 ? 'auto' : 'hidden';
  }

  async function send() {
    const text = input.value.trim();
    if (!text) return;
    if (new TextEncoder().encode(text).length > MAX_TEXT) {
      app.toast('That message is too long.');
      return;
    }
    try {
      if (editing) {
        if (text !== editing.text) await app.engine.edit(id, editing.message_id, text);
        stopEditing();
        return;
      }
      await app.engine.sendText(id, text, replyTo?.message_id ?? null);
      input.value = '';
      autosize();
      showSend();
      replyTo = null;
      clearTimeout(draftTimer);
      await m.setMeta(id, { draft: '' });
      scroller.scrollTop = scroller.scrollHeight;
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /** @param {Message} msg */
  function startReply(msg) {
    if (editing) stopEditing();
    replyTo = msg;
    update();
    input.focus();
  }

  /** @param {Message} msg */
  function startEdit(msg) {
    if (!editing) draftBefore = input.value;
    editing = msg;
    replyTo = null;
    input.value = msg.text;
    autosize();
    showSend();
    update();
    input.focus();
  }

  function stopEditing() {
    editing = null;
    input.value = draftBefore;
    autosize();
    showSend();
    update();
  }

  /** Opens the direct chat with the sender, quoting the message. @param {Message} msg @param {string} conversation */
  async function replyPrivately(msg, conversation) {
    const quote = msg.text.length > 80 ? `${msg.text.slice(0, 80)}…` : msg.text;
    await m.setMeta(conversation, { draft: `“${quote}”\n` });
    app.go(`#/chat/${conversation}`);
  }

  /** @param {Message} msg @param {Element} anchor the message's bubble */
  function forward(msg, anchor) {
    const targets = m.conversations().filter((x) => !blockedReason(x));
    sheet((close) => [
      h('h3', { class: 'section-title' }, 'Forward to'),
      targets.length
        ? h(
            'div',
            { class: 'group' },
            targets.map((x) =>
              actionButton(
                app,
                x.title,
                async () => {
                  close();
                  await app.engine.sendText(x.id, msg.text);
                  app.toast(`Forwarded to ${x.title}.`);
                },
                { class: 'row action' },
              ),
            ),
          )
        : h('p', { class: 'muted' }, 'No chat to forward to.'),
    ], { anchor });
  }

  /** Who sent it and when, and who reacted. @param {Message} msg @param {Element} anchor the message's bubble */
  function details(msg, anchor) {
    const reactions = Object.entries(msg.reactions ?? {}).filter(([, r]) => r.emoji);
    sheet(() => [
      h('h3', { class: 'section-title' }, 'Message'),
      h(
        'div',
        { class: 'group' },
        infoRow('From', m.name(msg.sender)),
        infoRow('Sent', full(msg.created_at)),
        infoRow('Received', full(msg.received_at)),
        msg.edited_at && !msg.deleted && infoRow('Edited', full(msg.edited_at)),
        msg.deleted && infoRow('Status', 'Deleted'),
      ),
      msg.sender === m.me && !msg.deleted && receiptRows(msg),
      reactions.length > 0 && [
        h('h3', { class: 'section-title' }, 'Reactions'),
        h('div', { class: 'group' }, reactions.map(([who, r]) => infoRow(m.name(who), r.emoji))),
      ],
    ], { anchor });
  }

  /** ✓ delivered (to anyone), ✓✓ read (by everyone). @param {Message} msg */
  function ticks(msg) {
    const r = m.receipts(msg);
    const read = r.readers.length > 0 && r.read.length === r.readers.length;
    if (!read && !r.delivered.length) return null;
    return h('span', { class: read ? 'ticks read' : 'ticks', title: read ? 'Read' : 'Delivered' }, read ? ' ✓✓' : ' ✓');
  }

  /** Who has read, and who only has, an own message. @param {Message} msg */
  function receiptRows(msg) {
    const r = m.receipts(msg);
    const only = r.delivered.filter((k) => !r.read.includes(k));
    return [
      r.read.length > 0 && [h('h3', { class: 'section-title' }, 'Read by'), h('div', { class: 'group' }, r.read.map((k) => infoRow(m.name(k), '✓✓')))],
      only.length > 0 && [h('h3', { class: 'section-title' }, 'Delivered to'), h('div', { class: 'group' }, only.map((k) => infoRow(m.name(k), '✓')))],
    ];
  }

  /** The message menu, next to the message. @param {Message} msg @param {Conversation} c @param {Element} anchor its bubble */
  function menu(msg, c, anchor) {
    const mine = msg.sender === m.me;
    const live = !msg.deleted;
    const canSend = live && !blockedReason(c);
    const own = msg.reactions?.[m.me]?.emoji;
    const peer = c.group && !mine ? m.peer(msg.sender) : null;
    sheet((close) => {
      /** @param {string} label @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts] */
      const item = (label, action, opts = {}) =>
        actionButton(
          app,
          label,
          async () => {
            close();
            await action();
          },
          { class: `row action${opts.danger ? ' danger' : ''}`, confirm: opts.confirm },
        );
      return [
        canSend &&
          h(
            'div',
            { class: 'react-pick' },
            REACTIONS.map((e) =>
              actionButton(
                app,
                e,
                async () => {
                  close();
                  await app.engine.react(id, msg.message_id, e === own ? '' : e);
                },
                { class: e === own ? 'on' : '' },
              ),
            ),
          ),
        h(
          'div',
          { class: 'group' },
          canSend && item('Reply', () => startReply(msg)),
          live && peer && !peer.pending && !peer.blocked && item('Reply privately', () => replyPrivately(msg, peer.conversation)),
          live && item('Forward', () => forward(msg, anchor)),
          live && item('Copy', () => copy(app, msg.text)),
          canSend && mine && item('Edit', () => startEdit(msg)),
          item('Info', () => details(msg, anchor)),
        ),
        h(
          'div',
          { class: 'group' },
          item('Delete for me', () => m.deleteMessages(id, [msg]), { danger: true }),
          canSend &&
            mine &&
            item('Delete for everyone', () => app.engine.deleteForEveryone(id, msg.message_id), {
              danger: true,
              confirm: 'Delete this message for everyone?',
            }),
        ),
      ];
    }, { anchor });
  }

  /** @param {Message} msg @param {Conversation} c */
  function bubble(msg, c) {
    const mine = msg.sender === m.me;
    const key = msgKey(msg);
    const quoted = msg.reply_to && !msg.deleted ? m.replied(id, msg.reply_to) : null;
    const emoji = msg.deleted ? 0 : emojiOnly(msg.text);
    const reactions = m.reactions(msg);
    revs.set(key, msg.rev ?? 0);
    const node = h(
      'div',
      { class: `msg ${mine ? 'mine' : 'theirs'}${focus === key ? ' focus' : ''}`, 'data-key': key },
      h(
        'div',
        {
          // Only emojis: big, and without a bubble unless it quotes.
          class: emoji && !msg.reply_to ? 'bubble bare' : 'bubble',
          onclick: (/** @type {Event} */ e) => {
            // Selecting message text is not a tap.
            if (getSelection()?.toString()) return;
            menu(msg, /** @type {Conversation} */ (m.conversation(id)), /** @type {Element} */ (e.currentTarget));
          },
        },
        c.group && !mine && h('div', { class: `sender ${hue(msg.sender)}` }, m.name(msg.sender)),
        msg.reply_to &&
          !msg.deleted &&
          h(
            'button',
            {
              class: 'quote',
              onclick: (/** @type {Event} */ e) => {
                e.stopPropagation();
                if (quoted) scrollTo(msgKey(quoted));
              },
            },
            quoted ? [h('b', null, m.name(quoted.sender)), quoted.text] : 'Earlier message',
          ),
        msg.deleted
          ? h('div', { class: 'text deleted' }, 'Message deleted')
          : h('div', { class: emoji ? `text emoji e${emoji}` : 'text' }, msg.text),
        h(
          'div',
          { class: 'meta' },
          msg.edited_at && !msg.deleted && 'edited · ',
          h('span', { 'data-at': msg.created_at, title: time(msg.created_at) }, stamp(msg.created_at)),
          mine && !msg.deleted && ticks(msg),
        ),
      ),
      reactions.length > 0 &&
        h(
          'button',
          {
            class: 'reactions',
            'aria-label': 'Reactions',
            onclick: (/** @type {Event} */ e) => details(msg, /** @type {Element} */ (e.currentTarget)),
          },
          reactions.map((r) => h('span', { class: r.from.includes(m.me) ? 'own' : '' }, r.emoji, r.from.length > 1 && ` ${r.from.length}`)),
        ),
    );
    return node;
  }

  /** Re-renders one message in place. @param {string} key */
  function redraw(key) {
    const c = m.conversation(id);
    const old = list.querySelector(`[data-key="${CSS.escape(key)}"]`);
    const msg = m.messages(id).find((x) => msgKey(x) === key);
    if (c && old && msg) old.replaceWith(bubble(msg, c));
  }

  /** Appends one message, with a day divider when the day changes. @param {Message} msg @param {Conversation} c */
  function append(msg, c) {
    const d = day(msg.created_at);
    if (d !== lastDay) list.append(h('div', { class: 'day' }, d));
    lastDay = d;
    list.append(bubble(msg, c));
    rendered.push(msgKey(msg));
  }

  /** Renders messages from `start` on, from scratch. @param {Conversation} c */
  function renderAll(c) {
    const all = m.messages(id);
    const latest = Math.max(0, all.length - PAGE);
    start = start < 0 ? latest : Math.min(start, latest);
    rendered = [];
    revs.clear();
    lastDay = null;
    list.replaceChildren();
    for (const msg of all.slice(start)) append(msg, c);
    if (!all.length) list.append(h('p', { class: 'empty' }, 'No messages yet.'));
  }

  /** Appends new messages, or renders again if earlier ones changed. @param {Conversation} c */
  function sync(c) {
    const tail = start < 0 ? [] : m.messages(id).slice(start);
    const same = start >= 0 && rendered.length > 0 && rendered.length <= tail.length && rendered.every((k, i) => k === msgKey(tail[i]));
    if (!same) return renderAll(c);
    for (const msg of tail.slice(0, rendered.length)) if ((msg.rev ?? 0) !== revs.get(msgKey(msg))) redraw(msgKey(msg));
    for (const msg of tail.slice(rendered.length)) append(msg, c);
  }

  /** @param {string} key */
  function scrollTo(key) {
    const el = list.querySelector(`[data-key="${CSS.escape(key)}"]`);
    el?.scrollIntoView({ block: 'center' });
    el?.classList.add('focus');
    setTimeout(() => el?.classList.remove('focus'), 1500);
  }

  function update() {
    const c = m.conversation(id);
    if (!c) {
      app.go('#/');
      return;
    }
    title.textContent = c.title;
    const reason = blockedReason(c);
    fill(
      banner,
      c.group?.status === 'pending' && [
        h('span', null, `${m.name(c.group.owner)} added you to this group.`),
        actionButton(app, 'Join', () => app.engine.joinGroup(id), { class: 'button small primary' }),
        actionButton(app, 'Decline', () => app.engine.leaveGroup(id), { class: 'button small' }),
      ],
      c.group?.status !== 'pending' && reason,
    );
    banner.hidden = !banner.childNodes.length;
    composer.hidden = !!reason;
    fill(
      replyBar,
      editing && [
        h('div', { class: 'quote grow' }, h('b', null, 'Edit message'), editing.text),
        h('button', { class: 'icon', 'aria-label': 'Cancel edit', onclick: stopEditing }, icon('close')),
      ],
      replyTo && [
        h('div', { class: 'quote grow' }, h('b', null, m.name(replyTo.sender)), replyTo.text),
        h(
          'button',
          {
            class: 'icon',
            'aria-label': 'Cancel reply',
            onclick: () => {
              replyTo = null;
              update();
            },
          },
          icon('close'),
        ),
      ],
    );
    replyBar.hidden = !replyTo && !editing;

    const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
    const before = scroller.scrollTop;
    sync(c);
    if (first) {
      if (focus) {
        const all = m.messages(id);
        const i = all.findIndex((x) => msgKey(x) === focus);
        if (i >= 0 && i < start) {
          start = i;
          renderAll(c);
        }
      }
      // The first render happens before the screen is on the page, where
      // nothing can scroll yet: place it once it is shown (main.js).
      queueMicrotask(() => (focus ? scrollTo(focus) : (scroller.scrollTop = scroller.scrollHeight)));
    } else if (atBottom) scroller.scrollTop = scroller.scrollHeight;
    else scroller.scrollTop = before;
    first = false;
    if (document.visibilityState === 'visible') m.markRead(id);
  }

  const el = h(
    'div',
    { class: 'screen' },
    header('', { back: m.meta(id).archived ? '#/archived' : '#/', onTitle: () => app.go(`#/info/${id}`) }),
    banner,
    scroller,
    composer,
  );
  el.querySelector('.title')?.append(title);
  update();
  queueMicrotask(() => {
    autosize();
    // On desktop, typing goes straight to the composer. Not on touch, where
    // focus would pop up the keyboard.
    if (!composer.hidden && matchMedia('(pointer: fine)').matches) input.focus({ preventScroll: true });
  });
  return {
    el,
    update,
    dispose: () => {
      clearTimeout(draftTimer);
      const draft = editing ? draftBefore : input.value;
      if (draft !== (m.meta(id).draft ?? '')) m.setMeta(id, { draft });
    },
  };
}

/** A full-width row that runs an action. @param {App} app @param {string} label @param {() => unknown} action @param {{ danger?: boolean, confirm?: string }} [opts] */
const actionRow = (app, label, action, opts = {}) => actionButton(app, label, action, { class: `row action${opts.danger ? ' danger' : ''}`, confirm: opts.confirm });

/** @param {App} app @param {string} id @returns {Screen} */
export function info(app, id) {
  const m = app.model;
  const body = h('main', { class: 'scroll pad flow' });
  const el = h('div', { class: 'screen' }, header('Info', { back: `#/chat/${id}` }), body);

  function update() {
    const c = m.conversation(id);
    if (!c) {
      app.go('#/');
      return;
    }
    const meta = m.meta(id);
    const switches = section(
      null,
      switchRow('Pin', !!meta.pinned, (on) => m.setMeta(id, { pinned: on })),
      switchRow('Mute', !!meta.muted, (on) => m.setMeta(id, { muted: on })),
      switchRow('Archive', !!meta.archived, (on) => m.setMeta(id, { archived: on })),
    );
    const exports = section(
      null,
      actionRow(app, 'Export chat', () => exportHistory(app, [id], false)),
      actionRow(app, 'Export and remove from this device', () => exportHistory(app, [id], true), { danger: true }),
    );
    const clear = actionRow(app, 'Clear chat on this device', () => m.deleteMessages(id, [...m.messages(id)]), {
      danger: true,
      confirm: 'Delete all messages in this chat on this device?',
    });
    if (c.peer) {
      const p = c.peer;
      fill(
        body,
        h('div', { class: 'profile' }, avatar(c.title, p.profile, p.avatar), h('h2', null, c.title), p.bio && h('p', { class: 'muted' }, p.bio)),
        p.pending && h('p', { class: 'notice' }, 'Waiting for them to accept your invitation.'),
        switches,
        exports,
        section(
          'Profile key',
          h('div', { class: 'row' }, h('code', { class: 'grow key' }, p.profile), h('button', { class: 'text-button', onclick: () => copy(app, p.profile) }, 'Copy')),
        ),
        p.mailbox &&
          section(
            'Mailbox',
            h(
              'div',
              { class: 'row' },
              h('div', { class: 'grow' }, h('code', { class: 'key' }, p.mailbox), h('div', { class: 'muted small' }, p.relay)),
              h('button', { class: 'text-button', onclick: () => copy(app, p.mailbox ?? '') }, 'Copy'),
            ),
          ),
        section(
          null,
          p.blocked
            ? actionRow(app, 'Unblock', () => app.engine.setBlocked(p.profile, false))
            : actionRow(app, 'Block', () => app.engine.setBlocked(p.profile, true), {
                danger: true,
                confirm: `Block ${c.title}? They will no longer be able to send you anything.`,
              }),
          clear,
        ),
      );
    } else if (c.group) {
      const g = c.group;
      const owner = g.owner === m.me;
      fill(
        body,
        h('div', { class: 'profile' }, avatar(c.title, g.id), h('h2', null, c.title), h('p', { class: 'muted' }, `Owner: ${m.name(g.owner)}`)),
        h(
          'section',
          { class: 'section flow' },
          h('div', { class: 'section-head' }, h('h3', { class: 'section-title' }, `${g.members.length} members`), owner && linkButton(`#/members/${id}`, 'Edit', 'text-button')),
          h(
            'div',
            { class: 'group' },
            g.members.map((k) => h('div', { class: 'row' }, avatar(m.name(k), k, m.photo(k)), h('span', { class: 'grow' }, m.name(k)))),
          ),
        ),
        switches,
        exports,
        section(
          null,
          !owner &&
            (g.status === 'joined'
              ? actionRow(app, 'Leave group', () => app.engine.leaveGroup(id), { danger: true, confirm: `Leave ${c.title}?` })
              : actionRow(app, 'Join group', () => app.engine.joinGroup(id))),
          clear,
        ),
      );
    }
  }
  update();
  return { el, update };
}
