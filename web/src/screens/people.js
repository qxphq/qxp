// Contacts, invitations, and choosing group members.

import { h, fill } from '../dom.js';
import { bounds } from '../engine.js';
import { inviteLink, qrSvg } from '../qr.js';
import { actionButton, avatar, avatarFrom, bigAvatar, copy, disclosure, explain, field, header, linkButton, monthYear, seen as lastSeen, sharesPresence, token, goBack, replaceRoute } from '../ui.js';
import { locale, t } from '../i18n.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../dom.js').Child} Child */
/** @typedef {import('../ui.js').Screen} Screen */

/**
 * A label with its value in white: "since Mar 2025" has the date as text.
 * @param {string} text @param {string} value @returns {Child[]}
 */
function withValue(text, value) {
  const at = value ? text.indexOf(value) : -1;
  if (at < 0) return [text];
  return [text.slice(0, at), h('span', { class: 'stat' }, value), text.slice(at + value.length)];
}

/** @param {App} app @returns {Screen} */
export function contacts(app) {
  const list = h('div', { class: 'list' });
  const el = h('div', { class: 'screen' }, header(t('people.contactsTitle'), { back: '#/' }), h('main', { class: 'scroll' }, list));
  /** @type {Map<string, { count: number, since: number }>} */
  let stats = new Map();
  let timer = 0;
  /** Bumped by each count and by dispose: a late answer is dropped. */
  let gen = 0;
  let failed = false;
  // Message count and first message's time per chat, from the store's keys.
  async function count() {
    timer = 0;
    const g = ++gen;
    try {
      const next = await app.model.store.stats(app.model.state.peers.map((p) => p.conversation));
      if (g !== gen) return;
      stats = next;
      failed = false;
      draw();
    } catch (e) {
      if (g === gen && !failed) app.toast(explain(e));
      failed = true;
    }
  }
  function draw() {
    const m = app.model;
    const presence = sharesPresence(m.state);
    const peers = m.state.peers.filter((p) => !p.removed).sort((a, b) => m.name(a.profile).localeCompare(m.name(b.profile), locale()));
    fill(
      list,
      peers.map((p) => {
        const s = stats.get(p.conversation);
        /** @type {Child[][]} */
        const lines = [];
        if (!p.blocked && p.can_send) {
          const seen = presence ? lastSeen(m.meta(p.conversation).presence) : '';
          if (seen) lines.push([seen]);
          if (s) {
            const count = s.count.toLocaleString(locale());
            const since = monthYear(s.since);
            lines.push([
              withValue(t('chat.messageCount', { n: count }), count),
              ' · ',
              withValue(t('people.chattingSince', { when: since }), since),
            ]);
          }
        }
        const line = p.blocked ? t('people.blocked') : !p.can_send ? t('people.waitingAccept') : lines.flatMap((part, i) => (i ? [h('br'), ...part] : part));
        return h(
          'a',
          { class: 'row', href: `#/chat/${p.conversation}` },
          avatar(m.name(p.profile), p.profile, p.avatar),
          h('div', { class: 'grow' }, h('div', { class: 'name' }, m.name(p.profile)), h('div', { class: 'preview' }, line)),
        );
      }),
      !peers.length && h('div', { class: 'empty' }, h('p', null, t('people.noContacts')), linkButton('#/invite', t('people.inviteSomeone'), 'button primary')),
    );
  }
  function update() {
    draw();
    clearTimeout(timer);
    timer = setTimeout(count, 500);
  }
  update();
  return { el, update, dispose: () => (clearTimeout(timer), gen++) };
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

/**
 * The owner's group edits (§5.3): picture, name and members, saved together.
 * A screen with nothing typed follows the group, so a change from another
 * device is not lost by a later save.
 * @param {App} app @param {string} id @returns {Screen}
 */
export function editGroup(app, id) {
  const m = app.model;
  const el = h('div', { class: 'screen' });
  /** @type {{ children: import('../dom.js').Child[], dirty: () => boolean, dispose: () => void } | null} */
  let built = null;
  let builtKey = '';

  /** The group's state as the screen shows it. */
  function key() {
    const g = m.group(id);
    return g ? JSON.stringify([g.name, g.members, g.avatar?.id ?? null, m.conversation(id)?.photo ?? null]) : '';
  }

  function build() {
    const g = m.group(id);
    if (!g) return null;
    const curName = g.name ?? '';
    const curMembers = g.members;
    const savedPhoto = m.conversation(id)?.photo ?? null;
    const nameInput = h('input', { type: 'text', value: curName, maxlength: 64 });
    const pick = picker(app, curMembers);
    const fileInput = h('input', { type: 'file', accept: 'image/*', hidden: true });
    /** The new picture: undefined leaves the saved one, null removes it, bytes replace it. @type {Uint8Array | null | undefined} */
    let photo;
    /** The picked picture's object URL, while it is picked. @type {string | null} */
    let preview = null;
    const pic = h('div', { class: 'profile' });
    function drawPhoto() {
      if (preview) URL.revokeObjectURL(preview);
      preview = photo instanceof Uint8Array ? URL.createObjectURL(new Blob([/** @type {Uint8Array<ArrayBuffer>} */ (photo)], { type: photo[0] === 0xff ? 'image/jpeg' : 'image/webp' })) : null;
      const shown = photo === undefined ? savedPhoto : preview;
      fill(
        pic,
        bigAvatar(avatar(curName || '?', id, shown), shown),
        h(
          'div',
          { class: 'photo-actions' },
          h('button', { class: 'text-button', onclick: () => fileInput.click() }, shown ? t('chat.changePhoto') : t('chat.addPhoto')),
          // Remove takes away the picture shown: a pick still unsaved, or
          // else the saved one.
          shown &&
            actionButton(app, t('chat.remove'), () => {
              photo = photo instanceof Uint8Array ? undefined : null;
              drawPhoto();
            }, { class: 'text-button danger' }),
          fileInput,
        ),
      );
    }
    fileInput.addEventListener('change', async () => {
      const file = fileInput.files?.[0];
      fileInput.value = '';
      if (!file) return;
      try {
        const bytes = await avatarFrom(file);
        if (!bytes) return;
        photo = bytes;
        drawPhoto();
      } catch (e) {
        app.toast(explain(e));
      }
    });
    drawPhoto();
    const membersChanged = () => {
      const now = pick.chosen();
      return now.length !== curMembers.length || now.some((k) => !curMembers.includes(k));
    };
    const save = actionButton(
      app,
      t('common.save'),
      async () => {
        const name = nameInput.value.trim();
        const members = pick.chosen();
        try {
          if (photo !== undefined) await app.engine.setGroupAvatar(id, photo);
          if (name !== curName) await app.engine.setGroupName(id, name || null);
          if (membersChanged()) await app.engine.setGroupMembers(id, members);
          goBack(`#/info/${id}`);
        } catch (e) {
          app.toast(explain(e));
        }
      },
      { class: 'button primary wide' },
    );
    return {
      children: [
        header(t('people.editGroup'), { back: `#/info/${id}` }),
        h(
          'main',
          { class: 'scroll pad flow' },
          pic,
          field(t('chat.nameLabel'), nameInput),
          h('section', { class: 'section flow' }, h('h3', { class: 'section-title' }, t('people.members')), h('p', { class: 'muted small' }, t('people.membersNote')), pick.el),
          save,
        ),
      ],
      dirty: () => photo !== undefined || nameInput.value.trim() !== curName || membersChanged(),
      dispose: () => {
        if (preview) URL.revokeObjectURL(preview);
        preview = null;
      },
    };
  }

  function update() {
    const k = key();
    if (!k || k === builtKey) return;
    // Anything typed is kept: a change from another device must not
    // replace it. Untouched, the screen follows the group.
    if (built?.dirty()) return;
    built?.dispose();
    built = build();
    builtKey = k;
    fill(el, built?.children ?? null);
  }

  update();
  return {
    el,
    update,
    dispose: () => built?.dispose(),
  };
}
