// Runs before everything else in the page. Windows lets the app answer the page's own requests. macOS does not,
// so here the page asks the app first: data through messages, songs through tp:// addresses.
if (window === top) {
  const waiting = new Map();
  // never the same number twice, also not after a reload
  let last = Date.now() * 1000;
  const siteFetch = window.fetch;

  window.fetch = (input, options = {}) => {
    const plain = typeof input === "string" || input instanceof URL;
    const url = plain && URL.canParse(input, location.href) && new URL(input, location.href);
    if (!url || url.origin !== location.origin || (options.method || "GET").toUpperCase() !== "GET") {
      return siteFetch(input, options);
    }
    return new Promise((done, fail) => {
      const signal = options.signal;
      if (signal && signal.aborted) return fail(signal.reason);
      const id = ++last;
      if (signal) signal.addEventListener("abort", () => { if (waiting.delete(id)) fail(signal.reason); }, { once: true });
      waiting.set(id, { done, ask: () => done(siteFetch(input, options)) });
      window.ipc.postMessage(`get:${id}:${url.href}`);
    });
  };

  // status 0: the app has no answer, so the site is asked
  window.appAnswer = (id, status, type, body) => {
    const one = waiting.get(id);
    if (!one) return;
    waiting.delete(id);
    if (status) one.done(new Response(body, { status, headers: { "Content-Type": type } }));
    else one.ask();
  };

  const src = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "src");
  Object.defineProperty(HTMLMediaElement.prototype, "src", {
    ...src,
    set(value) {
      const url = this.id === "player" && URL.canParse(value, location.href) && new URL(value, location.href);
      const song = url && url.origin === location.origin && /^\/(stream|imgur|pixeldrain|drive|exoshare|convert)\b/.test(url.pathname);
      src.set.call(this, song ? `tp://localhost${url.pathname}${url.search}` : value);
    },
  });
}
