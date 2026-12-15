// Seals and opens blobs (§2.4) off the page's thread: a 64 MiB file takes
// seconds, which would freeze the app. engine.js sends the work here.

import init, { open_blob, seal_blob } from '../pkg/qxp_wasm.js';

const ready = init();

/** @param {MessageEvent<{ n: number, op: 'seal', plain: Uint8Array, key?: string } | { n: number, op: 'open', sealed: Uint8Array, key: string, size: number }>} e */
onmessage = async ({ data: m }) => {
  await ready;
  try {
    if (m.op === 'seal') {
      const s = seal_blob(m.plain, m.key);
      const ciphertext = s.take_ciphertext();
      const reply = { n: m.n, id: s.id, key: s.key, ciphertext };
      s.free();
      postMessage(reply, { transfer: [ciphertext.buffer] });
    } else {
      const plain = open_blob(m.sealed, m.key, m.size);
      postMessage({ n: m.n, plain }, { transfer: [plain.buffer] });
    }
  } catch (e) {
    postMessage({ n: m.n, error: String(e) });
  }
};
