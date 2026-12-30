// Gate for qxp-wasm and the web adapter: the qxp-cli scenarios through the
// Engine (with an in-memory store) under Node, against a real qxp-relay
// process. Run with scripts/test-web.sh.

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, mkdtempSync } from 'node:fs';
import { execFileSync, spawn } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BackupEncoder, b64_encode, initSync, invite_record, seal_blob } from '../pkg/qxp_wasm.js';
import { Engine } from '../src/engine.js';
import { MemoryStore } from '../src/store.js';
import { KEEP, Model } from '../src/model.js';
import { waitForRelay } from './cdp.mjs';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

const RELAY = new URL('../../target/debug/qxp-relay', import.meta.url).pathname;
const dir = mkdtempSync(join(tmpdir(), 'qxp-web-gate-'));
const db = join(dir, 'relay.db');
const port = 20000 + Math.floor(Math.random() * 10000);
const origin = `https://127.0.0.1:${port}`;
// No rate limits: the tests make many mailboxes (§2.1, §2.3).
const noLimits = { ...process.env, QXP_NEW_USERS_PER_HOUR: '0', QXP_MSGS_PER_MINUTE: '0' };
const relay = spawn(RELAY, ['serve', '--db', db, '--listen', `127.0.0.1:${port}`], { stdio: 'inherit', env: noLimits });
after(() => relay.kill());

/** The relay serves plain http locally; origins stay https (§2.1). */
const local = (url) => url.replace(/^https:/, 'http:');

const opts = { plainHttp: true };
const record = () => execFileSync(RELAY, ['provision', '--db', db, '--origin', origin]).toString().trim();

class Device {
  /** @param {Engine} engine */
  constructor(engine) {
    this.store = engine.store;
    this.invite = null;
    this.failures = [];
    this.failureKinds = [];
    this.attach(engine);
  }

  attach(engine) {
    this.engine = engine;
    // No model here: changes are applied by the tests that load one.
    engine.applyChanges = () => [];
    engine.on((e) => {
      if (e.type === 'invite_ready') this.invite = e.invite;
      else if (e.type === 'request_failed') {
        this.failures.push(e.status);
        this.failureKinds.push(e.kind);
      }
    });
  }

  static async create() {
    return new Device(await Engine.create(new MemoryStore(), opts));
  }

  static async recover(phrase) {
    return new Device(await Engine.recover(new MemoryStore(), phrase, origin, opts));
  }

  /** Sends and reads until quiet, then reopens from the store as an app
   * restart would. */
  async sync() {
    await this.engine.sync();
    this.attach(await Engine.open(this.store, opts));
    return this;
  }

  get state() {
    return this.engine.state;
  }

  /** Texts of a conversation, oldest first, as "sender-name: text". */
  async texts(conversation) {
    const st = this.state;
    const name = (k) => (k === st.profile ? 'me' : st.peers.find((p) => p.profile === k)?.name ?? k);
    return (await this.store.messages(conversation)).map((m) => `${name(m.sender)}: ${m.notice ? JSON.stringify(m.notice) : m.text}`);
  }
}

test('a transcript finished after its file was dropped is not kept', async () => {
  const store = new MemoryStore();
  const engine = await Engine.create(store, opts);
  await store.putFile('v', new Blob(['audio']));
  let started;
  const reading = new Promise((r) => (started = r));
  let finish;
  const text = engine.transcript({ id: 'v', url: '', key: '', size: 5, type: 'audio/webm', voice: true }, () => (started(), new Promise((r) => (finish = r))));
  await reading;
  await engine.dropFiles(['v']);
  finish('hello');
  assert.equal(await text, 'hello');
  assert.equal(await store.getTranscript('v'), undefined);
});

/** Two new profiles, contacts of each other, and their conversation. */
async function pair() {
  await waitForRelay(origin);
  const a1 = await Device.create();
  await a1.engine.provision(record());
  await a1.sync();
  const b1 = await Device.create();
  await b1.engine.provision(record());
  await b1.sync();
  await a1.engine.createInvite();
  await a1.sync();
  await b1.engine.acceptInvite(a1.invite);
  await b1.sync();
  await a1.sync();
  await b1.sync();
  return /** @type {const} */ ([a1, b1, a1.state.peers[0].conversation]);
}

