/*
  Songs people edited with editor.js. What is kept on this device is the list of parts that stay, and the finished sound that
  the player plays in place of the file. The file itself, its downloads and everything the site knows about it stay as they are.

  With an account the list of parts follows it, never the sound: every device cuts its own. See /api/me/edits in server-accounts.js.
*/
(function () {
  const LOOK = "trackerEditorLook";
  const GONE = "trackerEditsGone", WHO = "trackerEditsAccount";
  // by song key: { key, parts, length, file, link, changed }. changed is when it was made here, 0 once the account has it,
  // and missing for an edit from before edits followed an account
  const items = new Map();
  const urls = new Map();

  const base = new Promise((done, fail) => {
    const ask = indexedDB.open("trackerEdits", 1);
    ask.onupgradeneeded = () => ask.result.createObjectStore("songs", { keyPath: "key" });
    ask.onsuccess = () => done(ask.result);
    ask.onerror = () => fail(new Error("this browser doesn't let the site keep files"));
  });
  async function store(mode, work) {
    const act = (await base).transaction("songs", mode);
    const ask = work(act.objectStore("songs"));
    return new Promise((done, fail) => {
      act.oncomplete = () => done(ask.result);
      act.onabort = act.onerror = () => fail(act.error || ask.error);
    });
  }
  const ready = store("readonly", all => all.getAll()).then(all => all.forEach(item => { if (!items.has(item.key)) items.set(item.key, item); })).catch(() => { /* a private window can refuse */ });

  const player = document.getElementById("player");
  const file = song => {
    const key = getSongKey(song), item = items.get(key);
    if (!item) return "";
    if (!urls.has(key)) urls.set(key, URL.createObjectURL(item.file));
    return urls.get(key);
  };
  // the edit that is being heard: a song that started before its edit was there still plays as the file is
  const heard = () => {
    const key = currentSong && getSongKey(currentSong);
    return key && urls.has(key) && player.src === urls.get(key) ? items.get(key) : null;
  };
  const toFile = at => { const item = heard(); return item ? trackerEditor.toSource(item.parts, at) : at; };
  const fromFile = at => { const item = heard(); return item ? trackerEditor.toEdited(item.parts, at) : at; };

  async function put(key, link, parts, wav, length, changed) {
    if (parts) {
      await store("readwrite", all => all.put({ key, link, parts, length, file: wav, changed }));
      navigator.storage?.persist?.().catch(() => {});
    } else await store("readwrite", all => all.delete(key));
    // read back, so that the page holds the file on the disk and not the one in memory
    const saved = parts ? await store("readonly", all => all.get(key)) : null;

    const playing = currentSong && getSongKey(currentSong) === key;
    const at = playing ? toFile(player.currentTime || 0) : 0;
    const old = urls.get(key);
    urls.delete(key);
    if (saved) items.set(key, saved); else items.delete(key);
    if (playing) {
      const start = saved ? trackerEditor.toEdited(saved.parts, at) : at;
      retryResumeAt = saved && start >= trackerEditor.lengthOf(saved.parts) - 1 ? 0 : start;
      player.src = songFile(currentSong);
    }
    if (old) URL.revokeObjectURL(old);
    loadNextSongAhead();    // the next song may have been loaded as it was before
  }
  async function keep(song, parts, wav, length) {
    const key = getSongKey(song), changed = Date.now();
    await put(key, song.link, parts, wav, length, changed);
    // other devices have to hear that an edit is gone
    const all = gone();
    delete all[key];
    if (!parts && read(WHO)) all[key] = { link: song.link, changed };
    write(GONE, JSON.stringify(all));
    showToast(!parts ? "The whole song plays again" : user ? "Edited. It plays like this on all your devices" : "Edited. It plays like this on this device");
    sync();
  }

  /* ---------------- the account ---------------- */

  let user = null, busy = false, again = false, making = false;
  let wanted = [];             // what other devices changed and this one still has to do
  const failed = new Set();    // tried again the next time the page is opened
  const read = name => { try { return localStorage.getItem(name); } catch (err) { return null; } };
  const write = (name, text) => { try { localStorage.setItem(name, text); } catch (err) { /* a private window can refuse */ } };
  const gone = () => { try { return JSON.parse(read(GONE)) || {}; } catch (err) { return {}; } };
  const plain = parts => parts.flatMap(part => [part.a, part.b, part.in || 0, part.out || 0, part.gap || 0, part.track ? 1 : 0]);
  const same = (one, two) => { const a = plain(one), b = plain(two); return a.length === b.length && a.every((value, i) => Math.abs(value - b[i]) < 1e-6); };

  async function sync() {
    if (!user || !window.trackerApi) return;
    if (busy) { again = true; return; }
    busy = true;
    const who = String(user);
    try {
      await ready;
      const first = read(WHO) !== who;    // all of this device's edits are new to this account
      if (first) write(GONE, "{}");
      const now = Date.now(), left = gone();
      const mine = [...items.values()].filter(item => item.link && (first || item.changed !== 0));
      const edits = [
        ...mine.map(({ key, link, parts, length, changed }) => ({ key, link, parts, length, age: changed ? now - changed : null })),
        ...Object.entries(left).map(([key, one]) => ({ key, link: one.link, parts: null, age: now - one.changed }))
      ];
      const res = await window.trackerApi("/api/me/edits", { body: { edits } });
      if (!res.ok || !Array.isArray(res.data.edits) || String(user) !== who) return;

      write(WHO, who);
      // anything changed here since then, or not taken by the site, is sent next time
      const taken = new Set(res.data.edits.map(one => one.key));
      for (const item of mine) if (taken.has(item.key) && items.get(item.key) === item) { item.changed = 0; await store("readwrite", all => all.put(item)); }
      const rest = gone();
      Object.keys(left).forEach(key => { if (taken.has(key) && rest[key]?.changed === left[key].changed) delete rest[key]; });
      write(GONE, JSON.stringify(rest));
      wanted = res.data.edits;
    } catch (err) {
      console.warn("Edited songs couldn't be synced", err);
    } finally {
      busy = false;
      if (again) { again = false; sync(); }
    }
    make();
  }

  // whether another device's edit still has to be done here. What was changed here and not sent yet goes first
  const news = one => {
    const mine = items.get(one.key);
    if (mine?.changed || gone()[one.key] || failed.has(one.key)) return false;
    return one.parts ? !mine || !same(mine.parts, one.parts) : Boolean(mine);
  };
  // one at a time, and never the song that is on: it goes on as it started
  async function make() {
    if (making || document.hidden) return;
    making = true;
    try {
      for (;;) {
        const one = wanted.find(one => news(one) && !(currentSong && getSongKey(currentSong) === one.key));
        if (!one) break;
        try {
          if (!one.parts) { await put(one.key, one.link, null); continue; }
          const res = await fetch(one.link);
          if (!res.ok) throw new Error(`the server answered ${res.status}`);
          const sound = await trackerEditor.decode(await res.arrayBuffer());
          const wav = trackerEditor.toWav(sound, one.parts);
          if (news(one) && !(currentSong && getSongKey(currentSong) === one.key)) await put(one.key, one.link, one.parts, wav, sound.duration, 0);
        } catch (err) {
          console.warn("An edit from another device couldn't be made here", err);
          failed.add(one.key);
        }
      }
    } finally { making = false; }
  }
  // edits from before this didn't say which file they are of. The song does
  async function learn(songs) {
    await ready;
    const lost = [...items.values()].filter(item => !item.link);
    if (!lost.length) return;
    const links = new Map(songs.map(song => [getSongKey(song), song.link]));
    const found = lost.filter(item => String(links.get(item.key) || "").startsWith("/"));
    if (!found.length) return;
    found.forEach(item => { item.link = links.get(item.key); });
    Promise.all(found.map(item => store("readwrite", all => all.put(item)))).then(sync).catch(() => {});
  }
  learn(songs);
  window.addEventListener("tracker-account", event => { user = event.detail?.id || null; wanted = []; sync(); });
  document.addEventListener("visibilitychange", () => { if (!document.hidden) { failed.clear(); sync(); } });
  window.addEventListener("online", () => { failed.clear(); sync(); });
  player.addEventListener("loadstart", () => { if (wanted.length) make(); });

  const can = song => Boolean(song) && isSongPlayable(song) && String(song.link || "").startsWith("/");
  function open(song) {
    if (!can(song)) return showToast("There is no file to edit for this song");
    const resume = !player.paused;
    player.pause();
    let look = isDesktop ? "lynx" : "lab";
    try { look = localStorage.getItem(LOOK) || look; } catch (err) { /* then it is the usual one */ }
    trackerEditor.open({
      title: songHeading(song), look, parts: items.get(getSongKey(song))?.parts || null,
      keepLook: to => { try { localStorage.setItem(LOOK, to); } catch (err) { /* only until the page closes */ } },
      file: async () => {
        const res = await fetch(window.trackerDownloads?.file(song) || song.link);
        if (!res.ok) throw new Error(`the server answered ${res.status}`);
        return res.arrayBuffer();
      },
      save: (parts, wav, length) => keep(song, parts, wav, length),
      closed: () => { if (resume) player.play().catch(() => {}); }
    });
  }

  window.trackerEdits = {
    file, toFile, fromFile, open, learn,
    has: song => items.has(getSongKey(song)),
    // how long the untouched file is, while an edit of it plays
    length: () => heard()?.length || 0,
    count: () => items.size,
    bytes: () => [...items.values()].reduce((sum, item) => sum + item.file.size, 0),
    action: song => can(song) && { icon: "edit", label: items.has(getSongKey(song)) ? "Change your edit" : "Edit song", run: () => open(song) }
  };
})();
