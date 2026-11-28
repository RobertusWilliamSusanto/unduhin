/* unduhin Service Worker: versioned static assets ONLY, never caches /api/*, with kill-switch */
"use strict";

const CACHE_VERSION = "unduhin-static-v5";
const KILL_SWITCH = false;
const STATIC_ASSETS = [
  "/",
  "/static/style.css",
  "/static/status.js",
  "/static/app.js",
  "/static/icon.svg",
  "/manifest.json",
];

self.addEventListener("install", (event) => {
  if (KILL_SWITCH) {
    self.skipWaiting();
    return;
  }
  event.waitUntil(
    caches.open(CACHE_VERSION).then((cache) => cache.addAll(STATIC_ASSETS))
  );
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(
        keys.map((key) => {
          if (KILL_SWITCH || key !== CACHE_VERSION) {
            return caches.delete(key);
          }
          return Promise.resolve();
        })
      )
    ).then(() => {
      if (KILL_SWITCH) {
        return self.registration.unregister();
      }
      return self.clients.claim();
    })
  );
});

self.addEventListener("message", (event) => {
  if (event.data && event.data.type === "KILL_SWITCH") {
    caches.keys()
      .then((keys) => Promise.all(keys.map((k) => caches.delete(k))))
      .then(() => self.registration.unregister());
  }
});

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (KILL_SWITCH || event.request.method !== "GET" || url.pathname.startsWith("/api/")) {
    return;
  }
  if (url.origin !== self.location.origin) {
    return;
  }
  event.respondWith(
    caches.match(event.request).then((cached) => cached || fetch(event.request))
  );
});
