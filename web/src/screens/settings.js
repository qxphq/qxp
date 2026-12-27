// Settings, in cards ordered by how often they are needed: profile,
// appearance, notifications and sounds, privacy, chats and storage, devices,
// transcription, account, this device.

import { SETTING_NOTIFY_TEXT } from '../store.js';
import { h, fill } from '../dom.js';
import { KEEP, READ_RECEIPTS } from '../model.js';
import { metricsJson } from '../metrics.js';
import { listModels, setSttConfig, sttSaved } from '../stt.js';
import { ACCENTS, avatarFrom, bigAvatar, progressLine, debugLogs, NOTIFY, sharesPresence, NOTIFY_TEXT, SOUNDS, TEXT_SIZES, actionButton, ask, actionRow, avatar, copy, explain, exportHistory, fetchVersion, field, header, pushable, setNotifications, setTextSize, switchRow, textSize, when } from '../ui.js';

/** @typedef {import('../ui.js').App} App */
/** @typedef {import('../ui.js').Screen} Screen */

/** Every chat in the list, archived ones too. @param {App} app */
const allIds = (app) => app.model.conversations().map((c) => c.id);

const DAY = 86_400_000;
/** The inactivity periods to choose from (§2.5); the relay's default is 6 months. */
const AWAY = /** @type {[string, number][]} */ ([
  ['1 month', 30 * DAY],
  ['3 months', 90 * DAY],
  ['6 months', 180 * DAY],
  ['12 months', 365 * DAY],
]);
/** How long this device keeps messages; 0 is for good. */
const KEEPS = /** @type {[string, number][]} */ ([
  ['Never', 0],
  ['1 day', DAY],
  ['1 week', 7 * DAY],
  ['1 month', 30 * DAY],
  ['3 months', 90 * DAY],
]);

