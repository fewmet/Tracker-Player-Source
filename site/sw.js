/*
  Opens the site without a connection, for browsers with downloaded songs. The network always goes first,
  so nobody sees an old page while there is one. The apps never load this file.
*/
const KEEP = "tracker-player-1";
const PAGE = ["/", "/customize.css", "/wrapped.js", "/account.js", "/report.js", "/sound-engine.js", "/sound.js", "/downloads.js", "/editor.js", "/edits.js", "/customize.js", "/artists"];

self.addEventListener("install", event => event.waitUntil(caches.open(KEEP).then(keep => keep.addAll(PAGE)).then(() => self.skipWaiting())));
self.addEventListener("activate", event => event.waitUntil(caches.keys()
  .then(names => Promise.all(names.filter(name => name.startsWith("tracker-player-") && name !== KEEP).map(name => caches.delete(name))))
  .then(() => self.clients.claim())));

self.addEventListener("fetch", event => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== location.origin || url.searchParams.has("fresh")) return;
  const home = request.mode === "navigate" && url.pathname === "/";
  if (!home && !/^\/(artists|artist-pics|songs|covers|sheet-image|[^/]+\.(js|css|json))$/.test(url.pathname)) return;

  url.searchParams.delete("cache");
  const key = home ? "/" : url.pathname + url.search;
  event.respondWith(fetch(request).then(answer => {
    if (answer.ok) {
      const copy = answer.clone();
      event.waitUntil(caches.open(KEEP).then(keep => keep.put(key, copy)).catch(() => {}));
    }
    return answer;
  }, async err => {
    const kept = await caches.match(key);
    if (kept) return kept;
    throw err;
  }));
});
