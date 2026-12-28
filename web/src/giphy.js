// GIPHY search for the GIF picker (§5.4). The API key comes from
// `config.json`, which the deploy writes from `.env`; without one, there
// are no GIFs to pick. Searching sends GIPHY what the user types (§7).

import { t } from './i18n.js';

/**
 * A search result: its ID and size for the message, and a small moving
 * preview for the picker.
 * @typedef {{ id: string, width: number, height: number, preview: string }} GifHit
 */

/** @type {Promise<string | null> | null} */
let key = null;

/** The GIPHY API key, or null if this deployment has none. */
export function giphyKey() {
  key ??= fetch('config.json')
    .then((r) => (r.ok ? r.json() : null))
    .then((c) => (typeof c?.giphy_key === 'string' && c.giphy_key ? c.giphy_key : null))
    .catch(() => null);
  return key;
}

/**
 * GIFs for `query`, or trending ones when it is empty, from `offset` on.
 * @param {string} query @param {number} [offset]
 * @returns {Promise<GifHit[]>}
 */
export async function searchGifs(query, offset = 0) {
  const k = await giphyKey();
  if (!k) throw new Error(t('giphy.notSetUp'));
  const params = new URLSearchParams({ api_key: k, limit: '24', offset: String(offset), rating: 'pg-13' });
  if (query) params.set('q', query);
  const res = await fetch(`https://api.giphy.com/v1/gifs/${query ? 'search' : 'trending'}?${params}`).catch(() => null);
  if (!res?.ok) throw new Error(t('giphy.unreachable'));
  /** @type {{ data: { id: string, images: Record<string, { width: string, height: string, webp?: string, url?: string }> }[] }} */
  const body = await res.json();
  return body.data.flatMap((g) => {
    const big = g.images.fixed_height;
    const small = g.images.fixed_height_small ?? big;
    const preview = small?.webp ?? small?.url;
    // The core accepts only these IDs; skip anything else.
    if (!big || !preview || !/^[A-Za-z0-9]{1,64}$/.test(g.id)) return [];
    return [{ id: g.id, width: Number(big.width), height: Number(big.height), preview }];
  });
}
