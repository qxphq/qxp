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
 * Asks for a provisioning record and a name until the mailbox exists.
 * @param {HTMLElement} root
 * @param {Engine} engine
 * @returns {Promise<void>}
 */
export function provision(root, engine) {
  return new Promise((resolve) => {
    const record = h('textarea', { rows: 4, placeholder: 'Provisioning record', autocapitalize: 'none', spellcheck: 'false' });
    const name = h('input', { type: 'text', placeholder: 'Your name', maxlength: 64 });
    const status = h('p', { class: 'error', role: 'alert' });
    const go = h('button', { class: 'button primary wide' }, 'Set up');
    let waiting = false;

    const off = engine.on((e) => {
      if (e.type === 'request_failed' && waiting) {
        waiting = false;
        go.disabled = false;
        status.textContent = 'The relay refused this record. It may be used already; ask for a new one.';
      } else if (e.type === 'changed' && waiting && engine.state.relay?.ready) {
        waiting = false;
        off();
        const n = name.value.trim();
        Promise.resolve(n ? engine.setProfile(n, null) : null).finally(() => resolve());
      }
    });

    go.addEventListener('click', async () => {
      status.textContent = '';
      try {
        await engine.provision(token(record.value));
        waiting = true;
        go.disabled = true;
        status.textContent = 'Setting up your mailbox…';
      } catch (e) {
        status.textContent = explain(e);
      }
    });

    fill(
      root,
      h(
        'main',
        { class: 'onboarding' },
        h('h1', null, 'Connect to a relay'),
        h('p', null, 'Paste the provisioning record from your relay operator. It works once.'),
        h('label', null, 'Provisioning record', record),
        h('label', null, 'Name (optional)', name),
        status,
        go,
      ),
    );
  });
}
