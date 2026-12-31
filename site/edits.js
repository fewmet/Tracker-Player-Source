/*
  Songs people edited with editor.js. What is kept on this device is the list of parts that stay, and the finished sound that
  the player plays in place of the file. The file itself, its downloads and everything the site knows about it stay as they are.
*/
(function () {
  const LOOK = "trackerEditorLook";
  const items = new Map();   // by song key: { key, parts, length, file }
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
  store("readonly", all => all.getAll()).then(all => all.forEach(item => { if (!items.has(item.key)) items.set(item.key, item); })).catch(() => { /* a private window can refuse */ });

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

  async function keep(song, parts, wav, length) {
    const key = getSongKey(song);
    if (parts) {
      await store("readwrite", all => all.put({ key, parts, length, file: wav }));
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
    showToast(saved ? "Edited. It plays like this on this device" : "The whole song plays again");
  }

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
    file, toFile, fromFile, open,
    has: song => items.has(getSongKey(song)),
    // how long the untouched file is, while an edit of it plays
    length: () => heard()?.length || 0,
    count: () => items.size,
    bytes: () => [...items.values()].reduce((sum, item) => sum + item.file.size, 0),
    action: song => can(song) && { icon: "edit", label: items.has(getSongKey(song)) ? "Change your edit" : "Edit song", run: () => open(song) }
  };
})();