test('the engine reports the relay going down and back', async () => {
  await waitForRelay(origin);
  const engine = await Engine.create(new MemoryStore(), opts);
  /** @type {boolean[]} */
  const events = [];
  engine.on((e) => e.type === 'down' && events.push(e.down));
  const realFetch = globalThis.fetch;
  globalThis.fetch = () => Promise.resolve(new Response('{}', { status: 503 }));
  try {
    await engine.provision(record());
    await until(() => events.length === 1);
    assert.deepEqual(events, [true]);
    assert.equal(engine.down, true);
    globalThis.fetch = realFetch;
    await engine.sync();
    await until(() => events.length === 2);
    assert.deepEqual(events, [true, false]);
    assert.equal(engine.down, false);
  } finally {
    globalThis.fetch = realFetch;
    engine.close();
  }
});

test('a long file name is cut before the upload, and a damaged file is fetched once', async () => {
  const [a1, b1, dm] = await pair();
  // 264 bytes: over the bound (§0.2), so cut, keeping the extension.
  await b1.engine.sendFile(dm, new Blob([new Uint8Array(100)]), { type: 'application/pdf', name: 'é'.repeat(130) + '.pdf' });
  await b1.sync();
  const [sent] = (await b1.store.messages(dm)).map((m) => m.file);
  assert.ok(sent.name.endsWith('….pdf') && new TextEncoder().encode(sent.name).length <= 256, sent.name);
  // Bob passes on a reference of the wrong size: Alice's copy is damaged.
  await b1.store.deleteFiles([sent.id]);
  await b1.engine.forwardFile(dm, { ...sent, size: sent.size + 1 });
  await b1.sync();
  const fetches = [];
  const real = globalThis.fetch;
  globalThis.fetch = (url, init) => (String(url).includes('/v0/blobs/') && fetches.push(url), real(url, init));
  try {
    await a1.sync();
    // Alice kept the good copy, under the same blob ID: drop it.
    await a1.store.deleteFiles([sent.id]);
    const damaged = (await a1.store.messages(dm)).at(-1).file;
    await a1.engine.loadFile(damaged).catch(() => {});
    assert.equal(a1.engine.fileError(damaged), 'This file is damaged.');
    const before = fetches.length;
    a1.engine.kick();
    await new Promise((r) => setTimeout(r, 300));
    assert.equal(fetches.length, before, 'a damaged file was fetched again');
  } finally {
    globalThis.fetch = real;
  }
});

test('a failed save stops the engine, so no message is skipped', async () => {
  const [a1, b1, dm] = await pair();
  await b1.engine.sendText(dm, 'one');
  await b1.sync();
  await a1.sync();
  await b1.engine.sendText(dm, 'two');
  await b1.sync();
  // Alice's next save fails, as on a full disk; then she sends.
  const commit = a1.store.commit.bind(a1.store);
  let fail = true;
  a1.store.commit = (...args) => (fail ? ((fail = false), Promise.reject(new Error('QuotaExceededError'))) : commit(...args));
  await assert.rejects(a1.engine.sync());
  await assert.rejects(a1.engine.sendText(dm, 'three'));
  // A reload starts from the last good save and reads "two" again.
  a1.attach(await Engine.open(a1.store, opts));
  await a1.sync();
  assert.deepEqual((await a1.store.messages(dm)).map((m) => m.text), ['one', 'two']);
});

