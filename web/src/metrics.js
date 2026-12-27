// Permanent performance metrics: how long the app's main steps take, kept in
// IndexedDB across reloads and deploys for later analysis. Raw samples roll
// off (RAW_CAP); daily per-metric aggregates (count, sum, max) and one row
// per app start stay for good. Never message text, names, or keys.
//
// Recording is in memory and cheap; writes happen in batches off the
// measured path. Works in the page and the service worker; in Node (tests)
// it only buffers, since there is no window or IndexedDB.

import { IdbStore } from './store.js';

/** Raw samples kept, newest last; older ones roll into the aggregates. */
const RAW_CAP = 5000;
/** Start summaries kept; one per app start. */
const START_CAP = 200;
/** A flush is scheduled this long after the first unsaved sample. */
const FLUSH_MS = 10_000;
/** Samples buffered before flushing at once. */
const BATCH = 200;

/**
 * One timed step. Extra fields are short: numbers or short strings.
 * @typedef {{ t: number, n: string, ms: number }} Sample
 */

/** @type {Sample[]} */
const pending = [];
/** @type {(Record<string, unknown> & { t: number })[]} */
const starts = [];
/** Boot timeline of this start: `[name, ms since navigation start]`. */
/** @type {[string, number][]} */
const boot = [];

/** @type {Promise<void>} */
let flushing = Promise.resolve();
/** @type {ReturnType<typeof setTimeout> | null} */
let timer = null;
/** @type {Promise<IdbStore | null> | null} */
let storeP = null;

/**
 * The metrics connection, or null on failure. A failed or blocked open
 * (another tab still holding an older database version) is not cached, so
 * a later flush tries again; nothing waits on it for long.
 * @returns {Promise<IdbStore | null>}
 */
function openDb() {
  if (typeof indexedDB === 'undefined') return Promise.resolve(null);
  if (storeP) return storeP;
  const p = Promise.race([
    IdbStore.open(),
    new Promise((resolve) => setTimeout(() => resolve(null), 3000)),
  ])
    .then((s) => {
      if (!s && storeP === p) storeP = null;
      return s;
    })
    .catch(() => {
      if (storeP === p) storeP = null;
      return null;
    });
  storeP = p;
  return p;
}

/** Two decimals, keeps the log small. @param {number} ms */
const round = (ms) => Math.round(ms * 100) / 100;

/** UTC day of a stamp. @param {number} t */
const day = (t) => new Date(t).toISOString().slice(0, 10);

/** @param {Sample} s */
const aggKey = (s) => `${s.n}|${day(s.t)}`;

/**
 * Records one measurement. `extra` fields (counts, status, bytes, sizes) go
 * in the raw sample; aggregates use the duration only. `t`, `n` (name) and
 * `ms` are reserved and overwrite any extra field of that name.
 * @param {string} name
 * @param {number} ms
 * @param {Record<string, number | string>} [extra]
 */
export function measure(name, ms, extra = {}) {
  pending.push({ ...extra, t: Date.now(), n: name, ms: round(ms) });
  if (pending.length >= BATCH) {
    void flushMetrics();
    return;
  }
  schedule();
}

/**
 * Starts a timer; the returned function stops it and records the step.
 * @param {string} name
 * @param {Record<string, number | string>} [extra]
 * @returns {(more?: Record<string, number | string>) => number}
 */
export function timed(name, extra = {}) {
  const t0 = performance.now();
  return (more) => {
    const ms = performance.now() - t0;
    measure(name, ms, more ? { ...extra, ...more } : extra);
    return ms;
  };
}

/** Whether this start's summary row has been stored; later marks don't add to it. */
let recorded = false;

/**
 * A point in the boot timeline: ms since navigation start, as a `boot.*`
 * metric and in this start's summary row.
 * @param {string} name
 * @param {Record<string, number | string>} [extra]
 */
export function bootMark(name, extra = {}) {
  const ms = round(performance.now());
  measure(`boot.${name}`, ms, extra);
  if (!recorded) boot.push([name, ms]);
}

/**
 * Stores the one permanent row for this app start, with its boot timeline.
 * @param {Record<string, number | string>} info
 */
