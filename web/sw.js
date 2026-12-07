// Push only (SPEC.md §6): no offline caching, no fetch handler. A push is
// an empty wake-up from the relay, so it can only say that something
// arrived. Safari drops the subscription of a site that gets a push and
// shows nothing, so every push shows a notification; the relay does not
// push a device while it has qxp open (it is reading its mailbox).

self.addEventListener('install', () => self.skipWaiting());

self.addEventListener('activate', (event) => {
  // Earlier versions cached files; this one never does.
  event.waitUntil(
    (async () => {
      await Promise.all((await caches.keys()).map((k) => caches.delete(k)));
      await self.clients.claim();
    })(),
  );
});

self.addEventListener('push', (event) => {
  event.waitUntil(self.registration.showNotification('qxp', { body: 'New message', icon: 'icons/icon-192.png' }));
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  event.waitUntil(
    (async () => {
      const open = (await self.clients.matchAll({ type: 'window', includeUncontrolled: true }))[0];
      if (open) await open.focus();
      else await self.clients.openWindow('./');
    })(),
  );
});