test('two profiles with two devices each', async () => {
  await waitForRelay(origin);

  const a1 = await Device.create();
  const phraseA = a1.engine.recoveryPhrase();
  await a1.engine.provision(record());
  await a1.sync();
  await a1.engine.setProfile('alice', null);
  await a1.sync();

  const b1 = await Device.create();
  const phraseB = b1.engine.recoveryPhrase();
  await b1.engine.provision(record());
  await b1.sync();
  await b1.engine.setProfile('bob', null);
  await b1.sync();
  const b2 = await (await Device.recover(phraseB)).sync();
  assert.equal(b2.state.name, 'bob');

  // Handshake.
  await a1.engine.createInvite();
  await a1.sync();
  assert.ok(a1.invite, 'invite ready');
  const alice = await b1.engine.acceptInvite(a1.invite);
  await b1.sync();
  await a1.sync();
  await b1.sync();
  await b2.sync();
  const bob = b1.state.profile;
  assert.equal(alice, a1.state.profile);
  assert.deepEqual(a1.state.peers.map((p) => [p.profile, p.name, p.can_send]), [[bob, 'bob', true]]);
  assert.deepEqual(b2.state.peers.map((p) => [p.profile, p.name, p.can_send]), [[alice, 'alice', true]]);

  // Direct messages, seen on every device of both sides.
  const dmB = b1.state.peers[0].conversation;
  const dmA = a1.state.peers[0].conversation;
  assert.equal(dmA, dmB);
  await b1.engine.sendText(dmB, 'hi alice');
  await b1.sync();
  await a1.sync();
  const first = (await a1.store.messages(dmA))[0].message_id;
  await a1.engine.sendText(dmA, 'hi bob', first);
  await a1.sync();
  await b2.sync();
  await b2.engine.sendText(dmB, "from bob's phone");
  await b2.sync();
  await a1.sync();
  await b1.sync();
  const dm = ['me: hi alice', 'alice: hi bob', "me: from bob's phone"];
  assert.deepEqual(await b1.texts(dmB), dm);
  assert.deepEqual(await b2.texts(dmB), dm);
  assert.deepEqual(await a1.texts(dmA), ['bob: hi alice', 'me: hi bob', "bob: from bob's phone"]);
  // The model runs without a browser: it applies an edit of Bob's. On its
  // own engine, closed after, so nothing it does outlives the test.
  const viewer = await Engine.open(a1.store, opts);
  const model = await Model.load(viewer);
  const [hi] = await a1.store.messages(dmA);
  const [edited] = await viewer.applyChanges([{ kind: 'edit', conversation: dmA, sender: hi.sender, target: hi.message_id, created_at: hi.created_at + 1, text: 'hi alice!' }]);
  assert.equal(edited?.text, 'hi alice!');
  assert.equal(model.message(dmA, hi.sender, hi.message_id)?.text, 'hi alice!');
  viewer.close();
  const reply = (await b2.store.messages(dmB)).find((m) => m.text === 'hi bob');
  assert.equal(reply.reply_to, first);

  // Files (§2.4): Bob's phone sends a voice message; Alice fetches it.
  const voice = new Blob([new Uint8Array(70_000).map((_, i) => i % 251)], { type: 'audio/webm' });
  await b2.engine.sendFile(dmB, voice, { type: 'audio/webm', voice: true, duration: 4200 }, 'listen');
  await b2.sync();
  await a1.sync();
  const got = (await a1.store.messages(dmA)).at(-1);
  assert.equal(got.text, 'listen');
  assert.deepEqual([got.file.type, got.file.size, got.file.voice, got.file.duration], ['audio/webm', 70_000, true, 4200]);
  assert.equal(a1.engine.fileUrl(got.file), null);
  await a1.engine.loadFile(got.file);
  assert.ok(a1.engine.fileUrl(got.file));
  const kept = await a1.store.getFile(got.file.id);
  assert.deepEqual(new Uint8Array(await kept.arrayBuffer()), new Uint8Array(await voice.arrayBuffer()));
  // A blob that is not the file's fails, and says so.
  const wrong = { ...got.file, id: got.file.id.replace(/^./, (c) => (c === 'A' ? 'B' : 'A')) };
  await assert.rejects(a1.engine.loadFile(wrong), /no longer on the relay/);

  // Forwarding a file uploads this device's copy again, so it outlives the
  // original blob. Bob's laptop cannot reach the relay's blobs when it
  // arrives; it fetches the file later, without opening the chat.
  await a1.engine.forwardFile(dmA, got.file, 'again');
  await a1.sync();
  const realFetch = globalThis.fetch;
  globalThis.fetch = (url, init) => (String(url).includes('/blobs/') ? Promise.reject(new Error('offline')) : realFetch(url, init));
  await b1.sync();
  const fwd = (await b1.store.messages(dmB)).at(-1);
  assert.deepEqual([fwd.text, fwd.forwarded], ['again', true]);
  assert.notEqual(fwd.file.id, got.file.id);
  await assert.rejects(b1.engine.loadFile(fwd.file), /reach/);
  globalThis.fetch = realFetch;
  assert.equal(await b1.store.getFile(fwd.file.id), undefined);
  await b1.engine.fetchMissingFiles();
  for (let i = 0; i < 50 && !(await b1.store.getFile(fwd.file.id)); i++) await new Promise((r) => setTimeout(r, 20));
  const copy = await b1.store.getFile(fwd.file.id);
  assert.deepEqual(new Uint8Array(await copy.arrayBuffer()), new Uint8Array(await voice.arrayBuffer()));

  // Recovery: Alice's second device gets her peers back by device sync.
  const a2 = await (await Device.recover(phraseA)).sync();
  await a1.sync();
  await a2.sync();
  assert.deepEqual(a2.state.peers.map((p) => p.name), ['bob']);
  await a2.engine.sendText(dmA, 'new laptop');
  await a2.sync();
  await b1.sync();
  await a1.sync();
  assert.equal((await b1.texts(dmB)).at(-1), 'alice: new laptop');
  assert.equal((await a1.texts(dmA)).at(-1), 'me: new laptop');

  // Group: created on Alice's laptop, joined on Bob's phone.
  const gid = await a2.engine.createGroup('club', [bob]);
  await a2.sync();
  await b1.sync();
  await b2.sync();
  assert.equal(b2.state.groups[0].status, 'pending');
  await b2.engine.joinGroup(gid);
  await b2.sync();
  await a1.sync();
  await a2.sync();
  await b1.sync();
  assert.equal(b1.state.groups[0].status, 'joined');
  await b1.engine.sendText(gid, 'hello club');
  await b1.sync();
  await a1.sync();
  await a1.engine.sendText(gid, 'welcome');
  await a1.sync();
  for (const d of [a2, b2]) {
    await d.sync();
    // Bob's joining is a notice, stored like a message on every device (§5.3).
    const bob = b1.state.profile;
    assert.deepEqual((await d.texts(gid)).map((t) => t.split(': ')[1]), [JSON.stringify([{ kind: 'joined', profile: bob }]), 'hello club', 'welcome']);
  }

  // Block: Alice's phone blocks Bob; the relay refuses his next message.
  await a1.engine.setBlocked(bob, true);
  await a1.sync();
  await a2.sync();
  assert.equal(a2.state.peers[0].blocked, true);
  await b2.engine.sendText(dmB, 'are you there?');
  await b2.sync();
  assert.deepEqual(b2.failures, [401]);
  await a1.sync();
  await a2.sync();
  for (const d of [a1, a2]) assert.equal((await d.texts(dmA)).at(-1), 'me: new laptop');
});

