// The web client in headless Chromium against a real relay: Alice, her
// second device, and Bob go through sign-up, an invitation, direct messages
// with a reply, a draft, a group, search, recovery, a block, a reload, and an
// offline start from the service worker.
// Skipped when no Chromium is found (see cdp.mjs). QXP_SHOTS=<dir> saves
// screenshots.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { findChrome, launch, serveWeb, startRelay, sleep } from './cdp.mjs';
import { inviteLink } from '../src/qr.js';
import { Client, initSync } from '../pkg/qxp_wasm.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });
const chrome = findChrome();

/** Waits until `p`'s outbox is empty: what it sent reached the relay. */
async function sent(p) {
  const state = `new Promise((ok) => { const r = indexedDB.open('qxp'); r.onsuccess = () => {
    const g = r.result.transaction('core').objectStore('core').get('state');
    g.onsuccess = () => (r.result.close(), ok(Array.from(g.result))); }; })`;
  const end = Date.now() + 15000;
  while (Date.now() < end) {
    const json = Client.load(new Uint8Array(await p.eval(state))).state();
    if (JSON.parse(json).queued === 0) return;
    await sleep(50);
  }
  throw new Error(`${p.name}: the outbox never emptied`);
}

/** Pairs of visible neighbors in a .flow container closer than 8px, as text. */
const CRAMPED = `[...document.querySelectorAll('.flow')].flatMap((f) => {
  const kids = [...f.children].filter((e) => e.getBoundingClientRect().height > 0);
  return kids.slice(1).flatMap((e, i) => {
    const gap = e.getBoundingClientRect().top - kids[i].getBoundingClientRect().bottom;
    return gap < 7.5 ? [kids[i].tagName + '.' + kids[i].className + ' / ' + e.tagName + '.' + e.className + ' ' + gap] : [];
  });
})`;

/**
 * Buttons whose label overflows them, and rows of buttons of uneven height,
 * as text.
 */
// The label is measured, not scrollHeight: that counts the button's clear
// tap layer (style.css) too.
const UNEVEN = `[...document.querySelectorAll('.button')].filter((b) => {
    if (!b.offsetHeight) return false;
    const label = document.createRange();
    label.selectNodeContents(b);
    const cs = getComputedStyle(b);
    return label.getBoundingClientRect().height + parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom) > b.clientHeight + 1;
  }).map((b) => 'overflows: ' + b.textContent)
  .concat([...document.querySelectorAll('.row')].filter((r) => r.children.length > 1 && [...r.children].every((c) => c.matches('.button')))
    .filter((r) => new Set([...r.children].map((c) => c.offsetHeight)).size > 1).map((r) => 'uneven: ' + r.textContent))`;

/**
 * Hands a generated 300×300 picture to the first file input on the screen.
 * @param {{ eval: (expr: string) => Promise<unknown> }} p
 */
const pickPhoto = (p) =>
  p.eval(`(async () => {
    const c = new OffscreenCanvas(300, 300);
    const g = c.getContext('2d');
    g.fillStyle = '#3a6'; g.fillRect(0, 0, 300, 300);
    const dt = new DataTransfer();
    dt.items.add(new File([await c.convertToBlob({ type: 'image/png' })], 'club.png', { type: 'image/png' }));
    const input = document.querySelector('.profile input[type=file]');
    input.files = dt.files;
    input.dispatchEvent(new Event('change'));
  })()`);

/** Fails if any .flow on the page has cramped neighbors, or its buttons are uneven. */
async function spaced(p) {
  const bad = await p.eval(CRAMPED);
  if (bad.length) throw new Error(`${p.name} ${await p.eval('location.hash')}: cramped ${JSON.stringify(bad)}`);
  const uneven = await p.eval(UNEVEN);
  if (uneven.length) throw new Error(`${p.name} ${await p.eval('location.hash')}: ${JSON.stringify(uneven)}`);
}

