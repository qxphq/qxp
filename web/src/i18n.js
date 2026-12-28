// Labels in the user's language: the dictionary for the browser's system
// language is imported at boot, the others are never fetched.
//
// Keys are flat and dotted by screen (`chat.send`, `settings.title`).

/** Every language with a dictionary; the first is the fallback. */
export const LANGS = ['en', 'de', 'ru'];

/** @typedef {keyof typeof import('./lang/en.js').lang} Key */

/** @type {Record<string, string>} */
let strings = {};
let current = 'en';

/**
 * The language to use for the browser's preference list: the first one with a
 * dictionary, matched by its primary subtag (`de-AT` → `de`), else `en`.
 * @param {readonly string[]} tags
 */
export function pickLang(tags) {
  for (const tag of tags) {
    const base = tag.toLowerCase().split('-')[0];
    if (LANGS.includes(base)) return base;
  }
  return 'en';
}

/** @type {Record<string, () => Promise<{ lang: Record<string, string> }>>} */
const loaders = {
  en: () => import('./lang/en.js'),
  de: () => import('./lang/de.js'),
  ru: () => import('./lang/ru.js'),
};

/** @param {string} lang @returns {Promise<Record<string, string> | null>} */
async function loadOne(lang) {
  try {
    return (await loaders[lang]()).lang;
  } catch {
    return null;
  }
}

/** Loads the dictionary for the browser's language list, English if that one
 * fails. Call once, before drawing.
 * @param {readonly string[]} [tags] */
export async function loadLabels(tags = navigator.languages?.length ? navigator.languages : [navigator.language]) {
  const wanted = pickLang(tags);
  for (const lang of wanted === 'en' ? ['en'] : [wanted, 'en']) {
    const dict = await loadOne(lang);
    if (!dict) continue;
    setLabels(dict, lang);
    if (typeof document !== 'undefined') document.documentElement.lang = current;
    return;
  }
}

/**
 * Sets the labels directly: for the service worker, where `import()` is not
 * allowed, so it imports every dictionary and picks one.
 * @param {Record<string, string>} dict @param {string} lang
 */
export function setLabels(dict, lang) {
  strings = dict;
  current = lang;
}

/** The language the labels are in, for `Intl`. */
export function locale() {
  return current;
}

/**
 * A label from the loaded dictionary. `{name}` in it is replaced by
 * `params.name`; a key with no text shows the key itself.
 * @param {Key} key
 * @param {Record<string, string | number>} [params]
 */
export function t(key, params) {
  const text = strings[key] ?? key;
  return params ? text.replace(/\{(\w+)\}/g, (m, k) => (k in params ? String(params[k]) : m)) : text;
}
