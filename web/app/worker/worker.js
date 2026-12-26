// SPDX-License-Identifier: AGPL-3.0-or-later
// Keeps the files of this app for use without a connection, and nothing else.
// The list and the version are filled in by scripts/worker.mjs.
const VERSION = '__VERSION__';
const FILES = __FILES__;
const PREFIX = 'family-app-';
const CACHE = PREFIX + VERSION;
const url = (path) => new URL(path, self.registration.scope).href;
const KNOWN = new Set(FILES.map((f) => url(f.path)));

// All files or none. Each must be exactly the file of this version.
self.addEventListener('install', (event) => {
  event.waitUntil((async () => {
    const answers = await Promise.all(FILES.map(async (f) => {
      const answer = await fetch(new Request(url(f.path), { cache: 'no-store', credentials: 'same-origin', integrity: f.integrity }));
      if (!answer.ok || answer.redirected) throw new Error('Incomplete version');
      return [url(f.path), answer];
    }));
    const cache = await caches.open(CACHE);
    try { await Promise.all(answers.map(([key, answer]) => cache.put(key, answer))); } catch (error) { await caches.delete(CACHE); throw error; }
  })());
});
// A new version waits until every open window of the old one is closed.
self.addEventListener('activate', (event) => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) if (name.startsWith(PREFIX) && name !== CACHE) await caches.delete(name);
  })());
});
self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET' || new URL(request.url).origin !== self.location.origin) return;
  const page = request.mode === 'navigate';
  const plain = request.url.split(/[?#]/)[0];
  const key = page && plain === url('./') ? url('index.html') : plain;
  // Everything outside the list goes to the network and is never kept.
  if (!KNOWN.has(key)) return;
  event.respondWith((async () => (await (await caches.open(CACHE)).match(key)) ?? fetch(request))());
});
