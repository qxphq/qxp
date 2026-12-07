// A conversation, and its info screen.

import { h, fill, icon } from '../dom.js';
import { actionButton, avatar, copy, day, explain, header, linkButton, time } from '../ui.js';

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
  /** @type {string | null} */
  let selected = null;
  let first = true;

  const title = h('span');
  const banner = h('div', { class: 'banner' });
  const list = h('div', { class: 'messages' });
  const scroller = h('main', { class: 'scroll chat' }, list);
  const replyBar = h('div', { class: 'reply-bar' });
  const input = h('textarea', { rows: 1, placeholder: 'Message', 'aria-label': 'Message' });
  const sendButton = h('button', { class: 'send', 'aria-label': 'Send' }, icon('send'));
  const composer = h('footer', { class: 'composer' }, replyBar, h('div', { class: 'compose-row' }, input, sendButton));

  input.value = m.meta(id).draft ?? '';
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let draftTimer;
  input.addEventListener('input', () => {
    autosize();
    clearTimeout(draftTimer);
    draftTimer = setTimeout(() => m.setMeta(id, { draft: input.value }), 400);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && matchMedia('(pointer: fine)').matches) {
      e.preventDefault();
      send();
    }
  });
  sendButton.addEventListener('click', send);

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
      await app.engine.sendText(id, text, replyTo?.message_id ?? null);
      input.value = '';
      autosize();
      replyTo = null;
      clearTimeout(draftTimer);
      await m.setMeta(id, { draft: '' });
      scroller.scrollTop = scroller.scrollHeight;
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /** @param {Message} msg @param {Conversation} c */
  function bubble(msg, c) {
    const mine = msg.sender === m.me;
    const key = msgKey(msg);
    const quoted = msg.reply_to ? m.replied(id, msg.reply_to) : null;
    return h(
      'div',
      { class: `msg ${mine ? 'mine' : 'theirs'}${focus === key ? ' focus' : ''}`, 'data-key': key },
      h(
        'div',
        {
          class: 'bubble',
          onclick: () => {
            selected = selected === key ? null : key;
            update();
          },
        },
        c.group && !mine && h('div', { class: 'sender' }, m.name(msg.sender)),
        msg.reply_to &&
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
        h('div', { class: 'text' }, msg.text),
        h('div', { class: 'meta' }, time(msg.created_at)),
      ),
      selected === key &&
        h(
          'div',
          { class: 'msg-actions' },
          !blockedReason(c) &&
            h(
              'button',
              {
                class: 'button small',
                onclick: () => {
                  replyTo = msg;
                  selected = null;
                  update();
                  input.focus();
                },
              },
              'Reply',
            ),
          h('button', { class: 'button small', onclick: () => copy(app, msg.text) }, 'Copy'),
          actionButton(app, 'Delete for me', () => m.deleteMessages(id, [msg]), { class: 'button small danger' }),
        ),
    );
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
          '✕',
        ),
      ],
    );
    replyBar.hidden = !replyTo;

    const atBottom = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
    const before = scroller.scrollTop;
    /** @type {string | null} */
    let lastDay = null;
    fill(
      list,
      m.messages(id).map((msg) => {
        const d = day(msg.created_at);
        const divider = d !== lastDay && h('div', { class: 'day' }, d);
        lastDay = d;
        return [divider, bubble(msg, c)];
      }),
      !m.messages(id).length && h('p', { class: 'empty' }, 'No messages yet.'),
    );
    if (first && focus) scrollTo(focus);
    else if (first || atBottom) scroller.scrollTop = scroller.scrollHeight;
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
  queueMicrotask(autosize);
  return {
    el,
    update,
    dispose: () => {
      clearTimeout(draftTimer);
      if (input.value !== (m.meta(id).draft ?? '')) m.setMeta(id, { draft: input.value });
    },
  };
}

/** @param {App} app @param {string} id @param {string} label @param {'pinned' | 'muted' | 'archived'} field */
function toggle(app, id, label, field) {
  const box = h('input', { type: 'checkbox', checked: !!app.model.meta(id)[field] });
  box.addEventListener('change', () => app.model.setMeta(id, { [field]: box.checked }));
  return h('label', { class: 'row check' }, h('span', { class: 'grow' }, label), box);
}

/** @param {App} app @param {string} id @returns {Screen} */
export function info(app, id) {
  const m = app.model;
  const body = h('main', { class: 'scroll pad' });
  const el = h('div', { class: 'screen' }, header('Info', { back: `#/chat/${id}` }), body);

  function update() {
    const c = m.conversation(id);
    if (!c) {
      app.go('#/');
      return;
    }
    const common = [
      h('section', { class: 'card' }, toggle(app, id, 'Pin', 'pinned'), toggle(app, id, 'Mute', 'muted'), toggle(app, id, 'Archive', 'archived')),
      h(
        'section',
        { class: 'card' },
        actionButton(app, 'Clear chat on this device', () => m.deleteMessages(id, [...m.messages(id)]), {
          class: 'button danger',
          confirm: 'Delete all messages in this chat on this device?',
        }),
      ),
    ];
    if (c.peer) {
      const p = c.peer;
      fill(
        body,
        h('div', { class: 'profile' }, avatar(c.title), h('h2', null, c.title), p.bio && h('p', { class: 'muted' }, p.bio)),
        p.pending && h('p', { class: 'notice' }, 'Waiting for them to accept your invitation.'),
        h(
          'section',
          { class: 'card' },
          h('div', { class: 'label' }, 'Profile key'),
          h('code', { class: 'key' }, p.profile),
          h('button', { class: 'button small', onclick: () => copy(app, p.profile) }, 'Copy'),
        ),
        common,
        h(
          'section',
          { class: 'card' },
          p.blocked
            ? actionButton(app, 'Unblock', () => app.engine.setBlocked(p.profile, false))
            : actionButton(app, 'Block', () => app.engine.setBlocked(p.profile, true), {
                class: 'button danger',
                confirm: `Block ${c.title}? They will no longer be able to send you anything.`,
              }),
        ),
      );
    } else if (c.group) {
      const g = c.group;
      const owner = g.owner === m.me;
      fill(
        body,
        h('div', { class: 'profile' }, avatar(c.title), h('h2', null, c.title), h('p', { class: 'muted' }, `Owner: ${m.name(g.owner)}`)),
        h(
          'section',
          { class: 'card' },
          h('div', { class: 'label' }, `${g.members.length} members`),
          g.members.map((k) => h('div', { class: 'row' }, avatar(m.name(k)), h('span', { class: 'grow' }, m.name(k)))),
          owner && linkButton(`#/members/${id}`, 'Edit members'),
        ),
        common,
        !owner &&
          h(
            'section',
            { class: 'card' },
            g.status === 'joined'
              ? actionButton(app, 'Leave group', () => app.engine.leaveGroup(id), {
                  class: 'button danger',
                  confirm: `Leave ${c.title}?`,
                })
              : actionButton(app, 'Join group', () => app.engine.joinGroup(id), { class: 'button primary' }),
          ),
      );
    }
  }
  update();
  return { el, update };
}
