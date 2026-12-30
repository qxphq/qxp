// Settings, in cards ordered by how often they are needed: profile,
// appearance, notifications and sounds, privacy, chats and storage, devices,
// transcription, account, this device.

import { SETTING_NOTIFY_TEXT } from '../store.js';
import { h, fill } from '../dom.js';
import { KEEP, READ_RECEIPTS } from '../model.js';
import { metricsJson } from '../metrics.js';
import { listModels, setSttConfig, sttSaved } from '../stt.js';
import { ACCENTS, downLabel, avatarFrom, bigAvatar, progressLine, debugLogs, NOTIFY, sharesPresence, NOTIFY_TEXT, SOUNDS, TEXT_SIZES, actionButton, ask, actionRow, avatar, copy, explain, exportHistory, fetchVersion, field, header, pushable, setNotifications, setTextSize, sheet, switchRow, textSize, when } from '../ui.js';
import { t, locale } from '../i18n.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */
/** @typedef {import('../i18n.js').Key} Key */

/** Every chat in the list, archived ones too. @param {App} app */
const allIds = (app) => app.model.conversations().map((c) => c.id);

const DAY = 86_400_000;
/** The inactivity periods to choose from (§2.5); the relay's default is 6 months: their label keys. */
const AWAY = /** @type {[Key, number][]} */ ([
  ['settings.away.m1', 30 * DAY],
  ['settings.away.m3', 90 * DAY],
  ['settings.away.m6', 180 * DAY],
  ['settings.away.m12', 365 * DAY],
]);
/** How long this device keeps messages; 0 is for good: the label keys. */
const KEEPS = /** @type {[Key, number][]} */ ([
  ['settings.keep.never', 0],
  ['settings.keep.d1', DAY],
  ['settings.keep.w1', 7 * DAY],
  ['settings.keep.m1', 30 * DAY],
  ['settings.keep.m3', 90 * DAY],
]);

/** The accent swatches' names. @type {Record<string, Key>} */
const ACCENT_NAMES = {
  mint: 'settings.accent.mint',
  teal: 'settings.accent.teal',
  green: 'settings.accent.green',
  lime: 'settings.accent.lime',
  cyan: 'settings.accent.cyan',
  blue: 'settings.accent.blue',
  indigo: 'settings.accent.indigo',
  purple: 'settings.accent.purple',
  pink: 'settings.accent.pink',
  rose: 'settings.accent.rose',
  red: 'settings.accent.red',
  orange: 'settings.accent.orange',
  gold: 'settings.accent.gold',
  brown: 'settings.accent.brown',
  slate: 'settings.accent.slate',
  gray: 'settings.accent.gray',
};