export function startRecord(info) {
  if (recorded) return;
  recorded = true;
  starts.push({ ...info, t: Date.now(), boot: boot.splice(0) });
  schedule();
}

function schedule() {
  if (typeof window === 'undefined' || timer) return;
  timer = setTimeout(() => {
    timer = null;
    void flushMetrics();
  }, FLUSH_MS);
}

if (typeof window !== 'undefined') {
  // Flush on leaving or backgrounding; a batch whose write fails stays
  // buffered for the next flush.
  window.addEventListener('pagehide', () => void flushMetrics());
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') void flushMetrics();
  });
}

/** Writes buffered samples, aggregates and start rows; serialized. */
export function flushMetrics() {
  flushing = flushing.then(write, write);
  return flushing;
}

async function write() {
  if (!pending.length && !starts.length) return;
  if (typeof indexedDB === 'undefined') {
    pending.length = 0;
    starts.length = 0;
    return;
  }
  const store = await openDb();
  if (!store) return;
  const samples = pending.splice(0);
  const rows = starts.splice(0);
  try {
    await writeBatch(store.db, samples, rows);
  } catch {
    // Keep the failed batch for the next flush, bounded.
    pending.unshift(...samples);
    starts.unshift(...rows);
    if (pending.length > RAW_CAP * 2) pending.splice(0, pending.length - RAW_CAP * 2);
    if (starts.length > START_CAP * 2) starts.splice(0, starts.length - START_CAP * 2);
  }
}

/**
 * One readwrite transaction: raw samples, start rows, and the aggregates of
 * the touched `name|day` keys, each read and written back in the same
 * transaction so a page flush and the worker's cannot drop each other's
 * counts.
 * @param {IDBDatabase} db
 * @param {Sample[]} samples
 * @param {(Record<string, unknown> & { t: number })[]} rows
 */
function writeBatch(db, samples, rows) {
  /** @type {Map<string, { n: number, sum: number, max: number }>} */
  const batch = new Map();
  for (const s of samples) {
    const key = aggKey(s);
    const b = batch.get(key) ?? { n: 0, sum: 0, max: 0 };
    b.n++;
    b.sum = round(b.sum + s.ms);
    b.max = Math.max(b.max, s.ms);
    batch.set(key, b);
  }
  return new Promise((resolve, reject) => {
    const tx = db.transaction(['metrics', 'metrics-agg', 'metrics-start'], 'readwrite');
    tx.oncomplete = () => resolve(undefined);
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error);
    const raw = tx.objectStore('metrics');
    for (const s of samples) raw.add(s);
    const startStore = tx.objectStore('metrics-start');
    for (const row of rows) startStore.add(row);
    cap(raw, RAW_CAP);
    cap(startStore, START_CAP);
    if (!batch.size) return;
    const aggStore = tx.objectStore('metrics-agg');
    /** @type {Map<string, { n: number, sum: number, max: number }>} */
    const prevs = new Map();
    let left = batch.size;
    /** @type {() => void} */
    const finish = () => {
      if (--left > 0) return;
      for (const [key, b] of batch) {
        const prev = prevs.get(key) ?? { n: 0, sum: 0, max: 0 };
        aggStore.put({ n: prev.n + b.n, sum: round(prev.sum + b.sum), max: Math.max(prev.max, b.max) }, key);
      }
    };
    for (const key of batch.keys()) {
      const r = aggStore.get(key);
      r.onsuccess = () => {
        const v = /** @type {{ n: number, sum: number, max: number } | undefined} */ (r.result);
        if (v) prevs.set(key, v);
        finish();
      };
      r.onerror = () => finish();
    }
  });
}

/** Drops the oldest rows once a store is over `max`. @param {IDBObjectStore} os @param {number} max */
function cap(os, max) {
  const count = os.count();
  count.onsuccess = () => {
    let excess = count.result - max;
    if (excess <= 0) return;
    const cur = os.openCursor();
    cur.onsuccess = () => {
      const c = cur.result;
      if (!c || excess <= 0) return;
      c.delete();
      excess--;
      c.continue();
    };
  };
}

