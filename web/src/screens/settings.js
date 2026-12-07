// Profile, relay, recovery phrase, and storage status.

import { h, fill } from '../dom.js';
import { actionButton, copy, header, section, token } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */

/** @param {App} app @returns {Screen} */
export function settings(app) {
  const st = app.model.state;
  const name = h('input', { type: 'text', value: st.name ?? '', maxlength: 64 });
  const bio = h('textarea', { rows: 2, maxlength: 256 }, st.bio ?? '');
  const record = h('textarea', { rows: 3, placeholder: 'Invitation from someone on the new server', autocapitalize: 'none', spellcheck: 'false' });
  const phrase = h('div');
  const relay = h('div', { class: 'row' });

  const el = h(
    'div',
    { class: 'screen' },
    header('Settings', { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad' },
      h(
        'section',
        { class: 'section' },
        h('h3', { class: 'section-title' }, 'Profile'),
        h('label', null, 'Name', name),
        h('label', null, 'About', bio),
        actionButton(
          app,
          'Save',
          async () => {
            await app.engine.setProfile(name.value.trim() || null, bio.value.trim() || null);
            app.toast('Saved. Your contacts get the update.');
          },
          { class: 'button primary' },
        ),
      ),
      h(
        'section',
        { class: 'section' },
        h('h3', { class: 'section-title' }, 'Recovery phrase'),
        h('p', { class: 'muted small' }, 'It restores your profile on a new device. Anyone who has it can read your messages.'),
        phrase,
      ),
      section(
        'Profile key',
        h('div', { class: 'row' }, h('code', { class: 'grow key' }, st.profile), h('button', { class: 'text-button', onclick: () => copy(app, st.profile) }, 'Copy')),
      ),
      section('Relay', relay),
      h(
        'section',
        { class: 'section' },
        h('h3', { class: 'section-title' }, 'Storage'),
        h(
          'p',
          { class: 'muted small' },
          app.persisted
            ? 'This browser keeps qxp data until you remove qxp.'
            : 'This browser may delete qxp data when space runs low. Add qxp to your home screen to keep it, and keep another device signed in.',
        ),
      ),
      h(
        'details',
        { class: 'section' },
        h('summary', null, 'Advanced'),
        h('h3', { class: 'section-title' }, 'Move to another server'),
        h('p', { class: 'muted small' }, 'Your contacts and groups follow you. Messages still waiting on the old relay are lost.'),
        record,
        actionButton(
          app,
          'Move',
          async () => {
            await app.engine.provision(token(record.value));
            record.value = '';
            app.toast('Moving. This finishes when the new relay answers.');
          },
          { class: 'button danger', confirm: 'Move to the new relay?' },
        ),
      ),
    ),
  );

  const hidden = () => fill(phrase, h('button', { class: 'button', onclick: show }, 'Show'));
  function show() {
    if (!confirm('Show your recovery phrase? Make sure nobody can see your screen.')) return;
    fill(phrase, h('ol', { class: 'phrase' }, app.engine.recoveryPhrase().split(' ').map((w) => h('li', null, w))), h('button', { class: 'button', onclick: hidden }, 'Hide'));
  }
  hidden();

  function update() {
    const s = app.model.state;
    fill(
      relay,
      h('div', { class: 'grow' }, h('code', { class: 'key' }, s.relay?.origin ?? 'none'), s.relay && h('div', { class: 'muted small' }, h('code', null, `Mailbox ${s.relay.mailbox}`))),
      h('span', { class: 'muted small' }, !s.relay?.ready ? 'Setting up…' : s.queued ? `${s.queued} waiting` : 'Connected'),
    );
  }
  update();
  return { el, update };
}
