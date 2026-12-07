// Service worker: the app starts from its cache, offline too, and every
// start refreshes the cache in the background, so the next start runs the
// newest files (stale-while-revalidate). Relay requests are cross-origin
// and never touched.

const CACHE = 'qxp';
const FILES = [
  './',
  'index.html',
  'style.css',
  'icon.svg',
  'manifest.webmanifest',
  'icons/icon-180.png',
  'icons/icon-192.png',
  'icons/icon-512.png',
  'icons/maskable-512.png',
  'pkg/qxp_wasm.js',
  'pkg/qxp_wasm_bg.wasm',
  'src/main.js',
  'src/engine.js',
  'src/store.js',
  'src/model.js',
  'src/dom.js',
  'src/ui.js',
  'src/screens/onboarding.js',
  'src/screens/chats.js',
  'src/screens/chat.js',
  'src/screens/people.js',
  'src/screens/settings.js',
];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((c) => c.addAll(FILES.map((f) => new Request(f, { cache: 'reload' }))))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET' || new URL(req.url).origin !== self.location.origin) return;
  event.respondWith(
    caches.open(CACHE).then(async (cache) => {
      const cached = await cache.match(req, { ignoreSearch: true });
      const fresh = fetch(req, { cache: 'no-cache' })
        .then((res) => {
          if (res.ok) cache.put(req, res.clone());
          return res;
        })
        .catch(() => cached ?? Response.error());
      if (cached) {
        event.waitUntil(fresh.then(() => undefined));
        return cached;
      }
      return fresh;
    }),
  );
});
