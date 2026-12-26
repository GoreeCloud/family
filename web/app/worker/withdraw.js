// SPDX-License-Identifier: AGPL-3.0-or-later
// Served as worker.js to take a faulty version back from devices that have it.
self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) if (name.startsWith('family-app-')) await caches.delete(name);
    await self.registration.unregister();
  })());
});
