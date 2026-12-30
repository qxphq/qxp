// First run: create a profile (then provision) or restore one.

import { Engine } from '../engine.js';
import { h, fill } from '../dom.js';
import { explain, field, linkButton, token } from '../ui.js';
import { inviteLink, qrSvg } from '../qr.js';
import { t } from '../i18n.js';
import { invite_record } from '../../pkg/qxp_wasm.js';

/** @typedef {import('../store.js').Store} Store */
/** @typedef {import('../engine.js').Options} Options */

/** The project page: what qxp is, and how to install the app. */
const ABOUT = 'https://about.qxp.chat/';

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

    const welcome = () => {
      const createButton = h('button', { class: 'button primary wide', onclick: () => create() }, t('onboarding.createProfile'));
      fill(
        root,
        h(
          'main',
          { class: 'onboarding welcome flow' },
          h('div', { class: 'logo', 'aria-hidden': 'true' }),
          h('h1', null, 'qxp'),
          h('p', { class: 'muted' }, t('onboarding.tagline')),
          createButton,
          h('button', { class: 'button wide', onclick: restore }, t('onboarding.restoreWithPhrase')),
          linkButton(ABOUT, t('onboarding.readMore'), 'about small muted'),
        ),
      );
      // A relay with open invites has the path (§2.1): it exists
      // there, so a GET is answered 405, where another relay has none.
      // Only over https: a record's origin must be (SPEC.md §2.1), and a
      // mint cannot be taken back.
      if (location.protocol !== 'https:') return;
      fetch('/v0/invites').then(
        (res) => {
          if (res.status !== 405 || !createButton.isConnected) return;
          createButton.className = 'button wide';
          createButton.before(h('button', { class: 'button primary wide', onclick: openInvite }, t('onboarding.joinDemo')));
        },
        () => {},
      );
    };

    /** Asks the relay for an open invite and shows it; the profile here can
     * use it, or another device scans it. */
    async function openInvite() {
      fill(root, h('main', { class: 'onboarding flow' }, h('p', { class: 'muted' }, t('onboarding.gettingInvite'))));
      let record;
      try {
        const res = await fetch('/v0/invites', { method: 'POST' });
        if (!res.ok) throw new Error(res.status === 429 ? t('onboarding.demoFull') : t('onboarding.demoFailed'));
        record = invite_record(new Uint8Array(await res.arrayBuffer()), location.origin);
      } catch (e) {
        fill(
          root,
          h(
            'main',
            { class: 'onboarding flow' },
            h('p', { class: 'error', role: 'alert' }, e instanceof Error ? e.message : String(e)),
            h('button', { class: 'button wide', onclick: welcome }, t('common.back')),
          ),
        );
        return;
      }
      const qr = qrSvg(inviteLink(location.origin, record), t('onboarding.demoQr'));
      fill(
        root,
        h(
          'main',
          { class: 'onboarding flow' },
          h('h1', null, t('onboarding.demoTitle')),
          qr && h('div', { class: 'qr-box' }, qr),
          h('p', { class: 'muted' }, t('onboarding.demoNote')),
          h('button', { class: 'button primary wide', onclick: () => create(record) }, t('onboarding.demoContinue')),
          h('button', { class: 'button wide', onclick: welcome }, t('common.back')),
        ),
      );
    }

    /** @param {string} [record] An open invite to join with once the
     * profile exists. */
    async function create(record = '') {
      const engine = await Engine.create(store, opts);
      const words = engine.recoveryPhrase().split(' ');
      const ok = h('input', { type: 'checkbox', id: 'wrote' });
      const next = h(
        'button',
        {
          class: 'button primary wide',
          disabled: true,
          onclick: () => (record ? provision(root, engine, record).then(() => resolve(engine)) : resolve(engine)),
        },
        t('common.continue'),
      );
      ok.addEventListener('change', () => (next.disabled = !ok.checked));
      // For a password manager. No toasts yet here: the button answers.
      const copyButton = h('button', {
        class: 'button wide',
        onclick: () =>
          navigator.clipboard.writeText(words.join(' ')).then(
            () => (copyButton.textContent = t('common.copied')),
            () => (copyButton.textContent = t('onboarding.copyFailed')),
          ),
      }, t('onboarding.copyWords'));
      fill(
        root,
        h(
          'main',
          { class: 'onboarding flow' },
          h('h1', null, t('onboarding.recoveryTitle')),
          h(
            'p',
            null,
            t('onboarding.recoveryBody'),
          ),
          h('ol', { class: 'phrase' }, words.map((w) => h('li', null, w))),
          copyButton,
          h('label', { class: 'check' }, ok, t('onboarding.savedThem')),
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
      const phrase = h('textarea', { rows: 3, placeholder: t('onboarding.wordsPlaceholder'), autocapitalize: 'none', spellcheck: 'false' });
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
          h('h1', null, t('onboarding.restore')),
          field(t('onboarding.recoveryLabel'), phrase),
          field(t('onboarding.relayLabel'), origin),
          h('p', { class: 'muted' }, t('onboarding.restoreNote')),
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
            t('onboarding.restore'),
          ),
          h('button', { class: 'button wide', onclick: welcome }, t('common.back')),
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
    const record = h('textarea', { rows: 5, placeholder: t('onboarding.invitationPlaceholder'), 'aria-label': t('onboarding.invitationLabel'), autocapitalize: 'none', spellcheck: 'false', value: scanned });
    const name = h('input', { type: 'text', placeholder: t('onboarding.namePlaceholder'), maxlength: 64 });
    const status = h('p', { class: 'status', role: 'status' });
    /** Shows progress as a status, a refusal as an alert. */
    /** @param {string} text @param {boolean} [error] */
    const say = (text, error = false) => {
      status.className = error ? 'error' : 'status';
      status.setAttribute('role', error ? 'alert' : 'status');
      status.textContent = text;
    };
    const go = h('button', { class: 'button primary wide' }, t('onboarding.join'));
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
          ? t('onboarding.invitationUsed')
          : e.kind === 'invitation'
            ? t('onboarding.invitationInvalid')
            : t('onboarding.invitationRefused'), true);
      } else if (e.type === 'changed' && waiting && engine.state.relay?.ready) {
        waiting = false;
        off();
        finish();
      }
    });

    go.addEventListener('click', async () => {
      say('');
      go.disabled = true;
      say(t('onboarding.joining'));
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
        h('h1', null, t('onboarding.join')),
        h('p', null, scanned ? t('onboarding.invited') : t('onboarding.pasteInvitation')),
        record,
        field(t('onboarding.nameLabel'), name),
        status,
        go,
      ),
    );
  });
}
