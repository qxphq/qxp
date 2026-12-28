// Contacts, invitations, and choosing group members.

import { h, fill } from '../dom.js';
import { bounds } from '../engine.js';
import { inviteLink, qrSvg } from '../qr.js';
import { actionButton, avatar, copy, disclosure, explain, field, header, linkButton, token, goBack, replaceRoute } from '../ui.js';
import { locale, t } from '../i18n.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */

/** @param {App} app @returns {Screen} */
export function contacts(app) {
  const list = h('div', { class: 'list' });
  const el = h('div', { class: 'screen' }, header(t('people.contactsTitle'), { back: '#/' }), h('main', { class: 'scroll' }, list));
  function update() {
    const m = app.model;
    const peers = m.state.peers.filter((p) => !p.removed).sort((a, b) => m.name(a.profile).localeCompare(m.name(b.profile), locale()));
    fill(
      list,
      peers.map((p) =>
        h(
          'a',
          { class: 'row', href: `#/chat/${p.conversation}` },
          avatar(m.name(p.profile), p.profile, p.avatar),
          h(
            'div',
            { class: 'grow' },
            h('div', { class: 'name' }, m.name(p.profile)),
            h('div', { class: 'preview' }, p.blocked ? t('people.blocked') : !p.can_send ? t('people.waitingAccept') : (p.bio ?? '')),
          ),
        ),
      ),
      !peers.length && h('div', { class: 'empty' }, h('p', null, t('people.noContacts')), linkButton('#/invite', t('people.inviteSomeone'), 'button primary')),
    );
  }
  update();
  return { el, update };
}

/** Creates an invitation and shows it once the relay has it. @param {App} app @returns {Screen} */
export function invite(app) {
  const body = h('main', { class: 'scroll pad flow' }, h('p', null, t('people.creatingInvite')));
  const el = h('div', { class: 'screen' }, header(t('people.inviteTitle'), { back: '#/' }), body);
  const off = app.engine.on((e) => {
    if (e.type !== 'invite_ready') return;
    off();
    const text = e.invite;
    // A phone that scans this opens this app with the invitation in the link
    // (main.js, `#/join/…`). This app's own address, not the relay's: the
    // two may be served apart, and the invitation carries its relay.
    const qr = qrSvg(inviteLink(location.origin, text), t('people.invitationQr'));
    fill(
      body,
      qr && h('div', { class: 'qr-box' }, qr),
      h('p', null, t('people.inviteNote')),
      h('div', { class: 'flow' },
        h('button', { class: 'button primary wide', onclick: () => copy(app, text) }, t('people.copyInvitation')),
        'share' in navigator && h('button', { class: 'button wide', onclick: () => navigator.share({ text }).catch(() => {}) }, t('people.share')),
      ),
      h(
        'p',
        { class: 'muted small' },
        qr ? t('people.inviteHelpQr') : t('people.inviteHelp'),
      ),
      disclosure(
        t('people.showInvitation'),
        h('textarea', { class: 'key', rows: 7, readonly: true, onfocus: (/** @type {Event} */ ev) => /** @type {HTMLTextAreaElement} */ (ev.target).select() }, text),
      ),
    );
  });
  app.engine.createInvite().catch((e) => {
    off();
    fill(body, h('p', { class: 'error' }, explain(e)));
  });
  return { el, dispose: off };
}

/**
 * @param {App} app
 * @param {string} [invite] An invitation from a link a phone scanned.
 * @returns {Screen}
 */
export function add(app, invite = '') {
  const input = h('textarea', { rows: 6, placeholder: t('people.invitationPlaceholder'), 'aria-label': t('people.invitationLabel'), autocapitalize: 'none', spellcheck: 'false', value: invite });
  const el = h(
    'div',
    { class: 'screen' },
    header(t('people.addContact'), { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad flow' },
      h(
        'section',
        { class: 'section flow' },
        h('p', null, t('people.pasteInvitation')),
        'clipboard' in navigator &&
          'readText' in navigator.clipboard &&
          h(
            'button',
            {
              class: 'button wide',
              onclick: async () => {
                try {
                  input.value = await navigator.clipboard.readText();
                } catch {
                  app.toast(t('people.clipboardFailed'));
                }
              },
            },
            t('common.paste'),
          ),
        input,
        actionButton(
          app,
          t('people.addContact'),
          async () => {
            const before = new Map(app.model.state.peers.map((p) => [p.profile, p]));
            const key = await app.engine.acceptInvite(token(input.value));
            const had = before.get(key);
            const name = app.model.name(key);
            app.toast(had && !had.removed && had.can_send ? t('people.alreadyConnected', { name }) : t('people.acceptedWaiting', { name }));
            replaceRoute('#/contacts');
          },
          { class: 'button primary wide' },
        ),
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
  // A removed contact is no peer any more and drops out of the next state.
  const still = (/** @type {string} */ k) => {
    if (k === m.me) return true;
    const p = m.peer(k);
    return p !== null && !p.removed;
  };
  const keys = new Set([
    ...m.state.peers.filter((p) => p.can_add).map((p) => p.profile),
    ...current.filter(still),
  ]);
  // The core counts the owner in the group's members.
  const max = bounds().group_members - (keys.has(m.me) ? 1 : 0);
  /** @type {Map<string, HTMLInputElement>} */
  const boxes = new Map();
  const checked = () => [...boxes.values()].filter((b) => b.checked).length;
  const sync = () => boxes.forEach((b) => (b.disabled = !b.checked && checked() >= max));
  const el = h(
    'section',
    // `picker` has no CSS rule: the browser test selects it (test hook).
    { class: 'group picker' },
    [...keys]
      .sort((a, b) => m.name(a).localeCompare(m.name(b), locale()))
      .map((k) => {
        const box = h('input', {
          type: 'checkbox',
          checked: current.includes(k),
          onchange: () => {
            if (checked() > max) box.checked = false;
            sync();
          },
        });
        boxes.set(k, box);
        return h('label', { class: 'row' }, avatar(k === m.me ? m.state.name || t('people.you') : m.name(k), k, m.photo(k)), h('span', { class: 'grow' }, m.name(k)), box);
      }),
    !keys.size && h('p', { class: 'empty' }, t('people.addFirst')),
  );
  sync();
  return { el, chosen: () => [...boxes].filter(([, b]) => b.checked).map(([k]) => k).slice(0, max) };
}

/** @param {App} app @returns {Screen} */
export function newGroup(app) {
  const name = h('input', { type: 'text', placeholder: t('people.groupNamePlaceholder'), maxlength: 64 });
  const pick = picker(app, []);
  const el = h(
    'div',
    { class: 'screen' },
    header(t('people.newGroup'), { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad flow' },
      field(t('people.nameLabel'), name),
      h('section', { class: 'section flow' }, h('h3', { class: 'section-title' }, t('people.members')), pick.el),
      actionButton(
        app,
        t('people.create'),
        async () => {
          const gid = await app.engine.createGroup(name.value.trim() || null, pick.chosen());
          replaceRoute(`#/chat/${gid}`);
        },
        { class: 'button primary wide' },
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
    header(t('people.members'), { back: `#/info/${id}` }),
    h(
      'main',
      { class: 'scroll pad flow' },
      h('p', { class: 'muted small' }, t('people.membersNote')),
      pick.el,
      actionButton(
        app,
        t('common.save'),
        async () => {
          await app.engine.setGroupMembers(id, pick.chosen());
          goBack(`#/info/${id}`);
        },
        { class: 'button primary wide' },
      ),
    ),
  );
  return { el };
}
