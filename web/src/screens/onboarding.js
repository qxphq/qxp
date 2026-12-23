// First run: create a profile (then provision) or restore one.

import { Engine } from '../engine.js';
import { h, fill } from '../dom.js';
import { explain, field, token } from '../ui.js';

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
          { class: 'onboarding welcome flow' },
          h('div', { class: 'logo', 'aria-hidden': 'true' }),
          h('h1', null, 'qxp'),
          h('p', { class: 'muted' }, 'Private chat for small circles.'),
          h('div', { class: 'flow' },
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
      // For a password manager. No toasts yet here: the button answers.
      const copyButton = h('button', {
        class: 'button wide',
        onclick: () =>
          navigator.clipboard.writeText(words.join(' ')).then(
            () => (copyButton.textContent = 'Copied'),
            () => (copyButton.textContent = "Couldn't copy: write them down"),
          ),
      }, 'Copy the 12 words');
      fill(
        root,
        h(
          'main',
          { class: 'onboarding flow' },
          h('h1', null, 'Your recovery phrase'),
          h(
            'p',
            null,
            'Write these 12 words down, or copy them into a password manager, and keep them safe. They restore your profile on a new device. Anyone who has them can read your messages.',
          ),
          h('ol', { class: 'phrase' }, words.map((w) => h('li', null, w))),
          copyButton,
          h('label', { class: 'check' }, ok, 'I saved them'),
          next,
        ),
      );
    }

    /** `https://` is the default: relays only use it (§2.1). @param {string} v */
    function relayOrigin(v) {
      const s = v.trim().toLowerCase().replace(/\/+$/, '');
      return /^[a-z]+:\/\//.test(s) ? s : `https://${s}`;
    }

    function restore() {
      const phrase = h('textarea', { rows: 3, placeholder: '12 words', autocapitalize: 'none', spellcheck: 'false' });
      // Served by the relay itself (scripts/deploy-relay.sh), the app's own
      // address is the likely relay.
      const origin = h('input', {
        type: 'url',
        placeholder: 'relay.example',
        autocapitalize: 'none',
        value: location.protocol === 'https:' ? location.host : '',
      });
      fill(
        root,
        h(
          'main',
          { class: 'onboarding flow' },
          h('h1', null, 'Restore'),
          field('Recovery phrase', phrase),
          field('Relay address', origin),
          h('p', { class: 'muted' }, 'Contacts and groups come back from your other devices while one of them is online.'),
          error,
          h(
            'button',
            {
              class: 'button primary wide',
              onclick: async () => {
                try {
                  const words = phrase.value.trim().toLowerCase().split(/\s+/).join(' ');
                  resolve(await Engine.recover(store, words, relayOrigin(origin.value), opts));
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
 * @param {string} [scanned] An invitation from a link a phone scanned.
 * @returns {Promise<void>}
 */
export function provision(root, engine, scanned = '') {
  return new Promise((resolve) => {
    const record = h('textarea', { rows: 5, placeholder: 'Paste the invitation', 'aria-label': 'Invitation', autocapitalize: 'none', spellcheck: 'false', value: scanned });
    const name = h('input', { type: 'text', placeholder: 'Your name', maxlength: 64 });
    const status = h('p', { class: 'status', role: 'status' });
    /** Shows progress as a status, a refusal as an alert. */
    /** @param {string} text @param {boolean} [error] */
    const say = (text, error = false) => {
      status.className = error ? 'error' : 'status';
      status.setAttribute('role', error ? 'alert' : 'status');
      status.textContent = text;
    };
    const go = h('button', { class: 'button primary wide' }, 'Join');
    let waiting = false;
    /** The invitation to accept once the mailbox exists, and what was pasted to join. */
    let invite = '';
    let joined = '';
    let finishing = false;

    /** Sets the name and accepts the invitation; an error stays on screen. */
    async function finish() {
      if (finishing) return;
      finishing = true;
      try {
        const n = name.value.trim();
        if (n) await engine.setProfile(n, null);
        if (invite) await engine.acceptInvite(invite);
        resolve();
      } catch (e) {
        finishing = false;
        go.disabled = false;
        say(explain(e), true);
      }
    }

    const off = engine.on((e) => {
      if (e.type === 'request_failed' && waiting) {
        waiting = false;
        go.disabled = false;
        say(e.status === 409
          ? 'This invitation was used already. Ask for a new one.'
          : e.kind === 'invitation'
            ? 'This invitation is no longer valid. Ask for a new one.'
            : 'The server refused this invitation. Ask for a new one.', true);
      } else if (e.type === 'changed' && waiting && engine.state.relay?.ready) {
        waiting = false;
        off();
        finish();
      }
    });

    go.addEventListener('click', async () => {
      say('');
      go.disabled = true;
      say('Joining…');
      const text = token(record.value);
      if (engine.state.relay?.ready) {
        // Retried after finish() failed: a newly pasted invitation replaces the old one.
        waiting = false;
        off();
        if (text !== joined) invite = text;
        await finish();
        return;
      }
      waiting = true;
      try {
        joined = text;
        invite = (await engine.provision(text)) ? text : '';
      } catch (e) {
        waiting = false;
        go.disabled = false;
        say(explain(e), true);
      }
    });

    fill(
      root,
      h(
        'main',
        { class: 'onboarding flow' },
        h('h1', null, 'Join'),
        h('p', null, scanned ? 'You were invited to qxp. Check the invitation and pick a name.' : 'Paste the invitation someone sent you.'),
        record,
        field('Your name', name),
        status,
        go,
      ),
    );
  });
}