test('a refused invitation leaves nothing queued and retries cleanly', async () => {
  await waitForRelay(origin);
  const a = await Device.create();
  await a.engine.provision(record());
  await a.sync();
  await a.engine.setProfile('Alice', null);
  await a.sync();
  await a.engine.createInvite();
  await a.sync();
  const usedInvite = a.invite;

  const used = await Device.create();
  await used.engine.provision(usedInvite);
  await used.sync();

  // A second profile on the used invite: only CreateMailbox is refused.
  const b = await Device.create();
  await b.engine.provision(usedInvite);
  await b.sync();
  assert.deepEqual(b.failures, [409]);
  assert.equal(b.state.relay.ready, false);

  // Retrying with a valid invitation on the same relay works with no 401s.
  await a.engine.createInvite();
  await a.sync();
  await b.engine.provision(a.invite);
  await b.sync();
  assert.equal(b.state.relay.ready, true);
  assert.deepEqual(b.failures, [409]);

  // Provisioning twice before the first attempt drains creates one mailbox.
  const c = await Device.create();
  await a.engine.createInvite();
  await a.sync();
  await Promise.all([c.engine.provision(a.invite), c.engine.provision(a.invite)]);
  await c.sync();
  assert.equal(c.state.relay.ready, true);
  assert.deepEqual(c.failures, []);
});

test('rescanning a used invitation is an invitation refusal', async () => {
  await waitForRelay(origin);
  const [a, b] = await pair();
  await b.engine.sendText(a.state.peers[0].conversation, 'hi');
  await b.sync();
  await a.sync();
  b.failures.length = 0;
  b.failureKinds.length = 0;
  await b.engine.acceptInvite(a.invite);
  await b.sync();
  await a.sync();
  assert.deepEqual(b.failures, [401]);
  assert.deepEqual(b.failureKinds, ['invitation']);
  assert.equal(b.state.peers.find((p) => p.profile === a.state.profile)?.can_send, true);
});

