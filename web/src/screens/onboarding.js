// First run: create a profile (then provision) or restore one.

import { Engine } from '../engine.js';
import { h, fill } from '../dom.js';
import { explain, token } from '../ui.js';

/** @typedef {import('../store.js').Store} Store */
/** @typedef {import('../engine.js').Options} Options */

/**
 * Shows the welcome, create, and restore steps in `root`. Resolves with the
 * engine once a profile exists.
 * @param {HTMLElement} root
 * @param {Store} store
 * @param {Options} opts
 * @returns {Promise<Engine>}
 */
export function onboarding(root, store, opts) {
  return new Promise((resolve) => {
    const error = h('p', { class: 'error', role: 'alert' });
    /** @param {unknown} e */
    const fail = (e) => (error.textContent = explain(e));

    const welcome = () =>
      fill(
        root,
        h(
          'main',
          { class: 'onboarding welcome' },
          h('div', { class: 'logo', 'aria-hidden': 'true' }),
          h('h1', null, 'qxp'),
          h('p', { class: 'muted' }, 'Private chat for small circles.'),
          h('div', { class: 'stack' },
            h('button', { class: 'button primary wide', onclick: create }, 'Create a profile'),
            h('button', { class: 'button wide', onclick: restore }, 'Restore with a recovery phrase'),
          ),
        ),
      );

    async function create() {
      const engine = await Engine.create(store, opts);
      const words = engine.recoveryPhrase().split(' ');
      const ok = h('input', { type: 'checkbox', id: 'wrote' });
      const next = h('button', { class: 'button primary wide', disabled: true, onclick: () => resolve(engine) }, 'Continue');
      ok.addEventListener('change', () => (next.disabled = !ok.checked));
      fill(
        root,
        h(
          'main',
          { class: 'onboarding' },
          h('h1', null, 'Your recovery phrase'),
          h(
            'p',
            null,
            'Write these 12 words down and keep them safe. They restore your profile on a new device. Anyone who has them can read your messages.',
          ),
          h('ol', { class: 'phrase' }, words.map((w) => h('li', null, w))),
          h('label', { class: 'check' }, ok, 'I wrote them down'),
          next,
        ),
      );
    }

    function restore() {
      const phrase = h('textarea', { rows: 3, placeholder: '12 words', autocapitalize: 'none', spellcheck: 'false' });
      const origin = h('input', { type: 'url', placeholder: 'https://relay.example', autocapitalize: 'none' });
      fill(
        root,
        h(
          'main',
          { class: 'onboarding' },
          h('h1', null, 'Restore'),
          h('label', null, 'Recovery phrase', phrase),
          h('label', null, 'Relay address', origin),
          h('p', { class: 'muted' }, 'Contacts and groups come back from your other devices while one of them is online.'),
          error,
          h(
            'button',
            {
              class: 'button primary wide',
              onclick: async () => {
                try {
                  const words = phrase.value.trim().toLowerCase().split(/\s+/).join(' ');
                  resolve(await Engine.recover(store, words, origin.value.trim(), opts));
                } catch (e) {
                  fail(e);
                }
              },
            },
            'Restore',
          ),
          h('button', { class: 'button wide', onclick: welcome }, 'Back'),
        ),
      );
    }

    welcome();
  });
}

/**
 * Asks for an invitation (or an operator's provisioning record) and a name
 * until the mailbox exists. An invitation also adds the inviter.
 * @param {HTMLElement} root
 * @param {Engine} engine
 * @returns {Promise<void>}
 */
export function provision(root, engine) {
  return new Promise((resolve) => {
    const record = h('textarea', { rows: 5, placeholder: 'Paste the invitation', 'aria-label': 'Invitation', autocapitalize: 'none', spellcheck: 'false' });
    const name = h('input', { type: 'text', placeholder: 'Your name', maxlength: 64 });
    const status = h('p', { class: 'error', role: 'alert' });
    const go = h('button', { class: 'button primary wide' }, 'Join');
    let waiting = false;
    /** The invitation to accept once the mailbox exists. */
    let invite = '';

    const off = engine.on((e) => {
      if (e.type === 'request_failed' && waiting) {
        waiting = false;
        go.disabled = false;
        status.textContent = e.status === 409
          ? 'This invitation was used already. Ask for a new one.'
          : 'The server refused this invitation. Ask for a new one.';
      } else if (e.type === 'changed' && waiting && engine.state.relay?.ready) {
        waiting = false;
        off();
        const n = name.value.trim();
        Promise.resolve(n ? engine.setProfile(n, null) : null)
          .then(() => invite && engine.acceptInvite(invite))
          .catch(() => {})
          .finally(() => resolve());
      }
    });

    go.addEventListener('click', async () => {
      status.textContent = '';
      try {
        const text = token(record.value);
        invite = (await engine.provision(text)) ? text : '';
        waiting = true;
        go.disabled = true;
        status.textContent = 'Joining…';
      } catch (e) {
        status.textContent = explain(e);
      }
    });

    fill(
      root,
      h(
        'main',
        { class: 'onboarding' },
        h('h1', null, 'Join'),
        h('p', null, 'Paste the invitation someone sent you.'),
        record,
        h('label', null, 'Your name', name),
        status,
        go,
      ),
    );
  });
}
