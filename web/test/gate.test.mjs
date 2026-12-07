// Gate for qxp-wasm: the qxp-cli scenarios through the WASM bindings under
// Node, against a real qxp-relay process. Run with scripts/test-web.sh.

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, mkdtempSync } from 'node:fs';
import { execFileSync, spawn } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { initSync, Client, b64_decode } from '../pkg/qxp_wasm.js';

initSync({ module: readFileSync(new URL('../pkg/qxp_wasm_bg.wasm', import.meta.url)) });

const RELAY = new URL('../../target/debug/qxp-relay', import.meta.url).pathname;
const dir = mkdtempSync(join(tmpdir(), 'qxp-web-gate-'));
const db = join(dir, 'relay.db');
const port = 20000 + Math.floor(Math.random() * 20000);
const origin = `https://127.0.0.1:${port}`;
const relay = spawn(RELAY, ['serve', '--db', db, '--listen', `127.0.0.1:${port}`], { stdio: 'inherit' });
after(() => relay.kill());

/** The relay serves plain http locally; origins stay https (§2.1). */
const local = (url) => url.replace(/^https:/, 'http:');

async function waitForRelay() {
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(local(origin) + '/', { method: 'OPTIONS' });
      return;
    } catch {
      await new Promise((r) => setTimeout(r, 50));
    }
  }
  throw new Error('relay did not start');
}

const record = () => execFileSync(RELAY, ['provision', '--db', db, '--origin', origin]).toString().trim();

async function send(req) {
  try {
    const res = await fetch(local(req.url), {
      method: req.method,
      headers: { authorization: req.authorization, ...(req.body ? { 'content-type': 'application/cbor' } : {}) },
      body: req.body ? b64_decode(req.body) : undefined,
    });
    return { status: res.status, body: new Uint8Array(await res.arrayBuffer()) };
  } catch {
    return { status: 0, body: new Uint8Array() };
  }
}

class Device {
  constructor(client) {
    this.client = client;
    /** @type {Map<string, any>} */
    this.messages = new Map();
    this.invite = null;
    this.failures = [];
    this.drain();
  }

  drain() {
    for (const e of JSON.parse(this.client.take_effects())) {
      if (e.type === 'message') this.messages.set(`${e.sender}|${e.message_id}`, e);
      else if (e.type === 'invite_ready') this.invite = e.invite;
      else if (e.type === 'request_failed') this.failures.push(e.status);
    }
  }

  do(f) {
    const out = f(this.client);
    this.drain();
    return out;
  }

  /** Sends queued requests and reads until a round changes nothing, then
   * reloads from the saved state as an app restart would. */
  async sync() {
    for (let round = 0; round < 100; round++) {
      const before = this.client.save();
      await Promise.all(
        JSON.parse(this.client.pending()).map(async (req) => {
          const res = await send(req);
          this.do((c) => c.on_response(req.id, res.status, res.body));
        }),
      );
      const read = this.client.read_request(0);
      if (read) {
        const from = this.client.origin();
        const res = await send(JSON.parse(read));
        this.do((c) => c.on_read(from, res.status, res.body));
      }
      if (Buffer.from(before).equals(Buffer.from(this.client.save()))) break;
    }
    this.client = Client.load(this.client.save());
    return this;
  }

  get state() {
    return JSON.parse(this.client.state());
  }

  /** Texts of a conversation, oldest first, as "sender-name: text". */
  texts(conversation) {
    const st = this.state;
    const name = (k) => (k === st.profile ? 'me' : st.peers.find((p) => p.profile === k)?.name ?? k);
    return [...this.messages.values()]
      .filter((m) => m.conversation === conversation)
      .sort((a, b) => a.created_at - b.created_at)
      .map((m) => `${name(m.sender)}: ${m.text}`);
  }
}

