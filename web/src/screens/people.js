// Contacts, invitations, and choosing group members.

import { h, fill } from '../dom.js';
import { actionButton, avatar, copy, explain, header, linkButton, token } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */

/** @param {App} app @returns {Screen} */
export function contacts(app) {
  const list = h('div', { class: 'list' });
  const el = h(
    'div',
    { class: 'screen' },
    header('Contacts', { back: '#/' }),
    h('div', { class: 'pad buttons' }, linkButton('#/invite', 'Invite someone'), linkButton('#/add', 'Add from invitation'), linkButton('#/new-group', 'New group')),
    h('main', { class: 'scroll' }, list),
  );
  function update() {
    const m = app.model;
    const peers = [...m.state.peers].sort((a, b) => m.name(a.profile).localeCompare(m.name(b.profile)));
    fill(
      list,
      peers.map((p) =>
        h(
          'a',
          { class: 'row', href: `#/chat/${p.conversation}` },
          avatar(m.name(p.profile)),
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'name' }, m.name(p.profile)),
            h('div', { class: 'preview' }, p.blocked ? 'Blocked' : p.pending ? 'Waiting for them to accept' : (p.bio ?? '')),
          ),
        ),
      ),
      !peers.length && h('p', { class: 'empty' }, 'No contacts yet.'),
    );
  }
  update();
  return { el, update };
}

/** Creates an invitation and shows it once the relay has it. @param {App} app @returns {Screen} */
export function invite(app) {
  const body = h('main', { class: 'scroll pad' }, h('p', null, 'Creating an invitation…'));
  const el = h('div', { class: 'screen' }, header('Invite', { back: '#/contacts' }), body);
  const off = app.engine.on((e) => {
    if (e.type !== 'invite_ready') return;
    off();
    const text = e.invite;
    fill(
      body,
      h('p', null, 'Send this invitation to one person over a channel you trust. It works once.'),
      h('textarea', { class: 'key', rows: 9, readonly: true, onfocus: (/** @type {Event} */ ev) => /** @type {HTMLTextAreaElement} */ (ev.target).select() }, text),
      h(
        'div',
        { class: 'buttons' },
        h('button', { class: 'button primary', onclick: () => copy(app, text) }, 'Copy'),
        'share' in navigator &&
          h('button', { class: 'button', onclick: () => navigator.share({ text }).catch(() => {}) }, 'Share'),
      ),
      h('p', { class: 'muted' }, 'They open qxp, choose "Add from invitation", and paste it. You become contacts when your device is online.'),
    );
  });
  app.engine.createInvite().catch((e) => {
    off();
    fill(body, h('p', { class: 'error' }, explain(e)));
  });
  return { el, dispose: off };
}

/** @param {App} app @returns {Screen} */
export function add(app) {
  const input = h('textarea', { rows: 6, placeholder: 'Paste the invitation', autocapitalize: 'none', spellcheck: 'false' });
  const el = h(
    'div',
    { class: 'screen' },
    header('Add contact', { back: '#/contacts' }),
    h(
      'main',
      { class: 'scroll pad' },
      h('label', null, 'Invitation', input),
      actionButton(
        app,
        'Add',
        async () => {
          const key = await app.engine.acceptInvite(token(input.value));
          app.toast(`Invitation accepted. Waiting for ${app.model.name(key)}.`);
          app.go('#/contacts');
        },
        { class: 'button primary' },
      ),
    ),
  );
  return { el };
}

/**
 * Checkboxes for group members: contacts who can be added, plus current
 * members (who may not be contacts).
 * @param {App} app
 * @param {string[]} current
 */
function picker(app, current) {
  const m = app.model;
  const keys = new Set([
    ...m.state.peers.filter((p) => !p.pending && !p.blocked).map((p) => p.profile),
    ...current.filter((k) => k !== m.me),
  ]);
  /** @type {Map<string, HTMLInputElement>} */
  const boxes = new Map();
  const el = h(
    'section',
    { class: 'card' },
    [...keys]
      .sort((a, b) => m.name(a).localeCompare(m.name(b)))
      .map((k) => {
        const box = h('input', { type: 'checkbox', checked: current.includes(k) });
        boxes.set(k, box);
        return h('label', { class: 'row check' }, avatar(m.name(k)), h('span', { class: 'grow' }, m.name(k)), box);
      }),
    !keys.size && h('p', { class: 'empty' }, 'Add contacts first.'),
  );
  return { el, chosen: () => [...boxes].filter(([, b]) => b.checked).map(([k]) => k) };
}

/** @param {App} app @returns {Screen} */
export function newGroup(app) {
  const name = h('input', { type: 'text', placeholder: 'Group name', maxlength: 64 });
  const pick = picker(app, []);
  const el = h(
    'div',
    { class: 'screen' },
    header('New group', { back: '#/contacts' }),
    h(
      'main',
      { class: 'scroll pad' },
      h('label', null, 'Name', name),
      h('div', { class: 'label' }, 'Members'),
      pick.el,
      actionButton(
        app,
        'Create',
        async () => {
          const gid = await app.engine.createGroup(name.value.trim() || null, pick.chosen());
          app.go(`#/chat/${gid}`);
        },
        { class: 'button primary' },
      ),
    ),
  );
  return { el };
}

/** @param {App} app @param {string} id @returns {Screen} */
export function members(app, id) {
  const g = app.model.group(id);
  const pick = picker(app, g?.members ?? []);
  const el = h(
    'div',
    { class: 'screen' },
    header('Members', { back: `#/info/${id}` }),
    h(
      'main',
      { class: 'scroll pad' },
      h('p', { class: 'muted' }, 'New members are asked to join. Removed members stop receiving messages.'),
      pick.el,
      actionButton(
        app,
        'Save',
        async () => {
          await app.engine.setGroupMembers(id, pick.chosen());
          app.go(`#/info/${id}`);
        },
        { class: 'button primary' },
      ),
    ),
  );
  return { el };
}
