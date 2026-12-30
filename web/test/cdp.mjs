// A small Chrome DevTools Protocol driver with no packages: a static server
// for web/, a relay process, and headless Chromium with isolated browser
// contexts (one per device, each with its own storage).
import { spawn, execFileSync } from 'node:child_process';
import { createServer, request } from 'node:http';
import { createServer as createSecureServer } from 'node:https';
import { readFile, writeFile } from 'node:fs/promises';
import { mkdtempSync, readdirSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { join, extname } from 'node:path';
import { tmpdir } from 'node:os';

const REPO = new URL('../..', import.meta.url).pathname;
/** Screenshots go here when set. */
const SHOTS = process.env.QXP_SHOTS;

/** QXP_CHROME, else a Playwright-cached Chromium, else null. */
export function findChrome() {
  if (process.env.QXP_CHROME) return process.env.QXP_CHROME;
  const cache = join(process.env.HOME ?? '', '.cache/ms-playwright');
  if (!existsSync(cache)) return null;
  for (const d of readdirSync(cache).filter((d) => d.startsWith('chromium-')).sort().reverse()) {
    const bin = join(cache, d, 'chrome-linux/chrome');
    if (existsSync(bin)) return bin;
  }
  return null;
}
const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.json': 'application/json', '.webmanifest': 'application/manifest+json', '.png': 'image/png' };

/**
 * An https server with a self-signed certificate for 127.0.0.1, made by
 * openssl in a temporary directory (`launch(chrome, { ignoreCertificateErrors:
 * true })` trusts it). The directory is removed on close.
 * @param {import('node:http').RequestListener} handler
 */
function createHttpsServer(handler) {
  const dir = mkdtempSync(join(tmpdir(), 'qxp-tls-'));
  const key = join(dir, 'key.pem');
  const cert = join(dir, 'cert.pem');
  execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', key, '-out', cert, '-days', '1', '-subj', '/CN=127.0.0.1', '-addext', 'subjectAltName=IP:127.0.0.1'], { stdio: 'ignore' });
  const server = createSecureServer({ key: readFileSync(key), cert: readFileSync(cert) }, handler);
  server.on('close', () => rmSync(dir, { recursive: true, force: true }));
  return server;
}

/**
 * Serves web/ and, like the deployed proxy, forwards /v0/ to the relay, so
 * the app and the relay share one origin (what the service worker sees).
 * With `tls`, the app is served over https with a self-signed certificate,
 * as a deployment is: a browser test of what needs a secure origin
 * (minting an invite, `SPEC.md` §2.1) uses that.
 * @param {{ port: number }} relay
 * @param {{ tls?: boolean }} [opts]
 */
export async function serveWeb(relay, { tls = false } = {}) {
  /** What /version.txt serves; none (404) while null, as in development. */
  const state = { version: /** @type {string | null} */ (null) };
  const handler = async (req, res) => {
    if (req.url?.startsWith('/version.txt') && state.version) {
      res.writeHead(200, { 'content-type': 'text/plain' });
      res.end(state.version);
      return;
    }
    // A GIPHY key, so the GIF picker shows (§5.4); tests stub GIPHY itself.
    if (req.url?.startsWith('/config.json')) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end('{"giphy_key":"test-key"}');
      return;
    }
    if (req.url.startsWith('/v0/')) {
      const fwd = request({ host: '127.0.0.1', port: relay.port, path: req.url, method: req.method, headers: req.headers }, (r) => {
        res.writeHead(r.statusCode ?? 502, r.headers);
        r.pipe(res);
      });
      fwd.on('error', () => (res.headersSent ? res.destroy() : (res.writeHead(502), res.end())));
      req.pipe(fwd);
      return;
    }
    const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    const file = join(REPO, 'web', path === '/' ? 'index.html' : path);
    try {
      const body = await readFile(file);
      res.writeHead(200, { 'content-type': MIME[extname(file)] ?? 'application/octet-stream' });
      res.end(body);
    } catch {
      res.writeHead(404);
      res.end();
    }
  };
  const server = tls ? createHttpsServer(handler) : createServer(handler);
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const port = server.address().port;
  return {
    state,
    url: `${tls ? 'https' : 'http'}://127.0.0.1:${port}/`,
    /** The relay origin through this server (the app sends it over http). */
    origin: `https://127.0.0.1:${port}`,
    close: () => {
      server.close();
      server.closeAllConnections();
    },
  };
}

/** Waits for a relay at `origin` to answer; throws after 5 s. */
export async function waitForRelay(origin) {
  const url = origin.replace(/^https:/, 'http:') + '/';
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(url, { method: 'OPTIONS' });
      return;
    } catch {
      await sleep(50);
    }
  }
  throw new Error(`relay at ${origin} did not start`);
}

