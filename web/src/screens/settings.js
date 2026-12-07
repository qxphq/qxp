// Profile, relay, recovery phrase, and storage status.

import { h, fill } from '../dom.js';
import { NOTIFY, actionButton, copy, disclosure, field, header, section, switchRow, token } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */

/** @param {App} app @returns {Screen} */
export function settings(app) {
  const st = app.model.state;
  const name = h('input', { type: 'text', value: st.name ?? '', maxlength: 64 });
  const bio = h('textarea', { rows: 2, maxlength: 256 }, st.bio ?? '');
  const record = h('textarea', { rows: 3, placeholder: 'Invitation from someone on the new server', autocapitalize: 'none', spellcheck: 'false' });
  const phrase = h('div', { class: 'flow' });
  const relay = h('div', { class: 'row' });
  const notifyGroup = h('div', { class: 'group' });
  const version = h('p', { class: 'muted small' });

  const el = h(
    'div',
    { class: 'screen' },
    header('Settings', { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad flow' },
      h(
        'section',
        { class: 'section flow' },
        h('h3', { class: 'section-title' }, 'Profile'),
        field('Name', name),
        field('About', bio),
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
        { class: 'section flow' },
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
        { class: 'section flow' },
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
        'section',
        { class: 'section flow' },
        h('h3', { class: 'section-title' }, 'Notifications'),
        'Notification' in window
          ? [
              notifyGroup,
              h('p', { class: 'muted small' }, 'For new messages while qxp is open in the background. When qxp is closed, it cannot notify you yet.'),
            ]
          : h('p', { class: 'muted small' }, 'This browser cannot show notifications from qxp yet.'),
      ),
      h(
        'section',
        { class: 'section flow' },
        h('h3', { class: 'section-title' }, 'This device'),
        h('p', { class: 'muted small' }, 'Removes your profile, contacts, and chats from this browser. Your other devices keep them. To use the profile here again, you need your recovery phrase.'),
        actionButton(
          app,
          'Remove from this device',
          async () => {
            await app.engine.remove();
            location.replace(location.pathname);
          },
          { class: 'button danger', confirm: 'Remove your profile from this browser? Without your recovery phrase it is gone for good.' },
        ),
      ),
      version,
      disclosure(
        'Advanced',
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

  function notifications() {
    if (!('Notification' in window)) return;
    const on = localStorage.getItem(NOTIFY) === '1' && Notification.permission === 'granted';
    fill(
      notifyGroup,
      switchRow('Notify me of new messages', on, async (want) => {
        if (want && (await Notification.requestPermission()) !== 'granted') {
          app.toast('Notifications are blocked in the browser settings for this site.');
          notifications();
          return;
        }
        if (want) localStorage.setItem(NOTIFY, '1');
        else localStorage.removeItem(NOTIFY);
      }),
    );
  }
  notifications();
  // Written by scripts/deploy-relay.sh; absent in development.
  fetch('version.txt', { cache: 'no-store' })
    .then((r) => (r.ok ? r.text() : 'development'))
    .then((v) => (version.textContent = `Version ${v.trim()}`))
    .catch(() => (version.textContent = 'Version unknown'));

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
