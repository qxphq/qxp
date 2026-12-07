// Offline caching is off for now. Browsers that installed an earlier
// service worker fetch this one as its update: it deletes every cache,
// unregisters itself, and reloads open pages, which then load from the
// network. The app no longer registers a service worker (src/main.js).

self.addEventListener('install', () => self.skipWaiting());

self.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      await Promise.all((await caches.keys()).map((k) => caches.delete(k)));
      await self.registration.unregister();
      for (const c of await self.clients.matchAll({ type: 'window' })) c.navigate(c.url);
    })(),
  );
});