test('background loops deliver without explicit syncs', async () => {
  await waitForRelay(origin);
  const a = await Device.create();
  const b = await Device.create();
  await a.engine.provision(record());
  await b.engine.provision(record());
  a.engine.start();
  b.engine.start();
  await until(() => a.state.relay?.ready && b.state.relay?.ready);
  await a.engine.createInvite();
  await until(() => a.invite);
  await b.engine.acceptInvite(a.invite);
  await until(() => a.state.peers[0]?.can_send === true && b.state.peers[0]?.can_send === true);
  const conv = a.state.peers[0].conversation;
  // Bob is waiting in a long poll; the message wakes it at once.
  const sent = Date.now();
  await a.engine.sendText(conv, 'live');
  await until(async () => (await b.texts(conv)).at(-1)?.endsWith(': live'));
  assert.ok(Date.now() - sent < 5000);
  // In the background with pushes on, Bob stops reading, so his relay
  // pushes him (§6); back again, he reads what came meanwhile.
  b.engine.away();
  await a.engine.sendText(conv, 'while away');
  await new Promise((r) => setTimeout(r, 500));
  assert.ok(!(await b.texts(conv)).at(-1).endsWith(': while away'));
  b.engine.back();
  await until(async () => (await b.texts(conv)).at(-1)?.endsWith(': while away'));
  a.engine.close();
  b.engine.close();
});

/** localStorage for the Model under Node, which has none. */
function memoryStorage() {
  const m = new Map();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k) };
}

/** Waits until `f()` is true, for at most `ms`. */
async function until(f, ms = 10000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((r) => setTimeout(r, 20))) if (await f()) return;
  throw new Error(`timed out: ${f}`);
}

test('history moves from one device to another, with files, merged and not unread (§5.5)', async () => {
  globalThis.localStorage = memoryStorage();
  const [a1, b1, dm] = await pair();
  const bob = b1.state.profile;
  const DAY = 86_400_000;
  const old = Date.now() - 10 * DAY;
  const id = () => b64_encode(crypto.getRandomValues(new Uint8Array(32)));
  const msg = (text, at, extra = {}) => ({ conversation: dm, sender: bob, message_id: id(), created_at: at, received_at: at + 1000, text, reply_to: null, reactions: {}, ...extra });

  // Recent messages both devices get from the mailbox: one Bob later edits
  // and one he deletes, as only a1 saw (stored there directly).
  await b1.engine.sendText(dm, 'keep me');
  await b1.engine.sendText(dm, 'edit me');
  await b1.engine.sendText(dm, 'delete me');
  await b1.engine.sync();
  await a1.engine.sync();
  const a2 = await Device.recover(a1.engine.recoveryPhrase());
  await a2.engine.sync();
  assert.deepEqual((await a2.texts(dm)).slice(-3), ['b: keep me', 'b: edit me', 'b: delete me'].map((t) => t.replace('b:', `${bob}:`)));
  const byText = async (store, text) => (await store.messages(dm)).find((m) => m.text === text);
  const edited = await byText(a1.store, 'edit me');
  const deleted = await byText(a1.store, 'delete me');
  await a1.store.putMessages([
    { ...edited, text: 'edited', edited_at: edited.created_at + 5, reactions: { [a1.state.profile]: { emoji: '👍', at: edited.created_at + 6 } } },
    { ...deleted, text: '', deleted: true },
  ]);

  // Older than the mailbox keeps: only a1 has them, one with a file whose
  // blob never reached the relay (kept on a1 only).
  const plain = crypto.getRandomValues(new Uint8Array(3000));
  const sealed = seal_blob(plain, undefined);
  const file = { url: origin, id: sealed.id, key: sealed.key, size: plain.length, type: 'image/png', voice: false };
  sealed.free();
  await a1.store.putFile(file.id, new Blob([plain]));
  const olds = [msg('old one', old), msg('old two', old + 60_000), msg('old photo', old + 120_000, { file })];
  await a1.store.putMessages(olds);

  // Both devices list each other.
  await a1.engine.startDevice();
  await a2.engine.startDevice();
  for (let i = 0; i < 2; i++) for (const d of [a1, a2]) await d.engine.sync();
  assert.equal(a2.state.devices.length, 2);
  assert.equal(a1.state.devices.length, 2);

  const m1 = await Model.load(a1.engine);
  const m2 = await Model.load(a2.engine);
  const unreadBefore = m2.conversation(dm)?.unread;

  // a2 asks a1; a1 hears it, says yes, and uploads with progress.
  const asked = [];
  a1.engine.on((e) => e.type === 'history_request' && asked.push(e.request));
  await m2.askHistory(a1.state.device);
  assert.equal(m2.asked?.status, 'waiting');
  await a2.engine.sync();
  await a1.engine.sync();
  assert.equal(asked.length, 1);
  const [request] = a1.state.history_requests;
  assert.equal(request.from, a2.state.device);
  assert.equal(request.since, 0);
  /** @type {import('../src/engine.js').Progress[]} */
  const ticks = [];
  await a1.engine.sendHistory(request.id, (p) => ticks.push(p));
  const last = ticks.at(-1);
  assert.ok(last && last.done === last.total && last.total > plain.length, JSON.stringify(last));
  assert.equal(last.files, 1);
  assert.ok(ticks.every((p, i) => i === 0 || p.done >= ticks[i - 1].done), 'progress never goes back');
  assert.equal(a1.state.history_requests.length, 0);
  await a1.engine.sync();

  // a2 hears the answer and the history, fetches it, merges, gets the file.
  await a2.engine.sync();
  await until(() => m2.asked?.status === 'done' || m2.asked?.status === 'failed');
  assert.equal(m2.asked?.status, 'done', m2.asked?.error);
  assert.equal(m2.asked.bytes, last.total);
  assert.equal(m2.asked.added, 3);
  const texts = (await a2.store.messages(dm)).map((m) => m.text);
  assert.deepEqual(texts.slice(0, 3), ['old one', 'old two', 'old photo']);
  const photo = await byText(a2.store, 'old photo');
  assert.equal(photo.received_at, olds[2].received_at, 'kept when it first arrived');
  assert.equal(photo.file.id, file.id);
  const got = await a2.store.getFile(file.id);
  assert.deepEqual(new Uint8Array(await got.arrayBuffer()), plain);
  const e2 = await byText(a2.store, 'edited');
  assert.equal(e2?.reactions[a1.state.profile]?.emoji, '👍');
  assert.ok((await a2.store.messages(dm)).find((m) => m.message_id === deleted.message_id)?.deleted);
  assert.equal(m2.conversation(dm)?.unread, unreadBefore, 'history is not unread');
  // Sent again, nothing is new.
  assert.equal(await m2.importHistory(olds), 0);

  // Declined: a2 hears it.
  await m2.askHistory(a1.state.device);
  await a2.engine.sync();
  await a1.engine.sync();
  await a1.engine.declineHistory(a1.state.history_requests[0].id);
  await a1.engine.sync();
  await a2.engine.sync();
  await until(() => m2.asked?.status === 'declined');
  assert.equal(a1.state.history_requests.length, 0);

  // Keeping a week only, a2 asks for that week.
  localStorage.setItem(KEEP, String(7 * DAY));
  await m2.askHistory(a1.state.device);
  await a2.engine.sync();
  await a1.engine.sync();
  const since = a1.state.history_requests[0].since;
  assert.ok(Math.abs(since - (Date.now() - 7 * DAY)) < 60_000, String(since));
  delete globalThis.localStorage;
});