/**
 * Every row of a store with its key, oldest first.
 * @param {IDBDatabase} db @param {string} name
 * @returns {Promise<[IDBValidKey, any][]>}
 */
function entries(db, name) {
  return new Promise((resolve) => {
    const tx = db.transaction(name);
    const os = tx.objectStore(name);
    const kr = os.getAllKeys();
    const vr = os.getAll();
    /** @type {IDBValidKey[]} */
    let keys = [];
    /** @type {any[]} */
    let values = [];
    kr.onsuccess = () => (keys = kr.result);
    vr.onsuccess = () => (values = vr.result);
    tx.oncomplete = () => resolve(keys.map((k, i) => [k, values[i]]));
    tx.onerror = () => resolve([]);
    tx.onabort = () => resolve([]);
  });
}

/**
 * Everything stored, as JSON, for analysis.
 * @returns {Promise<string>}
 */
export async function metricsJson() {
  await flushMetrics();
  const store = await openDb();
  if (!store) return JSON.stringify({ exported: new Date().toISOString(), raw: [], agg: [], starts: [] });
  const db = store.db;
  const [raw, agg, startRows] = await Promise.all([entries(db, 'metrics'), entries(db, 'metrics-agg'), entries(db, 'metrics-start')]);
  return JSON.stringify(
    {
      exported: new Date().toISOString(),
      raw: raw.map(([, v]) => v),
      agg: agg.map(([key, v]) => ({ key, ...v })),
      starts: startRows.map(([, v]) => v),
    },
    null,
    1,
  );
}

/**
 * A compact summary for Settings' Copy logs: last start timeline, slowest
 * metrics ever recorded (averages and maxima), and the slowest recent steps.
 * @returns {Promise<string[]>}
 */
export async function metricsText() {
  await flushMetrics();
  const store = await openDb();
  if (!store) return [];
  const db = store.db;
  const raw = (await entries(db, 'metrics')).map(([, v]) => v);
  const aggRows = await entries(db, 'metrics-agg');
  const startRows = (await entries(db, 'metrics-start')).map(([, v]) => v);
  /** @type {string[]} */
  const out = [];
  const lastStart = startRows.at(-1);
  if (lastStart?.boot) {
    const bootText = /** @type {[string, number][]} */ (lastStart.boot)
      .map(([k, v]) => `${k} ${v}`)
      .join(' ');
    out.push(`metrics start ${lastStart.v ?? '?'} boot: ${bootText} | chats ${lastStart.chats ?? '?'}`);
  }
  // Lifetime totals per metric across all days.
  /** @type {Map<string, { n: number, sum: number, max: number }>} */
  const totals = new Map();
  for (const [key, a] of aggRows) {
    const name = String(key).split('|')[0];
    const t = totals.get(name) ?? { n: 0, sum: 0, max: 0 };
    t.n += a.n;
    t.sum += a.sum;
    t.max = Math.max(t.max, a.max);
    totals.set(name, t);
  }
  const top = [...totals.entries()].sort((a, b) => b[1].max - a[1].max).slice(0, 15);
  if (top.length)
    out.push(
      `metrics lifetime (ms avg/max, n): ${top.map(([name, t]) => `${name} ${Math.round(t.sum / t.n)}/${Math.round(t.max)} (${t.n})`).join('; ')}`,
    );
  // Slowest samples of the recent ring, oldest first.
  const slow = /** @type {Record<string, number | string>[]} */ (raw)
    .filter((s) => /** @type {number} */ (s.ms) >= 100)
    .slice(-10)
    .map((s) => {
      const { t, n, ms, ...extra } = s;
      const fields = Object.entries(extra)
        .map(([k, v]) => `${k}=${v}`)
        .join(' ');
      return `${new Date(/** @type {number} */ (t)).toISOString().slice(5, 19).replace('T', ' ')} ${n} ${Math.round(/** @type {number} */ (ms))}ms${fields ? ` ${fields}` : ''}`;
    });
  if (slow.length) out.push(`metrics recent slow: ${slow.join(' | ')}`);
  return out;
}
