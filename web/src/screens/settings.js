// Profile, relay, recovery phrase, and storage status.

import { h, fill } from '../dom.js';
import { actionButton, copy, header, token } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */

/** @param {App} app @returns {Screen} */
export function settings(app) {
  const st = app.model.state;
  const name = h('input', { type: 'text', value: st.name ?? '', maxlength: 64 });
  const bio = h('textarea', { rows: 2, maxlength: 256 }, st.bio ?? '');
  const record = h('textarea', { rows: 3, placeholder: 'Provisioning record for the new relay', autocapitalize: 'none', spellcheck: 'false' });
  const phrase = h('div');
  const relay = h('div');

  const el = h(
    'div',
    { class: 'screen' },
    header('Settings', { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad' },
      h(
        'section',
        { class: 'card' },
        h('div', { class: 'label' }, 'Profile'),
        h('label', null, 'Name', name),
        h('label', null, 'About', bio),
        actionButton(app, 'Save', async () => {
          await app.engine.setProfile(name.value.trim() || null, bio.value.trim() || null);
          app.toast('Saved. Your contacts get the update.');
        }),
      ),
      h(
        'section',
        { class: 'card' },
        h('div', { class: 'label' }, 'Profile key'),
        h('code', { class: 'key' }, st.profile),
        h('button', { class: 'button small', onclick: () => copy(app, st.profile) }, 'Copy'),
      ),
      h('section', { class: 'card' }, h('div', { class: 'label' }, 'Relay'), relay),
      h(
        'section',
        { class: 'card' },
        h('div', { class: 'label' }, 'Move to another relay'),
        h('p', { class: 'muted' }, 'Your contacts and groups follow you. Messages still waiting on the old relay are lost.'),
        record,
        actionButton(
          app,
          'Move',
          async () => {
            await app.engine.provision(token(record.value));
            record.value = '';
            app.toast('Moving. This finishes when the new relay answers.');
          },
          { confirm: 'Move to the new relay?' },
        ),
      ),
      h(
        'section',
        { class: 'card' },
        h('div', { class: 'label' }, 'Recovery phrase'),
        h('p', { class: 'muted' }, 'It restores your profile on a new device. Anyone who has it can read your messages.'),
        phrase,
      ),
      h(
        'section',
        { class: 'card' },
        h('div', { class: 'label' }, 'Storage'),
        h(
          'p',
          { class: 'muted' },
          app.persisted
            ? 'This browser keeps qxp data until you remove qxp.'
            : 'This browser may delete qxp data when space runs low. Add qxp to your home screen to keep it, and keep another device signed in.',
        ),
      ),
    ),
  );

  const hidden = () => fill(phrase, h('button', { class: 'button', onclick: show }, 'Show recovery phrase'));
  function show() {
    if (!confirm('Show your recovery phrase? Make sure nobody can see your screen.')) return;
    fill(phrase, h('ol', { class: 'phrase' }, app.engine.recoveryPhrase().split(' ').map((w) => h('li', null, w))), h('button', { class: 'button', onclick: hidden }, 'Hide'));
  }
  hidden();

  function update() {
    const s = app.model.state;
    fill(
      relay,
      h('code', { class: 'key' }, s.relay?.origin ?? 'none'),
      h('p', { class: 'muted' }, !s.relay?.ready ? 'Setting up…' : s.queued ? `${s.queued} request(s) waiting to send.` : 'Connected.'),
    );
  }
  update();
  return { el, update };
}