test('an encrypted backup restores messages and files on another device', async () => {
  globalThis.localStorage = memoryStorage();
  const [a1, b1, dm] = await pair();
  const bob = b1.state.profile;
  const old = Date.now() - 30 * 86_400_000;
  const id = () => b64_encode(crypto.getRandomValues(new Uint8Array(32)));
  await b1.engine.sendText(dm, 'from the mailbox');
  await b1.engine.sync();
  await a1.engine.sync();
  // Older than the mailbox keeps, with a file only a1 has.
  const plain = crypto.getRandomValues(new Uint8Array(1500));
  const sealed = seal_blob(plain, undefined);
  const file = { url: origin, id: sealed.id, key: sealed.key, size: plain.length, type: 'image/png', name: 'holiday photo.png' };
  sealed.free();
  await a1.store.putFile(file.id, new Blob([plain]));
  const at = (i) => old + i * 60_000;
  await a1.store.putMessages([
    { conversation: dm, sender: bob, message_id: id(), created_at: at(0), received_at: at(0), text: 'old text', reply_to: null, reactions: {} },
    { conversation: dm, sender: bob, message_id: id(), created_at: at(1), received_at: at(1), text: 'old photo', reply_to: null, reactions: {}, file },
  ]);
  const m1 = await Model.load(a1.engine);
  const ticks = [];
  const passphrase = 'correct horse battery staple';
  const tar = await m1.backup(passphrase, (p) => ticks.push(p));

  // The file is not a tar and exposes neither names nor message plaintext.
  const bytes = new Uint8Array(await tar.arrayBuffer());
  assert.equal(new TextDecoder().decode(bytes.slice(0, 8)), 'qxpback\0');
  const exposed = new TextDecoder().decode(bytes);
  assert.ok(!exposed.includes('old text') && !exposed.includes('holiday photo') && !exposed.includes('messages.json'));
  assert.throws(() => execFileSync('tar', ['-tf', '-'], { input: bytes, stdio: ['pipe', 'pipe', 'pipe'] }));

  // A new device restores it: everything, once, nothing unread.
  const a2 = await Device.recover(a1.engine.recoveryPhrase());
  await a2.engine.sync();
  const m2 = await Model.load(a2.engine);
  const unread = m2.conversation(dm)?.unread;
  const restored = [];
  assert.equal(await m2.restore(tar, passphrase, (p) => restored.push(p)), 2);
  assert.deepEqual((await a2.store.messages(dm)).map((m) => m.text), ['old text', 'old photo', 'from the mailbox']);
  assert.deepEqual(new Uint8Array(await (await a2.store.getFile(file.id)).arrayBuffer()), plain);
  assert.deepEqual(restored.at(-1), { done: plain.length, total: plain.length, file: 1, files: 1 });
  assert.equal(m2.conversation(dm)?.unread, unread, 'a restore is not unread');
  assert.equal(await m2.restore(tar, passphrase, () => {}), 0);

  // Wrong passphrases, damage, truncation and old plaintext tars are refused.
  await assert.rejects(m2.restore(tar, 'wrong', () => {}), /encrypted qxp backup/);
  const bent = bytes.slice();
  bent[bent.length - 1] ^= 1;
  await assert.rejects(m2.restore(new Blob([bent]), passphrase, () => {}), /encrypted qxp backup/);
  await assert.rejects(m2.restore(new Blob([bytes.slice(0, -1)]), passphrase, () => {}), /encrypted qxp backup/);
  await assert.rejects(m2.restore(new Blob(['not a tar']), passphrase, () => {}), /encrypted qxp backup/);
  await assert.rejects(m2.restore(tar, '', () => {}), /passphrase|encrypted qxp backup/);

  // A late failure commits neither messages nor files on a fresh device.
  const a3 = await Device.recover(a1.engine.recoveryPhrase());
  const m3 = await Model.load(a3.engine);
  await assert.rejects(m3.restore(new Blob([bytes.slice(0, -1)]), passphrase, () => {}), /encrypted qxp backup/);
  assert.equal(await a3.store.getFile(file.id), undefined);
  assert.deepEqual(await a3.store.allMessages(), []);

  // A valid container with an invalid message or an unreferenced file is refused.
  const craft = async (doc, extra = []) => {
    const encoder = new BackupEncoder(passphrase, new Uint8Array(16), new Uint8Array(12));
    const parts = [encoder.header];
    const add = (b) => b.length && parts.push(b);
    const addEntry = (name, data) => {
      add(encoder.entry(name, data.length));
      if (data.length) add(encoder.data(data));
    };
    addEntry('messages.json', new TextEncoder().encode(doc));
    for (const [name, data] of extra) addEntry(name, data);
    add(encoder.finish());
    encoder.free();
    return new Blob(parts, { type: 'application/octet-stream' });
  };
  const invalidDoc = JSON.stringify({
    qxp_backup: 2,
    exported_at: 0,
    messages: [{ conversation: id(), sender: 'nobody', message_id: id(), created_at: 1, received_at: 1, text: 'bad' }],
  });
  await assert.rejects(m3.restore(await craft(invalidDoc), passphrase, () => {}), /encrypted qxp backup/);
  const extra = await craft('{"qxp_backup":2,"exported_at":0,"messages":[]}', [[`files/${id()}-x.bin`, new Uint8Array([1, 2])]]);
  await assert.rejects(m3.restore(extra, passphrase, () => {}), /encrypted qxp backup/);
  assert.deepEqual(await a3.store.allMessages(), []);
  delete globalThis.localStorage;
});