/** @param {App} app @returns {Screen} */
export function settings(app) {
  const st = app.model.state;
  const name = h('input', { type: 'text', value: st.name ?? '', maxlength: 64 });
  const bio = h('textarea', { rows: 2, maxlength: 256 }, st.bio ?? '');
  const phrase = h('div', { class: 'flow' });
  const relay = h('div', { class: 'row' });
  const notifyGroup = h('div', { class: 'group' });
  const sizes = h('div', { class: 'choices', role: 'group', 'aria-label': 'Text size' });
  const away = h('div', { class: 'choices', role: 'group', 'aria-label': 'Delete my account if away for' });
  const keep = h('div', { class: 'choices', role: 'group', 'aria-label': 'Delete messages older than' });
  const lastActive = h('p', { class: 'muted small' });
  const accents = h('div', { class: 'swatches', role: 'group', 'aria-label': 'Color' });
  const devices = h('div', { class: 'group' });
  // Backups (desktop app): progress under the rows, a file picker to restore.
  // The desktop app (crates/qxp-app): settings only for a browser are hidden there.
  const native = !!(/** @type {{ qxpApp?: boolean }} */ (globalThis).qxpApp);
  const here = native ? 'app' : 'browser';
  const backupStatus = h('p', { class: 'muted small', hidden: true });
  const progress = (/** @type {string} */ what) => (/** @type {import('../engine.js').Progress} */ p) => {
    backupStatus.hidden = false;
    backupStatus.textContent = progressLine(what, p);
  };
  async function backup() {
    try {
      const tar = await app.model.backup(progress('Fetching files'));
      const name = `qxp-backup-${new Date().toISOString().slice(0, 10)}.tar`;
      const url = URL.createObjectURL(tar);
      h('a', { href: url, download: name }).click();
      // Long enough for gigabytes to be written.
      setTimeout(() => URL.revokeObjectURL(url), 600_000);
      // The app opens its folder once it is saved.
      app.toast(`Saving ${name}…`);
    } finally {
      backupStatus.hidden = true;
    }
  }
  const restoreInput = h('input', { type: 'file', accept: '.tar,application/x-tar', hidden: true });
  restoreInput.addEventListener('change', async () => {
    const file = /** @type {HTMLInputElement} */ (restoreInput).files?.[0];
    /** @type {HTMLInputElement} */ (restoreInput).value = '';
    if (!file) return;
    try {
      const added = await app.model.restore(file, progress('Restoring files'));
      app.toast(added ? `${added} ${added === 1 ? 'message' : 'messages'} restored.` : 'Nothing new in this backup.');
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
      app.toast('Photo updated. Your contacts get it.');
    } catch (e) {
      app.toast(explain(e));
    }
  });
  const version = h('p', { class: 'muted small' });
  const saved = sttSaved();
  const sttUrl = h('input', { type: 'url', value: saved.url, placeholder: 'llm.example.ts.net', autocapitalize: 'none', spellcheck: 'false' });
  const sttKey = h('input', { type: 'password', value: saved.key, placeholder: 'Optional', autocomplete: 'off' });
  const sttModel = h('select', { 'aria-label': 'Speech to text model' });
  /** Fills the model list, keeping the saved one even if not listed. @param {string[]} ids */
  const models = (ids) => {
    const now = sttSaved().model;
    const all = now && !ids.includes(now) ? [now, ...ids] : ids;
    fill(sttModel, h('option', { value: '' }, all.length ? 'None' : 'Load the models first'), all.map((id) => h('option', { value: id, selected: id === now }, id)));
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
    header('Settings', { back: '#/' }),
    h(
      'main',
      { class: 'scroll pad flow' },
      card(
        'Profile',
        photo,
        picker,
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
      card('Appearance', labeled('Color', accents), labeled('Text size', sizes)),
      card(
        'Notifications and sounds',
        'Notification' in window
          ? notifyGroup
          : h('p', { class: 'muted small' }, 'This browser cannot show notifications from qxp yet.'),
        h(
          'div',
          { class: 'group' },
          switchRow('Sounds', localStorage.getItem(SOUNDS) !== '0', (on) => (on ? localStorage.removeItem(SOUNDS) : localStorage.setItem(SOUNDS, '0'))),
        ),
        h(
          'p',
          { class: 'muted small' },
          native
            ? 'A notification shows who wrote what, while the app runs, also hidden in the tray; after Quit none arrive. Sounds play when you send a message, for reactions, and for new messages.'
            : 'A notification shows who wrote what. When qxp is closed, it says just "New message" if the text is turned off or the messages could not be read in time. Sounds play when you send a message, for reactions, and for new messages.',
        ),
      ),
      card(
        'Privacy',
        h(
          'div',
          { class: 'group' },
          switchRow('Send read receipts and typing', localStorage.getItem(READ_RECEIPTS) !== '0', (on) =>
            on ? localStorage.removeItem(READ_RECEIPTS) : localStorage.setItem(READ_RECEIPTS, '0'),
          ),
          // Synced to all devices, so none shares after it is turned off.
          switchRow("Share when I'm online", sharesPresence(app.model.state), (on) => app.engine.setSetting('presence', on ? null : 'off')),
        ),
      ),
      card(
        'Chats and storage',
        h(
          'p',
          { class: 'muted small' },
          native
            ? 'The app keeps qxp data on this computer until you remove it here.'
            : app.persisted
              ? 'This browser keeps qxp data until you remove qxp.'
              : 'This browser may delete qxp data when space runs low. Add qxp to your home screen to keep it, and keep another device signed in.',
        ),
        labeled('Delete messages older than', [
          keep,
          h('p', { class: 'muted small' }, 'On this device only, with their files. Your other devices and your contacts keep theirs.'),
        ]),
        h(
          'div',
          { class: 'group' },
          // The desktop app backs up instead: everything, files too, and
          // it saves big downloads to disk (crates/qxp-app).
          !native && actionRow(app, 'Export all chats', () => exportHistory(app, allIds(app))),
          native && actionRow(app, 'Back up all messages and files', backup),
          native && actionRow(app, 'Restore a backup', () => restoreInput.click()),
          // GIFs come back from GIPHY when shown: nothing is lost.
          actionRow(app, 'Clear GIF cache', async () => (await app.engine.clearGifs(), app.toast('GIF cache cleared.')), {
            confirm: 'Clear the GIFs kept on this device? They are fetched from GIPHY again when shown.',
          }),
        ),
        native && backupStatus,
        native && h('p', { class: 'muted small' }, 'A backup is a plain .tar file with all your messages and files: anyone who has it can read them.'),
        restoreInput,
      ),
      card(
        'Devices',
        h('p', { class: 'muted small' }, 'Your devices with this profile. A new device gets the last 7 days of messages; to get older ones with their files, sync from another device. It asks you there first.'),
        devices,
      ),
      card(
        'Transcription',
        h(
          'p',
          { class: 'muted small' },
          'Transcribes voice messages with your own speech to text server, OpenAI-compatible. Voice messages are sent to it. It needs HTTPS and must allow this site (CORS); plain HTTP works only for localhost on a computer. On this device only.',
        ),
        field('Server address', sttUrl),
        field('API key', sttKey),
        labeled('Speech to text model', h('div', { class: 'row' }, h('div', { class: 'grow' }, sttModel), actionButton(app, 'Load models', async () => {
          saveStt();
          const ids = await listModels({ url: sttUrl.value.trim(), key: sttKey.value.trim() });
          if (!sttModel.value) {
            const guess = ids.find((id) => /whisper|stt|transcri|speech/i.test(id));
            if (guess) setSttConfig({ ...sttSaved(), model: guess });
          }
          models(ids);
          app.toast(ids.length ? `${ids.length} models found.` : 'The server lists no models.');
        }))),
      ),
      card(
        'Account',
        labeled('Recovery phrase', [h('p', { class: 'muted small' }, 'It restores your profile on a new device. Anyone who has it can read your messages.'), phrase]),
        labeled(
          'Profile key',
          h('div', { class: 'row' }, h('code', { class: 'grow key' }, st.profile), h('button', { class: 'text-button', onclick: () => copy(app, st.profile) }, 'Copy')),
        ),
        labeled('Relay', relay),
        labeled(
          'Delete my account if away for',
          [
            away,
            h(
              'p',
              { class: 'muted small' },
              'If you open qxp on none of your devices for this long, your relay deletes your account: its messages and files, and your contacts can no longer reach you. Your contacts see a deleted account.',
            ),
            lastActive,
          ],
        ),
      ),
      card(
        'This device',
        h('button', { class: 'button', onclick: async () => copy(app, await debugLogs(app)) }, 'Copy logs'),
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
          'Download metrics',
        ),
        h('p', { class: 'muted small' }, `Removes your profile, contacts, and chats from this ${here}. Your other devices keep them. To use the profile here again, you need your recovery phrase.`),
        actionButton(
          app,
          'Remove from this device',
          async () => {
            await app.engine.remove();
            location.replace(location.pathname);
          },
          { class: 'button danger', confirm: `Remove your profile from this ${here}? Without your recovery phrase it is gone for good.` },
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
      switchRow('Notify me of new messages', on, async (want) => {
        await setNotifications(app, want);
        notifications();
      }),
      !native && !pushable() && h('p', { class: 'muted small' }, 'This browser cannot notify you while qxp is closed. On iPhone, add qxp to your home screen first.'),
      on &&
        switchRow('Show message text', localStorage.getItem(NOTIFY_TEXT) !== '0', async (want) => {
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
      TEXT_SIZES.map(([label, factor]) =>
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
          label,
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
      KEEPS.map(([label, ms]) =>
        h(
          'button',
          {
            class: ms === now ? 'button small primary' : 'button small',
            'aria-pressed': String(ms === now),
            onclick: async () => {
              const n = ms ? (await app.model.older(ms)).reduce((sum, [, l]) => sum + l.length, 0) : 0;
              if (n && !(await ask(`Delete ${n.toLocaleString()} ${n === 1 ? 'message' : 'messages'} older than ${label} on this device now? Export first to keep a copy.`, 'Delete', true))) return;
              if (ms) localStorage.setItem(KEEP, String(ms));
              else localStorage.removeItem(KEEP);
              drawKeep();
              await app.model.prune();
              if (n) app.toast(`Deleted ${n.toLocaleString()} ${n === 1 ? 'message' : 'messages'} from this device.`);
            },
          },
          label,
        ),
      ),
    );
  }
  drawKeep();
  // Written by scripts/deploy-relay.sh; absent in development.
  fetchVersion().then((v) => (version.textContent = `Version ${v ?? 'development'}`));

  const hidden = () => fill(phrase, h('button', { class: 'button', onclick: show }, 'Show'));
  async function show() {
    if (!(await ask('Show your recovery phrase? Make sure nobody can see your screen.', 'Show'))) return;
    const words = app.engine.recoveryPhrase();
    fill(
      phrase,
      h('ol', { class: 'phrase' }, words.split(' ').map((w) => h('li', null, w))),
      h('button', { class: 'button', onclick: () => copy(app, words) }, 'Copy'),
      h('button', { class: 'button', onclick: hidden }, 'Hide'),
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
          const b = actionButton(app, label, () => app.engine.setExpiry(ms), { class: 'button small' });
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
    lastActive.textContent = r?.active_at ? `Last active: ${new Date(r.active_at).toLocaleDateString(undefined, { dateStyle: 'medium' })}` : '';
  }
  app.engine.fetchExpiry().catch(() => {});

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
          const input = h('input', { type: 'text', value: d.name ?? '', maxlength: 64, 'aria-label': 'Device name' });
          setTimeout(() => input.focus());
          return h(
            'div',
            { class: 'row' },
            h('div', { class: 'grow' }, input),
            h('button', { class: 'text-button', onclick: () => ((renaming = null), drawDevices()) }, 'Cancel'),
            actionButton(app, 'Save', async () => {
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
            h('div', null, d.name || 'Unnamed device'),
            h('div', { class: 'muted small' }, here ? 'This device' : d.seen_at ? `Last active ${when(d.seen_at)}` : ''),
          ),
          h('button', { class: 'text-button', onclick: () => ((renaming = d.id), drawDevices()) }, 'Rename'),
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
            actionButton(app, 'Remove', () => app.engine.removeDevice(d.id), {
              class: 'text-button danger',
              confirm: `Remove “${d.name || 'this device'}” from the list? Do this for a device you lost or reset; one that still runs comes back.`,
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
        'Sync messages',
        async () => {
          await app.model.askHistory(d.id);
          app.toast(`Asked “${d.name || 'the device'}”. Confirm there; progress shows in the chat list.`);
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
          b.title = name[0].toUpperCase() + name.slice(1);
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
        h('button', { class: 'text-button', onclick: () => picker.click() }, s.avatar ? 'Change photo' : 'Add photo'),
        s.avatar &&
          actionButton(app, 'Remove', () => app.engine.setProfile(s.name, s.bio, null), {
            class: 'text-button danger',
          }),
      );
    }
    const relayKey = JSON.stringify([s.relay?.origin, s.relay?.mailbox, s.relay?.ready, s.queued, app.engine.down]);
    if (relayKey !== lastRelay) {
      lastRelay = relayKey;
      fill(
        relay,
        h('div', { class: 'grow' }, h('code', { class: 'key' }, s.relay?.origin ?? 'none'), s.relay && h('div', { class: 'muted small' }, h('code', null, `Mailbox ${s.relay.mailbox}`))),
        h('span', { class: 'muted small' }, !s.relay?.ready ? 'Setting up…' : app.engine.down ? 'Not connected' : s.queued ? `${s.queued} waiting` : 'Connected'),
      );
    }
  }
  update();
  return { el, update };
}