/**
 * A relay for the tests. With `openInvites`, it mints invites for anyone who
 * asks (`QXP_OPEN_INVITES`, SPEC.md §2.1); with `newUsersPerHour`, that is
 * the cap on new mailboxes and mints an hour (`QXP_NEW_USERS_PER_HOUR`, 0 is
 * off, the relay's default 5).
 * @param {{ openInvites?: boolean, newUsersPerHour?: number }} [opts]
 */
export async function startRelay({ openInvites = false, newUsersPerHour = 0 } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'qxp-e2e-'));
  const db = join(dir, 'relay.db');
  const port = 30000 + Math.floor(Math.random() * 20000);
  const origin = `https://127.0.0.1:${port}`;
  const bin = join(REPO, 'target/debug/qxp-relay');
  const proc = spawn(bin, ['serve', '--db', db, '--listen', `127.0.0.1:${port}`], {
    stdio: 'ignore',
    // No rate limits unless asked: the journeys make many mailboxes (§2.1, §2.3).
    env: { ...process.env, QXP_PUSH_SUBJECT: 'https://qxp.example', QXP_NEW_USERS_PER_HOUR: String(newUsersPerHour), QXP_MSGS_PER_MINUTE: '0', QXP_OPEN_INVITES: openInvites ? '1' : '0' },
  });
  await waitForRelay(origin);
  return {
    port,
    origin,
    /** @param {string} [as] The origin to put in the record. */
    record: (as = origin) => execFileSync(bin, ['provision', '--db', db, '--origin', as]).toString().trim(),
    close: () => stop(proc, dir),
  };
}

/** Ends `proc` and deletes its temporary `dir` once it has exited. */
function stop(proc, dir) {
  const gone = proc.exitCode !== null || proc.signalCode !== null ? Promise.resolve() : new Promise((r) => proc.once('exit', r));
  proc.kill();
  return gone.then(() => rmSync(dir, { recursive: true, force: true }));
}

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * Headless Chromium. `ignoreCertificateErrors` trusts serveWeb's self-signed
 * certificate (`serveWeb(relay, { tls: true })`); left off, a certificate
 * failure is one the test sees.
 * @param {string} chrome
 * @param {{ ignoreCertificateErrors?: boolean }} [opts]
 */