test('relay migration across two real relays', async () => {
  await waitForRelay(origin);
  // A second relay with its own database, reached through plain http locally.
  const dir2 = mkdtempSync(join(tmpdir(), 'qxp-web-gate-2-'));
  const db2 = join(dir2, 'relay.db');
  const port2 = 20000 + Math.floor(Math.random() * 10000);
  const origin2 = `https://127.0.0.1:${port2}`;
  const relay2 = spawn(RELAY, ['serve', '--db', db2, '--listen', `127.0.0.1:${port2}`], { stdio: 'inherit', env: noLimits });
  after(() => relay2.kill());
  await waitForRelay(origin2);
  const record2 = () => execFileSync(RELAY, ['provision', '--db', db2, '--origin', origin2]).toString().trim();

  // A member on the second relay offers an invitation: moving with it also
  // adds the inviter, but only once the relay switch actually completed.
  const c1 = await Device.create();
  await c1.engine.provision(record2());
  await c1.sync();
  await c1.engine.setProfile('carol', null);
  await c1.sync();
  await c1.engine.createInvite();
  await c1.sync();

  const a1 = await Device.create();
  await a1.engine.provision(record());
  await a1.sync();
  await a1.engine.setProfile('alice', null);
  await a1.sync();
  const a2 = await (await Device.recover(a1.engine.recoveryPhrase())).sync();

  const b1 = await Device.create();
  await b1.engine.provision(record());
  await b1.sync();
  await b1.engine.setProfile('bob', null);
  await b1.sync();

  await a1.engine.createInvite();
  await a1.sync();
  await b1.engine.acceptInvite(a1.invite);
  await b1.sync();
  await a1.sync();
  await b1.sync();
  const dm = b1.state.peers[0].conversation;

  // Move Alice's profile to the second relay, then add the inviter there.
  const inviter = await a1.engine.moveRelay(c1.invite);
  await a1.sync();
  assert.equal(a1.state.relay.origin, origin2);
  assert.equal(inviter, c1.state.profile);
  await a1.engine.acceptInvite(c1.invite);
  await a1.sync();
  await c1.sync();
  await b1.sync();
  await a2.sync();
  assert.equal(a2.state.relay.origin, origin2);
  assert.equal(b1.state.peers.find((p) => p.profile === a1.state.profile).relay, origin2);
  assert.equal(a1.state.peers.find((p) => p.profile === c1.state.profile)?.relay, origin2);
  await a1.engine.sendText(dm, 'to the new relay');
  await a1.sync();
  await b1.sync();
  assert.deepEqual((await b1.store.messages(dm)).map((m) => m.text).at(-1), 'to the new relay');
});

