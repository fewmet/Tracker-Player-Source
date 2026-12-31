/*
  Songs kept in this browser or app for playing without a connection, each with its cover and its lyrics.
  The files are the site's own, untouched. sw.js opens the page itself without a connection.
*/
(function () {
  const esc = text => String(text).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const inApp = Boolean(window.chrome?.webview || window.ipc);
  const ORDER = "trackerDownloadsOrder";
  let items = new Map();       // by song key: { key, song, bytes, at, file, cover, lyrics }
  let waiting = [];
  let part = 0;                // how much of the song that is coming in is there, 0 to 1
  let coming = null;           // the request of that song
  let reading = false;
  let safe = true;             // whether the browser promised not to throw them away by itself
  const urls = new Map();

  /* ---------------- storage ---------------- */

  const base = new Promise((done, fail) => {
    const ask = indexedDB.open("trackerDownloads", 1);
    ask.onupgradeneeded = () => { ask.result.createObjectStore("songs", { keyPath: "key" }); ask.result.createObjectStore("state"); };
    ask.onsuccess = () => done(ask.result);
    ask.onerror = () => fail(new Error("this browser doesn't let the site keep files"));
  });
  base.catch(() => {}); // told when a song is downloaded
  async function store(name, mode, work) {
    const act = (await base).transaction(name, mode);
    const ask = work(act.objectStore(name));
    return new Promise((done, fail) => {
      act.oncomplete = () => done(ask.result);
      act.onabort = act.onerror = () => fail(act.error || ask.error);
    });
  }
  const saveWaiting = () => store("state", "readwrite", all => all.put(waiting, "waiting")).catch(() => {});

  const ready = Promise.all([store("songs", "readonly", all => all.getAll()), store("state", "readonly", all => all.get("waiting"))]).then(([songs, rest]) => {
    songs.sort((a, b) => b.at - a.at).forEach(item => items.set(item.key, item));
    waiting = (rest || []).filter(song => !items.has(getSongKey(song)));
    if (items.size || waiting.length) openOffline();
    navigator.storage?.persisted?.().then(yes => { safe = yes || inApp; });
    show();
    run();
  }).catch(() => { /* a private window can refuse: then there is nothing to show */ });

  // the page itself, for a browser. The Windows and Mac apps keep it their own way
  function openOffline() {
    if (inApp || !navigator.serviceWorker) return;
    // the first time, what this page already loaded is asked for again, so that it is kept too
    if (!navigator.serviceWorker.controller) navigator.serviceWorker.oncontrollerchange = () => {
      navigator.serviceWorker.oncontrollerchange = null;
      performance.getEntriesByType("resource").map(one => one.name)
        .filter(name => name.startsWith(location.origin) && /^\/(artists|artist-pics|songs|covers|sheet-image|cover-links)/.test(new URL(name).pathname))
        .forEach(name => fetch(name).catch(() => {}));
    };
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  }

  const url = (key, what) => {
    const blob = items.get(key)?.[what];
    if (!blob) return "";
    if (!urls.has(what + key)) urls.set(what + key, URL.createObjectURL(blob));
    return urls.get(what + key);
  };
  const size = bytes => bytes < 1e6 ? `${Math.max(1, Math.round(bytes / 1e3))} kB` : bytes < 1e9 ? `${(bytes / 1e6).toFixed(1)} MB` : `${(bytes / 1e9).toFixed(2)} GB`;
  const count = many => `${many} ${many === 1 ? "song" : "songs"}`;
  const taken = item => item.bytes + (item.cover?.size || 0) + (item.lyrics ? JSON.stringify(item.lyrics).length : 0);
  const total = () => [...items.values()].reduce((sum, item) => sum + taken(item), 0);

  // what a file is, by how it begins. False for an error page and the like
  function isSound(bytes) {
    const text = String.fromCharCode(...bytes);
    return /^(OggS|RIFF|fLaC|FORM|ID3)/.test(text) || text.slice(4, 8) === "ftyp" || (bytes[0] === 0x1a && bytes[1] === 0x45) || (bytes[0] === 0xff && (bytes[1] & 0xe0) === 0xe0);
  }

  /* ---------------- downloading ---------------- */

  const can = song => Boolean(song) && !unavailableReason(song) && String(song.link || "").startsWith("/");
  const isWaiting = song => waiting.some(one => getSongKey(one) === getSongKey(song));

  function add(songs) {
    const seen = new Set();
    // the name of the artist goes along: without a connection its tracker may not be open
    const fresh = songs.filter(song => {
      const key = getSongKey(song);
      return can(song) && !items.has(key) && !isWaiting(song) && !seen.has(key) && seen.add(key);
    }).map(song => ({ ...song, artistName: songArtistName(song) }));
    if (!fresh.length) return showToast(songs.length === 1 ? "There is no file to download for this song" : "Every song here that has a file is downloaded");

    waiting.push(...fresh);
    showToast(fresh.length === 1 ? `Downloading ${displaySongName(fresh[0])}` : `Downloading ${count(fresh.length)}`);
    openOffline();
    navigator.storage?.persist?.().then(yes => { safe = yes || inApp; show(); });
    saveWaiting();
    show();
    run();
  }

  async function run() {
    if (!coming && waiting.length && navigator.onLine !== false) {
      coming = new AbortController();
      while (waiting.length && navigator.onLine !== false) {
        const song = waiting[0];
        part = 0;
        let problem = "";
        try {
          await fetchSong(song, coming.signal);
        } catch (err) {
          if (coming.signal.aborted) { coming = new AbortController(); continue; }
          if (navigator.onLine === false) break;
          problem = err.name === "QuotaExceededError" ? "there is not enough room left" : err.message || "it couldn't be saved";
        }
        waiting = waiting.filter(one => one !== song);
        saveWaiting();
        if (problem) showToast(`${displaySongName(song)}: ${problem}`);
        show();
        readLyrics();
      }
      coming = null;
    }
    readLyrics();
  }

  async function fetchSong(song, signal) {
    const res = await fetch(song.link, { signal }).catch(err => { throw signal.aborted ? err : new Error("the connection dropped. Try again"); });
    if (!res.ok) throw new Error(`the server answered ${res.status}, so it wasn't downloaded`);
    const whole = res.headers.get("Content-Encoding") ? 0 : Number(res.headers.get("Content-Length")) || 0;
    const parts = [];
    let got = 0;
    let told = 0;
    const from = res.body.getReader();
    for (;;) {
      const { done, value } = await from.read().catch(err => { throw signal.aborted ? err : new Error("the connection dropped. Try again"); });
      if (done) break;
      parts.push(value);
      got += value.length;
      if (whole) part = got / whole;
      if (Date.now() - told > 250) { told = Date.now(); showPart(); }
    }
    if (!got || (whole && got !== whole)) throw new Error("the file didn't arrive whole. Try again");
    const file = new Blob(parts, { type: res.headers.get("Content-Type") || "" });
    if (!isSound(new Uint8Array(await file.slice(0, 12).arrayBuffer()))) throw new Error("that link holds no song file");

    const picture = getCoverForEra(song.era, song);
    let cover = null;
    for (const address of new Set(picture ? [largeCover(picture), picture] : [])) {
      const answer = await fetch(address, { signal }).catch(() => null);   // some hosts only let a page show their pictures
      const blob = answer?.ok ? await answer.blob().catch(() => null) : null;
      if (blob?.type.startsWith("image/")) { cover = blob; break; }
    }
    if (signal.aborted) throw new DOMException("Stopped", "AbortError");

    const key = getSongKey(song);
    await store("songs", "readwrite", all => all.put({ key, song, bytes: got, at: Date.now(), file, cover, lyrics: null }));
    // read back, so that the page holds the file on the disk and not the one in memory
    const saved = await store("songs", "readonly", all => all.get(key));
    items = new Map([[key, saved], ...items]);
  }

  const seconds = key => new Promise(done => {
    const sound = new Audio();
    const tell = () => done(Number.isFinite(sound.duration) ? sound.duration : 0);
    sound.onloadedmetadata = sound.onerror = tell;
    setTimeout(tell, 5000);
    sound.preload = "metadata";
    sound.src = url(key, "file");
  });

  // The lyrics come after the song, since the site may have to listen to it first
  async function readLyrics() {
    if (reading) return;
    reading = true;
    const tried = new Set();
    for (;;) {
      const item = [...items.values()].find(one => !one.lyrics && !tried.has(one.key));
      if (!item || navigator.onLine === false) break;
      tried.add(item.key);
      const online = () => navigator.onLine !== false && items.has(item.key);
      const keep = async words => {
        if (!words || !items.has(item.key)) return;
        item.lyrics = words;
        await store("songs", "readwrite", all => all.put(item)).catch(() => {});
        show();
      };
      await readLyricsOf(item.song, await seconds(item.key), online, keep).then(keep).catch(() => {});
    }
    reading = false;
  }

  function forget(key) {
    ["file", "cover"].forEach(what => {
      const old = urls.get(what + key);
      // the song that is on keeps its file until the next one
      if (old && document.getElementById("player").src !== old) URL.revokeObjectURL(old);
      urls.delete(what + key);
    });
    items.delete(key);
  }
  async function remove(song) {
    const key = getSongKey(song);
    if (isWaiting(song)) {
      const first = getSongKey(waiting[0]) === key;
      waiting = waiting.filter(one => getSongKey(one) !== key);
      saveWaiting();
      if (first) coming?.abort();
    }
    if (items.has(key)) {
      await store("songs", "readwrite", all => all.delete(key));
      forget(key);
    }
    show();
  }
  async function removeAll() {
    waiting = [];
    coming?.abort();
    saveWaiting();
    await store("songs", "readwrite", all => all.clear());
    [...items.keys()].forEach(forget);
    show();
  }

  addEventListener("online", () => { run(); show(); });
  addEventListener("offline", () => show());

  /* ---------------- for the player ---------------- */

  const offline = () => navigator.onLine === false && items.size > 0;
  window.trackerDownloads = {
    ready, add, remove, can, offline, isWaiting,
    has: song => items.has(getSongKey(song)),
    file: song => url(getSongKey(song), "file"),
    cover: song => song && navigator.onLine === false ? url(getSongKey(song), "cover") : "",
    lyrics: song => items.get(getSongKey(song))?.lyrics || null,
    // what comes after a song when nothing in the queue is here
    another(song, shuffle) {
      const all = sorted().filter(isSongPlayable);
      const at = all.findIndex(one => getSongKey(one) === getSongKey(song || {}));
      if (!shuffle || all.length < 2) return all[(at + 1) % all.length];
      const rest = all.filter((_, i) => i !== at);
      return rest[Math.floor(Math.random() * rest.length)];
    },
    action(song) {
      if (this.has(song)) return { icon: "remove", label: "Remove download", run: () => remove(song).then(() => showToast("Download removed", { actionLabel: "Undo", onAction: () => add([song]) })) };
      if (isWaiting(song)) return { icon: "remove", label: "Stop downloading", run: () => remove(song) };
      return can(song) && { icon: "offline", label: "Download for offline", run: () => add([song]) };
    }
  };

  /* ---------------- the page ---------------- */

  const order = () => { try { return localStorage.getItem(ORDER) || "new"; } catch (err) { return "new"; } };
  function sorted() {
    const all = [...items.values()];
    if (order() === "big") all.sort((a, b) => b.bytes - a.bytes);
    if (order() === "name") all.sort((a, b) => displaySongName(a.song).localeCompare(displaySongName(b.song)));
    return all.map(item => item.song);
  }
  function play(shuffled, from) {
    const list = sorted().filter(isSongPlayable);
    if (!list.length) return;
    if (shuffled !== undefined) { playMode = shuffled ? "shuffle" : "order"; updateShuffleButton(); }
    const at = from ? Math.max(list.findIndex(song => getSongKey(song) === getSongKey(from)), 0) : 0;
    const rest = list.slice(at + 1).concat(list.slice(0, at));
    const all = playMode === "shuffle" ? (from ? [list[at], ...shuffleInPlace(rest)] : shuffleInPlace(list)) : [list[at], ...rest];
    startPlaylistPlayback({ id: "downloads", name: "Downloads" }, all, 0);
  }

  const isOpen = () => isDesktop ? desktopView === "downloadsModal" : !isModalHidden("downloadsModal");
  function showPart() {
    const text = document.querySelector("#downloadsBody [data-part]");
    if (text) text.textContent = `${Math.round(part * 100)}%`;
  }
  function show() {
    const sub = document.getElementById("downloadsSub");
    if (sub) sub.textContent = items.size ? `${count(items.size)} · ${size(total())}` : "Plays without a connection";
    if (isOpen()) window.renderDownloads();
  }

  let drawn = 0;
  window.renderDownloads = async function () {
    const mine = ++drawn;
    const body = document.getElementById("downloadsBody");
    const room = await navigator.storage?.estimate?.().catch(() => null);
    if (mine !== drawn) return;
    const songs = sorted();
    const left = room?.quota ? Math.max(room.quota - room.usage, 0) : 0;

    body.innerHTML = `
      ${!songs.length ? "" : `<div class="eraActions compact">
        <button class="eraActionBtn primary" type="button" data-do="play"><svg viewBox="0 0 24 24" fill="currentColor"><path d="M6.6 4.6c0-1 1.1-1.6 1.9-1.1l11 6.6c.8.5.8 1.7 0 2.2l-11 6.6c-.8.5-1.9-.1-1.9-1.1V4.6z"/></svg>Play</button>
        <button class="eraActionBtn" type="button" data-do="shuffle"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7h3.2c1.3 0 2.2.7 2.9 1.7l5 7c.7 1 1.6 1.7 2.9 1.7H21"/><path d="M3 17h3.2c1.3 0 2.2-.7 2.9-1.7l.5-.7"/><path d="M14.3 9.4l.7-.7C15.7 7.7 16.6 7 17.9 7H21"/><path d="M18.4 4.4L21 7l-2.6 2.6M18.4 14.8L21 17.4 18.4 20"/></svg>Shuffle</button>
      </div>`}
      <div class="setGroup">
        <div class="setLabel">Storage</div>
        <div class="setCard">
          <div class="formRow"><span>Downloaded songs</span><span class="downFact">${size(total()).replace(/^1 kB$/, items.size ? "1 kB" : "0 MB")}</span></div>
          ${window.trackerEdits?.count() ? `<div class="formRow"><span>Edited songs</span><span class="downFact">${trackerEdits.count()} · ${size(trackerEdits.bytes())}</span></div>` : ""}
          ${left ? `<div class="formRow"><span>Room left for more</span><span class="downFact">${size(left)}</span></div>` : ""}
          ${songs.length > 1 ? `<label class="formRow"><span>Order</span><span class="selectWrap"><select id="downOrder">${[["new", "Newest first"], ["big", "Largest first"], ["name", "By title"]].map(([key, name]) =>
            `<option value="${key}"${key === order() ? " selected" : ""}>${name}</option>`).join("")}</select><svg class="selectArrow" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5L6 8.5L10 4.5"/></svg></span></label>` : ""}
          ${songs.length ? `<button class="formRow rowButton downDanger" type="button" data-do="clear"><span>Remove all downloads</span></button>` : ""}
        </div>
      </div>
      ${songs.length && !safe ? `<p class="downNote">A browser may clear these by itself when it runs low on room. The apps never do.</p>` : ""}
      <div id="downloadsList"></div>`;

    const list = body.querySelector("#downloadsList");
    if (!songs.length && !waiting.length) list.innerHTML = `<div class="emptyText">Nothing downloaded yet. Open the three dots next to a song, then Download for offline.</div>`;

    waiting.forEach((song, i) => {
      const row = document.createElement("div");
      row.className = "listItem";
      row.innerHTML = `${rowArtHtml(song)}<div class="songText"><div class="songTitle">${esc(displaySongName(song))}</div><div class="songMeta">${formatSongInfo(song)}</div></div>
        <span class="downSize"${i ? "" : " data-part"}>${i || !coming ? "Waiting" : `${Math.round(part * 100)}%`}</span>
        <button class="rowMoreBtn" type="button" title="Stop" aria-label="Stop downloading"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg></button>`;
      row.querySelector("button").onclick = () => remove(song);
      list.appendChild(row);
    });
    songs.forEach(song => {
      const key = getSongKey(song);
      const row = document.createElement("div");
      row.className = "listItem clickable" + (key === currentSongKey ? " nowPlayingRow" : "");
      row.onclick = () => play(undefined, song);
      row.innerHTML = `${rowArtHtml(song)}<div class="songText"><div class="songTitle">${esc(displaySongName(song))}</div><div class="songMeta">${formatSongInfo(song)}</div></div>
        <span class="downSize">${size(items.get(key).bytes)}</span>${playlistAddBtnHtml()}`;
      const own = url(key, "cover");
      if (own) row.querySelector(".rowArt").src = own;
      wirePlaylistAddBtn(row, song);
      list.appendChild(row);
    });

    body.querySelectorAll("[data-do]").forEach(btn => { btn.onclick = () => ({
      play: () => play(false), shuffle: () => play(true),
      clear: () => openPromptDialog({ title: "Remove All Downloads?", text: `${count(items.size)} and their lyrics will be removed from this device. Your playlists stay.`, confirmLabel: "Remove", destructive: true,
        onConfirm: () => removeAll().then(() => showToast("Downloads removed")) })
    })[btn.dataset.do](); });
    const pick = body.querySelector("#downOrder");
    if (pick) pick.onchange = () => { try { localStorage.setItem(ORDER, pick.value); } catch (err) {} window.renderDownloads(); };
  };
  window.openDownloads = function () {
    show();
    window.renderDownloads();
    openModal("downloadsModal");
  };
  show();

  const style = document.createElement("style");
  style.textContent = `
    .downFact { flex: none !important; color: var(--muted); font-variant-numeric: tabular-nums; }
    .downSize { flex: none; font-size: 14px; color: var(--muted); font-variant-numeric: tabular-nums; }
    .downDanger { color: #ff6b6b; }
    .downNote { margin: 0 4px 16px; font-size: 14px; line-height: 1.4; color: var(--muted); }
    #downloadsBody .eraActions { margin-bottom: 18px; }
    .downMark { display: inline-block; width: 13px; height: 13px; margin-right: 5px; vertical-align: -2px; color: var(--green); flex: none; }
  `;
  document.head.appendChild(style);
})();