/** @param {App} app @returns {Screen} */
export function settings(app) {
  const st = app.model.state;
  const name = h('input', { type: 'text', value: st.name ?? '', maxlength: 64 });
  const bio = h('textarea', { rows: 2, maxlength: 256 }, st.bio ?? '');
  const phrase = h('div', { class: 'flow' });
  const relay = h('div', { class: 'row' });
  const notifyGroup = h('div', { class: 'group' });
  const sizes = h('div', { class: 'choices', role: 'group', 'aria-label': t('settings.size') });
  const away = h('div', { class: 'choices', role: 'group', 'aria-label': t('settings.away.title') });
  const keep = h('div', { class: 'choices', role: 'group', 'aria-label': t('settings.keep.title') });
  const lastActive = h('p', { class: 'muted small' });
  const accents = h('div', { class: 'swatches', role: 'group', 'aria-label': t('settings.color') });
  const devices = h('div', { class: 'group' });
  // Backups (desktop app): progress under the rows, a file picker to restore.
  // The desktop app (crates/qxp-app): settings only for a browser are hidden there.
  const native = !!(/** @type {{ qxpApp?: boolean }} */ (globalThis).qxpApp);
  const here = native ? t('settings.here.app') : t('settings.here.browser');
  const backupStatus = h('p', { class: 'muted small', hidden: true });
  const progress = (/** @type {string} */ what) => (/** @type {import('../engine.js').Progress} */ p) => {
    backupStatus.hidden = false;
    backupStatus.textContent = progressLine(what, p);
  };
  /** Asks for a backup passphrase; a second field confirms a new one. */
  /** @param {boolean} confirm @returns {Promise<string | null>} */
  function passphrase(confirm) {
    return new Promise((resolve) => {
      /** @type {string | null} */
      let value = null;
      const first = h('input', { type: 'password', autocomplete: 'new-password', 'aria-label': t('settings.backup.passphrase') });
      const second = h('input', { type: 'password', autocomplete: 'new-password', 'aria-label': t('settings.backup.confirm') });
      const error = h('p', { class: 'muted small' });
      const submit = () => {
        if (!first.value) {
          error.textContent = t('settings.backup.required');
          return;
        }
        if (confirm && first.value !== second.value) {
          error.textContent = t('settings.backup.mismatch');
          return;
        }
        value = first.value;
        close();
      };
      const close = sheet((closeSheet) => [
        h('h3', { class: 'section-title' }, t(confirm ? 'settings.backup.newTitle' : 'settings.backup.title')),
        field(t('settings.backup.passphrase'), first),
        confirm && field(t('settings.backup.confirm'), second),
        error,
        h('div', { class: 'row' },
          h('button', { class: 'button grow', onclick: closeSheet }, t('common.cancel')),
          h('button', { class: 'button grow primary', onclick: submit }, t(confirm ? 'settings.backup.make' : 'settings.backup.restore')),
        ),
      ], { center: true, onClose: () => resolve(value) });
      first.addEventListener('keydown', (e) => e.key === 'Enter' && (confirm ? second.focus() : submit()));
      second.addEventListener('keydown', (e) => e.key === 'Enter' && submit());
    });
  }
  async function backup() {
    const phrase = await passphrase(true);
    if (phrase === null) return;
    try {
      const tar = await app.model.backup(phrase, progress(t('settings.backup.fetching')));
      const name = `qxp-backup-${new Date().toISOString().slice(0, 10)}.qxp-backup`;
      const url = URL.createObjectURL(tar);
      h('a', { href: url, download: name }).click();
      // Long enough for gigabytes to be written.
      setTimeout(() => URL.revokeObjectURL(url), 600_000);
      // The app asks where to save it, then toasts the path and opens its
      // folder; the browser saves to its Downloads folder and says the name.
      if (!native) app.toast(t('settings.backup.saving', { name }));
    } finally {
      backupStatus.hidden = true;
    }
  }
  const restoreInput = h('input', { type: 'file', accept: '.qxp-backup,application/octet-stream', hidden: true });
  restoreInput.addEventListener('change', async () => {
    const file = /** @type {HTMLInputElement} */ (restoreInput).files?.[0];
    /** @type {HTMLInputElement} */ (restoreInput).value = '';
    if (!file) return;
    const phrase = await passphrase(false);
    if (phrase === null) return;
    try {
      const added = await app.model.restore(file, phrase, progress(t('settings.backup.restoring')));
      app.toast(added ? t(added === 1 ? 'settings.restore.one' : 'settings.restore.many', { n: added }) : t('settings.restore.nothing'));
    } catch (e) {
      app.toast(explain(e));
    } finally {
      backupStatus.hidden = true;
    }
  });
  /** The device being renamed, if any. @type {string | null} */
  let renaming = null;
  const photo = h('div', { class: 'row photo' });
  const picker = h('input', { type: 'file', accept: 'image/*', hidden: true });
  picker.addEventListener('change', async () => {
    const file = picker.files?.[0];
    picker.value = '';
    if (!file) return;
    try {
      const photo = await avatarFrom(file);
      if (!photo) return;
      const s = app.model.state;
      await app.engine.setProfile(s.name, s.bio, photo);
      app.toast(t('settings.photo.updated'));
    } catch (e) {
      app.toast(explain(e));
    }
  });
  const version = h('p', { class: 'muted small' });
  const saved = sttSaved();
  const sttUrl = h('input', { type: 'url', value: saved.url, placeholder: 'llm.example.ts.net', autocapitalize: 'none', spellcheck: 'false' });
  const sttKey = h('input', { type: 'password', value: saved.key, placeholder: t('settings.stt.optional'), autocomplete: 'off' });
  const sttModel = h('select', { 'aria-label': t('settings.stt.model') });
  /** Fills the model list, keeping the saved one even if not listed. @param {string[]} ids */
  const models = (ids) => {
    const now = sttSaved().model;
    const all = now && !ids.includes(now) ? [now, ...ids] : ids;
    fill(sttModel, h('option', { value: '' }, all.length ? t('settings.stt.none') : t('settings.stt.loadFirst')), all.map((id) => h('option', { value: id, selected: id === now }, id)));
  };
  models([]);
  const saveStt = () => setSttConfig({ url: sttUrl.value.trim(), key: sttKey.value.trim(), model: sttModel.value });
  sttUrl.addEventListener('change', saveStt);
  sttKey.addEventListener('change', saveStt);
  sttModel.addEventListener('change', saveStt);

  /** A setting with its name above it. @param {string} label @param {import('../dom.js').Child} what */
  const labeled = (label, what) => h('div', { class: 'field' }, h('span', null, label), what);
  /** A titled card; sections are ordered by how often they are needed. @param {string} title @param {...import('../dom.js').Child} children */
  const card = (title, ...children) =>
    h('section', { class: 'section flow' }, h('h3', { class: 'section-title' }, title), h('div', { class: 'card flow' }, children));

  const el = h(
    'div',
    { class: 'screen' },
    header(t('settings.title'), { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad flow' },
      card(
        t('settings.profile'),
        photo,
        picker,
        field(t('settings.name'), name),
        field(t('settings.about'), bio),
        actionButton(
          app,
          t('common.save'),
          async () => {
            await app.engine.setProfile(name.value.trim() || null, bio.value.trim() || null);
            app.toast(t('settings.saved'));
          },
          { class: 'button primary' },
        ),
      ),
      card(t('settings.appearance'), labeled(t('settings.color'), accents), labeled(t('settings.size'), sizes)),
      card(
        t('settings.notifications'),
        'Notification' in window
          ? notifyGroup
          : h('p', { class: 'muted small' }, t('settings.notifications.unsupported')),
        h(
          'div',
          { class: 'group' },
          switchRow(t('settings.sounds'), localStorage.getItem(SOUNDS) !== '0', (on) => (on ? localStorage.removeItem(SOUNDS) : localStorage.setItem(SOUNDS, '0'))),
        ),
        h(
          'p',
          { class: 'muted small' },
          native ? t('settings.notifications.native') : t('settings.notifications.browser'),
        ),
      ),
      card(
        t('settings.privacy'),
        h(
          'div',
          { class: 'group' },
          switchRow(t('settings.readReceipts'), localStorage.getItem(READ_RECEIPTS) !== '0', (on) =>
            on ? localStorage.removeItem(READ_RECEIPTS) : localStorage.setItem(READ_RECEIPTS, '0'),
          ),
          // Synced to all devices, so none shares after it is turned off.
          switchRow(t('settings.presence'), sharesPresence(app.model.state), (on) => app.engine.setSetting('presence', on ? null : 'off')),
        ),
      ),
      card(
        t('settings.chats'),
        h(
          'p',
          { class: 'muted small' },
          native
            ? t('settings.storage.app')
            : app.persisted
              ? t('settings.storage.browser')
              : t('settings.storage.unsaved'),
        ),
        labeled(t('settings.keep.title'), [
          keep,
          h('p', { class: 'muted small' }, t('settings.keep.hint')),
        ]),
        h(
          'div',
          { class: 'group' },
          // The desktop app backs up instead: everything, files too, and
          // it saves big downloads to disk (crates/qxp-app).
          !native && actionRow(app, t('settings.export'), () => exportHistory(app, allIds(app))),
          native && actionRow(app, t('settings.backup.make'), backup),
          native && actionRow(app, t('settings.backup.restore'), () => restoreInput.click()),
          // GIFs come back from GIPHY when shown: nothing is lost.
          actionRow(app, t('settings.gifs.clear'), async () => (await app.engine.clearGifs(), app.toast(t('settings.gifs.cleared'))), {
            confirm: t('settings.gifs.confirm'),
          }),
        ),
        native && backupStatus,
        native && h('p', { class: 'muted small' }, t('settings.backup.warning')),
        restoreInput,
      ),
      card(
        t('settings.devices'),
        h('p', { class: 'muted small' }, t('settings.devices.hint')),
        devices,
      ),
      card(
        t('settings.transcription'),
        h('p', { class: 'muted small' }, t('settings.stt.hint')),
        field(t('settings.stt.url'), sttUrl),
        field(t('settings.stt.key'), sttKey),
        labeled(t('settings.stt.model'), h('div', { class: 'row' }, h('div', { class: 'grow' }, sttModel), actionButton(app, t('settings.stt.load'), async () => {
          saveStt();
          const ids = await listModels({ url: sttUrl.value.trim(), key: sttKey.value.trim() });
          if (!sttModel.value) {
            const guess = ids.find((id) => /whisper|stt|transcri|speech/i.test(id));
            if (guess) setSttConfig({ ...sttSaved(), model: guess });
          }
          models(ids);
          app.toast(ids.length ? t(ids.length === 1 ? 'settings.stt.found.one' : 'settings.stt.found.many', { n: ids.length }) : t('settings.stt.noneFound'));
        }))),
      ),
      card(
        t('settings.account'),
        labeled(t('settings.phrase'), [h('p', { class: 'muted small' }, t('settings.phrase.hint')), phrase]),
        labeled(
          t('settings.profileKey'),
          h('div', { class: 'row' }, h('code', { class: 'grow key' }, st.profile), h('button', { class: 'text-button', onclick: () => copy(app, st.profile) }, t('common.copy'))),
        ),
        labeled(t('settings.relay'), relay),
        h('div', { class: 'group' }, actionRow(app, t('settings.relay.move'), () => moveRelay())),
        labeled(
          t('settings.away.title'),
          [
            away,
            h('p', { class: 'muted small' }, t('settings.away.hint')),
            lastActive,
          ],
        ),
      ),
      card(
        t('settings.thisDevice'),
        h('button', { class: 'button', onclick: async () => copy(app, await debugLogs(app)) }, t('settings.logs')),
        h(
          'button',
          {
            class: 'button',
            onclick: async () => {
              const url = URL.createObjectURL(new Blob([await metricsJson()], { type: 'application/json' }));
              h('a', { href: url, download: `qxp-metrics-${new Date().toISOString().slice(0, 10)}.json` }).click();
              setTimeout(() => URL.revokeObjectURL(url), 60000);
            },
          },
          t('settings.metrics'),
        ),
        h('p', { class: 'muted small' }, t('settings.remove.hint', { here })),
        actionButton(
          app,
          t('settings.remove.button'),
          async () => {
            await app.engine.remove();
            location.replace(location.pathname);
          },
          { class: 'button danger', confirm: t('settings.remove.confirm', { here }) },
        ),
      ),
      version,
    ),
  );

  function notifications() {
    if (!('Notification' in window)) return;
    const on = localStorage.getItem(NOTIFY) === '1' && Notification.permission === 'granted';
    fill(
      notifyGroup,
      switchRow(t('settings.notify'), on, async (want) => {
        await setNotifications(app, want);
        notifications();
      }),
      !native && !pushable() && h('p', { class: 'muted small' }, t('settings.notify.noPush')),
      on &&
        switchRow(t('settings.notify.text'), localStorage.getItem(NOTIFY_TEXT) !== '0', async (want) => {
          // Mirrored for the service worker, which has no localStorage.
          if (want) localStorage.removeItem(NOTIFY_TEXT);
          else localStorage.setItem(NOTIFY_TEXT, '0');
          await app.engine.setDeviceSetting(SETTING_NOTIFY_TEXT, want);
        }),
    );
  }
  function drawSizes() {
    fill(
      sizes,
      TEXT_SIZES.map(([key, factor]) =>
        h(
          'button',
          {
            class: factor === textSize() ? 'button small primary' : 'button small',
            'aria-pressed': String(factor === textSize()),
            onclick: () => {
              setTextSize(factor);
              drawSizes();
            },
          },
          t(key),
        ),
      ),
    );
  }
  drawSizes();
  notifications();

  function drawKeep() {
    const now = Number(localStorage.getItem(KEEP)) || 0;
    fill(
      keep,
      KEEPS.map(([key, ms]) =>
        h(
          'button',
          {
            class: ms === now ? 'button small primary' : 'button small',
            'aria-pressed': String(ms === now),
            onclick: async () => {
              const n = ms ? (await app.model.older(ms)).reduce((sum, [, l]) => sum + l.length, 0) : 0;
              if (n && !(await ask(t('settings.keep.confirm', { n: n.toLocaleString(locale()), messages: t(n === 1 ? 'settings.message.one' : 'settings.message.many'), label: t(key) }), t('common.delete'), true))) return;
              if (ms) localStorage.setItem(KEEP, String(ms));
              else localStorage.removeItem(KEEP);
              drawKeep();
              await app.model.prune();
              if (n) app.toast(t(n === 1 ? 'settings.keep.deleted.one' : 'settings.keep.deleted.many', { n: n.toLocaleString(locale()) }));
            },
          },
          t(key),
        ),
      ),
    );
  }
  drawKeep();
  // Written by scripts/deploy-relay.sh; absent in development.
  fetchVersion().then((v) => (version.textContent = t('settings.version', { v: v ?? t('settings.version.development') })));

  const hidden = () => fill(phrase, h('button', { class: 'button', onclick: show }, t('settings.phrase.show')));
  async function show() {
    if (!(await ask(t('settings.phrase.ask'), t('settings.phrase.show')))) return;
    const words = app.engine.recoveryPhrase();
    fill(
      phrase,
      h('ol', { class: 'phrase' }, words.split(' ').map((w) => h('li', null, w))),
      h('button', { class: 'button', onclick: () => copy(app, words) }, t('common.copy')),
      h('button', { class: 'button', onclick: hidden }, t('settings.phrase.hide')),
    );
  }
  hidden();

  /** The relay's inactivity period (§2.5), once it answered. */
  function drawAway() {
    const r = app.model.state.relay;
    const after = r?.inactive_after;
    if (!away.childNodes.length) {
      fill(
        away,
        AWAY.map(([label, ms]) => {
          const b = actionButton(app, t(label), () => app.engine.setExpiry(ms), { class: 'button small' });
          b.dataset.ms = String(ms);
          return b;
        }),
      );
    }
    for (const child of away.children) {
      const b = /** @type {HTMLButtonElement} */ (child);
      const on = Number(b.dataset.ms) === after;
      b.className = on ? 'button small primary' : 'button small';
      b.setAttribute('aria-pressed', String(on));
      b.disabled = after === undefined;
    }
    lastActive.textContent = r?.active_at ? t('settings.away.lastActive', { when: new Date(r.active_at).toLocaleDateString(locale(), { dateStyle: 'medium' }) }) : '';
  }
  app.engine.fetchExpiry().catch(() => {});

  /** Asks for a provisioning record or invitation and moves to that relay (§3.3). */
  async function moveRelay() {
    const value = await new Promise((resolve) => {
      /** @type {string | null} */
      let out = null;
      const input = h('textarea', { rows: 4, class: 'key', 'aria-label': t('settings.relay.move') });
      const close = sheet((closeSheet) => [
        h('h3', { class: 'section-title' }, t('settings.relay.moveTitle')),
        h('p', { class: 'muted small' }, t('settings.relay.moveHint')),
        input,
        h('div', { class: 'row' },
          h('button', { class: 'button grow', onclick: closeSheet }, t('common.cancel')),
          h('button', { class: 'button grow primary', onclick: () => { out = input.value.trim(); closeSheet(); } }, t('settings.relay.moveConfirm')),
        ),
      ], { center: true, onClose: () => resolve(out) });
      setTimeout(() => input.focus());
    });
    if (!value) return;
    try {
      const before = app.model.state.relay?.origin;
      const inviter = await app.engine.moveRelay(value);
      await app.engine.sync();
      const moved = app.model.state.relay?.origin !== before && !!app.model.state.relay?.ready;
      if (!moved) return;
      if (inviter) {
        await app.engine.acceptInvite(value);
        app.toast(t('settings.relay.movedInvite'));
      } else app.toast(t('settings.relay.moved'));
    } catch (e) {
      app.toast(explain(e));
    }
  }

  /** Sync buttons in the device list, disabled while a request is in flight. @type {HTMLButtonElement[]} */
  let syncButtons = [];
  /** @param {boolean} busy */
  function setSyncBusy(busy) {
    for (const b of syncButtons) b.disabled = busy;
  }

  /** The profile's devices (§5.2): rename, remove, and sync messages from (§5.5). */
  function drawDevices() {
    const s = app.model.state;
    const list = s.devices.filter((d) => !d.removed).sort((a, b) => Number(b.id === s.device) - Number(a.id === s.device) || b.seen_at - a.seen_at);
    syncButtons = [];
    fill(
      devices,
      list.map((d) => {
        const here = d.id === s.device;
        if (renaming === d.id) {
          const input = h('input', { type: 'text', value: d.name ?? '', maxlength: 64, 'aria-label': t('settings.device.name') });
          setTimeout(() => input.focus());
          return h(
            'div',
            { class: 'row' },
            h('div', { class: 'grow' }, input),
            h('button', { class: 'text-button', onclick: () => ((renaming = null), drawDevices()) }, t('common.cancel')),
            actionButton(app, t('common.save'), async () => {
              const name = input.value.trim();
              if (name) await app.engine.renameDevice(d.id, name);
              renaming = null;
              drawDevices();
            }, { class: 'button small primary' }),
          );
        }
        const top = h(
          'div',
          { class: 'row' },
          h(
            'div',
            { class: 'grow' },
            h('div', null, d.name || t('settings.device.unnamed')),
            h('div', { class: 'muted small' }, here ? t('settings.device.this') : d.seen_at ? t('settings.device.lastActive', { when: when(d.seen_at) }) : ''),
          ),
          h('button', { class: 'text-button', onclick: () => ((renaming = d.id), drawDevices()) }, t('settings.device.rename')),
        );
        if (here) return top;
        // Its actions on a line of their own: they fit a phone.
        return h(
          'div',
          { class: 'device' },
          top,
          h(
            'div',
            { class: 'row' },
            actionButton(app, t('settings.remove'), () => app.engine.removeDevice(d.id), {
              class: 'text-button danger',
              confirm: t('settings.device.removeConfirm', { name: d.name || t('settings.device.thisLower') }),
            }),
            h('div', { class: 'grow' }),
            syncButton(d),
          ),
        );
      }),
    );
    /** @param {import('../engine.js').Device} d */
    function syncButton(d) {
      const b = actionButton(
        app,
        t('settings.device.sync'),
        async () => {
          await app.model.askHistory(d.id);
          app.toast(t('settings.device.asked', { name: d.name || t('settings.device.theDevice') }));
        },
        { class: 'button small' },
      );
      // One request at a time.
      syncButtons.push(b);
      return b;
    }
    setSyncBusy(!!app.model.asked && !['done', 'declined', 'failed'].includes(app.model.asked.status));
  }

  /** Draws the accent swatches once, then updates which is on in place. @param {string} current */
  function drawAccents(current) {
    if (!accents.childNodes.length) {
      fill(
        accents,
        Object.entries(ACCENTS).map(([name, [color]]) => {
          const b = actionButton(app, '', () => app.engine.setSetting('accent', name === 'mint' ? null : name), { class: 'swatch' });
          b.style.background = color;
          b.title = t(ACCENT_NAMES[name]);
          b.setAttribute('aria-label', b.title);
          b.dataset.accent = name;
          return b;
        }),
      );
    }
    for (const child of accents.children) {
      const b = /** @type {HTMLButtonElement} */ (child);
      const on = b.dataset.accent === current;
      b.className = on ? 'swatch on' : 'swatch';
      b.setAttribute('aria-pressed', String(on));
    }
  }

  let lastAway = '';
  let lastDevices = '';
  let lastAccent = '';
  let lastPhoto = '';
  let lastRelay = '';
  function update() {
    const s = app.model.state;
    // Each region redraws only when its own content changed, so a control
    // under a Tab key (or a screen reader) is not replaced.
    const awayKey = JSON.stringify([s.relay?.inactive_after, s.relay?.active_at]);
    if (awayKey !== lastAway) {
      lastAway = awayKey;
      drawAway();
    }
    const devicesKey = JSON.stringify([renaming, s.devices.map((d) => [d.id, d.name, d.removed, d.seen_at])]);
    if (!renaming && devicesKey !== lastDevices) {
      lastDevices = devicesKey;
      drawDevices();
    }
    setSyncBusy(!!app.model.asked && !['done', 'declined', 'failed'].includes(app.model.asked.status));
    // Synced to the user's other devices (§5.2).
    const current = s.settings?.accent && s.settings.accent in ACCENTS ? s.settings.accent : 'mint';
    if (current !== lastAccent) {
      lastAccent = current;
      drawAccents(current);
    }
    const photoKey = JSON.stringify([s.name, s.profile, s.avatar]);
    if (photoKey !== lastPhoto) {
      lastPhoto = photoKey;
      fill(
        photo,
        bigAvatar(avatar(s.name || '?', s.profile, s.avatar), s.avatar),
        h('div', { class: 'grow' }),
        h('button', { class: 'text-button', onclick: () => picker.click() }, s.avatar ? t('settings.photo.change') : t('settings.photo.add')),
        s.avatar &&
          actionButton(app, t('settings.remove'), () => app.engine.setProfile(s.name, s.bio, null), {
            class: 'text-button danger',
          }),
      );
    }
    const relayKey = JSON.stringify([s.relay?.origin, s.relay?.mailbox, s.relay?.ready, s.queued, app.engine.down, app.engine.downStatus, app.engine.downOrigin]);
    if (relayKey !== lastRelay) {
      lastRelay = relayKey;
      fill(
        relay,
        h('div', { class: 'grow' }, h('code', { class: 'key' }, s.relay?.origin ?? t('settings.relay.none')), s.relay && h('div', { class: 'muted small' }, h('code', null, t('settings.relay.mailbox', { mailbox: s.relay.mailbox })))),
        h('span', { class: 'muted small' }, !s.relay?.ready ? t('settings.relay.settingUp') : app.engine.down ? downLabel(app, 'settings.relay.down') : s.queued ? t('settings.relay.waiting', { n: s.queued }) : t('settings.relay.connected')),
      );
    }
  }
  update();
  return { el, update };
}