test('a message and its reaction in one batch both apply', async () => {
  globalThis.localStorage = memoryStorage();
  const [a1, b1, dm] = await pair();
  const bob = b1.state.profile;
  // While Alice is away, Bob sends a message and reacts to it: her next
  // read returns both packets in one batch.
  await b1.engine.sendText(dm, 'look');
  await b1.sync();
  const id = (await b1.store.messages(dm)).at(-1).message_id;
  await b1.engine.react(dm, id, '👍');
  await b1.sync();

  const engine = await Engine.open(a1.store, opts);
  const model = await Model.load(engine);
  assert.equal(model.messages(dm).length, 0);
  await engine.sync();
  assert.equal(model.replied(dm, id)?.reactions?.[bob]?.emoji, '👍');
  engine.close();
  delete globalThis.localStorage;
});

test('a relay with open invites hands one out, and the engine joins with it', async () => {
  await waitForRelay(origin);
  const dir = mkdtempSync(join(tmpdir(), 'qxp-web-gate-open-'));
  const port2 = 20000 + Math.floor(Math.random() * 10000);
  const origin2 = `https://127.0.0.1:${port2}`;
  const relay2 = spawn(RELAY, ['serve', '--db', join(dir, 'relay.db'), '--listen', `127.0.0.1:${port2}`], {
    stdio: 'inherit',
    env: { ...process.env, QXP_OPEN_INVITES: '1', QXP_NEW_USERS_PER_HOUR: '2', QXP_MSGS_PER_MINUTE: '0' },
  });
  after(() => relay2.kill());
  await waitForRelay(origin2);
  const url = `${local(origin2)}/v0/invites`;
  // A GET says whether the relay mints at all (SPEC.md §2.1).
  assert.equal((await fetch(url)).status, 405);
  const mint = async () => {
    const res = await fetch(url, { method: 'POST' });
    assert.equal(res.status, 200);
    return invite_record(new Uint8Array(await res.arrayBuffer()), origin2);
  };
  const d = await Device.create();
  await d.engine.provision(await mint());
  await d.sync();
  assert.equal(d.state.relay.ready, true);
  assert.equal(d.state.relay.origin, origin2);
  // One mint and the mailbox it made use up the hour's two.
  assert.equal((await fetch(url, { method: 'POST' })).status, 429);
});