test('web client in a browser', { skip: !chrome && 'no Chromium found; set QXP_CHROME' }, async () => {
  // One origin for the app and the relay, as deployed.
  const relay = await startRelay();
  const web = await serveWeb(relay);
  relay.origin = web.origin;
  const browser = await launch(chrome);
  const pages = [];

  async function signup(p, name, record = relay.record(web.origin)) {
    await p.click('button', 'Create a profile');
    await p.until(`document.querySelectorAll('.phrase li').length === 12`);
    const phrase = await p.eval(`[...document.querySelectorAll('.phrase li')].map(l => l.textContent).join(' ')`);
    await p.shot(`01-phrase-${p.name}`);
    await spaced(p);
    // The phrase can be copied, words separated by spaces.
    await p.eval(`navigator.clipboard.writeText = (t) => ((window.copied = t), Promise.resolve())`);
    await p.click('button', 'Copy the 12 words');
    await p.until(`window.copied !== undefined && [...document.querySelectorAll('button')].some((b) => b.textContent === 'Copied')`);
    assert.equal(await p.eval(`window.copied`), phrase);
    await p.eval(`document.getElementById('wrote').click()`);
    await p.click('button', 'Continue');
    await spaced(p);
    await p.type('textarea', record);
    await p.type('input[type=text]', name);
    await p.click('button', 'Join');
    await p.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`);
    return phrase;
  }

  try {
    const alice = await browser.page('alice', web.url);
    const bob = await browser.page('bob', web.url);
    pages.push(alice, bob);
    await alice.until(`document.body.innerText.includes('Create a profile')`);
    // The one way off the welcome screen: the project page, at its own domain.
    assert.equal(await alice.eval(`document.querySelector('main.onboarding a.about')?.href`), 'https://about.qxp.chat/');
    await alice.shot('00-welcome');
    // An injected script's error in the page, and a cross-origin script's
    // ("Script error."): neither is the app's, so neither shows a toast.
    await alice.eval(`window.dispatchEvent(new ErrorEvent('error', { message: 'Script error.' }))`);
    await alice.eval(`window.dispatchEvent(new ErrorEvent('error', { message: "Can't find variable: __9CrWeb", filename: location.origin + '/' }))`);
    await sleep(100);
    assert.equal(await alice.eval(`document.querySelectorAll('.error-toast').length`), 0);
    await alice.eval(`window.dispatchEvent(new ErrorEvent('error', { message: 'boom', filename: location.origin + '/src/main.js' }))`);
    await alice.until(`document.querySelectorAll('.error-toast').length === 1`);
    await alice.eval(`document.querySelector('.error-toast').remove()`);
    const phraseA = await signup(alice, 'Alice');
    await signup(bob, 'Bob');
    await alice.shot('02-empty-chats');
    assert.equal(await alice.eval(`document.querySelector('.notice')?.getAttribute('role')`), 'status');

    // Invitation, from the empty chat list's button.
    await alice.click('.empty a', 'Invite someone');
    await alice.until(`location.hash === '#/invite'`);
    await alice.until(`document.querySelector('textarea.key')?.value.length > 40`);
    const invite = await alice.eval(`document.querySelector('textarea.key').value`);
    // The QR of the link a phone scans: the app on this relay, invitation in
    // the hash (main.js `#/join/…`).
    assert.ok(await alice.eval(`(document.querySelector('.qr-box svg.qr path')?.getAttribute('d') ?? '').length > 200`));
    await alice.shot('03-invite');
    await spaced(alice);
    await bob.go('#/add');
    await spaced(bob);
    await bob.shot('03b-add');
    await bob.type('textarea', `here is my invite: ${invite} see you`);
    await bob.click('button', 'Add');
    await bob.until(`location.hash === '#/contacts'`);
    await bob.until(`document.body.innerText.includes('Alice') && !document.body.innerText.includes('Waiting')`, 15000);
    // Contacts is an icon in the chat list's header, not under +.
    await alice.go('#/');
    await alice.click('.bar .actions a[href="#/contacts"]');
    await alice.until(`location.hash === '#/contacts'`);
    await alice.until(`document.body.innerText.includes('Bob')`, 15000);
    await alice.shot('04-contacts');

    // A new person joins with nothing but an invitation: it creates Carol's
    // mailbox on Alice's relay and connects the two.
    await alice.go('#/invite');
    await alice.until(`document.querySelector('textarea.key')?.value.length > 40`);
    const invite2 = await alice.eval(`document.querySelector('textarea.key').value`);
    const carol = await browser.page('carol', web.url);
    pages.push(carol);
    await signup(carol, 'Carol', invite2);
    await carol.until(`document.querySelector('a.row .name')?.textContent === 'Alice'`, 15000);
    await alice.go('#/');
    await alice.until(`[...document.querySelectorAll('a.row .name')].some((e) => e.textContent === 'Carol')`, 15000);
    await carol.shot('04b-joined-by-invitation');
    // The same invitation does not let anyone else join. Dave opens the
    // link the invitation's QR carries, as a phone scanning it would: the
    // app comes up with the invitation filled in, and the hash left clean
    // for the app's own routes.
    const dave = await browser.page('dave', inviteLink(web.url, invite2));
    pages.push(dave);
    await dave.click('button', 'Create a profile');
    await dave.until(`document.querySelectorAll('.phrase li').length === 12`);
    await dave.eval(`document.getElementById('wrote').click()`);
    await dave.click('button', 'Continue');
    await dave.until(`document.querySelector('textarea')?.value.length > 40 && location.hash === '#/'`);
    await dave.shot('04c-join-by-link');
    await dave.click('button', 'Join');
    await dave.until(`document.body.innerText.includes('used already')`, 15000);
    assert.equal(await dave.eval(`document.querySelector('.error')?.getAttribute('role')`), 'alert');

    // Scanning that link while qxp is open: Add contact, filled in, and the
    // link not left in the address bar.
    await bob.go('#/invite');
    await bob.until(`document.querySelector('textarea.key')?.value.length > 40`);
    const invite3 = await bob.eval(`document.querySelector('textarea.key').value`);
    await bob.go('#/');
    await alice.go(`#/join/${invite3}`);
    await alice.until(`location.hash === '#/add' && document.querySelector('textarea')?.value === ${JSON.stringify(invite3)}`);
    await alice.shot('04d-add-from-link');
    await alice.go('#/');
    await alice.until(`location.hash === '#/'`);

    // Messages both ways with the person who joined by invitation.
    await alice.click('a.row .name', 'Carol');
    await alice.until(`document.querySelector('.composer:not([hidden]) textarea')`);
    assert.deepEqual(await alice.eval(`(() => { const l = document.querySelector('.messages'); return [l?.getAttribute('role'), l?.getAttribute('aria-live')]; })()`), ['log', 'polite']);
    await alice.type('.composer textarea', 'Hi Carol');
    await alice.click('button.send');
    await carol.go('#/');
    await carol.until(`document.querySelector('.badge')?.textContent === '1'`, 15000);
    await carol.click('a.row .name', 'Alice');
    await carol.until(`document.querySelector('.composer:not([hidden]) textarea')`);
    await carol.type('.composer textarea', 'Hi Alice');
    await carol.click('button.send');
    await alice.until(`[...document.querySelectorAll('.msg.theirs')].some((m) => m.textContent.includes('Hi Alice'))`, 15000);

    // Only emojis: big, smaller with each one, normal from four or with text.
    for (const [i, t] of ['👍🏽', '🇨🇭 ❤️', '👨‍👩‍👧😀🎉', '😀😀😀😀', 'ok 👍'].entries()) {
      await alice.type('.composer textarea', t);
      await alice.click('button.send');
      await alice.until(`document.querySelectorAll('.msg.mine').length === ${i + 2}`);
    }
    // Markdown in message text: the formatting renders, the text stays text.
    await alice.type('.composer textarea', '**bold** and `code`');
    await alice.click('button.send');
    await alice.until(`document.querySelectorAll('.msg.mine').length === 7`);
    assert.deepEqual(
      await alice.eval(`(() => { const t = [...document.querySelectorAll('.msg.mine .text')].at(-1); return [t.className, t.querySelector('strong')?.textContent, t.querySelector('code')?.textContent]; })()`),
      ['text md', 'bold', 'code'],
    );
    // Opening a chat taller than the screen shows its latest messages.
    await alice.resize(390, 420);
    await alice.go('#/');
    await alice.click('a.row .name', 'Carol');
    await alice.until(`document.querySelector('.main .chat')?.scrollHeight > document.querySelector('.main .chat').clientHeight`);
    await sleep(300);
    assert.ok(
      await alice.eval(`(() => { const s = document.querySelector('.main .chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`),
      'chat opens scrolled to the bottom',
    );
    await alice.resize(390, 844);
    // Recent messages show relative times.
    assert.equal(await alice.eval(`document.querySelector('.msg.mine .meta [data-at]').textContent`), 'now');
    assert.deepEqual(
      await alice.eval(`[...document.querySelectorAll('.msg.mine')].slice(1).map((m) => m.querySelector('.text').className + (m.querySelector('.bare') ? ' bare' : ''))`),
      ['text emoji e1 bare', 'text emoji e2 bare', 'text emoji e3 bare', 'text md', 'text md', 'text md'],
    );
    await alice.shot('06b-emoji');
    // Own bubble color (§5.2 `colors`): picked on the contact's profile,
    // colors the user's own bubbles there, and clears to the default.
    const carolChat = await alice.eval(`location.hash`);
    const carolInfo = carolChat.replace('#/chat/', '#/info/');
    await alice.go(carolInfo);
    await alice.eval(`document.querySelector('.swatch[aria-label=Purple]').focus()`);
    await alice.click('.swatch[aria-label=Purple]');
    await alice.until(`document.querySelector('.swatch[aria-label=Purple].on')`);
    assert.ok(await alice.eval(`document.activeElement?.getAttribute('aria-label') === 'Purple'`), 'color swatch was replaced under focus');
    await alice.go(carolChat);
    await alice.until(
      `getComputedStyle(document.querySelector('.msg.mine.colored .bubble') ?? document.body).backgroundColor === 'rgb(124, 58, 237)' && !document.querySelector('.msg.theirs.colored')`,
    );
    // The chat's color is the screen's accent: its send button too.
    assert.equal(await alice.eval(`getComputedStyle(document.querySelector('button.send')).backgroundColor`), 'rgb(124, 58, 237)');
    await alice.go(carolInfo);
    await alice.click('.swatch[aria-label=Default]');
    await alice.until(`document.querySelector('.swatch[aria-label=Default].on')`);
    // A switch keeps its node and focus while the chat changes.
    await alice.eval(`document.querySelector('.main input.switch').focus()`);
    await alice.eval(`document.querySelector('.main input.switch').click()`);
    await sleep(300);
    assert.ok(await alice.eval(`document.activeElement?.matches('.main input.switch') && document.activeElement.checked`), 'contact info switch lost focus on update');
    await alice.eval(`document.activeElement.click()`);
    await sleep(300);
    await alice.go(carolChat);
    await alice.until(`!document.querySelector('.colored')`);
    // Gone with the color: back to the app's accent.
    assert.equal(await alice.eval(`getComputedStyle(document.querySelector('button.send')).backgroundColor`), 'rgb(11, 132, 102)');
    await alice.go('#/');

    // Contact cards and requests (§3.4): Alice shares Bob with Carol, who
    // asks Bob to add her; he accepts from his chat list.
    await alice.click('a.row .name', 'Bob');
    const bobInfo = (await alice.eval(`location.hash`)).replace('#/chat/', '#/info/');
    await alice.go(bobInfo);
    await alice.click('button.row.action', 'Share contact');
    await alice.click('.sheet button', 'Carol');
    await alice.until(`document.body.innerText.includes('Shared Bob with Carol')`, 15000);
    await carol.until(`document.querySelector('.msg.theirs .contact-card')?.innerText.includes('Bob')`, 15000);
    await sleep(300);
    await carol.shot('06c-contact-card');
    await carol.click('.msg.theirs .contact-card button', 'Add contact');
    await carol.until(`document.querySelector('.msg.theirs .contact-card')?.innerText.includes('Waiting for them to accept')`, 15000);
    await bob.go('#/');
    await bob.until(`document.querySelector('.row.invitation')?.innerText.includes('Carol')`, 15000);
    await bob.shot('06d-contact-request');
    await bob.click('.row.invitation button', 'Accept');
    await bob.until(`!document.querySelector('.row.invitation') && [...document.querySelectorAll('a.row .name')].some((e) => e.textContent === 'Carol')`, 15000);
    await carol.until(`document.querySelector('.msg.theirs .contact-card a')?.textContent === 'Message'`, 15000);
    await alice.go('#/');

    // Notifications: on in Settings; a message while qxp is in the
    // background shows one. A fake Notification records them.
    await alice.eval(`(() => {
      window.shown = [];
      window.Notification = class { constructor(title, o) { shown.push({ title, body: o.body }); } close() {} };
      Notification.permission = 'default';
      Notification.requestPermission = async () => (Notification.permission = 'granted');
    })()`);
    await alice.go('#/settings');
    // The relay deletes an account unused for 6 months, unless she picks
    // another period (§2.5).
    const away = (label) => `document.querySelector('[aria-label="Delete my account if away for"] [aria-pressed=true]')?.textContent === '${label}'`;
    await alice.until(away('6 months'), 15000);
    assert.ok(await alice.eval(`document.body.innerText.includes('Last active:')`));
    await alice.click('[aria-label="Delete my account if away for"] button', '3 months');
    await alice.until(away('3 months'), 15000);
    // Subscribing is stubbed: headless Chrome has no push service.
    await alice.eval(`PushManager.prototype.getSubscription = async () => null;
      PushManager.prototype.subscribe = async (o) => ({ endpoint: 'https://fcm.googleapis.com/fcm/send/alice', options: o, unsubscribe: async () => true })`);
    // The chat list offers notifications until turned on or put off.
    await alice.go('#/');
    await alice.until(`document.querySelector('.notice')?.textContent.includes('Get notified of new messages')`);
    await alice.click('.notice button', 'Turn on');
    await alice.until(`localStorage.getItem('qxp.notify') === '1' && localStorage.getItem('qxp.push') === '1'`, 15000);
    await alice.until(`!document.querySelector('.notice')?.textContent.includes('Get notified')`);
    await alice.go('#/settings');
    await alice.until(`[...document.querySelectorAll('label.row')].some((l) => l.textContent.includes('Notify me') && l.querySelector('input').checked)`);
    await alice.eval(`Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' })`);
    await carol.type('.composer textarea', 'Are you there?');
    await carol.click('button.send');
    await alice.until(`shown.some((n) => n.title === 'Carol' && n.body === 'Are you there?')`, 15000);
    await alice.until(`document.title === '(1) qxp'`);
    await alice.eval(`delete document.visibilityState`);
    await alice.go('#/');

    // Carol removes her profile from this browser and is back at the start.
    await carol.go('#/settings');
    // Copying the logs first must not keep the database open and block removal.
    await carol.eval(`navigator.clipboard.writeText = () => Promise.resolve()`);
    await carol.click('button', 'Copy logs');
    await carol.until(`document.body.innerText.includes('Copied.')`);
    await carol.click('button', 'Remove from this device');
    await carol.click('.sheet-backdrop.center button', 'Remove from this device');
    await carol.until(`document.body.innerText.includes('Create a profile')`, 15000);
    // The app opened a fresh, empty database for the welcome screen.
    assert.equal(await carol.eval(`new Promise((r) => { const q = indexedDB.open('qxp'); q.onsuccess = () => { const g = q.result.transaction('core').objectStore('core').count(); g.onsuccess = () => r(g.result); }; })`), 0);

    // Direct messages.
    await alice.click('a.row .name', 'Bob');
    await alice.until(`document.querySelector('.composer:not([hidden]) textarea')`);
    const composerHeight = `document.querySelector('.composer textarea').offsetHeight`;
    const oneLine = await alice.eval(composerHeight);
    await alice.type('.composer textarea', 'Hi Bob! 👋\nSecond line <b>not bold</b>, and it goes on long enough to be wider than any phone screen');
    // The composer grows with its text, up to a cap, and shrinks back once sent.
    assert.ok((await alice.eval(composerHeight)) > oneLine);
    await alice.type('.composer textarea', 'x\n'.repeat(20));
    assert.equal(await alice.eval(composerHeight), 160);
    await alice.type('.composer textarea', 'Hi Bob! 👋\nSecond line <b>not bold</b>, and it goes on long enough to be wider than any phone screen (https://example.org/a_(b)).');
    await alice.click('button.send');
    await alice.until(`document.querySelectorAll('.msg.mine').length === 1`);
    assert.equal(await alice.eval(composerHeight), oneLine);
    await bob.go('#/');
    await bob.until(`document.querySelector('.badge')?.textContent === '1'`, 15000);
    // New messages: the badge pulsates, slowly, and the other chats dim,
    // everything in them; with "reduce motion", the badge is still and the
    // dimming stays. The same on a phone's grid.
    const pulse = `(() => {
      const rows = [...document.querySelectorAll('.list > .row')];
      const cs = getComputedStyle(rows.map((r) => r.querySelector('.badge')).find(Boolean));
      return [cs.animationName, cs.animationDuration, rows.filter((r) => !r.querySelector('.badge')).map((r) => getComputedStyle(r).opacity)];
    })()`;
    assert.deepEqual(await bob.eval(pulse), ['pending', '2.6s', ['0.45']]);
    await bob.reduceMotion(true);
    assert.deepEqual(await bob.eval(pulse), ['none', '0s', ['0.45']]);
    await bob.reduceMotion(false);
    const tilePulse = `(() => {
      const tiles = [...document.querySelectorAll('.chat-grid .chat-tile')];
      const cs = getComputedStyle(tiles.map((t) => t.querySelector('.tile-badge')).find(Boolean));
      return [cs.animationName, cs.animationDuration, tiles.filter((t) => !t.querySelector('.tile-badge')).map((t) => getComputedStyle(t).opacity)];
    })()`;
    await bob.touchScreen(true);
    await bob.until(`document.querySelector('.chat-grid .tile-badge')`);
    assert.deepEqual(await bob.eval(tilePulse), ['pending', '2.6s', ['0.45']]);
    await bob.reduceMotion(true);
    assert.deepEqual(await bob.eval(tilePulse), ['none', '0s', ['0.45']]);
    await bob.reduceMotion(false);
    await bob.touchScreen(false);
    await bob.until(`document.querySelector('.list > .row .badge')`);
    // A red dot on the tab icon while there are unread messages.
    await bob.until(`document.querySelector('link[rel=icon]').href.startsWith('data:image/png')`);
    await bob.shot('05-unread');
    // The back link steps back in history, as a swipe does: no entry added,
    // so going back again never returns to the chat.
    const [entries, depth] = await bob.eval(`[history.length, history.state.depth]`);
    await bob.click('a.row .name', 'Alice');
    await bob.until(`document.querySelector('.main .composer')`);
    await bob.eval(`document.querySelector('.main .bar a[aria-label=Back]').click()`);
    await bob.until(`location.hash === '#/' && history.state?.depth === ${depth}`);
    assert.equal(await bob.eval(`history.length`), entries + 1);
    await bob.click('a.row .name', 'Alice');
    await bob.until(`document.querySelectorAll('.msg.theirs').length === 1`);
    await bob.until(`document.querySelector('link[rel=icon]').getAttribute('href') === 'icon.svg'`);
    if (await bob.eval(`!!document.querySelector('.msg b')`)) throw new Error('HTML was rendered');
    // Links open, without the punctuation after them.
    assert.equal(await bob.eval(`document.querySelector('.msg .text a')?.getAttribute('href')`), 'https://example.org/a_(b)');
    await bob.menu('.bubble', 'Hi Bob');
    await bob.click('.sheet button', 'Reply');
    await bob.type('.composer textarea', 'Hey Alice');
    // Alice sees Bob typing: a bubble of pulsing dots under the last
    // message, the feed kept at the bottom; the header stays as it was.
    await alice.until(`!document.querySelector('.typing-msg').hidden`, 15000);
    assert.equal(await alice.eval(`document.querySelector('.typing-msg .bubble').getAttribute('aria-label')`), 'typing…');
    assert.notEqual(await alice.eval(`document.querySelector('.bar .who .status')?.textContent`), 'typing…');
    await alice.until(`(() => { const s = document.querySelector('.scroll.chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`, 2000);
    const dotMotion = `getComputedStyle(document.querySelector('.typing-msg .dots > span')).animationName`;
    assert.equal(await alice.eval(dotMotion), 'typing');
    await alice.shot('05b-typing-bubble');
    // With the system's "reduce motion", the dots only fade.
    await alice.reduceMotion(true);
    assert.equal(await alice.eval(dotMotion), 'typing-still');
    await alice.reduceMotion(false);
    const aliceChat = await alice.eval(`location.hash`);
    await alice.go('#/');
    await alice.until(`[...document.querySelectorAll('a.row')].some((r) => r.textContent.includes('Bob') && r.querySelector('.preview.typing')?.textContent === 'typing…')`);
    await alice.shot('05c-typing-list');
    await alice.go(aliceChat);
    await bob.click('button.send');
    // His message ends it.
    await alice.until(`document.querySelectorAll('.msg.theirs').length === 1 && document.querySelector('.typing-msg').hidden`, 15000);
    // Coming back to qxp, he shows as online; leaving it, last seen now (§5.4).
    const visible = (v) => `Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => '${v}' }); document.dispatchEvent(new Event('visibilitychange'))`;
    await bob.eval(visible('hidden'));
    await bob.eval(visible('visible'));
    await alice.until(`document.querySelector('.bar .who .status')?.textContent === 'online'`, 15000);
    await bob.eval(visible('hidden'));
    // "today", or "yesterday" if the clock passed midnight since.
    await alice.until(`/^last seen (today|yesterday) at /.test(document.querySelector('.bar .who .status')?.textContent ?? '')`, 15000);
    // Not sharing it, he stays last seen when back; turned on again, online.
    const bobChat = await bob.eval(`location.hash`);
    await bob.go('#/settings');
    await bob.click('label.row', "Share when I'm online");
    await bob.go(bobChat);
    await bob.eval(visible('visible'));
    await sleep(1500);
    assert.ok(await alice.eval(`document.querySelector('.bar .who .status')?.textContent.startsWith('last seen')`));
    await bob.go('#/settings');
    await bob.click('label.row', "Share when I'm online");
    await bob.go(bobChat);
    await bob.eval(visible('hidden'));
    await bob.eval(visible('visible'));
    await alice.until(`document.querySelector('.bar .who .status')?.textContent === 'online'`, 15000);
    // The + offers files and the location; a location asks before going,
    // and shows as a map that opens OpenStreetMap (§5.4).
    await alice.eval(`navigator.geolocation.getCurrentPosition = (ok) => ok({ coords: { latitude: 51.5074, longitude: -0.1278, accuracy: 12 } })`);
    await alice.click('button.attach');
    // With a mouse, it opens a popover.
    await alice.until(`document.querySelector('.sheet .send-panel')?.innerText.includes('Emojis')`);
    await alice.click('.sheet .send-panel button', 'Location');
    await alice.until(`document.querySelector('.sheet')?.innerText.includes('Send your location?')`);
    assert.ok(await alice.eval(`document.querySelector('.sheet .coords').textContent.startsWith('51.50740, -0.12780')`));
    await alice.click('.sheet button', 'Send');
    // On a phone it opens the map app, else openstreetmap.org.
    await bob.until(`document.querySelector('.msg.theirs a.map')?.href === (matchMedia('(pointer: coarse)').matches ? 'geo:51.50740,-0.12780?q=51.50740,-0.12780' : 'https://www.openstreetmap.org/?mlat=51.50740&mlon=-0.12780#map=17/51.50740/-0.12780')`, 15000);
    assert.ok(await bob.eval(`[...document.querySelectorAll('.msg.theirs a.map .tiles img')].every((i) => i.src.startsWith('https://tile.openstreetmap.org/16/'))`));
    await bob.shot('06b-location');
    // GIFs (§5.4), GIPHY stubbed in both pages: the picker searches it and
    // sends only the ID; the receiver fetches exactly the address the core
    // builds from it.
    const fakeGiphy = `(() => {
      const real = window.fetch;
      window.giphyAsked = [];
      window.fetch = (u, o) => {
        const s = String(u);
        if (s.startsWith('https://api.giphy.com/')) {
          window.giphyAsked.push(s);
          const hit = { id: 'qxpTestGif0', images: { fixed_height: { width: '356', height: '200' }, fixed_height_small: { width: '178', height: '100', webp: 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7' } } };
          return Promise.resolve(new Response(JSON.stringify({ data: [hit] })));
        }
        if (s.startsWith('https://media.giphy.com/')) {
          window.giphyAsked.push(s);
          if (s.endsWith('/100_s.gif')) return Promise.resolve(new Response(Uint8Array.from(atob('R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'), (c) => c.charCodeAt(0)), { headers: { 'content-type': 'image/gif' } }));
          return Promise.resolve(new Response(new Uint8Array(64), { headers: { 'content-type': 'video/mp4' } }));
        }
        return real(u, o);
      };
    })()`;
    await alice.eval(fakeGiphy);
    await bob.eval(fakeGiphy);
    await alice.click('button.attach');
    // The + sheet opens after the device's cached GIFs are read: wait for it.
    await alice.click('.sheet .send-panel button[aria-label="GIFs"]');
    await alice.until(`document.querySelector('.gif-grid button img')`);
    assert.ok(await alice.eval(`window.giphyAsked.some((u) => u.startsWith('https://api.giphy.com/v1/gifs/trending?'))`));
    assert.ok(await alice.eval(`document.querySelector('.sheet .giphy-mark')?.textContent === 'Powered by GIPHY'`));
    await alice.shot('06c-gif-picker');
    await alice.click('.gif-grid button');
    // On screen, it gets its cached file (GIFs off screen wait).
    await bob.until(`document.querySelector('.msg.theirs video.media.gif')?.getAttribute('src')?.startsWith('blob:')`, 15000);
    // No `loop` attribute: WebKitGTK loops a cached MP4 early; ended
    // restarts it instead.
    assert.equal(await bob.eval(`document.querySelector('.msg.theirs video.media.gif').loop`), false);
    assert.equal(await bob.eval(`(() => { const v = document.querySelector('.msg.theirs video.media.gif'); let played = false; const play = v.play; v.play = () => ((played = true), Promise.resolve()); v.dispatchEvent(new Event('ended')); v.play = play; return played && v.currentTime === 0; })()`), true);
    // In the chat list, the GIF is the latest message (§5.4).
    const bobAt = await bob.eval(`location.hash`);
    await bob.go('#/');
    await bob.until(`[...document.querySelectorAll('.list .row .preview')].some((p) => p.textContent === '🎞️ GIF')`);
    await bob.go(bobAt);
    assert.ok(await bob.eval(`window.giphyAsked.includes('https://media.giphy.com/media/qxpTestGif0/200.mp4')`));
    // With it, its still first frame, from its fixed address (§5.4).
    await bob.until(`window.giphyAsked.includes('https://media.giphy.com/media/qxpTestGif0/100_s.gif')`);
    // Hidden like a picture: its still behind frost, no video.
    const gifMenu = `document.querySelector('.msg.theirs video.media.gif').closest('.bubble').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`;
    await bob.until(`document.querySelector('.msg.theirs video.media.gif')`);
    await bob.eval(gifMenu);
    await bob.click('.sheet button', 'Hide GIF');
    await bob.until(`document.querySelector('.msg.theirs .media.veiled img')?.naturalWidth > 0 && !document.querySelector('.msg.theirs video.media.gif')`);
    assert.equal(await bob.eval(`document.querySelector('.msg.theirs .media.veiled').getAttribute('aria-label')`), 'Show hidden GIF');
    // A tap on it shows it again.
    await bob.click('.msg.theirs .media.veiled');
    await bob.until(`document.querySelector('.msg.theirs video.media.gif') && !document.querySelector('.msg.theirs .media.veiled')`);
    await alice.until(`document.querySelector('.msg.mine video.media.gif')`, 15000);
    // A redraw of the GIF's row (a reaction on it) keeps the element already
    // shown, and its cached src: it neither goes blank nor restarts.
    const gif = `document.querySelector('.msg.theirs video.media.gif')`;
    await bob.eval(`window.__gif = ${gif}`);
    await alice.eval(`document.querySelector('.msg.mine video.media.gif').closest('.bubble').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await alice.until(`document.querySelector('.sheet .react-pick button')`);
    await alice.eval(`document.querySelector('.sheet .react-pick button').click()`);
    await bob.until(`document.querySelector('.msg.theirs .reactions')`, 15000);
    assert.ok(
      await bob.eval(`(() => { const v = ${gif}; return v === window.__gif && !!v.getAttribute('src')?.startsWith('blob:'); })()`),
      'the GIF element and its cached src stay across a redraw',
    );
    // The + sheet now offers it as a still tile, after five emoji tiles.
    // On a touch screen, + opens a panel in the keyboard's place, its
    // button now a keyboard that closes it again.
    await alice.touchScreen(true);
    assert.ok(await alice.eval(`matchMedia('(pointer: coarse)').matches`));
    const videosAsked = `window.giphyAsked.filter((u) => u.endsWith('.mp4')).length`;
    const before = await alice.eval(videosAsked);
    await alice.click('button.attach');
    await alice.until(`!document.querySelector('.composer .send-panel').hidden && document.querySelector('.composer .send-panel .gif-tile img')`);
    // Its GIFs are pictures of their first frame, never videos, and
    // showing them fetches no video.
    assert.equal(await alice.eval(`document.querySelectorAll('.composer .send-panel video').length`), 0);
    await alice.until(`document.querySelector('.composer .send-panel .gif-tile img')?.naturalWidth > 0`);
    assert.equal(await alice.eval(videosAsked), before);
    // Five columns: Photos, Location, Emojis, GIFs, Contact; five emojis.
    assert.equal(await alice.eval(`document.querySelector('.composer .send-panel .send-row').children.length`), 5);
    assert.equal(await alice.eval(`document.querySelectorAll('.composer .send-panel .tile .emoji').length`), 5);
    assert.equal(await alice.eval(`document.querySelector('button.attach').getAttribute('aria-label')`), 'Keyboard');
    await alice.shot('06d-send-panel');
    // Carol's unread message, counted on the back arrow of Bob's chat.
    assert.equal(await alice.eval(`document.querySelector('.main .bar a[aria-label=Back] .badge:not([hidden])')?.textContent`), '1');
    await alice.click('button.attach');
    await alice.until(`document.querySelector('.composer .send-panel').hidden && document.querySelector('button.attach').getAttribute('aria-label') === 'Attach'`);
    // On a touch screen, the camera next to the mic sends a photo at once.
    await alice.type('.composer textarea', '');
    await alice.until(`!document.querySelector('button[aria-label="Take a photo"]').hidden`);
    await alice.shot('06e-camera');
    const mineImages = `document.querySelectorAll('.msg.mine img.media').length`;
    const imagesBefore = await alice.eval(mineImages);
    await alice.eval(`(async () => {
      const c = new OffscreenCanvas(40, 30);
      c.getContext('2d').fillRect(0, 0, 40, 30);
      const dt = new DataTransfer();
      dt.items.add(new File([await c.convertToBlob({ type: 'image/jpeg' })], 'shot.jpg', { type: 'image/jpeg' }));
      const input = document.querySelector('.composer input[capture]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await alice.until(`${mineImages} > ${imagesBefore}`, 15000);
    await alice.touchScreen(false);
    // On a desktop, a popover of a phone's width.
    await alice.resize(1280, 800);
    await alice.click('button.attach');
    await alice.until(`document.querySelector('.sheet .send-panel .gif-tile img')`);
    await alice.shot('06e-send-popover-desktop');
    // Opened again, the empty search shows the GIF just sent first, from
    // this device's recent ones (not synced), then trending ones not already shown.
    assert.ok(await alice.eval(`localStorage.getItem('qxp.recent-gifs')?.length > 0`));
    await alice.eval(`document.querySelector('.sheet .send-panel button[aria-label="GIFs"]').click()`);
    await alice.until(`document.querySelector('.gif-grid > button:first-child video')`);
    assert.equal(await alice.eval(`document.querySelector('.gif-grid > button:first-child video').loop`), false);
    await alice.until(`window.giphyAsked.filter((u) => u.startsWith('https://api.giphy.com/v1/gifs/trending?')).length === 2`);
    assert.equal(await alice.eval(`document.querySelectorAll('.gif-grid > button').length`), 1, 'the trending one is the recent one: shown once');
    await alice.eval(`document.querySelector('.sheet-backdrop').click()`);
    await alice.until(`!document.querySelector('.sheet')`);
    await alice.resize(390, 844);
    // An emoji tile sends that emoji as a message of its own.
    await alice.click('button.attach');
    await alice.until(`document.querySelector('.sheet .send-panel .tile .emoji')`);
    const tapped = await alice.eval(`(() => { const t = document.querySelector('.sheet .send-panel .tile .emoji'); const e = t.textContent; t.closest('button').click(); return e; })()`);
    await bob.until(`[...document.querySelectorAll('.msg.theirs .text.emoji')].some((t) => t.textContent === ${JSON.stringify(tapped)})`, 15000);
    // The Contact tile offers the user's own card and other contacts'.
    await alice.click('button.attach');
    await alice.click('.sheet .send-panel button', 'Contact');
    await alice.until(`document.querySelector('.sheet')?.innerText.includes('Share a contact')`);
    assert.deepEqual(await alice.eval(`[...document.querySelectorAll('.sheet button.row')].map((b) => b.innerText.split('\\n').pop())`), ['Alice (you)', 'Carol']);
    await alice.eval(`document.querySelector('.sheet-backdrop').click()`);
    await alice.until(`!document.querySelector('.sheet')`);
    // Its menu also opens it on openstreetmap.org.
    await bob.eval(`document.querySelector('.msg.theirs a.map').closest('.bubble').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.until(`document.querySelector('.sheet')?.innerText.includes('Open in OpenStreetMap')`);
    await bob.eval(`document.querySelector('.sheet-backdrop').click()`);
    await bob.until(`!document.querySelector('.sheet')`);
    await bob.until(`document.querySelectorAll('.msg.mine .quote').length === 1`);
    // A quote of a long message stays inside the screen, cut short.
    const quoted = await bob.eval(`[document.documentElement.clientWidth, ...[...document.querySelectorAll('.msg .bubble')].map((b) => { const r = b.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.right)]; })]`);
    assert.ok(quoted.slice(1).every(([l, r]) => l >= 0 && r <= quoted[0]), `bubbles span ${quoted.slice(1).join(' ')} in ${quoted[0]}`);
    // The quote wraps onto more than one line instead of being cut.
    assert.ok(await bob.eval(`document.querySelector('.msg.mine .quote .quoted').getBoundingClientRect().height > 30`));
    await alice.until(`document.querySelectorAll('.msg.theirs').length === 1`, 15000);
    // Bob opened the chat: Alice's message shows as read, and Info says by whom.
    await alice.until(`document.querySelector('.msg.mine .ticks.read')`, 15000);
    await alice.shot('06-chat-alice');
    // Native feel: only message text and fields can be selected.
    assert.deepEqual(
      await alice.eval(`['.main .bar', '.msg .meta', '.msg .text', '.composer textarea'].map((s) => getComputedStyle(document.querySelector(s)).userSelect)`),
      ['none', 'none', 'text', 'text'],
    );
    await bob.shot('07-chat-bob');
    await bob.setDark(true);
    await bob.shot('07b-chat-bob-dark');
    await bob.setDark(false);

    // Holding a message opens its menu, as on a phone; the tap that ends
    // the hold does not close it again.
    const held = await alice.center('.msg.theirs .bubble');
    await alice.touch('touchStart', [held]);
    // The hold opens the menu from its own timer: wait for it, so a busy
    // page cannot make the release beat the timer.
    await alice.until(`document.querySelector('.sheet .react-pick')`, 5000);
    await alice.touch('touchEnd', []);
    await sleep(200);
    assert.ok(await alice.eval(`!!document.querySelector('.sheet .react-pick')`), 'the release closed the menu');
    assert.ok(await alice.eval(`document.querySelector('.sheet').innerText.includes('Info')`));
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await alice.until(`!document.querySelector('.sheet')`);
    // A tap opens nothing, even after the hold delay passes: the press is
    // followed on the window, so a re-render cannot leave its timer running.
    const spot = await alice.center('.msg.theirs .bubble');
    await alice.touch('touchStart', [spot]);
    await alice.touch('touchEnd', []);
    await sleep(600);
    assert.ok(!(await alice.eval(`!!document.querySelector('.sheet')`)), 'a tap opens no menu');
    // A hold whose finger lifts off the row opens nothing either.
    await alice.touch('touchStart', [spot]);
    await sleep(100);
    await alice.touch('touchMove', [[spot[0], spot[1] + 200]]);
    await alice.touch('touchEnd', []);
    await sleep(600);
    assert.ok(!(await alice.eval(`!!document.querySelector('.sheet')`)), 'a hold released off the row opens nothing');
    // Info on her own message says when Bob got it and read it.
    // What was held flashes briefly: the class is read as it goes on, since
    // the flash ends on its own after 300 ms.
    assert.deepEqual(
      await alice.eval(`(() => {
        const b = [...document.querySelectorAll('.msg.mine .bubble')].find((e) => e.textContent.includes('Hi Bob'));
        b.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 2, pointerType: 'mouse' }));
        b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
        return [b.classList.contains('held'), getComputedStyle(b).animationName];
      })()`),
      [true, 'held'],
    );
    await alice.until(`!document.querySelector('.held')`, 5000);
    await alice.click('.sheet button', 'Info');
    await alice.until(`(() => { const t = document.querySelector('.sheet')?.innerText ?? ''; return t.includes('Delivered and read') && /✓✓ .*[0-9]/.test(t); })()`);
    await sleep(200);
    await alice.shot('07g-receipt-times');
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await alice.until(`!document.querySelector('.sheet')`);

    // The message menu. Alice reacts to Bob's reply; Bob sees it.
    await alice.menu('.msg.theirs .bubble', 'Hey Alice');
    await alice.until(`document.querySelector('.sheet .react-pick')`);
    await sleep(300);
    await alice.shot('07c-message-menu');
    await alice.setDark(true);
    await alice.shot('07c-message-menu-dark');
    await alice.setDark(false);
    await spaced(alice);
    // A change is stored with the state that read it (§4): a write of the
    // message on its own, which the page could die before, must not matter.
    await bob.eval(`(() => {
      const put = IDBObjectStore.prototype.put;
      IDBObjectStore.prototype.put = function (v, k) {
        if (v?.reactions && !this.transaction.objectStoreNames.contains('core')) return (this.transaction.abort(), {});
        return put.call(this, v, k);
      };
    })()`);
    // A new reaction grows in where it arrives; a reload shows it still.
    const flashed = `window.flashed = []; document.addEventListener('animationstart', (e) => e.animationName === 'pop' && window.flashed.push(e.target.dataset.emoji))`;
    await bob.eval(flashed);
    await alice.click('.react-pick button', '👍');
    await alice.until(`document.querySelector('.msg.theirs .reactions')?.textContent === '👍'`);
    await bob.until(`document.querySelector('.msg.mine .reactions')?.textContent === '👍'`, 15000);
    await bob.until(`window.flashed.includes('👍')`, 10000);
    // The reaction grows the last row: the feed stays at its bottom.
    await sleep(400);
    assert.ok(await bob.eval(`(() => { const s = document.querySelector('.scroll.chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`), 'a reaction pushed the feed up, its last row under the composer');
    await bob.shot('07a-reaction');
    // The emojis stay clear of the time, the bubble no taller than needed.
    const clear = `[...document.querySelectorAll('.msg:has(.reactions)')].every((m) => {
      const r = m.querySelector('.reactions').getBoundingClientRect();
      const t = m.querySelector('.meta .when').getBoundingClientRect();
      // The box is a little taller than the emoji drawn in it.
      return r.right <= t.left || r.top + 3 >= t.bottom;
    })`;
    assert.ok(await alice.eval(clear) && (await bob.eval(clear)), 'a reaction covers a time');
    // Room is made only when needed: the time row stays one line; a short
    // message's bubble widens instead; only with more emojis than a full
    // bubble fits does the time go up a line.
    const rows = `(() => { const m = document.querySelector('.msg.mine:has(.reactions) .meta'); return Math.round(m.getBoundingClientRect().height / parseFloat(getComputedStyle(m).lineHeight)); })()`;
    assert.equal(await bob.eval(rows), 1);
    await bob.eval(`(() => { const b = document.querySelector('.msg.mine:has(.reactions) .bubble'); for (const e of b.querySelectorAll(':scope > :not(.meta)')) e.remove(); b.prepend('Hi'); })()`);
    assert.equal(await bob.eval(rows), 1);
    assert.ok(await bob.eval(clear), 'a reaction covers the time of a short message');
    await bob.eval(`(() => { const m = document.querySelector('.msg.mine:has(.reactions)'); for (const sel of ['.reactions', '.meta .room']) { const r = m.querySelector(sel); const one = r.firstElementChild; for (let i = 0; i < 12; i++) r.append(one.cloneNode(true)); } })()`);
    assert.equal(await bob.eval(rows), 2);
    assert.ok(await bob.eval(clear), 'many reactions cover a time');
    await bob.shot('07a-reactions-many');
    // Tilted like a sticker, by the same angle on both devices.
    const tilted = `document.querySelector('.msg .reactions span').style.getPropertyValue('--tilt')`;
    const angle = await alice.eval(tilted);
    assert.match(angle, /^-?([4-9]|1[0-2])deg$/);
    assert.equal(await bob.eval(tilted.replace('.msg ', '.msg.mine ')), angle);
    await bob.reload();
    await bob.eval(flashed);
    await bob.until(`document.querySelector('.msg.mine .reactions')?.textContent === '👍'`, 15000);
    await sleep(500);
    assert.deepEqual(await bob.eval('window.flashed'), [], 'a reaction grew in on a reload');
    // Bob edits it; Alice sees the new text, marked edited.
    await bob.menu('.msg.mine .bubble', 'Hey Alice');
    await bob.click('.sheet button', 'Edit');
    await bob.until(`document.querySelector('.composer textarea').value === 'Hey Alice'`);
    await bob.type('.composer textarea', 'Hey Alice!');
    await bob.click('button.send');
    await alice.until(`[...document.querySelectorAll('.msg.theirs')].some((m) => m.textContent.includes('Hey Alice!') && m.textContent.includes('edited'))`, 15000);
    assert.equal(await bob.eval(`document.querySelector('.composer textarea').value`), '');
    // Up in the empty composer edits the latest own message; cancel restores.
    await bob.eval(`document.querySelector('.composer textarea').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true }))`);
    await bob.until(`document.querySelector('.composer textarea').value === 'Hey Alice!' && document.body.innerText.includes('Edit message')`);
    await bob.click('button[aria-label="Cancel edit"]');
    await bob.until(`document.querySelector('.composer textarea').value === '' && !document.body.innerText.includes('Edit message')`);

    // Files (§2.4): Bob picks a picture and a web page and drops another
    // picture; they wait in the tray while he captions them, and go with
    // Send. Alice sees the pictures inline and the page only as a file.
    await bob.eval(`(async () => {
      const c = document.createElement('canvas');
      c.width = 64; c.height = 48;
      const g = c.getContext('2d');
      g.fillStyle = 'red';
      g.fillRect(0, 0, 64, 48);
      const png = await new Promise((r) => c.toBlob(r, 'image/png'));
      const dt = new DataTransfer();
      dt.items.add(new File([png], 'red.png', { type: 'image/png' }));
      dt.items.add(new File(['<script>parent.pwned = 1</script>'], 'page.html', { type: 'text/html' }));
      c.width = 30; c.height = 60;
      c.getContext('2d').fillStyle = 'blue';
      c.getContext('2d').fillRect(0, 0, 30, 60);
      const drop = new DataTransfer();
      drop.items.add(new File([await new Promise((r) => c.toBlob(r, 'image/png'))], 'tall.png', { type: 'image/png' }));
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
      document.querySelector('.scroll.chat').dispatchEvent(new DragEvent('drop', { dataTransfer: drop, bubbles: true, cancelable: true }));
    })()`);
    await bob.until(`document.querySelectorAll('.tray-item').length === 3`, 15000);
    assert.equal(await bob.eval(`document.querySelectorAll('.msg.mine img.media').length`), 0);
    await bob.type('.composer textarea', 'red');
    await bob.shot('07c-tray');
    await bob.click('.composer .send');
    await bob.until(`!document.querySelector('.tray-item') && document.querySelector('.composer textarea').value === ''`);
    await bob.until(`document.querySelector('.msg.mine img.media')?.naturalWidth === 64`, 15000);
    // The caption goes on the last picture sent: the first would stand
    // between the pictures and the rest of the run.
    await alice.until(`[...document.querySelectorAll('.msg.theirs')].some((m) => m.querySelector('img.media')?.naturalWidth === 30 && m.textContent.includes('red'))`, 15000);
    await alice.until(`document.querySelector('.msg.theirs .file-row')?.textContent.includes('page.html')`, 15000);
    // The message's info says the file's size.
    await alice.menu('.msg.theirs .bubble', 'red');
    await alice.click('.sheet button', 'Info');
    await alice.until(`document.querySelector('.sheet')?.textContent.includes('Size')`);
    assert.match(await alice.eval(`[...document.querySelectorAll('.sheet .info-row')].find((r) => r.textContent.startsWith('Size')).querySelector('.value').textContent`), /^[0-9.]+ (KB|MB|GB)$/);
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await alice.until(`!document.querySelector('.sheet')`);
    assert.equal(await alice.eval(`document.querySelectorAll('.msg iframe, .msg object, .msg embed').length`), 0);
    // At least half the chat's width, keeping the shape; portrait cropped
    // to a square; without a caption the picture is the whole bubble.
    await alice.until(`document.querySelectorAll('.msg.theirs img.media').length === 2`, 15000);
    const [pane, wide, tall] = await alice.eval(`[document.querySelector('.messages'), ...document.querySelectorAll('.msg.theirs img.media')].map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height]; })`);
    assert.ok(wide[0] >= pane[0] / 2 && Math.abs(wide[1] - (wide[0] * 3) / 4) < 1, `wide ${wide} in ${pane}`);
    assert.ok(tall[0] >= pane[0] / 2 && Math.abs(tall[1] - tall[0]) < 1, `tall ${tall} in ${pane}`);
    // Unloaded (far from the screen, or not yet read), it keeps that shape:
    // nothing moves when it loads.
    const blank = await alice.eval(`(async () => {
      const i = document.querySelector('.msg.theirs img.media'), src = i.src;
      i.src = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';
      await i.decode();
      const r = i.getBoundingClientRect();
      i.src = src;
      await i.decode();
      return [r.width, r.height];
    })()`);
    assert.deepEqual(blank, wide);
    // Back in the chat, its pictures (and videos, GIFs) are read again:
    // each placeholder stays until its picture is ready, never a blank.
    const filesChat = await alice.eval('location.hash');
    await alice.eval(`window.blanks = 0; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1) for (const i of [n, ...n.querySelectorAll('img.media, video.media')]) if ((i.matches('img.media') && i.getAttribute('src')?.startsWith('data:image/gif')) || (i.matches('video.media') && !i.getAttribute('src'))) window.blanks++; }).observe(document.body, { childList: true, subtree: true })`);
    await alice.eval(`location.hash = '#/'`);
    await alice.until(`!document.querySelector('.msg')`);
    await alice.eval(`location.hash = ${JSON.stringify(filesChat)}`);
    await alice.until(`[...document.querySelectorAll('.msg.theirs img.media')].filter((i) => i.src.startsWith('blob:') && i.complete).length === 2`, 15000);
    assert.equal(await alice.eval('window.blanks'), 0);
    const fills = await alice.eval(`(() => { const b = document.querySelector('.msg.theirs .bubble.media-only'); const i = b.querySelector('img').getBoundingClientRect(); const r = b.getBoundingClientRect(); return [r.width - i.width, r.height - i.height].map(Math.round); })()`);
    assert.deepEqual(fills, [0, 0]);
    await alice.shot('07d-files');
    // Tapped, a picture opens full screen: two fingers zoom it, a tap
    // unzooms it, and a swipe down closes it.
    await alice.click('.msg.theirs img.media');
    await alice.until(`document.querySelector('.viewer img')`);
    const zoom = `new DOMMatrix(getComputedStyle(document.querySelector('.viewer img')).transform).a`;
    const [vx, vy] = await alice.center('.viewer');
    await alice.touch('touchStart', [[vx - 20, vy], [vx + 20, vy]]);
    for (const d of [40, 60, 80]) await alice.touch('touchMove', [[vx - d, vy], [vx + d, vy]]);
    await alice.touch('touchEnd', []);
    assert.ok((await alice.eval(zoom)) > 3, 'pinch zooms');
    await alice.touch('touchStart', [[vx, vy]]);
    await alice.touch('touchEnd', []);
    await alice.until(`${zoom} === 1`);
    await alice.touch('touchStart', [[vx, vy]]);
    for (const d of [50, 100, 200]) await alice.touch('touchMove', [[vx, vy + d]]);
    await alice.touch('touchEnd', []);
    await alice.until(`!document.querySelector('.viewer')`);
    // Pictures sent one after another with nothing else on them are one
    // gallery of tiles: three as one big and two small. A tap opens the
    // first in the viewer, a swipe goes to the next, the counter says
    // which; a hold on a tile is that picture's own message.
    await bob.type('.composer textarea', 'three');
    await bob.click('.composer .send');
    await alice.until(`[...document.querySelectorAll('.msg.theirs')].some((m) => m.textContent.includes('three'))`, 15000);
    await bob.eval(`(async () => {
      const c = document.createElement('canvas');
      const g = c.getContext('2d');
      const dt = new DataTransfer();
      // The first is portrait: taller than the two square tiles beside it.
      for (const [color, w, h] of [['green', 30, 60], ['yellow', 64, 48], ['purple', 64, 48]]) {
        c.width = w; c.height = h;
        g.fillStyle = color;
        g.fillRect(0, 0, w, h);
        dt.items.add(new File([await new Promise((r) => c.toBlob(r, 'image/png'))], color + '.png', { type: 'image/png' }));
      }
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await bob.until(`document.querySelectorAll('.tray-item').length === 3`);
    await bob.click('.composer .send');
    await alice.until(`document.querySelectorAll('.msg.theirs .bubble.gallery.g3 .shot').length === 3`, 15000);
    await alice.until(`[...document.querySelectorAll('.msg.theirs .gallery.g3 .shot img')].filter((i) => i.src.startsWith('blob:') && i.complete).length === 3`, 15000);
    const [big, small] = await alice.eval(`[...document.querySelectorAll('.msg.theirs .gallery.g3 .shot')].slice(0, 2).map((e) => { const r = e.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; })`);
    assert.ok(Math.abs(small[0] - small[1]) < 1, `a tile is square: ${small}`);
    assert.ok(Math.abs(big[1] - (small[1] * 2 + 4)) < 2, `the first tile is exactly two rows: ${big} beside ${small}`);
    const tileFills = await alice.eval(`[...document.querySelectorAll('.msg.theirs .gallery.g3 .shot')].map((s) => { const a = s.getBoundingClientRect(); const b = s.querySelector('img').getBoundingClientRect(); return [Math.round(a.width), Math.round(a.height), Math.round(b.width), Math.round(b.height)]; })`);
    assert.ok(tileFills.every(([tw, th, iw, ih]) => Math.abs(tw - iw) < 1 && Math.abs(th - ih) < 1), `every picture covers its tile: ${JSON.stringify(tileFills)}`);
    // Any tile opens the gallery, not just the one tapped. The viewer takes
    // the focus, shuts the app out, and gives focus back on close.
    await alice.eval(`(() => { const t = document.querySelectorAll('.msg.theirs .gallery.g3 .shot')[2]; t.focus(); t.click(); })()`);
    await alice.until(`document.querySelector('.viewer .count')?.textContent === '1 / 3'`);
    assert.ok(await alice.eval(`document.activeElement?.classList.contains('viewer') && document.querySelector('.viewer').getAttribute('aria-modal') === 'true' && document.getElementById('app').inert`), 'the viewer is not a modal');
    const [gx, gy] = await alice.center('.viewer');
    await alice.touch('touchStart', [[gx, gy]]);
    for (const d of [40, 90, 140]) await alice.touch('touchMove', [[gx - d, gy]]);
    await alice.touch('touchEnd', []);
    await alice.until(`document.querySelector('.viewer .count')?.textContent === '2 / 3'`);
    await alice.touch('touchStart', [[gx, gy]]);
    await alice.touch('touchEnd', []);
    await alice.until(`!document.querySelector('.viewer')`);
    assert.ok(await alice.eval(`!document.getElementById('app').inert && document.activeElement === document.querySelectorAll('.msg.theirs .gallery.g3 .shot')[2]`), 'the viewer did not return focus');
    await alice.eval(`(() => { const t = document.querySelectorAll('.msg.theirs .gallery.g3 .shot')[1]; t.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 2, pointerType: 'mouse' })); t.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); })()`);
    await alice.until(`document.body.innerText.includes('Delete for me')`);
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
    await alice.until(`!document.querySelector('.sheet-backdrop')`);
    // Two more within the minute join the gallery; five or more are rows of
    // three, and the last row fills its own width too.
    await bob.eval(`(async () => {
      const c = document.createElement('canvas');
      c.width = 64; c.height = 48;
      const g = c.getContext('2d');
      const dt = new DataTransfer();
      for (const color of ['orange', 'black']) {
        g.fillStyle = color;
        g.fillRect(0, 0, 64, 48);
        dt.items.add(new File([await new Promise((r) => c.toBlob(r, 'image/png'))], color + '.png', { type: 'image/png' }));
      }
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await bob.until(`document.querySelectorAll('.tray-item').length === 2`);
    await bob.click('.composer .send');
    await alice.until(`document.querySelectorAll('.msg.theirs .bubble.gallery.g5 .shot').length === 5`, 15000);
    const [across, ...tiles] = await alice.eval(`[document.querySelector('.msg.theirs .gallery.g5'), ...document.querySelectorAll('.msg.theirs .gallery.g5 .shot')].map((e) => { const r = e.getBoundingClientRect(); return e.classList.contains('shot') ? [r.width, r.height] : r.width; })`);
    assert.ok(tiles.slice(0, 4).every(([w, h]) => Math.abs(w - h) < 1), `the first four are square: ${JSON.stringify(tiles)}`);
    assert.ok(Math.abs(tiles[3][0] + tiles[4][0] + 4 - across) < 2, `the last row fills its width: ${JSON.stringify(tiles)} in ${across}`);
    // Captioned, the pictures are still one gallery, the text under the tiles.
    await bob.type('.composer textarea', 'a line before the captioned pair');
    await bob.click('.composer .send');
    await alice.until(`[...document.querySelectorAll('.msg.theirs')].some((m) => m.textContent.includes('a line before the captioned pair'))`, 15000);
    await bob.type('.composer textarea', 'two with a caption');
    await bob.eval(`(async () => {
      const c = document.createElement('canvas');
      c.width = 48; c.height = 48;
      const g = c.getContext('2d');
      const dt = new DataTransfer();
      for (const color of ['orange', 'teal']) {
        g.fillStyle = color; g.fillRect(0, 0, 48, 48);
        dt.items.add(new File([await new Promise((r) => c.toBlob(r, 'image/png'))], color + '.png', { type: 'image/png' }));
      }
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await bob.until(`document.querySelectorAll('.tray-item').length === 2`);
    await bob.click('.composer .send');
    await alice.until(`document.querySelectorAll('.msg.theirs .bubble.gallery.g2 .shot').length === 2 && [...document.querySelectorAll('.msg.theirs .bubble.gallery.g2')].some((b) => b.textContent.includes('two with a caption'))`, 15000);
    // A picture the viewer has to read first shows once it is read.
    await alice.eval(`(async () => {
      const { viewer } = await import('./src/viewer.js');
      const gif = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAAIBRAA7';
      window.read = new Promise((r) => (window.readNow = r));
      viewer([{ load: () => window.read }, { url: gif }]);
    })()`);
    await alice.until(`document.querySelector('.viewer .count')?.textContent === '1 / 2'`);
    assert.equal(await alice.eval(`document.querySelector('.viewer img').hasAttribute('src')`), false);
    await alice.eval(`window.readNow('data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7')`);
    await alice.until(`document.querySelector('.viewer img').src.startsWith('data:')`);
    await alice.touch('touchStart', [[gx, gy]]);
    await alice.touch('touchEnd', []);
    await alice.until(`!document.querySelector('.viewer')`);
    // A growing composer keeps the feed at its latest message.
    await alice.eval(`(() => { const s = document.querySelector('.scroll.chat'); s.scrollTop = s.scrollHeight; })()`);
    await sleep(100);
    await alice.type('.composer textarea', 'one\ntwo\nthree\nfour');
    await alice.until(`(() => { const s = document.querySelector('.scroll.chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`, 2000);
    // At the bottom, it stays there when something grows late, such as a
    // picture or video whose size was not known.
    await alice.eval(`document.querySelector('.messages').append(Object.assign(document.createElement('div'), { id: 'late', style: 'height: 300px' }))`);
    await alice.until(`(() => { const s = document.querySelector('.scroll.chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`, 2000);
    await alice.eval(`document.getElementById('late').remove()`);
    // Typing on, the feed does not move at all.
    await sleep(100);
    const feedTop = `document.querySelector('.scroll.chat').scrollTop`;
    const still = await alice.eval(feedTop);
    for (const t of ['one\ntwo\nthree\nfour!', 'one\ntwo\nthree\nfour!!', 'one\ntwo\nthree\nfour!!!']) {
      await alice.type('.composer textarea', t);
      assert.equal(await alice.eval(feedTop), still, 'the feed moved while typing');
      await sleep(50);
      assert.equal(await alice.eval(feedTop), still, 'the feed moved while typing');
    }
    await alice.type('.composer textarea', '');
    assert.equal(await alice.eval(`getComputedStyle(document.querySelector('.msg-actions')).display`), 'none');
    // A voice message from the (fake) microphone plays inline.
    await bob.click('button[aria-label="Record a voice message"]');
    await bob.until(`document.querySelector('.recording:not([hidden])')`);
    await sleep(1500);
    await bob.click('button[aria-label="Send voice message"]');
    await alice.until(`document.querySelector('.msg.theirs .voice canvas.wave') && !document.querySelector('.msg.theirs .voice .play').disabled`, 15000);
    // A wave, not a native player or an emoji; playing fills it and shows pause.
    assert.equal(await alice.eval(`document.querySelectorAll('.msg audio[controls]').length + (document.querySelector('.msg.theirs .voice').textContent.includes('🎤') ? 1 : 0)`), 0);
    // The fake microphone beeps: the wave has bars of more than one height.
    await alice.until(`(() => { const c = document.querySelector('.msg.theirs .voice canvas'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; const tall = new Set(); for (let x = 0; x < c.width; x++) { let n = 0; for (let y = 0; y < c.height; y++) n += d[(y * c.width + x) * 4 + 3] > 0 ? 1 : 0; if (n) tall.add(n); } return tall.size > 2; })()`);
    await alice.click('.msg.theirs .voice .play');
    await alice.until(`document.querySelector('.msg.theirs .voice .play').getAttribute('aria-label') === 'Pause'`);
    await alice.shot('07e-voice');
    // The icon is swapped only on a state change: a redraw while a tap is in
    // flight would detach its target, and Chromium then drops the click.
    assert.ok(
      await alice.eval(`(async () => {
        const b = document.querySelector('.msg.theirs .voice .play');
        const icon = b.firstElementChild;
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        return b.isConnected && b.firstElementChild === icon;
      })()`),
      'the play icon element stays across frames',
    );
    // A play nudges the clock a millisecond ahead: WebKit stays silent on a
    // seek to the same time.
    assert.equal(
      await alice.eval(`(async () => {
        const proto = HTMLMediaElement.prototype;
        const real = proto.play;
        let delta = null;
        proto.play = function () {
          const d = Object.getOwnPropertyDescriptor(proto, 'currentTime');
          Object.defineProperty(this, 'currentTime', {
            configurable: true,
            get: () => d.get.call(this),
            set: (v) => { delta = v - d.get.call(this); d.set.call(this, v); },
          });
          return real.call(this);
        };
        try {
          const b = document.querySelector('.msg.theirs .voice .play');
          if (b.getAttribute('aria-label') === 'Pause') b.click();
          await new Promise((r) => setTimeout(r, 100));
          b.click();
          await new Promise((r) => setTimeout(r, 300));
          return delta !== null && delta > 0.0005 && delta < 0.01;
        } finally { proto.play = real; }
      })()`),
      true,
      'a play nudges the clock past the current time',
    );
    // Transcription through a (stubbed) OpenAI-compatible endpoint: set up in
    // Settings, a received voice message gets a transcript, and a recording
    // can go into the message box as text.
    const stubStt = (text) => `(() => {
      const f = window.fetch;
      window.fetch = (u, i) => {
        const s = String(u);
        if (!s.startsWith('http://localhost:9/')) return f(u, i);
        const body = s.endsWith('/v1/models') ? { data: [{ id: 'llama' }, { id: 'whisper-1' }] } : ${text === undefined ? '{}' : `{ text: ${JSON.stringify(text)} }`};
        return Promise.resolve(new Response(JSON.stringify(body)));
      };
    })()`;
    await alice.eval(stubStt('Hello from Bob'));
    await bob.eval(stubStt('Hi as text'));
    const chatHash = await alice.eval(`location.hash`);
    await alice.go('#/settings');
    await alice.until(`document.querySelector('input[type=url]')`);
    await alice.eval(`(() => { const u = document.querySelector('input[type=url]'); u.value = 'localhost:9'; u.dispatchEvent(new Event('change')); })()`);
    await alice.click('button', 'Load models');
    await alice.until(`document.querySelector('select[aria-label="Speech to text model"]').value === 'whisper-1' && localStorage.getItem('qxp.stt-model') === 'whisper-1'`);
    // A password in the address is refused before any request, so no log keeps it.
    await alice.eval(`(() => { const u = document.querySelector('input[type=url]'); u.value = 'https://u:secret@localhost:9'; u.dispatchEvent(new Event('change')); })()`);
    await alice.click('button', 'Load models');
    await alice.until(`[...document.querySelectorAll('.toast')].some((t) => t.textContent.includes('Put the key in the API key field'))`);
    assert.ok(!(await alice.eval(`localStorage.getItem('qxp.log') ?? ''`)).includes('secret'), 'the password stays out of the log');
    await alice.eval(`(() => { const u = document.querySelector('input[type=url]'); u.value = 'localhost:9'; u.dispatchEvent(new Event('change')); })()`);
    await alice.eval(`document.querySelector('input[type=url]').closest('section').scrollIntoView()`);
    await alice.shot('16c-settings-transcription');
    await alice.go(chatHash);
    await alice.until(`document.querySelector('.msg.theirs .voice-row .text-button')?.textContent === 'Show text'`);
    await alice.click('.msg.theirs .voice-row .text-button');
    await alice.until(`document.querySelector('.msg.theirs .transcript:not([hidden])')?.textContent === 'Hello from Bob'`);
    await alice.eval(`document.querySelectorAll('.toast').forEach((t) => t.remove())`);
    await alice.shot('07e-voice-transcript');
    // A transcript of a file no longer kept is not stored: it would outlive it.
    assert.equal(await alice.eval(`(async () => {
      const { IdbStore } = await import('./src/store.js');
      const s = await IdbStore.open('transcript-test');
      await s.putTranscript('gone', 'text');
      const t = await s.getTranscript('gone');
      s.db.close();
      indexedDB.deleteDatabase('transcript-test');
      return t ?? null;
    })()`), null);
    await bob.eval(`localStorage.setItem('qxp.stt-url', 'http://localhost:9'); localStorage.setItem('qxp.stt-model', 'whisper-1')`);
    await bob.click('button[aria-label="Record a voice message"]');
    await bob.until(`document.querySelector('.recording:not([hidden])')`);
    await sleep(700);
    await bob.click('button[aria-label="Transcribe"]');
    await bob.until(`document.querySelector('.composer textarea').value === 'Hi as text'`);
    await bob.type('.composer textarea', '');
    // On a phone, the chat list is a grid of tiles, each with a mic for a
    // quick voice message: sent as is, or transcribed, edited, and sent as text.
    const bobVoiceChat = await bob.eval(`location.hash`);
    const voices = `document.querySelectorAll('.msg.theirs .voice').length`;
    const heard = await alice.eval(voices);
    await bob.touchScreen(true);
    await bob.go('#/');
    await bob.until(`document.querySelector('.chat-grid .chat-tile') && !document.querySelector('.list > a.row')`);
    assert.ok(await bob.eval(`(document.querySelector('.chat-tile .time')?.textContent ?? '').length > 0`), 'a phone chat tile has no time');
    await bob.shot('01b-chats-grid');
    // Pinned: a mark in the top left corner, the size of the mic.
    await bob.menu('.chat-tile', 'Alice');
    await bob.click('.sheet button', 'Pin');
    await bob.until(`document.querySelector('.chat-tile .tile-marks [title=Pinned]')`);
    assert.deepEqual(await bob.eval(`(() => {
      const t = document.querySelector('.chat-tile').getBoundingClientRect();
      const p = document.querySelector('.chat-tile .tile-marks [title=Pinned]').getBoundingClientRect();
      const m = document.querySelector('.chat-tile .send').getBoundingClientRect();
      return [p.width === m.width && p.height === m.height, p.left - t.left < 12 && p.top - t.top < 12];
    })()`), [true, true]);
    await bob.shot('01b-chats-grid-pinned');
    await bob.menu('.chat-tile', 'Alice');
    await bob.click('.sheet button', 'Unpin');
    await bob.until(`!document.querySelector('.chat-tile [title=Pinned]')`);
    // Marked unread on a tile: an empty dot in the top right corner.
    await bob.menu('.chat-tile', 'Alice');
    await bob.click('.sheet button', 'Mark as unread');
    await bob.until(`document.querySelector('.chat-tile .dot')`);
    await bob.menu('.chat-tile', 'Alice');
    await bob.click('.sheet button', 'Mark as read');
    await bob.until(`!document.querySelector('.chat-tile .dot')`);
    await alice.eval(stubStt());
    await bob.click('button[aria-label="Voice message to Alice"]');
    await bob.until(`document.querySelector('.sheet .recording button[aria-label="Send voice message"]')`);
    await sleep(700);
    await bob.shot('01c-quick-voice');
    await bob.click('.sheet button[aria-label="Send voice message"]');
    await bob.until(`!document.querySelector('.sheet')`, 15000);
    await alice.until(`${voices} === ${heard + 1}`, 15000);
    // An answer without text is a failure to retry, not a transcript.
    await alice.until(`[...document.querySelectorAll('.msg.theirs .voice-row .text-button')].at(-1)?.textContent === 'Failed · Retry'`, 15000);
    await bob.click('button[aria-label="Voice message to Alice"]');
    await bob.until(`document.querySelector('.sheet .recording button[aria-label="Transcribe"]')`);
    await sleep(700);
    await bob.click('.sheet button[aria-label="Transcribe"]');
    await bob.until(`document.querySelector('.sheet textarea')?.value === 'Hi as text'`);
    await bob.shot('01d-quick-transcript');
    // With the keyboard up (the app fits what it leaves), the sheet sits above it.
    await bob.eval(`document.documentElement.style.setProperty('--app-height', '420px')`);
    assert.ok(await bob.eval(`document.querySelector('.sheet').getBoundingClientRect().bottom <= 420`), 'the sheet is under the keyboard');
    await bob.eval(`window.visualViewport.dispatchEvent(new Event('resize'))`);
    await bob.type('.sheet textarea', 'Hi as text, edited');
    await bob.click('.sheet button', 'Send');
    await bob.until(`!document.querySelector('.sheet')`);
    await alice.until(`[...document.querySelectorAll('.msg.theirs .text')].some((t) => t.textContent.includes('Hi as text, edited'))`);
    // A failed transcription offers the voice message instead, its buttons even.
    await bob.eval(`localStorage.setItem('qxp.stt-url', 'localhost:8')`);
    await bob.click('button[aria-label="Voice message to Alice"]');
    await bob.until(`document.querySelector('.sheet .recording button[aria-label="Transcribe"]')`);
    await sleep(700);
    await bob.click('.sheet button[aria-label="Transcribe"]');
    await bob.until(`[...document.querySelectorAll('.sheet button')].some((b) => b.textContent === 'Send voice message')`, 15000);
    await spaced(bob);
    await bob.shot('01e-quick-failed');
    // The log says what was asked, and that the server was not reachable at all.
    assert.match(await bob.eval(`localStorage.getItem('qxp.log')`), /stt POST http:\/\/localhost:8\/v1\/audio\/transcriptions failed after \d+ms: .*; reachable without CORS: no/);
    await bob.click('.sheet button', 'Cancel');
    await bob.until(`!document.querySelector('.sheet')`);
    await bob.eval(`localStorage.setItem('qxp.stt-url', 'http://localhost:9')`);
    // Off a touch screen, the list again.
    await bob.touchScreen(false);
    await bob.until(`document.querySelector('.list > a.row') && !document.querySelector('.chat-grid')`);
    await bob.go(bobVoiceChat);
    for (const p of [alice, bob]) await p.eval(`['qxp.stt-url', 'qxp.stt-model'].forEach((k) => localStorage.removeItem(k))`);
    // Tapping the reactions shows the details.
    await alice.click('.msg.theirs .reactions');
    await alice.until(`document.querySelector('.sheet')?.innerText.includes('Reactions')`);
    await sleep(300);
    await alice.shot('07d-message-info');
    await alice.eval(`document.querySelector('.sheet-backdrop').click()`);
    // Forward to Carol.
    await alice.menu('.msg.theirs .bubble', 'Hey Alice!');
    await alice.click('.sheet button', 'Forward');
    await alice.click('.sheet button', 'Carol');
    // It asks first, and the message says it was forwarded.
    await alice.until(`document.querySelector('.sheet')?.innerText.includes('Forward to Carol?')`);
    await sleep(200);
    await alice.shot('07f-forward-confirm');
    await alice.click('.sheet button', 'Forward');
    await alice.until(`document.body.innerText.includes('Forwarded to Carol')`);
    const back = await alice.eval(`location.hash`);
    await alice.go('#/');
    await alice.click('a.row .name', 'Carol');
    await alice.until(`[...document.querySelectorAll('.msg.mine')].some((m) => m.querySelector('.forwarded') && m.textContent.includes('Hey Alice!'))`);
    await alice.go(back);
    // Select mode: picks messages with taps and forwards them together.
    await alice.menu('.msg.theirs .bubble', 'Hey Alice!');
    await alice.click('.sheet button', 'Select');
    await alice.until(`document.querySelectorAll('.msg.selected').length === 1 && document.querySelector('.composer').hidden`);
    await alice.click('.msg.theirs .bubble', 'red');
    await alice.until(`document.querySelector('.select-row')?.innerText.includes('2 selected')`);
    await alice.shot('07h-select');
    await alice.click('.select-row button[aria-label="Forward"]');
    await alice.click('.sheet button', 'Carol');
    await alice.until(`document.querySelector('.sheet')?.innerText.includes('2 messages')`);
    await alice.click('.sheet button', 'Forward');
    await alice.until(`!document.querySelector('.msg.selected') && !document.querySelector('.composer').hidden`);
    await alice.go('#/');
    await alice.click('a.row .name', 'Carol');
    await alice.until(`[...document.querySelectorAll('.msg.mine')].filter((m) => m.querySelector('.forwarded')).length === 3`, 15000);
    await alice.go(back);
    // Bob deletes it for everyone.
    await bob.menu('.msg.mine .bubble', 'Hey Alice!');
    await bob.click('.sheet button', 'Delete for everyone');
    await bob.click('.sheet-backdrop.center button', 'Delete for everyone');
    await alice.until(`document.querySelector('.msg.theirs .text.deleted')`, 15000);
    await bob.until(`document.querySelector('.msg.mine .text.deleted')`);

    // Draft survives navigation.
    await alice.type('.composer textarea', 'unfinished');
    await alice.go('#/');
    await alice.until(`document.body.innerText.includes('Draft: unfinished')`);
    await alice.shot('08-draft');

    // Group.
    await alice.go('#/new-group');
    await alice.type('input[type=text]', 'Club');
    await alice.eval(`document.querySelector('.picker input[type=checkbox]').click()`);
    await alice.click('button', 'Create');
    await alice.until(`location.hash.startsWith('#/chat/')`);
    await bob.go('#/');
    await bob.until(`document.querySelector('.invitation')`, 15000);
    await bob.shot('09-group-invitation');
    await bob.click('.invitation button', 'Join');
    await bob.until(`!document.querySelector('.invitation') && document.body.innerText.includes('Club')`, 15000);
    await bob.click('a.row .name', 'Club');
    await bob.until(`document.querySelector('.composer:not([hidden])')`);
    await bob.type('.composer textarea', 'hello club');
    await bob.click('button.send');
    await alice.until(`document.body.innerText.includes('hello club')`, 15000);
    // Group changes show as lines in the chat, not as messages (§5.3).
    await alice.until(`[...document.querySelectorAll('.group-notice')].some((n) => n.textContent.endsWith(' joined'))`);
    await alice.shot('10-group-alice');
    await alice.eval(`document.querySelector('.main .bar .title').click()`);
    await alice.until(`document.body.textContent.includes('2 members')`);
    await alice.shot('11-group-info');
    // Your own row shows your initial, not the "Y" of "You".
    assert.equal(await alice.eval(`[...document.querySelectorAll('.main .row')].find((r) => r.textContent.endsWith('You')).querySelector('.avatar').textContent`), 'A');
    assert.equal(await alice.eval(`document.querySelector('.profile .photo-actions')`), null, 'the info screen only reads');
    // The owner sets the group's picture; members get it (§5.3). Its edits
    // live on the edit screen, saved together.
    await alice.click('.main .profile a', 'Edit');
    await alice.until(`location.hash.startsWith('#/edit/')`);
    await pickPhoto(alice);
    await alice.until(`document.querySelector('.sheet .crop img')`);
    await alice.click('.sheet button', 'Use');
    await alice.until(`document.querySelector('.profile img.avatar')`);
    await alice.type('.main input[type=text]', 'Club 2');
    await alice.click('button', 'Save');
    await alice.until(`location.hash.startsWith('#/info/')`);
    await alice.until(`document.querySelector('.profile img.avatar')`, 15000);
    await bob.until(`document.querySelector('.main .bar img.avatar')`, 15000);
    await bob.until(`document.body.innerText.includes('Club 2')`, 15000);
    // Leaving a chat keeps the picture: it is read again, not lost.
    const clubChat = await bob.eval(`location.hash`);
    await bob.go('#/');
    await bob.until(`!document.querySelector('.main .composer')`);
    await bob.go(clubChat);
    await bob.until(`document.querySelector('.main .bar img.avatar')`, 15000);
    // A tap on the photo opens it over the window.
    await alice.click('.profile img.avatar');
    await alice.until(`document.querySelector('.viewer img.fill')?.getBoundingClientRect().width > 300`);
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await alice.until(`!document.querySelector('.viewer')`);
    await bob.until(`[...document.querySelectorAll('.group-notice')].some((n) => n.textContent.includes('changed the group photo'))`);
    // A member reads the info screen; the owner's edits are all on the edit
    // screen.
    await bob.eval(`document.querySelector('.main .bar .title').click()`);
    await bob.until(`location.hash.startsWith('#/info/') && document.body.textContent.includes('2 members')`);
    assert.equal(
      await bob.eval(`[...document.querySelectorAll('.main .profile a')].some((a) => a.textContent.includes('Edit'))`),
      false,
      'only the owner gets the edit screen',
    );
    assert.equal(await bob.eval(`document.querySelector('.main input[type=text], .main .photo-actions')`), null, 'a member has nothing to change there');
    await bob.go(clubChat);

    // The edit screen saves what changed and nothing else: a picked picture
    // removed again keeps the group's saved one.
    await alice.click('.main .profile a', 'Edit');
    await alice.until(`location.hash.startsWith('#/edit/')`);
    const clubPhoto = await alice.eval(`document.querySelector('.profile img.avatar')?.src`);
    assert.ok(clubPhoto, 'the group has its picture');
    await pickPhoto(alice);
    await alice.until(`document.querySelector('.sheet .crop img')`);
    await alice.click('.sheet button', 'Use');
    await alice.until(`document.querySelector('.profile img.avatar')?.src !== ${JSON.stringify(clubPhoto)}`);
    await alice.click('.photo-actions button', 'Remove');
    await alice.until(`document.querySelector('.profile img.avatar')?.src === ${JSON.stringify(clubPhoto)}`);
    await alice.click('button', 'Save');
    await alice.until(`location.hash.startsWith('#/info/')`);
    await alice.until(`document.querySelector('.profile img.avatar')`);
    // The member list saves with it: Carol is added, then dropped again.
    const carolBox = (on) =>
      alice.eval(`(() => {
        const box = [...document.querySelectorAll('.picker label')].find((l) => l.textContent.includes('Carol')).querySelector('input');
        box.checked = ${on};
        box.dispatchEvent(new Event('change', { bubbles: true }));
      })()`);
    await alice.click('.main .profile a', 'Edit');
    await alice.until(`location.hash.startsWith('#/edit/')`);
    await carolBox(true);
    await alice.click('button', 'Save');
    await alice.until(`location.hash.startsWith('#/info/')`);
    await alice.until(`document.body.textContent.includes('3 members')`);
    await bob.until(`[...document.querySelectorAll('.group-notice')].some((n) => n.textContent.includes('added Carol'))`, 15000);
    await alice.click('.main .profile a', 'Edit');
    await alice.until(`location.hash.startsWith('#/edit/')`);
    await carolBox(false);
    await alice.click('button', 'Save');
    await alice.until(`location.hash.startsWith('#/info/')`);
    await alice.until(`document.body.textContent.includes('2 members')`);
    await bob.until(`[...document.querySelectorAll('.group-notice')].some((n) => n.textContent.includes('Carol is no longer in the group'))`, 15000);
    // A member who types the edit route is sent back: it is the owner's.
    await bob.go(`#/edit/${clubChat.split('/')[2]}`);
    await bob.until(`!location.hash.startsWith('#/edit/')`);
    await bob.go(clubChat);
    await spaced(alice);

    // Search.
    await alice.go('#/search');
    await alice.type('input[type=search]', 'club');
    await alice.until(`document.querySelectorAll('.main .list .row').length === 1`);
    await alice.shot('12-search');

    // Recovery on a second device.
    const alice2 = await browser.page('alice2', web.url);
    pages.push(alice2);
    await alice2.click('button', 'Restore');
    // A valid phrase of no profile here (a mistyped one can be valid too).
    await alice2.type('textarea', 'abandon '.repeat(11) + 'about');
    await alice2.type('input[type=url]', relay.origin.replace('https://', ''));
    await alice2.click('button', 'Restore');
    await alice2.until(`document.body.innerText.includes('No profile found for this phrase')`);
    await alice2.type('textarea', phraseA.toUpperCase());
    // Without https://, which is the default.
    await alice2.type('input[type=url]', relay.origin.replace('https://', '') + '/');
    await alice2.click('button', 'Restore');
    await alice2.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`);
    await alice2.go('#/contacts');
    await alice2.until(`document.body.innerText.includes('Bob')`, 20000);
    await alice2.go('#/');
    await alice2.until(`document.body.innerText.includes('Club')`, 20000);
    await alice2.shot('13-recovered');

    // History (§5.5): a message older than the mailbox keeps is on Alice's
    // first device only. She names it in Settings; the new one asks it,
    // she confirms there, and it arrives.
    await alice.eval(`(async () => {
      const { IdbStore } = await import('./src/store.js');
      const { b64_encode } = await import('./pkg/qxp_wasm.js');
      const s = await IdbStore.open();
      const from = (await s.allMessages()).find((m) => !m.notice && m.text === 'Hi Alice');
      const at = Date.now() - 30 * 86400000;
      await s.putMessages([{ ...from, message_id: b64_encode(crypto.getRandomValues(new Uint8Array(32))), created_at: at, received_at: at, text: 'From long ago', reactions: {} }]);
      s.db.close();
    })()`);
    await alice.reload();
    await alice.go('#/settings');
    await alice.until(`[...document.querySelectorAll('.main .row')].some((r) => r.textContent.includes('This device'))`, 15000);
    await alice.eval(`[...document.querySelectorAll('.main .row')].find((r) => r.textContent.includes('This device')).querySelector('button').click()`);
    await alice.type('.main input[aria-label="Device name"]', 'Laptop');
    await alice.click('.main .row button', 'Save');
    await alice2.go('#/settings');
    await alice2.until(`document.querySelector('.main').innerText.includes('Laptop')`, 20000);
    await alice2.eval(`[...document.querySelectorAll('.section-title')].find((t) => t.textContent === 'Devices').scrollIntoView()`);
    await alice2.shot('13b-devices');
    await spaced(alice2);
    await alice2.click('.main button', 'Sync messages');
    await alice2.go('#/');
    await alice2.until(`document.querySelector('.notice')?.textContent.includes('Waiting for “Laptop”')`);
    await alice.go('#/');
    await alice.until(`document.querySelector('.notice')?.textContent.includes('asks for all your messages')`, 20000);
    await alice.shot('13c-history-request');
    await alice.click('.notice button', 'Send');
    await alice.until(`!document.querySelector('.notice')?.textContent.includes('asks for')`, 20000);
    await alice2.until(`document.querySelector('.notice')?.textContent.includes('Messages synced from “Laptop”')`, 30000);
    await alice2.shot('13d-history-synced');
    await alice2.click('a.row .name', 'Carol');
    await alice2.until(`[...document.querySelectorAll('.msg')].some((m) => m.textContent.includes('From long ago'))`, 15000);
    await alice2.go('#/');

    // A push while qxp is closed: the service worker decrypts what waits and
    // shows who wrote what. Subscribing is stubbed (headless Chrome has no
    // push service); the push itself comes through DevTools.
    await bob.go('#/');
    await bob.click('.notice button', 'Not now');
    await bob.until(`!document.querySelector('.notice')?.textContent.includes('Get notified')`);
    await bob.go('#/settings');
    await bob.eval(`PushManager.prototype.getSubscription = async () => null;
      PushManager.prototype.subscribe = async (o) => ({ endpoint: 'https://fcm.googleapis.com/fcm/send/bob', options: o, unsubscribe: async () => true })`);
    await bob.click('label.row', 'Notify me of new messages');
    await bob.until(`document.body.innerText.includes('even when qxp is closed')`, 15000);
    await bob.until(`navigator.serviceWorker.getRegistration().then((r) => !!r?.active)`, 15000);
    await bob.open(new URL('icon.svg', web.url).href);
    await alice.go('#/');
    await alice.click('a.row .name', 'Bob');
    await alice.type('.main .composer textarea', 'Are you there?');
    await alice.click('button.send');
    await alice.until(`document.querySelector('.main .composer textarea').value === ''`);
    await sent(alice);
    await bob.push();
    const shown = `navigator.serviceWorker.getRegistration().then((r) => r.getNotifications()).then((ns) => ns.map((n) => n.title + ': ' + n.body))`;
    await bob.until(`${shown}.then((t) => t.length > 0)`, 15000);
    assert.deepEqual(await bob.eval(shown), ['Alice: Are you there?']);
    // A second push finds the same text: it replaces its notification, not
    // adds one (iOS can run two at once).
    const runs = `new Promise((ok) => { const r = indexedDB.open('qxp'); r.onsuccess = () => {
      const g = r.result.transaction('core').objectStore('core').get('setting:sw-log');
      g.onsuccess = () => (r.result.close(), ok((g.result ?? '').split('nothing fresh').length - 1)); }; })`;
    const ranBefore = await bob.eval(runs);
    await bob.push();
    await bob.until(`${runs}.then((n) => n > ${ranBefore})`, 15000);
    assert.deepEqual(await bob.eval(shown), ['Alice: Are you there?']);
    await bob.open(web.url);
    await bob.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`, 15000);
    // A muted chat's text is not shown, only that something came.
    const aliceTile = `[...document.querySelectorAll('a.row')].find((r) => r.querySelector('.name')?.textContent === 'Alice')`;
    await bob.eval(`${aliceTile}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Mute');
    await bob.click('.sheet button', 'Always');
    await bob.until(`${aliceTile}.querySelector('[title=Muted]')`);
    // Opening the app closes the notifications it was opened for.
    await bob.until(`${shown}.then((t) => t.length === 0)`);
    await bob.open(new URL('icon.svg', web.url).href);
    await alice.type('.main .composer textarea', 'Muted?');
    await alice.click('button.send');
    await alice.until(`document.querySelector('.main .composer textarea').value === ''`);
    await sent(alice);
    await bob.push();
    await bob.until(`${shown}.then((t) => t.length > 0)`, 15000);
    assert.deepEqual(await bob.eval(shown), ['qxp: New message']);
    await bob.open(web.url);
    await bob.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`, 15000);
    await bob.eval(`${aliceTile}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Unmute');
    await bob.until(`!${aliceTile}.querySelector('[title=Muted]')`);

    // Block: Bob blocks Alice; Alice's next message is refused.
    await bob.go('#/contacts');
    await bob.click('a.row .name', 'Alice');
    await bob.until(`document.querySelector('.main .bar .title')`);
    await bob.eval(`document.querySelector('.main .bar .title').click()`);
    await bob.click('button', 'Block');
    await bob.click('.sheet-backdrop.center button', 'Block');
    await bob.until(`document.body.innerText.includes('Unblock')`);
    await bob.shot('14-blocked');
    await spaced(bob);
    await sleep(500);
    await alice.go('#/');
    await alice.click('a.row .name', 'Bob');
    await alice.until(`document.querySelector('.composer:not([hidden]) textarea')`);
    await alice.type('.composer textarea', 'are you there?');
    await alice.click('button.send');
    await alice.until(`document.body.innerText.includes('refused')`, 15000);
    await alice.shot('15-refused');

    // Settings and reload persistence.
    await alice.go('#/settings');
    await alice.until(`document.body.innerText.includes('Connected')`);
    await alice.shot('16-settings');
    // A bio within 256 characters but over 256 bytes is refused in words,
    // not as a code.
    await alice.type('.main textarea', 'ä'.repeat(256));
    await alice.click('.main button', 'Save');
    await alice.until(`[...document.querySelectorAll('.toast')].some((t) => t.textContent === 'That bio is too long.')`);
    await alice.type('.main textarea', '');
    // A sheet keeps the focus: the app behind it is inert until it closes.
    await alice.eval(`void import('./src/ui.js').then((u) => u.ask('Sure?', 'Go'))`);
    await alice.until(`document.querySelector('.sheet')`);
    assert.ok(await alice.eval(`document.getElementById('app').inert`), 'the app behind a sheet is not inert');
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await alice.until(`!document.querySelector('.sheet') && !document.getElementById('app').inert`);
    await alice.until(`document.querySelector('.main').innerText.includes('Version development')`);
    // Pushes: the relay hands out its key and the switch registers this
    // device. Headless Chrome has no push service, so subscribing is stubbed.
    // Resource timings are capped (250): start afresh to see the reads below.
    await alice.eval(`performance.clearResourceTimings()`);
    await alice.eval(`window.subscribed = null;
      PushManager.prototype.getSubscription = async () => null;
      PushManager.prototype.subscribe = async (o) => {
        window.subscribed = o.applicationServerKey.byteLength;
        return { endpoint: 'https://fcm.googleapis.com/fcm/send/e2e', options: o, unsubscribe: async () => true };
      }`);
    // One switch for both: off turns pushes off; on again subscribes.
    await alice.click('label.row', 'Notify me of new messages');
    await alice.until(`localStorage.getItem('qxp.push') === null && localStorage.getItem('qxp.notify') === null`);
    await alice.click('label.row', 'Notify me of new messages');
    await alice.until(`document.body.innerText.includes('even when qxp is closed')`, 15000);
    assert.equal(await alice.eval(`window.subscribed`), 65);
    assert.equal(await alice.eval(`localStorage.getItem('qxp.push')`), '1');
    assert.ok(await alice.eval(`navigator.serviceWorker.getRegistration().then((r) => !!r)`));
    // Reads now name the device, so the relay does not push it while open.
    await alice.until(`performance.getEntriesByType('resource').some((e) => e.name.includes('&device='))`, 30000);
    await alice.click('label.row', 'Notify me of new messages');
    await alice.until(`localStorage.getItem('qxp.push') === null`);
    // A failing push service leaves notifications off, not half on, and
    // says so in words, not in the browser's.
    await alice.eval(`PushManager.prototype.subscribe = async () => { throw new Error('no push service'); }`);
    await alice.click('label.row', 'Notify me of new messages');
    await alice.until(`document.body.innerText.includes("This browser can't deliver notifications while qxp is closed.")`, 15000);
    assert.ok(!(await alice.eval(`document.body.innerText.includes('no push service')`)));
    assert.equal(await alice.eval(`localStorage.getItem('qxp.notify')`), null);
    // Text size scales all text, and stays after a reload.
    const bodySize = () => alice.eval(`parseFloat(getComputedStyle(document.body).fontSize)`);
    assert.equal(await bodySize(), 17);
    await alice.click('.choices button', 'Larger');
    assert.equal(await bodySize(), 17 * 1.3);
    await alice.shot('16e-text-larger');
    await alice.reload();
    await alice.until(`document.querySelector('.choices button[aria-pressed=true]')?.textContent === 'Larger'`);
    await alice.click('.choices button', 'Default');
    assert.equal(await bodySize(), 17);
    // A photo: picked, shrunk to a small square, and shown to contacts.
    await alice.eval(`(async () => {
      const c = new OffscreenCanvas(600, 400);
      const g = c.getContext('2d');
      g.fillStyle = '#c33'; g.fillRect(0, 0, 600, 400);
      g.fillStyle = '#36c'; g.fillRect(200, 100, 200, 200);
      const file = new File([await c.convertToBlob({ type: 'image/png' })], 'me.png', { type: 'image/png' });
      const dt = new DataTransfer();
      dt.items.add(file);
      const input = document.querySelector('.main input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    // First the square to use: zoomed in on the blue middle and dragged.
    await alice.until(`document.querySelector('.sheet .crop img')?.complete`);
    await alice.eval(`(() => { const z = document.querySelector('.sheet input[type=range]'); z.value = '2'; z.dispatchEvent(new Event('input')); })()`);
    await alice.shot('16e-avatar-crop');
    await alice.click('.sheet button', 'Use');
    await alice.until(`document.querySelector('.main .row.photo img.avatar')`, 15000);
    assert.ok((await alice.eval(`document.querySelector('.main .row.photo img.avatar').src`)).startsWith('data:image/webp;base64,'));
    // 512 pixels square, and only the blue middle: the crop was applied.
    await alice.until(`document.querySelector('.main .row.photo img.avatar').naturalWidth === 512`);
    // A tap on one's own photo opens it too.
    await alice.click('.main .row.photo img.avatar');
    await alice.until(`document.querySelector('.viewer img.fill')`);
    await alice.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await alice.until(`!document.querySelector('.viewer')`);
    assert.deepEqual(await alice.eval(`(() => { const i = document.querySelector('.main .row.photo img.avatar'); const c = new OffscreenCanvas(256, 256).getContext('2d'); c.drawImage(i, 0, 0); return [...c.getImageData(5, 5, 1, 1).data.slice(0, 3)].map((v) => v > 128); })()`), [false, false, true]);
    // Bob has blocked Alice by now; her other device gets it by device sync.
    await alice2.go('#/settings');
    await alice2.until(`document.querySelector('.main .row.photo img.avatar')`, 15000);
    await alice.shot('16d-avatar');
    // A color picked on one device shows on the other (a synced setting).
    const accent = `getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()`;
    assert.equal(await alice2.eval(accent), '#0b8466');
    await alice.eval(`document.querySelector('.swatch[aria-label=Purple]').focus()`);
    await alice.click('.swatch[aria-label=Purple]');
    await alice.until(`${accent} === '#7c3aed' && document.querySelector('.swatch.on')?.title === 'Purple'`);
    assert.ok(await alice.eval(`document.activeElement?.getAttribute('aria-label') === 'Purple'`), 'settings swatch was replaced under focus');
    await alice.shot('16e-accent');
    await alice2.until(`${accent} === '#7c3aed'`, 15000);
    await alice.click('.swatch[aria-label=Mint]');
    await alice2.until(`${accent} === '#0b8466'`, 15000);
    await alice.click('button', 'Show');
    await alice.click('.sheet-backdrop.center button', 'Show');
    await alice.until(`document.querySelectorAll('.phrase li').length === 12`);
    await spaced(alice);
    await alice.shot('16b-settings-phrase');
    await alice.eval(`navigator.clipboard.writeText = (t) => ((window.copied = t), Promise.resolve())`);
    await alice.click('.phrase ~ button', 'Copy');
    await alice.until(`window.copied === [...document.querySelectorAll('.phrase li')].map((l) => l.textContent).join(' ')`);
    await alice.click('button', 'Hide');
    // The log: a header and the start; once over its cap, the oldest lines
    // go so that it still fits one message (§0.2).
    await alice.click('button', 'Copy logs');
    await alice.until(`window.copied?.startsWith('qxp ')`);
    assert.match(await alice.eval(`window.copied`), / start /);
    await alice.eval(`localStorage.setItem('qxp.log', 'é filler\\n'.repeat(2000))`);
    await alice.eval(`window.dispatchEvent(new ErrorEvent('error', { message: 'log test', filename: location.origin + '/src/main.js' }))`);
    await alice.click('button', 'Copy logs');
    await alice.until(`window.copied?.includes('error: log test')`);
    const log = await alice.eval(`window.copied`);
    assert.ok(new TextEncoder().encode(log).length <= 8192 && log.includes('é filler'));
    // Moving to another relay is available from the settings.
    assert.ok(await alice.eval(`document.body.innerText.includes('Move to another relay')`));
    // Messages of a conversation that is no contact's or group's (an old
    // group the core dropped) go at the next start.
    const orphan = `new Promise((ok) => { const r = indexedDB.open('qxp'); r.onsuccess = () => { const g = r.result.transaction('messages').objectStore('messages').getAll(); g.onsuccess = () => ok(g.result.filter((m) => m.conversation === 'orphan').length); }; })`;
    await bob.eval(`new Promise((ok) => { const r = indexedDB.open('qxp'); r.onsuccess = () => {
      const os = r.result.transaction('messages', 'readwrite').objectStore('messages');
      const g = os.getAll();
      g.onsuccess = () => { os.put({ ...g.result[0], conversation: 'orphan', message_id: 'orphan' }); os.transaction.oncomplete = ok; };
    }; })`);
    assert.equal(await bob.eval(orphan), 1);
    await bob.reload();
    await bob.until(`document.querySelector('.main .bar .title')?.textContent === 'Contact info' && document.body.innerText.includes('Unblock')`);
    await bob.until(`${orphan}.then((n) => n === 0)`);
    await bob.go('#/');
    await bob.until(`document.body.innerText.includes('Club')`);
    // Holding a chat in the list opens its menu: mute it for an hour, then
    // unmute it and pin it.
    const aliceRow = `[...document.querySelectorAll('a.row')].find((r) => r.querySelector('.name')?.textContent === 'Alice')`;
    await bob.eval(`window.rowAt = (() => { const r = ${aliceRow}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    const at = await bob.eval(`rowAt`);
    await bob.touch('touchStart', [at]);
    await bob.until(`document.querySelector('.sheet.popover')?.innerText.includes('Mute')`, 5000);
    await bob.touch('touchEnd', []);
    await sleep(200);
    assert.equal(await bob.eval(`location.hash`), '#/', 'holding does not open the chat');
    await bob.shot('04c-chat-menu');
    for (const label of ['Pin', 'Archive', 'Contact info', 'Export chat', 'Unblock', 'Clear chat'])
      assert.ok(await bob.eval(`document.querySelector('.sheet').innerText.includes(${JSON.stringify(label)})`), label);
    await bob.click('.sheet button', 'Mute');
    await bob.until(`document.querySelector('.sheet')?.innerText.includes('1 week')`);
    await bob.click('.sheet button', '1 hour');
    await bob.until(`${aliceRow}.querySelector('[title=Muted]')`);
    await bob.eval(`${aliceRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Unmute');
    await bob.until(`!${aliceRow}.querySelector('[title=Muted]')`);
    await bob.eval(`${aliceRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Pin');
    await bob.until(`${aliceRow}.querySelector('[title=Pinned]')`);
    await bob.eval(`${aliceRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Unpin');
    await bob.until(`!${aliceRow}.querySelector('[title=Pinned]')`);
    // Mark as unread: an empty badge on the avatar, and an empty app badge,
    // until the chat is opened again.
    const clubRow = `[...document.querySelectorAll('a.row')].find((r) => r.querySelector('.name')?.textContent.includes('Club'))`;
    await bob.eval(`window.badges = []; navigator.setAppBadge = (n) => (window.badges.push(n ?? null), Promise.resolve()); navigator.clearAppBadge = () => (window.badges.push('clear'), Promise.resolve())`);
    await bob.eval(`${clubRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Mark as unread');
    await bob.until(`${clubRow}.querySelector('.avatar-wrap .dot')`);
    assert.equal(await bob.eval(`window.badges.at(-1)`), null, 'an empty badge on the app icon');
    // The mark survives a reload, and the menu's "Mark as read" clears it.
    await bob.reload();
    await bob.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`, 15000);
    await bob.until(`${clubRow}.querySelector('.avatar-wrap .dot')`);
    await bob.eval(`${clubRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Mark as read');
    await bob.until(`${clubRow} && !${clubRow}.querySelector('.avatar-wrap .dot')`);
    // Marked again, opening the chat clears it.
    await bob.eval(`${clubRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Mark as unread');
    await bob.until(`${clubRow}.querySelector('.avatar-wrap .dot')`);
    await bob.click('a.row .name', 'Club');
    await bob.until(`document.querySelector('.main .composer:not([hidden])')`);
    await bob.go('#/');
    await bob.until(`${clubRow} && !${clubRow}.querySelector('.avatar-wrap .dot')`);

    // Wide windows: list and chat side by side, the open chat highlighted.
    await bob.resize(1280, 800);
    await bob.click('a.row .name', 'Club');
    await bob.until(`getComputedStyle(document.querySelector('.side')).display !== 'none' && document.querySelector('.main .composer') && document.querySelector('a.row[aria-current]')`);
    await bob.shot('17-wide');
    // The chat on the screen is being read: no "Mark as unread" for it.
    await bob.eval(`${clubRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.until(`document.querySelector('.sheet.popover')`);
    assert.ok(!(await bob.eval(`document.querySelector('.sheet').innerText.includes('Mark as unread')`)), 'no marking the open chat unread');
    await bob.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await bob.until(`!document.querySelector('.sheet')`);
    // The list folds to avatars by its button, and by itself in a narrower window.
    const sideWidth = `document.querySelector('.side').getBoundingClientRect().width`;
    assert.equal(await bob.eval(sideWidth), 340);
    // A message from a chat that is not open: its count shows, folded, over
    // the avatar, where the full list has it at the row's end.
    await bob.go('#/');
    await alice.go('#/');
    await alice.click('a.row .name', 'Club');
    await alice.until(`document.querySelector('.composer:not([hidden]) textarea')`);
    await alice.type('.composer textarea', 'Folded badge');
    await alice.click('button.send');
    await bob.until(`document.querySelector('.side a.row .badge')?.textContent === '1'`, 15000);
    await bob.click('.side-toggle');
    await bob.until(`document.querySelector('.layout.rail') && ${sideWidth} === 78 && !document.querySelector('.side a.row .name')?.offsetParent`);
    const railBadge = `(() => {
      const row = [...document.querySelectorAll('.side a.row')].find((r) => r.querySelector('.badge'));
      const b = row?.querySelector('.badge'), a = row?.querySelector('.avatar');
      if (!b || !a) return null;
      const rb = b.getBoundingClientRect(), ra = a.getBoundingClientRect();
      return [getComputedStyle(b).display !== 'none', rb.width > 0 && rb.left < ra.right && rb.right > ra.left && rb.top < ra.bottom && rb.bottom > ra.top];
    })()`;
    assert.deepEqual(await bob.eval(railBadge), [true, true], 'the unread count rides the avatar when folded');
    await bob.shot('17d-folded');
    await bob.click('.side-toggle');
    await bob.until(`!document.querySelector('.layout.rail') && ${sideWidth} === 340`);
    // Unfolded, the badge is at the row's end again; opening the chat
    // clears it.
    assert.equal(await bob.eval(`document.querySelector('.side a.row .badge').offsetParent !== null`), true);
    await bob.click('a.row .name', 'Club');
    await bob.until(`document.querySelector('.main .composer') && !document.querySelector('.side a.row .badge')`);
    await bob.resize(750, 800);
    await bob.until(`document.querySelector('.layout.rail') && ${sideWidth} === 78 && document.querySelector('.main .composer')`);
    assert.equal(await bob.eval(`getComputedStyle(document.querySelector('.side-toggle')).display`), 'none');
    await bob.shot('17e-narrow-folded');
    await bob.resize(1280, 800);
    await bob.until(`!document.querySelector('.layout.rail')`);
    // Quick actions beside a message, only while the mouse is over its row;
    // a new sender's messages start with more room above.
    const actions = `getComputedStyle(document.querySelector('.msg:has(.msg-actions) .msg-actions')).visibility`;
    assert.equal(await bob.eval(actions), 'hidden');
    assert.equal(await bob.eval(`getComputedStyle(document.querySelector('.msg.first')).marginTop`), '12px');
    await bob.hover('.msg:has(.msg-actions)');
    await bob.until(`${actions} === 'visible'`);
    await bob.shot('17b-hover-actions');
    await bob.click('.msg-actions button[aria-label=Reply]');
    await bob.until(`!document.querySelector('.reply-bar').hidden`);
    await bob.click('button[aria-label="Cancel reply"]');
    // React offers every emoji at once; the one chosen leads next time.
    await bob.click('.msg-actions button[aria-label=React]');
    await bob.until(`document.querySelector('.sheet .emoji-picker')`);
    await sleep(200);
    await bob.shot('17c-emoji-picker');
    // It fits on the screen, and finds emoji by name.
    assert.ok(await bob.eval(`document.querySelector('.sheet').getBoundingClientRect().bottom <= innerHeight`));
    assert.equal(await bob.eval(`getComputedStyle(document.querySelector('.emoji-grid')).gridTemplateColumns.split(' ').length`), 8, 'eight emojis to a row');
    await bob.type('.emoji-picker input[type=search]', 'fox');
    await bob.until(`[...document.querySelectorAll('.emoji-scroll > div:not([hidden]) .emoji-grid button')].map((b) => b.textContent).join('') === '🦊'`);
    await bob.click('.emoji-grid button', '🦊');
    await bob.until(`document.querySelector('.msg:has(.msg-actions) .reactions')?.textContent === '🦊'`);
    await bob.click('.msg-actions button[aria-label=React]');
    await bob.until(`document.querySelector('.sheet .emoji-grid button')?.textContent === '🦊'`);
    await bob.eval(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
    await bob.click('button.fab');
    await bob.until(`document.querySelector('.sheet.popover[aria-label=New]')`);
    await bob.shot('18-menu');
    await bob.click('.sheet button', 'New group');
    await bob.until(`location.hash === '#/new-group' && !document.querySelector('.sheet')`);
    await bob.setDark(true);
    await bob.go('#/settings');
    await bob.until(`document.body.innerText.includes('Connected')`);
    await bob.shot('19-wide-settings-dark');
    await bob.setDark(false);

    // A page left open across a deploy offers to reload, in a dialog over
    // whatever screen is open.
    web.state.version = 'aaaaaa';
    await bob.reload();
    await bob.until(`document.querySelector('.bar .title')`);
    await bob.go('#/settings');
    web.state.version = 'bbbbbb';
    await bob.eval(`document.dispatchEvent(new Event('visibilitychange'))`);
    await bob.until(`document.querySelector('.sheet-backdrop.center .sheet[role=dialog]')?.innerText.includes('A new version')`);
    await bob.shot('19b-update');
    await bob.click('.sheet button', 'Reload');
    await bob.until(`document.querySelector('.bar .title') && !document.querySelector('.sheet')`, 15000);
    web.state.version = null;

    // Export: a readable HTML file through the share sheet (stubbed here).
    await alice.eval(`navigator.canShare = () => true;
      navigator.share = async ({ files }) => { window.exported = { name: files[0].name, html: await files[0].text() }; };`);
    await alice.go('#/settings');
    // The GIF cache can be emptied; GIPHY has them all.
    const cachedGifs = `new Promise((ok) => { const r = indexedDB.open(${JSON.stringify('qxp')}); r.onsuccess = () => { const c = r.result.transaction('gifs').objectStore('gifs').count(); c.onsuccess = () => ok(c.result); }; })`;
    assert.ok((await alice.eval(cachedGifs)) > 0);
    await alice.click('button', 'Clear GIF cache');
    await alice.click('.sheet-backdrop.center button', 'Clear GIF cache');
    await alice.until(`document.body.innerText.includes('GIF cache cleared.')`);
    assert.equal(await alice.eval(cachedGifs), 0);
    await alice.click('button', 'Export all chats');
    await alice.until(`window.exported`);
    const all = await alice.eval(`window.exported`);
    assert.match(all.name, /^qxp-chats-\d{4}-\d\d-\d\d\.html$/);
    assert.ok(all.html.includes('Hi Carol') && all.html.includes('&lt;b&gt;not bold&lt;/b&gt;') && !all.html.includes('<b>not bold'));
    // In the desktop app, Settings back up instead of exporting, and
    // speaks of the app, not a browser.
    await alice.eval(`void Object.defineProperty(window, 'qxpApp', { value: true, configurable: true })`);
    await alice.go('#/');
    await alice.go('#/settings');
    await alice.until(`document.body.innerText.includes('Back up all messages and files')`);
    const inApp = await alice.eval(`document.querySelector('.main').innerText`);
    assert.ok(!inApp.includes('Export all chats') && !/browser|home screen/i.test(inApp), inApp);
    assert.ok(inApp.includes('Restore a backup') && inApp.includes('from this app'));
    await alice.eval(`delete window.qxpApp`);
    // One chat exports from its info; nothing offers to remove it too.
    await alice.go('#/');
    await alice.click('a.row .name', 'Carol');
    await alice.until(`document.querySelector('.main .msg')`);
    await alice.eval(`window.exported = null; document.querySelector('.main .bar .title').click()`);
    await alice.click('button', 'Export chat');
    await alice.until(`window.exported?.name.startsWith('qxp-Carol-')`);
    assert.ok(!(await alice.eval(`document.body.innerText.includes('Export and remove')`)));

    // Removing Carol: from contact info, after a confirmation. She is gone
    // from the chats and the contacts.
    await alice.eval(`document.querySelector('.main .bar .title').click()`);
    await alice.click('button', 'Remove contact');
    await alice.until(`document.querySelector('.sheet-backdrop.center p')?.textContent.startsWith('Remove Carol?')`);
    await alice.click('.sheet-backdrop.center button', 'Remove contact');
    await alice.until(`location.hash === '#/'`);
    await alice.until(`![...document.querySelectorAll('a.row .name')].some((n) => n.textContent === 'Carol')`);
    await alice.go('#/contacts');
    await alice.until(`document.body.innerText.includes('Bob')`);
    assert.ok(!(await alice.eval(`document.querySelector('.main').innerText.includes('Carol')`)));
    // The second line is the stats, not a bio: messages, and since when.
    await alice.until(`[...document.querySelectorAll('.list .row .preview')].some((el) => /\\d+ messages/.test(el.textContent))`, 5000);
    await alice.go('#/');

    // Old messages go after the period this device keeps them, by when
    // they arrived; newer ones stay.
    const stored = `new Promise((ok) => { const r = indexedDB.open('qxp'); r.onsuccess = () => { const g = r.result.transaction('messages').objectStore('messages').getAll(); g.onsuccess = () => ok(g.result.map((m) => m.text)); }; })`;
    await alice.eval(`new Promise((ok) => { const r = indexedDB.open('qxp'); r.onsuccess = () => {
      const os = r.result.transaction('messages', 'readwrite').objectStore('messages');
      const g = os.getAll();
      g.onsuccess = () => { for (const m of g.result) if (m.text.startsWith('Hi Bob')) os.put({ ...m, received_at: Date.now() - 2 * 86400000 }); os.transaction.oncomplete = ok; };
    }; })`);
    const kept = await alice.eval(stored);
    const aged = kept.filter((t) => t.startsWith('Hi Bob')).length;
    assert.ok(aged > 0 && kept.length > aged);
    await alice.reload();
    await alice.go('#/settings');
    await alice.click('[aria-label="Delete messages older than"] button', '1 day');
    await alice.until(`document.querySelector('.sheet-backdrop.center p')`);
    assert.equal(await alice.eval(`document.querySelector('.sheet-backdrop.center p').textContent`), `Delete ${aged} ${aged === 1 ? 'message' : 'messages'} older than 1 day on this device now? Export first to keep a copy.`);
    await alice.click('.sheet-backdrop.center button', 'Delete');
    await alice.until(`document.body.innerText.includes('from this device.')`);
    const left = await alice.eval(stored);
    assert.equal(left.length, kept.length - aged);
    assert.ok(!left.some((t) => t.startsWith('Hi Bob')));
    await alice.click('[aria-label="Delete messages older than"] button', 'Never');
    await alice.until(`document.querySelector('[aria-label="Delete messages older than"] [aria-pressed=true]')?.textContent === 'Never'`);
    await alice.go('#/');

    // Bob leaves the group; the owner drops him, and he is not offered to
    // join again until a state lists him (§5.3). He unblocks Alice first, so
    // she hears that he left.
    await bob.go('#/');
    await bob.until(aliceRow);
    await bob.eval(`${aliceRow}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
    await bob.click('.sheet button', 'Unblock');
    await bob.until(`!document.querySelector('.sheet')`);
    await bob.click('a.row .name', 'Club');
    await bob.until(`document.querySelector('.main .bar .title')`);
    await bob.eval(`document.querySelector('.main .bar .title').click()`);
    await bob.click('button.row', 'Leave group');
    await bob.click('.sheet button', 'Leave group');
    await bob.eval(`history.back()`);
    await bob.until(`document.body.innerText.includes('You are no longer in this group.')`, 15000);
    assert.equal(await bob.eval(`document.querySelector('.banner button')`), null, 'no Join');
    await bob.go('#/');
    await bob.until(`document.body.innerText.includes('Club')`);
    assert.equal(await bob.eval(`document.querySelector('.invitation')`), null, 'no invitation');

    // No offline caching: pushes are off again, so after a reload no
    // service worker, and no caches.
    await alice.reload();
    await alice.until(`document.querySelector('.bar .title')`);
    await alice.until(`navigator.serviceWorker.getRegistrations().then((r) => r.length === 0)`);
    assert.equal(await alice.eval(`caches.keys().then((k) => k.length)`), 0);

    // A reaction this device fails to store shows an error, not silence.
    await alice.click('a.row .name', 'Bob');
    await alice.until(`document.querySelector('.msg.theirs .bubble')`);
    await alice.eval(`(() => {
      const put = IDBObjectStore.prototype.put;
      IDBObjectStore.prototype.put = function (v, k) {
        if (Object.keys(v?.reactions ?? {}).length) return (this.transaction.abort(), {});
        return put.call(this, v, k);
      };
    })()`);
    await alice.eval(`(() => {
      const b = [...document.querySelectorAll('.msg.theirs .bubble')].find((e) => !e.innerText.includes('Message deleted'));
      b.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 2, pointerType: 'mouse' }));
      b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    })()`);
    await alice.until(`document.querySelector('.sheet .react-pick button')`);
    await alice.eval(`document.querySelector('.sheet .react-pick button').click()`);
    await alice.until(`[...document.querySelectorAll('.toast')].some((t) => t.textContent.includes('Could not save on this device.'))`);
    // And stops the app until a reload: saving on past a failed save would
    // skip what it held.
    await alice.until(`document.body.innerText.includes('qxp could not save on this device')`);
    await alice.reload();
    // A commit queued behind a failed one does not land: it holds the state
    // the failed one advanced to, without its messages.
    const queued = await alice.eval(`(async () => {
      const { IdbStore } = await import('./src/store.js');
      const s = await IdbStore.open('qxp-commit-test');
      const put = IDBObjectStore.prototype.put;
      IDBObjectStore.prototype.put = function (v, k) {
        return v?.fail ? (this.transaction.abort(), {}) : put.call(this, v, k);
      };
      const first = s.commit(new Uint8Array([1]), [], [{ conversation: 'c', sender: 's', message_id: 'm', created_at: 0, fail: true }]).then(() => 'saved', () => 'failed');
      const second = s.commit(new Uint8Array([2]), []).then(() => 'saved', () => 'failed');
      const out = JSON.stringify([await first, await second, [...((await s.load()) ?? [])]]);
      IDBObjectStore.prototype.put = put;
      await s.destroy();
      return out;
    })()`);
    assert.equal(queued, '["failed","failed",[]]');
    // Destroying a store whose last transaction is still finishing waits for
    // it: closing the connection early blocks the delete, which then fails
    // as if another tab held the database.
    const destroyed = await alice.eval(`(async () => {
      const { IdbStore } = await import('./src/store.js');
      const s = await IdbStore.open('qxp-destroy-test');
      const commit = s.commit(new Uint8Array([1]), [{ conversation: 'c', sender: 's', message_id: 'm', created_at: 0, text: 'kept', reply_to: null }]);
      const reading = s.load();
      await Promise.all([commit, reading]);
      await s.destroy();
      return (await indexedDB.databases()).some((d) => d.name === 'qxp-destroy-test');
    })()`);
    assert.equal(destroyed, false);
    // A database from the first version (1) upgrades to this one keeping
    // what it holds, and takes what the later versions store.
    const upgraded = await alice.eval(`(async () => {
      await new Promise((ok, fail) => {
        const r = indexedDB.open('qxp-upgrade-test', 1);
        r.onupgradeneeded = () => {
          const db = r.result;
          db.createObjectStore('core').put(new Uint8Array([7]), 'state');
          db.createObjectStore('meta');
          const messages = db.createObjectStore('messages', { keyPath: ['sender', 'message_id'] });
          messages.createIndex('conversation', ['conversation', 'created_at']);
          messages.put({ conversation: 'c', sender: 's', message_id: 'm', created_at: 1, received_at: 1, text: 'kept', reply_to: null });
        };
        r.onsuccess = () => (r.result.close(), ok());
        r.onerror = () => fail(r.error);
      });
      const { IdbStore } = await import('./src/store.js');
      const s = await IdbStore.open('qxp-upgrade-test');
      await s.putFile('f', new Blob(['file']));
      await s.putTranscript('f', 'words');
      await s.putGif('g', new Blob(['gif']));
      await s.putGifThumb('g', new Blob(['still']));
      const out = JSON.stringify([
        [...((await s.load()) ?? [])],
        (await s.messages('c')).map((m) => m.text),
        await s.getTranscript('f'),
        await s.gifIds(),
        !!(await s.getGifThumb('g')),
        ['metrics', 'metrics-agg', 'metrics-start'].every((n) => s.db.objectStoreNames.contains(n)),
      ]);
      await s.destroy();
      return out;
    })()`);
    assert.equal(upgraded, '[[7],["kept"],"words",["g"],true,true]');
    // Performance metrics: a sample lands in the raw ring, its daily
    // aggregate keeps its metric key, and Copy logs names it. An hour, so
    // the metric outranks every real one in the log's top fifteen: the log
    // shows the fifteen slowest, and the journey's own are slow enough to
    // push a millisecond sample out.
    const metrics = JSON.parse(
      await alice.eval(`(async () => {
        const m = await import('./src/metrics.js');
        m.measure('test.metric', 3600000);
        await m.flushMetrics();
        const json = JSON.parse(await m.metricsJson());
        const raw = json.raw.filter((s) => s.n === 'test.metric');
        const agg = json.agg.filter((a) => typeof a.key === 'string' && a.key.startsWith('test.metric|'));
        const text = await m.metricsText();
        return JSON.stringify({
          raw: raw.length ? raw[raw.length - 1].ms : -1,
          agg: agg.length === 1 && agg[0].n === 1 && agg[0].max === 3600000,
          key: agg.length ? agg[0].key : '',
          text: text.some((l) => l.includes('test.metric 3600000/3600000 (1)')),
        });
      })()`),
    );
    assert.equal(metrics.raw, 3600000);
    assert.equal(metrics.agg, true);
    assert.match(metrics.key, /^test\.metric\|\d{4}-\d{2}-\d{2}$/);
    assert.equal(metrics.text, true);
    await alice.until(`document.querySelector('.bar .title')`);
    await alice.click('a.row .name', 'Bob');
    await alice.until(`document.querySelector('.composer:not([hidden]) textarea')`);

    // Small buttons take taps 44px across (style.css): just past the attach
    // button's 40px is still the button.
    assert.ok(await alice.eval(`(() => {
      const r = document.querySelector('.composer .attach').getBoundingClientRect();
      return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2 - 21)?.closest('.attach') !== null;
    })()`), 'a tap just past a small button misses it');

    // What is typed while a message is being sent stays: the box is emptied
    // before sending, not after.
    await alice.eval(`(() => {
      const t = document.querySelector('.composer textarea');
      t.value = 'sent first';
      t.dispatchEvent(new Event('input', { bubbles: true }));
      document.querySelector('button.send').click();
      t.value = 'typed meanwhile';
      t.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    await alice.until(`[...document.querySelectorAll('.msg.mine .text')].some((e) => e.textContent === 'sent first')`);
    assert.equal(await alice.eval(`document.querySelector('.composer textarea').value`), 'typed meanwhile');
    await alice.type('.composer textarea', '');

    // A file that fails to upload is kept, and the user asked to try again:
    // a recording exists nowhere else.
    await alice.eval(`(() => {
      const real = window.fetch;
      let fail = true;
      window.fetch = (url, init) => (fail && init?.method === 'PUT' && String(url).includes('/blobs/') ? ((fail = false), Promise.reject(new TypeError('offline'))) : real(url, init));
      const dt = new DataTransfer();
      dt.items.add(new File(['retry me'], 'retry.txt', { type: 'text/plain' }));
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await alice.until(`document.querySelector('.tray-item')`);
    await alice.click('.composer .send');
    await alice.until(`document.querySelector('.sheet')?.textContent.includes('Try again?')`);
    await alice.click('.sheet button', 'Try again');
    await alice.until(`[...document.querySelectorAll('.msg.mine .file-row')].some((e) => e.textContent.includes('retry.txt'))`);

    // A large file is sealed off the page's thread: the page keeps drawing.
    await alice.eval(`(() => {
      window.gap = 0;
      let last = performance.now();
      const tick = (now) => {
        window.gap = Math.max(window.gap, now - last);
        last = now;
        if (!window.stopTicks) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
      const dt = new DataTransfer();
      dt.items.add(new File([new Uint8Array(48 * 1024 * 1024)], 'big.bin', { type: 'application/octet-stream' }));
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await alice.until(`document.querySelector('.tray-item')`);
    await alice.click('.composer .send');
    await alice.until(`[...document.querySelectorAll('.msg.mine .file-row')].some((e) => e.textContent.includes('big.bin'))`, 60000);
    assert.ok((await alice.eval(`(window.stopTicks = true, window.gap)`)) < 500, 'the page froze while sealing');

    // Scrolling back adds the earlier page above, leaving the shown messages
    // as they are: rebuilding them all made each page slower than the last.
    await alice.eval(`(async () => {
      const { IdbStore } = await import('./src/store.js');
      const s = await IdbStore.open();
      const conversation = location.hash.split('/')[2];
      const first = (await s.allMessages()).filter((m) => m.conversation === conversation).sort((a, b) => a.created_at - b.created_at)[0];
      const at = (i) => first.created_at - (250 - i) * 3600000;
      await s.putMessages(Array.from({ length: 250 }, (_, i) => ({ conversation, sender: first.sender, message_id: 'old' + i, created_at: at(i), received_at: at(i), text: 'old ' + i, reply_to: null })));
      s.db.close();
    })()`);
    await alice.reload();
    await alice.until(`document.querySelectorAll('.msg').length >= 100`);
    const earlier = `(async () => {
      const sc = document.querySelector('.scroll.chat');
      sc.scrollTop = 0;
      sc.dispatchEvent(new Event('scroll'));
      await new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
    })()`;
    await alice.eval(earlier);
    await alice.eval(`window.kept = document.querySelector('.msg'); window.shown = document.querySelectorAll('.msg').length`);
    await alice.eval(earlier);
    assert.ok(await alice.eval(`window.kept.isConnected && document.querySelectorAll('.msg').length > window.shown`), 'the shown messages were rebuilt');
    const days = await alice.eval(`[...document.querySelectorAll('.messages > .day')].map((d) => d.textContent)`);
    assert.equal(new Set(days).size, days.length, `a day shown twice: ${days}`);

    // Sent while scrolled up, a photo brings the feed to the bottom, as a text does.
    await alice.eval(`(() => { const s = document.querySelector('.scroll.chat'); s.scrollTop = s.scrollHeight / 2; })()`);
    await sleep(200);
    const sentImages = await alice.eval(`document.querySelectorAll('.msg.mine img.media').length`);
    await alice.eval(`(async () => {
      const c = new OffscreenCanvas(400, 300);
      c.getContext('2d').fillRect(0, 0, 400, 300);
      const dt = new DataTransfer();
      dt.items.add(new File([await c.convertToBlob({ type: 'image/jpeg' })], 'up.jpg', { type: 'image/jpeg' }));
      const input = document.querySelector('.composer input[capture]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await alice.until(`document.querySelectorAll('.msg.mine img.media').length > ${sentImages}`, 15000);
    // The composer's upload line goes away in the same frame: it must not
    // put the feed back where it was.
    await sleep(500);
    assert.ok(await alice.eval(`(() => { const s = document.querySelector('.scroll.chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`), 'a photo sent while scrolled up left the feed up');
    // So does a text: one rule for every kind (chat.js update).
    await alice.eval(`(() => { const s = document.querySelector('.scroll.chat'); s.scrollTop = s.scrollHeight / 2; })()`);
    await sleep(200);
    await alice.type('.composer textarea', 'from up there');
    await alice.click('button.send');
    await alice.until(`(() => { const s = document.querySelector('.scroll.chat'); return [...document.querySelectorAll('.msg.mine')].at(-1).textContent.includes('from up there') && s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`, 5000);
    // Its row grows in from nothing; once grown, the feed is still at the bottom.
    await sleep(500);
    assert.ok(await alice.eval(`(() => { const s = document.querySelector('.scroll.chat'); return s.scrollHeight - s.scrollTop - s.clientHeight < 2; })()`), 'the sent row growing in left the feed above the bottom');

    // A photo bigger than a photo goes at most 2048 pixels on its longer
    // side: 3000×2000 arrives as 2048×1365.
    await alice.eval(`(async () => {
      const c = new OffscreenCanvas(3000, 2000);
      const g = c.getContext('2d');
      g.fillStyle = 'teal';
      g.fillRect(0, 0, 3000, 2000);
      const dt = new DataTransfer();
      dt.items.add(new File([await c.convertToBlob({ type: 'image/jpeg' })], 'big.jpg', { type: 'image/jpeg' }));
      const input = document.querySelector('.composer input[type=file]');
      input.files = dt.files;
      input.dispatchEvent(new Event('change'));
    })()`);
    await alice.until(`document.querySelectorAll('.tray-item').length === 1`, 15000);
    await alice.click('.composer .send');
    await alice.until(`[...document.querySelectorAll('.msg.mine img.media')].at(-1)?.naturalWidth === 2048`, 20000);
    assert.deepEqual(
      await alice.eval(`(() => { const i = [...document.querySelectorAll('.msg.mine img.media')].at(-1); return [i.naturalWidth, i.naturalHeight]; })()`),
      [2048, 1365],
    );
    // photo() itself: a photo that fits is sent as it is, and so are a GIF,
    // an animated WebP, an unreadable file, and a HEIC nothing can read; a
    // photo that does not fit leaves as a smaller WebP.
    assert.deepEqual(
      await alice.eval(`(async () => {
        const { photo } = await import('./src/ui.js');
        const jpeg = async (w, h) => { const c = new OffscreenCanvas(w, h); const g = c.getContext('2d'); g.fillStyle = 'gray'; g.fillRect(0, 0, w, h); return c.convertToBlob({ type: 'image/jpeg' }); };
        const out = [];
        const small = new File([await jpeg(64, 48)], 'small.jpg', { type: 'image/jpeg' });
        const gif = new File(['GIF89a'], 'a.gif', { type: 'image/gif' });
        const animated = new File(['RIFF\\u0000\\u0000\\u0000\\u0000WEBPANIM'], 'a.webp', { type: 'image/webp' });
        const junk = new File(['not a picture'], 'x.jpg', { type: 'image/jpeg' });
        const heic = new File(['not a picture either'], 'IMG.HEIC', { type: '' });
        out.push(await photo(small) === small, await photo(gif) === gif, await photo(animated) === animated, await photo(junk) === junk, await photo(heic) === heic);
        const big = new File([await jpeg(2500, 1000)], 'big.jpg', { type: 'image/jpeg' });
        const shrunk = await photo(big);
        out.push(shrunk.type, shrunk.name, shrunk.size < big.size);
        return out;
      })()`),
      [true, true, true, true, true, 'image/webp', 'big.webp', true],
    );

    // With the desktop app's keyring key (crates/qxp-app), a plain state
    // saved before is read, then saved sealed; without the key it fails
    // instead of starting over.
    const crypt = await alice.eval(`(async () => {
      const { IdbStore } = await import('./src/store.js');
      const { seal_state, open_state } = await import('./pkg/qxp_wasm.js');
      const key = new Uint8Array(32).fill(7);
      const crypt = { seal: (s) => seal_state(key, s), open: (s) => open_state(key, s) };
      const plain = await IdbStore.open('crypt-test');
      await plain.commit(new Uint8Array([1, 2, 3]), []);
      plain.db.close();
      const s = await IdbStore.open('crypt-test', crypt);
      const before = [...(await s.load())];
      await s.commit(new Uint8Array([4, 5, 6]), []);
      const raw = await new Promise((r) => { const q = s.db.transaction('core').objectStore('core').get('state'); q.onsuccess = () => r(q.result); });
      const after = [...(await s.load())];
      s.db.close();
      const other = await IdbStore.open('crypt-test');
      const locked = await other.load().then(() => 'opened', (e) => e.message.startsWith('qxp saved this profile encrypted'));
      other.db.close();
      return { before, sealed: raw.sealed?.length === 12 + 3 + 16, after, locked };
    })()`);
    assert.deepEqual(crypt, { before: [1, 2, 3], sealed: true, after: [4, 5, 6], locked: true });
  } catch (e) {
    for (const p of pages) console.log(p.logs.join('\n'));
    throw e;
  } finally {
    web.close();
    await Promise.all([browser.close(), relay.close()]);
  }
});

// A relay that mints invites (`SPEC.md` §2.1) needs none from anyone: the
// app takes one from it, when the user joins. The app is served over https
// here, as deployed: it asks for an invite only on a secure origin, so a
// record's origin is one.
test('a profile at a relay that mints invites needs no invitation', { skip: !chrome && 'no Chromium found; set QXP_CHROME' }, async () => {
  const relay = await startRelay({ openInvites: true });
  const web = await serveWeb(relay, { tls: true });
  relay.origin = web.origin;
  const browser = await launch(chrome, { ignoreCertificateErrors: true });
  const pages = [];
  try {
    const eve = await browser.page('eve', web.url);
    pages.push(eve);
    await eve.until(`document.body.innerText.includes('Create a profile')`);
    // One way to make a profile, with no separate "join the demo" door.
    assert.equal(await eve.eval(`/\\bdemo\\b|join/i.test([...document.querySelectorAll('main.onboarding button')].map((b) => b.textContent).join(' | '))`), false);
    await spaced(eve);
    await eve.click('button', 'Create a profile');
    await eve.until(`document.querySelectorAll('.phrase li').length === 12`);
    await eve.eval(`document.getElementById('wrote').click()`);
    await eve.click('button', 'Continue');
    // The paste box stays hidden once the relay says it mints invites, and
    // no invite is minted until the user joins.
    await eve.until(`document.querySelector('textarea')?.hidden && !document.querySelector('button.primary').disabled`);
    assert.equal(await eve.eval(`document.body.innerText.includes('Paste the invitation')`), false);
    await spaced(eve);
    await eve.type('input[type=text]', 'Eve');
    await eve.click('button', 'Join');
    await eve.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`, 15000);
    await eve.shot('12-open-invite-joined');

    // An invitation link a phone scanned is used as it is: the relay's own
    // invite is not asked for on top, and the inviter comes back as a contact.
    await eve.go('#/invite');
    await eve.until(`document.querySelector('textarea.key')?.value.length > 40`);
    const invitation = await eve.eval(`document.querySelector('textarea.key').value`);
    const frank = await browser.page('frank', inviteLink(web.url, invitation));
    pages.push(frank);
    await frank.click('button', 'Create a profile');
    await frank.until(`document.querySelectorAll('.phrase li').length === 12`);
    await frank.eval(`document.getElementById('wrote').click()`);
    await frank.click('button', 'Continue');
    await frank.until(`document.querySelector('textarea')?.value.length > 40 && !document.querySelector('textarea').hidden`);
    assert.equal(await frank.eval(`document.querySelector('textarea').value`), invitation);
    await frank.type('input[type=text]', 'Frank');
    await frank.click('button', 'Join');
    await frank.until(`[...document.querySelectorAll('a.row .name')].some((e) => e.textContent === 'Eve')`, 15000);
    await eve.go('#/');
    await eve.until(`[...document.querySelectorAll('a.row .name')].some((e) => e.textContent === 'Frank')`, 15000);
    await frank.shot('12b-scanned-invite-on-open-relay');

  } catch (e) {
    for (const p of pages) console.log(p.logs.join('\n'));
    throw e;
  } finally {
    web.close();
    await Promise.all([browser.close(), relay.close()]);
  }
});

// With the hour's new mailboxes used up, the relay refuses to mint an invite
// (429, `SPEC.md` §2.1): the invitation is asked for by hand instead, with
// the refusal on screen, and no second mint is tried.
test('a relay that refuses to mint leaves the invitation to be pasted', { skip: !chrome && 'no Chromium found; set QXP_CHROME' }, async () => {
  const relay = await startRelay({ openInvites: true, newUsersPerHour: 2 });
  const web = await serveWeb(relay, { tls: true });
  relay.origin = web.origin;
  const browser = await launch(chrome, { ignoreCertificateErrors: true });
  const pages = [];
  try {
    const eve = await browser.page('eve', web.url);
    const pam = await browser.page('pam', web.url);
    pages.push(eve, pam);
    for (const p of [eve, pam]) {
      await p.until(`document.body.innerText.includes('Create a profile')`);
      await p.click('button', 'Create a profile');
      await p.until(`document.querySelectorAll('.phrase li').length === 12`);
      await p.eval(`document.getElementById('wrote').click()`);
      await p.click('button', 'Continue');
      await p.until(`document.querySelector('button.primary') && !document.querySelector('button.primary').disabled`);
    }
    // Eve's mint and her mailbox take the hour's two new users up.
    await eve.type('input[type=text]', 'Eve');
    await eve.click('button', 'Join');
    await eve.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`, 15000);
    // Pam's mint is refused: the refusal shows, and the paste box is back.
    await pam.until(`document.querySelector('textarea').hidden`);
    await pam.type('input[type=text]', 'Pam');
    await pam.click('button', 'Join');
    await pam.until(`document.querySelector('textarea') && !document.querySelector('textarea').hidden`);
    assert.equal(await pam.eval(`document.querySelector('.status, .error')?.textContent`), 'This relay is full for now. Try again later.');
    assert.equal(await pam.eval(`document.body.innerText.includes('Paste the invitation someone sent you.')`), true);
    await spaced(pam);
    // A provisioning record pasted then joins.
    await pam.type('textarea', relay.record(web.origin));
    await pam.click('button', 'Join');
    await pam.until(`document.querySelector('.bar .title')?.textContent === 'Chats'`, 15000);
    await pam.shot('13-mint-refused');
  } catch (e) {
    for (const p of pages) console.log(p.logs.join('\n'));
    throw e;
  } finally {
    web.close();
    await Promise.all([browser.close(), relay.close()]);
  }
});

// A boot that fails shows the way out: a reload first, and a start over that
// says plainly it wipes this device. A device with no profile saved has
// nothing to wipe, so it is not offered one.
test('a failed boot offers a reload, and a start over only where a profile is', { skip: !chrome && 'no Chromium found; set QXP_CHROME' }, async () => {
  const relay = await startRelay();
  const web = await serveWeb(relay);
  relay.origin = web.origin;
  const browser = await launch(chrome);
  const p = await browser.page('boot', web.url);
  try {
    await p.until(`document.body.innerText.includes('Create a profile')`);
    // A profile, made this far: its state is saved, then broken.
    await p.click('button', 'Create a profile');
    await p.until(`document.querySelectorAll('.phrase li').length === 12`);
    // The profile is saved when the phrase shows (Engine.create persists it).
    const saved = `new Promise((ok) => {
      const r = indexedDB.open('qxp');
      r.onsuccess = () => {
        const g = r.result.transaction('core').objectStore('core').getKey('state');
        g.onsuccess = () => (r.result.close(), ok(g.result !== undefined));
      };
    })`;
    await p.eval(`new Promise((ok, fail) => {
      const r = indexedDB.open('qxp');
      r.onsuccess = () => {
        const tx = r.result.transaction('core', 'readwrite');
        tx.objectStore('core').put(new Uint8Array([0, 1, 2, 3]), 'state');
        tx.oncomplete = () => (r.result.close(), ok());
        tx.onerror = () => fail(tx.error);
      };
    })`);
    await p.reload();
    await p.until(`document.body.innerText.includes('qxp could not start')`);
    await spaced(p);
    await p.shot('14-boot-failed');
    // Reload is the highlighted way out; Start over is a plain button under
    // the warning that says what it costs.
    assert.deepEqual(
      await p.eval(`[...document.querySelectorAll('main.onboarding .button')].map((b) => [b.textContent, b.className])`),
      [['Reload', 'button primary wide'], ['Start over on this device', 'button wide']],
    );
    const warning = await p.eval(`document.querySelector('.wipe-warning')?.textContent`);
    assert.match(warning, /wipes this device/);
    assert.match(warning, /recovery phrase/);
    // The prompt says the same; answering no deletes nothing.
    await p.eval(`window.confirm = (m) => ((window.asked = m), false)`);
    await p.click('main.onboarding .button', 'Start over');
    await sleep(100);
    assert.match(await p.eval(`window.asked`), /wipes this device[\s\S]*recovery phrase/);
    assert.equal(await p.eval(saved), true);
    // Answering yes wipes this device: the welcome screen is back.
    await p.eval(`window.confirm = () => true`);
    await p.click('main.onboarding .button', 'Start over');
    await p.until(`document.body.innerText.includes('Create a profile')`);
    assert.equal(await p.eval(saved), false);
    // No profile saved: a boot that fails (here, a store without `core`)
    // says so and offers the reload only, with no wipe to warn about.
    await p.eval(`(async () => {
      await new Promise((ok, fail) => {
        const r = indexedDB.deleteDatabase('qxp');
        r.onsuccess = ok; r.onerror = () => fail(r.error); r.onblocked = () => fail(new Error('blocked'));
      });
      await new Promise((ok, fail) => {
        const r = indexedDB.open('qxp', 9);
        r.onupgradeneeded = () => r.result.createObjectStore('meta');
        r.onsuccess = () => (r.result.close(), ok()); r.onerror = () => fail(r.error);
      });
    })()`);
    await p.reload();
    await p.until(`document.body.innerText.includes('qxp could not start')`);
    await spaced(p);
    assert.deepEqual(
      await p.eval(`[...document.querySelectorAll('main.onboarding .button')].map((b) => [b.textContent, b.className])`),
      [['Reload', 'button primary wide']],
    );
    assert.equal(await p.eval(`document.querySelector('.wipe-warning')`), null);
  } catch (e) {
    console.log(p.logs.join('\n'));
    throw e;
  } finally {
    web.close();
    await Promise.all([browser.close(), relay.close()]);
  }
});