test('two profiles with two devices each', async () => {
  await waitForRelay();

  const a1 = new Device(Client.create());
  const phraseA = a1.client.recovery_phrase();
  a1.do((c) => c.provision(record()));
  await a1.sync();
  a1.do((c) => c.set_profile('alice', undefined));
  await a1.sync();

  const b1 = new Device(Client.create());
  const phraseB = b1.client.recovery_phrase();
  b1.do((c) => c.provision(record()));
  await b1.sync();
  b1.do((c) => c.set_profile('bob', undefined));
  await b1.sync();
  const b2 = await new Device(Client.recover(phraseB, origin)).sync();
  assert.equal(b2.state.name, 'bob');

  // Handshake.
  a1.do((c) => c.create_invite());
  await a1.sync();
  assert.ok(a1.invite, 'invite ready');
  const alice = b1.do((c) => c.accept_invite(a1.invite));
  await b1.sync();
  await a1.sync();
  await b1.sync();
  await b2.sync();
  const bob = b1.state.profile;
  assert.equal(alice, a1.state.profile);
  assert.deepEqual(a1.state.peers.map((p) => [p.profile, p.name, p.pending]), [[bob, 'bob', false]]);
  assert.deepEqual(b2.state.peers.map((p) => [p.profile, p.name, p.pending]), [[alice, 'alice', false]]);

  // Direct messages, seen on every device of both sides.
  const dmB = b1.state.peers[0].conversation;
  const dmA = a1.state.peers[0].conversation;
  assert.equal(dmA, dmB);
  b1.do((c) => c.send_text(dmB, 'hi alice', undefined));
  await b1.sync();
  await a1.sync();
  const first = [...a1.messages.values()][0].message_id;
  a1.do((c) => c.send_text(dmA, 'hi bob', first));
  await a1.sync();
  await b2.sync();
  b2.do((c) => c.send_text(dmB, "from bob's phone", undefined));
  await b2.sync();
  await a1.sync();
  await b1.sync();
  const dm = ['me: hi alice', 'alice: hi bob', "me: from bob's phone"];
  assert.deepEqual(b1.texts(dmB), dm);
  assert.deepEqual(b2.texts(dmB), dm);
  assert.deepEqual(a1.texts(dmA), ['bob: hi alice', 'me: hi bob', "bob: from bob's phone"]);
  const reply = [...b2.messages.values()].find((m) => m.text === 'hi bob');
  assert.equal(reply.reply_to, first);

  // Recovery: Alice's second device gets her peers back by device sync.
  const a2 = await new Device(Client.recover(phraseA, origin)).sync();
  await a1.sync();
  await a2.sync();
  assert.deepEqual(a2.state.peers.map((p) => p.name), ['bob']);
  a2.do((c) => c.send_text(dmA, 'new laptop', undefined));
  await a2.sync();
  await b1.sync();
  await a1.sync();
  assert.equal(b1.texts(dmB).at(-1), 'alice: new laptop');
  assert.equal(a1.texts(dmA).at(-1), 'me: new laptop');

  // Group: created on Alice's laptop, joined on Bob's phone.
  const gid = a2.do((c) => c.create_group('club', [bob]));
  await a2.sync();
  await b1.sync();
  await b2.sync();
  assert.equal(b2.state.groups[0].status, 'pending');
  b2.do((c) => c.join_group(gid));
  await b2.sync();
  await a1.sync();
  await a2.sync();
  await b1.sync();
  assert.equal(b1.state.groups[0].status, 'joined');
  b1.do((c) => c.send_text(gid, 'hello club', undefined));
  await b1.sync();
  await a1.sync();
  a1.do((c) => c.send_text(gid, 'welcome', undefined));
  await a1.sync();
  for (const d of [a2, b2]) {
    await d.sync();
    assert.deepEqual(d.texts(gid).map((t) => t.split(': ')[1]), ['hello club', 'welcome']);
  }

  // Block: Alice's phone blocks Bob; the relay refuses his next message.
  a1.do((c) => c.set_blocked(bob, true));
  await a1.sync();
  await a2.sync();
  assert.equal(a2.state.peers[0].blocked, true);
  b2.do((c) => c.send_text(dmB, 'are you there?', undefined));
  await b2.sync();
  assert.deepEqual(b2.failures, [401]);
  await a1.sync();
  await a2.sync();
  for (const d of [a1, a2]) assert.equal(d.texts(dmA).at(-1), 'me: new laptop');
});
