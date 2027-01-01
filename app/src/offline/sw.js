// Keeps the app itself on the device, so that it opens without network. Map and road files are not touched here:
// the tiles along saved routes are kept by the app, everything personal stays out of this cache.
const VERSION = '__VERSION__', FILES = __FILES__;
const CACHE = `app-${VERSION}`, MANIFEST = '/data/manifest.json';

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(CACHE).then(async (cache) => {
    await cache.addAll(FILES.map((file) => new Request(file, { cache: 'reload' })));
    // The page asked for the list of map data before this worker was there. A server without maps has none yet.
    await cache.add(MANIFEST).catch(() => {});
  }).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (event) => {
  event.waitUntil(caches.keys()
    .then((names) => Promise.all(names.filter((name) => name.startsWith('app-') && name !== CACHE).map((name) => caches.delete(name))))
    .then(() => self.clients.claim()));
});

/** The newest from the server; without network, or when it takes too long, what is here. */
async function newest(request, kept) {
  const cache = await caches.open(CACHE);
  try {
    const answer = await fetch(request, { signal: AbortSignal.timeout(8000) });
    if (answer.ok) await cache.put(kept, answer.clone());
    return answer;
  } catch (error) {
    const found = await cache.match(kept, { ignoreVary: true });
    if (found) return found;
    throw error;
  }
}

self.addEventListener('fetch', (event) => {
  const { request } = event, url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== self.location.origin) return;
  if (url.pathname === MANIFEST) event.respondWith(newest(request, MANIFEST));
  else if (/^\/(data|api|l|mcp|oauth|todolino|\.well-known)(\/|$)/.test(url.pathname) && url.pathname !== '/oauth/authorize') return;
  // Pages of their own, not the app: kept under its name they would replace it.
  else if (url.pathname.startsWith('/licenses')) return;
  else if (request.mode === 'navigate') event.respondWith(newest(request, '/index.html'));
  else event.respondWith(caches.match(request, { ignoreSearch: true, ignoreVary: true }).then((found) => found ?? fetch(request)));
});