export async function launch(chrome, { ignoreCertificateErrors = false } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'qxp-chrome-'));
  const proc = spawn(chrome, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${dir}`, '--no-first-run', '--no-sandbox', '--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required',
    ...(ignoreCertificateErrors ? ['--ignore-certificate-errors'] : []),
    // A mouse, as on a desktop: headless Chromium reports no hover or pointer.
    '--blink-settings=primaryHoverType=2,primaryPointerType=4,availableHoverTypes=2,availablePointerTypes=4', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  const wsUrl = await new Promise((resolve, reject) => {
    let buf = '';
    proc.stderr.on('data', (d) => {
      buf += d;
      const m = buf.match(/DevTools listening on (ws:\S+)/);
      if (m) resolve(m[1]);
    });
    proc.on('exit', () => reject(new Error('chrome exited: ' + buf)));
  });
  const ws = new WebSocket(wsUrl);
  await new Promise((r) => ws.addEventListener('open', r));
  let id = 0;
  const pending = new Map();
  const listeners = [];
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? reject(new Error(JSON.stringify(msg.error))) : resolve(msg.result);
    } else for (const l of listeners) l(msg);
  });
  const send = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const mid = ++id;
      pending.set(mid, { resolve, reject });
      ws.send(JSON.stringify({ id: mid, method, params, sessionId }));
    });

  /** A page in its own browser context (own storage). */
  async function page(name, url, width = 390, height = 844) {
    const { browserContextId } = await send('Target.createBrowserContext');
    const { targetId } = await send('Target.createTarget', { url: 'about:blank', browserContextId });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const s = (m, p) => send(m, p, sessionId);
    const logs = [];
    /** Service worker registration IDs by scope URL. @type {Map<string, string>} */
    const workers = new Map();
    listeners.push((msg) => {
      if (msg.sessionId !== sessionId) return;
      if (msg.method === 'ServiceWorker.workerRegistrationUpdated')
        for (const r of msg.params.registrations) if (!r.isDeleted) workers.set(r.scopeURL, r.registrationId);
      if (msg.method === 'Runtime.consoleAPICalled') logs.push(`[${name}] console.${msg.params.type}: ${msg.params.args.map((a) => a.value ?? a.description).join(' ')}`);
      if (msg.method === 'Runtime.exceptionThrown') logs.push(`[${name}] EXCEPTION: ${msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text}`);
      if (msg.method === 'Log.entryAdded') logs.push(`[${name}] log ${msg.params.entry.level}: ${msg.params.entry.text}${msg.params.entry.url ? ` ${msg.params.entry.url}` : ''}`);
    });
    await s('Runtime.enable');
    await s('Log.enable');
    await s('Page.enable');
    await s('ServiceWorker.enable');
    await s('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 2, mobile: true });
    await s('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite', 'notifications'], browserContextId }).catch(() => {});
    await s('Page.navigate', { url });
    // Emulated media features, kept together: each call sets them all.
    /** @type {Record<string, string>} */
    const media = {};
    const emulate = (name, value) => ((media[name] = value), s('Emulation.setEmulatedMedia', { features: Object.entries(media).map(([n, v]) => ({ name: n, value: v })) }));
    const p = {
      name,
      logs,
      /** Hands the page's service worker an empty push, as a push service would. */
      async push() {
        const [scope, registrationId] = [...workers][0] ?? [];
        if (!scope) throw new Error(`${name}: no service worker`);
        await s('ServiceWorker.deliverPushMessage', { origin: new URL(scope).origin, registrationId, data: '' });
      },
      async eval(expr) {
        const r = await s('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
        if (r.exceptionDetails) throw new Error(`${name}: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
        return r.result.value;
      },
      /** Waits until `expr` is truthy. */
      async until(expr, ms = 10000) {
        const end = Date.now() + ms;
        while (Date.now() < end) {
          if (await p.eval(expr).catch(() => false)) return;
          await sleep(50);
        }
        await p.shot(`fail-${name}`);
        const app = await p.eval(`localStorage.getItem('qxp.log') ?? ''`).catch(() => '');
        throw new Error(`${name}: timed out waiting for ${expr}\n${logs.join('\n')}\n${app}`);
      },
      /** Clicks the first element matching `sel` whose text includes `text`. */
      async click(sel, text = '') {
        await p.until(`[...document.querySelectorAll(${JSON.stringify(sel)})].some(e => e.textContent.includes(${JSON.stringify(text)}) && !e.disabled)`);
        await p.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].find(e => e.textContent.includes(${JSON.stringify(text)}) && !e.disabled).click()`);
      },
      /** Right-clicks the first element matching `sel` whose text includes `text`: opens its menu. */
      async menu(sel, text = '') {
        await p.until(`[...document.querySelectorAll(${JSON.stringify(sel)})].some(e => e.textContent.includes(${JSON.stringify(text)}))`);
        await p.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].find(e => e.textContent.includes(${JSON.stringify(text)})).dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 2, pointerType: 'mouse' }))`);
        await p.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].find(e => e.textContent.includes(${JSON.stringify(text)})).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`);
      },
      /** Moves the mouse over the middle of the first element matching `sel`. */
      async hover(sel) {
        await p.until(`document.querySelector(${JSON.stringify(sel)})`);
        const [x, y] = await p.eval(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
        await s('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
      },
      /** A touch event: `points` are [x, y] fingers (none to end). */
      touch: (type, points) =>
        s('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) }),
      /** The middle of the first element matching `sel`. */
      center: (sel) => p.eval(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`),
      /** Sets a field's value as typing would. */
      async type(sel, value) {
        await p.until(`document.querySelector(${JSON.stringify(sel)})`);
        await p.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      },
      text: () => p.eval('document.body.innerText'),
      async shot(file) {
        if (!SHOTS) return;
        const { data } = await s('Page.captureScreenshot', { format: 'png' });
        await writeFile(join(SHOTS, `${file}.png`), Buffer.from(data, 'base64'));
      },
      /**
       * Goes to a hash route, returning after the app has handled the
       * hashchange (its handler draws the screen): a click or a query right
       * after `go` finds it. Setting the hash alone leaves the event to a
       * later task, which a raw query can beat.
       */
      go: (hash) =>
        p.eval(`new Promise((r) => {
          const to = ${JSON.stringify(hash)};
          if (location.hash === to) return r();
          addEventListener('hashchange', () => setTimeout(r, 0), { once: true });
          location.hash = to;
        })`),
      /** Resizes the viewport; wide ones are desktop-like. */
      resize: (width, height) => s('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: width > 600 ? 1 : 2, mobile: width <= 600 }),
      /** Emulates a touch screen, (pointer: coarse), or not. */
      touchScreen: (on) => s('Emulation.setTouchEmulationEnabled', { enabled: on, maxTouchPoints: on ? 5 : 1 }),
      setDark: (dark) => emulate('prefers-color-scheme', dark ? 'dark' : 'light'),
      /** The system's "reduce motion" setting. */
      reduceMotion: (on) => emulate('prefers-reduced-motion', on ? 'reduce' : ''),
      reload: () => s('Page.reload'),
      /** Loads `url` in place of the page (closing the app there). */
      open: (url) => s('Page.navigate', { url }),
    };
    return p;
  }
  return { page, close: () => stop(proc, dir) };
}
