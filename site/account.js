/*
  Accounts, sync, play counting and leaderboards (browser side).

  The server keeps: a username, a scrypt hash of the password, this person's
  playlists/settings (encrypted), and play counts. The login is an HttpOnly
  cookie - this script never sees it and can't leak it. Staying logged in is
  automatic until "Log out".

  Sync model
    - Logging in on a device merges: playlists from both sides are kept,
      settings come from the account.
    - After that the account is the source of truth: every change here is
      pushed a moment later, and every page load pulls the latest copy.
*/
(function () {
  const SYNC_KEY = /^tracker(Playlists(:[a-z0-9_-]{1,64})?|HideSnippets|HidePartial|HideReleased|HideEmoji|TitleParts|ShowUnavailable|SeparateData|ArtistOrder|MixArtists|CustomArtists|HiddenArtists|DefaultArtist)$/;
  const PLAYLIST_KEY = /^trackerPlaylists(:|$)/;
  const MIN_LISTEN = 30;

  const account = { enabled: false, url: "", username: null, ready: false };
  window.trackerAccount = account;

  /* ---------------- requests ---------------- */

  async function api(path, options) {
    const opts = options || {};
    const headers = { "X-TP": "1" };
    if (opts.body !== undefined) headers["Content-Type"] = "application/json";

    try {
      const res = await fetch(path, {
        method: opts.method || (opts.body !== undefined ? "POST" : "GET"),
        credentials: "same-origin",
        headers,
        body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
        keepalive: Boolean(opts.keepalive)
      });

      let data = {};
      try { data = await res.json(); } catch (err) {}
      return { ok: res.ok, status: res.status, data };
    } catch (err) {
      return { ok: false, status: 0, data: { error: "Can't reach the server. Check your connection." } };
    }
  }

  window.trackerApi = api;   // customize.js syncs the design with it

  /* ---------------- local storage sync ---------------- */

  const store = window.localStorage;
  let applying = false;
  let pushTimer = null;

  function collectLocal() {
    const out = {};
    try {
      for (let i = 0; i < store.length; i++) {
        const key = store.key(i);
        if (SYNC_KEY.test(key)) out[key] = store.getItem(key);
      }
    } catch (err) {}
    return out;
  }

  function schedulePush() {
    if (!account.username) return;
    clearTimeout(pushTimer);
    pushTimer = setTimeout(pushNow, 1200);
  }

  function pushNow(keepalive) {
    clearTimeout(pushTimer);
    pushTimer = null;
    if (!account.username) return Promise.resolve();
    return api("/api/me/data", { method: "PUT", body: { data: collectLocal() }, keepalive });
  }

  // any change to a synced key, from anywhere in the player, gets pushed
  try {
    const proto = Object.getPrototypeOf(store);
    const originalSet = proto.setItem;
    const originalRemove = proto.removeItem;

    proto.setItem = function (key, value) {
      originalSet.call(this, key, value);
      if (this === store && !applying && SYNC_KEY.test(String(key))) schedulePush();
    };
    proto.removeItem = function (key) {
      originalRemove.call(this, key);
      if (this === store && !applying && SYNC_KEY.test(String(key))) schedulePush();
    };
  } catch (err) {}

  // a change made just before closing the tab still gets saved
  window.addEventListener("pagehide", () => { if (pushTimer) pushNow(true); });

  function parseList(raw) {
    try {
      const list = JSON.parse(raw || "[]");
      return Array.isArray(list) ? list : [];
    } catch (err) {
      return [];
    }
  }

  // playlists from both sides, the account's copy winning for the same playlist
  function mergePlaylists(serverRaw, localRaw) {
    const server = parseList(serverRaw);
    const ids = new Set(server.map(item => item && item.id));
    const names = new Set(server.map(item => String(item && item.name || "").toLowerCase()));

    parseList(localRaw).forEach(item => {
      if (!item || !item.id || ids.has(item.id) || names.has(String(item.name || "").toLowerCase())) return;
      server.push(item);
      ids.add(item.id);
    });

    return JSON.stringify(server);
  }

  /*
    mode "merge"   first login on this device: keep both sides' playlists
    mode "replace" normal page load: the account's copy is the truth
    Returns true when anything on this device changed.
  */
  async function pullFromAccount(mode) {
    const res = await api("/api/me/data");
    if (!res.ok) return false;

    const remote = res.data.data || {};
    const hasRemote = res.data.updated > 0;
    const local = collectLocal();
    const result = {};

    if (!hasRemote) {
      // brand-new account: this device's data becomes the account's
      await pushNow();
      return false;
    }

    if (mode === "merge") {
      Object.assign(result, local, remote);
      Object.keys(result).forEach(key => {
        if (PLAYLIST_KEY.test(key) && local[key] && remote[key]) result[key] = mergePlaylists(remote[key], local[key]);
      });
    } else {
      Object.assign(result, remote);
    }

    let changed = false;
    applying = true;
    try {
      Object.keys(local).forEach(key => {
        if (!(key in result)) { store.removeItem(key); changed = true; }
      });
      Object.keys(result).forEach(key => {
        if (store.getItem(key) !== result[key]) { store.setItem(key, result[key]); changed = true; }
      });
    } catch (err) {
    } finally {
      applying = false;
    }

    if (mode === "merge") await pushNow();
    return changed;
  }

  // reload so the player picks up what came from the account - once
  function reloadOnce() {
    try {
      const last = Number(sessionStorage.getItem("tpSyncReload") || 0);
      if (Date.now() - last < 15000) return;
      sessionStorage.setItem("tpSyncReload", String(Date.now()));
    } catch (err) {}
    location.reload();
  }

  /* ---------------- play counting ---------------- */

  let listen = { key: null, secs: 0, last: 0, play: null };

  // tells the server how long a counted play went on, for Wrapped
  function reportListen(one, done) {
    if (!one.play || (one.told === Math.round(one.secs) && !done)) return;
    one.told = Math.round(one.secs);
    one.play.then(play => {
      if (play) api("/api/plays/heard", { body: { play, seconds: one.told, done: Boolean(done) }, keepalive: true });
    });
  }

  function trackListening() {
    const player = document.getElementById("player");
    if (!player) return;

    player.addEventListener("ended", () => { reportListen(listen, true); listen.key = null; });
    player.addEventListener("seeking", () => { listen.last = player.currentTime || 0; });
    window.addEventListener("pagehide", () => reportListen(listen));
    document.addEventListener("visibilitychange", () => { if (document.hidden) reportListen(listen); });

    player.addEventListener("timeupdate", () => {
      if (!account.username || typeof currentSong === "undefined" || !currentSong) return;

      const key = typeof currentSongKey !== "undefined" ? currentSongKey : null;
      const now = player.currentTime || 0;

      if (key !== listen.key) {
        if (listen.key !== null) reportListen(listen);
        listen = { key, secs: 0, last: now, play: null };
        return;
      }

      const step = now - listen.last;
      listen.last = now;
      if (step > 0 && step < 3 && !player.paused) listen.secs += step;

      if (!listen.play && listen.secs >= MIN_LISTEN) {
        const song = currentSong;
        listen.play = api("/api/plays", {
          body: {
            artist: song.artist || (typeof artistKey !== "undefined" ? artistKey : ""),
            era: song.era || "",
            song: key,
            listened: Math.round(listen.secs)
          }
        }).then(res => res.data.play);
      }
    });
  }

  /* ---------------- UI helpers ---------------- */

  const esc = text => String(text == null ? "" : text)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#039;");

  function setStatus(text) {
    const el = document.getElementById("status");
    if (el) el.innerText = text;
  }

  function show(id) {
    if (typeof openModal === "function") openModal(id);
    else document.getElementById(id).style.display = "block";
  }

  function hide(id) {
    if (typeof closeModal === "function") closeModal(id);
    else document.getElementById(id).style.display = "none";
  }

  /*
    Tells the stats (analytics.js) who is logged in, so PostHog can tie a
    person's plays and feature use to their account. The account's number is
    the ID, so a renamed or re-used username never mixes two people up.
  */
  function announceAccount(created) {
    window.trackerAccount = account.username
      ? { id: account.id, username: account.username, created: account.created || null, isNew: Boolean(created) }
      : null;
    try {
      window.dispatchEvent(new CustomEvent("tracker-account", { detail: window.trackerAccount }));
    } catch (err) {}
  }

  function updateAccountButtons() {
    const btn = document.getElementById("accountBtn");
    const label = document.getElementById("accountLabel");
    if (btn) btn.innerText = account.username ? "Manage" : (account.enabled ? "Log in" : "Open");
    if (label) label.innerText = account.username ? `Account · ${account.username}` : "Account";
  }

  /* ---------------- account sheet ---------------- */

  let sheetMode = "login";

  function ensureAccountSheet() {
    if (document.getElementById("accountSheet")) return;

    const sheet = document.createElement("div");
    sheet.id = "accountSheet";
    sheet.className = "modalOverlay";
    sheet.innerHTML = `
      <div class="modalBox">
        <div class="sheetGrabber"></div>
        <div class="modalHeader">
          <h2>Account</h2>
          <button class="closeBtn" type="button" id="accountCloseBtn" aria-label="Close"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg></button>
        </div>
        <div id="accountBody"></div>
      </div>`;
    document.body.appendChild(sheet);

    sheet.addEventListener("click", event => { if (event.target === sheet) hide("accountSheet"); });
    document.getElementById("accountCloseBtn").onclick = () => hide("accountSheet");
  }

  function renderAccountSheet(message) {
    ensureAccountSheet();
    const body = document.getElementById("accountBody");

    if (!account.enabled) {
      body.innerHTML = `
        <p class="acctText">Accounts, synced playlists and leaderboards are on the new site.</p>
        <a class="acctPrimary" href="${esc(account.url || "https://trackerplayer.duckdns.org")}">Go to ${esc((account.url || "https://trackerplayer.duckdns.org").replace(/^https?:\/\//, ""))}</a>`;
      return;
    }

    if (account.username) {
      body.innerHTML = `
        <p class="acctText">Logged in as <b>${esc(account.username)}</b>. Your playlists, settings, design and edited songs follow you to any device you log in on. The songs you play are counted for the leaderboards and your yearly Wrapped.</p>
        ${message ? `<p class="acctMsg">${esc(message)}</p>` : ""}
        <div class="acctStack">
          <button class="acctSecondary" type="button" data-act="password">Change password</button>
          <button class="acctSecondary" type="button" data-act="logout">Log out</button>
          <button class="acctDanger" type="button" data-act="delete">Delete account</button>
        </div>`;
      body.querySelector('[data-act="password"]').onclick = renderChangePassword;
      body.querySelector('[data-act="logout"]').onclick = logout;
      body.querySelector('[data-act="delete"]').onclick = renderDeleteAccount;
      return;
    }

    const creating = sheetMode === "register";
    body.innerHTML = `
      <div class="acctTabs">
        <button type="button" class="acctTab${creating ? "" : " on"}" data-mode="login">Log in</button>
        <button type="button" class="acctTab${creating ? " on" : ""}" data-mode="register">Create account</button>
      </div>
      <p class="acctText">${creating
        ? "Pick a username - it shows on the leaderboards. No email needed."
        : "Log in to get your playlists, settings, design and edited songs on this device."}</p>
      <form class="acctForm" autocomplete="on">
        <input class="acctInput" name="username" autocomplete="username" autocapitalize="none" spellcheck="false"
               placeholder="Username" maxlength="20" required>
        <input class="acctInput" name="password" type="password" autocomplete="${creating ? "new-password" : "current-password"}"
               placeholder="Password${creating ? " (8+ characters)" : ""}" maxlength="200" required>
        ${creating ? `<input class="acctInput" name="confirm" type="password" autocomplete="new-password" placeholder="Type the password again" maxlength="200" required>` : ""}
        <p class="acctError" id="acctError">${message ? esc(message) : ""}</p>
        <button class="acctPrimary" type="submit">${creating ? "Create account" : "Log in"}</button>
      </form>
      ${creating ? `<p class="acctFine">Forgot passwords can't be reset by email, so keep it somewhere safe.</p>` : ""}`;

    body.querySelectorAll(".acctTab").forEach(tab => {
      tab.onclick = () => { sheetMode = tab.dataset.mode; renderAccountSheet(); };
    });

    const form = body.querySelector("form");
    form.onsubmit = async event => {
      event.preventDefault();
      const username = form.username.value.trim();
      const password = form.password.value;
      const err = document.getElementById("acctError");

      if (creating && password !== form.confirm.value) {
        err.innerText = "The passwords don't match.";
        return;
      }

      const submit = form.querySelector("button[type=submit]");
      submit.disabled = true;
      submit.innerText = creating ? "Creating..." : "Logging in...";

      const res = await api(creating ? "/api/auth/register" : "/api/auth/login", { body: { username, password } });

      if (!res.ok) {
        submit.disabled = false;
        submit.innerText = creating ? "Create account" : "Log in";
        err.innerText = res.data.error || "Something went wrong. Try again.";
        return;
      }

      account.username = res.data.username;
      account.id = res.data.id;
      account.created = creating ? Date.now() : account.created;
      updateAccountButtons();
      announceAccount(creating);
      submit.innerText = "Syncing...";

      const changed = await pullFromAccount("merge");
      hide("accountSheet");
      setStatus(creating ? `Account created - welcome, ${account.username}` : `Logged in as ${account.username}`);
      if (changed) reloadOnce();
    };

    setTimeout(() => form.username.focus(), 120);
  }

  function renderChangePassword() {
    const body = document.getElementById("accountBody");
    body.innerHTML = `
      <p class="acctText">Changing your password logs you out everywhere else.</p>
      <form class="acctForm">
        <input class="acctInput" name="current" type="password" autocomplete="current-password" placeholder="Current password" required>
        <input class="acctInput" name="next" type="password" autocomplete="new-password" placeholder="New password (8+ characters)" required>
        <input class="acctInput" name="confirm" type="password" autocomplete="new-password" placeholder="New password again" required>
        <p class="acctError" id="acctError"></p>
        <button class="acctPrimary" type="submit">Change password</button>
        <button class="acctSecondary" type="button" data-act="back">Back</button>
      </form>`;

    const form = body.querySelector("form");
    form.querySelector('[data-act="back"]').onclick = () => renderAccountSheet();
    form.onsubmit = async event => {
      event.preventDefault();
      const err = document.getElementById("acctError");
      if (form.next.value !== form.confirm.value) { err.innerText = "The new passwords don't match."; return; }

      const res = await api("/api/me/password", { body: { current: form.current.value, next: form.next.value } });
      if (!res.ok) { err.innerText = res.data.error || "Could not change it."; return; }
      renderAccountSheet("Password changed.");
    };
  }

  function renderDeleteAccount() {
    const body = document.getElementById("accountBody");
    body.innerHTML = `
      <p class="acctText">This deletes your account, synced playlists, design, edited songs and leaderboard spots for good. Playlists and edited songs already on this device stay here.</p>
      <form class="acctForm">
        <input class="acctInput" name="password" type="password" autocomplete="current-password" placeholder="Password" required>
        <p class="acctError" id="acctError"></p>
        <button class="acctDanger" type="submit">Delete my account</button>
        <button class="acctSecondary" type="button" data-act="back">Back</button>
      </form>`;

    const form = body.querySelector("form");
    form.querySelector('[data-act="back"]').onclick = () => renderAccountSheet();
    form.onsubmit = async event => {
      event.preventDefault();
      const res = await api("/api/me/delete", { body: { password: form.password.value } });
      if (!res.ok) { document.getElementById("acctError").innerText = res.data.error || "Could not delete it."; return; }
      account.username = null;
      account.id = null;
      updateAccountButtons();
      announceAccount();
      renderAccountSheet();
      setStatus("Account deleted");
    };
  }

  async function logout() {
    await pushNow();
    await api("/api/auth/logout", { body: {} });
    account.username = null;
    account.id = null;
    updateAccountButtons();
    announceAccount();
    renderAccountSheet();
    setStatus("Logged out - your playlists stay on this device");
  }

  window.openAccountSheet = function () {
    sheetMode = "login";
    renderAccountSheet();
    ensureAccountSheet();
    document.getElementById("accountSheet").style.display = "block";
  };

  /* ---------------- leaderboards ---------------- */

  let lbArtist = null;
  let lbEra = null;

  function officialArtists() {
    const list = typeof artistCatalog !== "undefined" ? artistCatalog : [];
    return list.filter(artist => !artist.custom);
  }

  function eraOrderFor(key) {
    // the tracker on screen knows its era order; use it when we can
    if (typeof artistKey !== "undefined" && key === artistKey && typeof songs !== "undefined" && Array.isArray(songs)) {
      const order = [];
      songs.forEach(song => { if (song.era && !order.includes(song.era)) order.push(song.era); });
      return order;
    }
    return [];
  }

  function rankRows(rows, me) {
    if (!rows.length) return `<div class="lbEmpty">Nobody yet - play a song for 30 seconds while logged in to get on the board.</div>`;

    return rows.map((row, index) => `
      <div class="lbRow${me && row.username === me.username ? " mine" : ""}">
        <span class="lbRank${index < 3 ? ` top${index + 1}` : ""}">${index + 1}</span>
        <span class="lbName">${esc(row.username)}</span>
        <span class="lbCount">${row.n.toLocaleString()} ${row.n === 1 ? "play" : "plays"}</span>
      </div>`).join("");
  }

  function meLine(me) {
    if (!account.enabled) return "";
    if (!account.username) return `<button class="lbLogin" type="button" onclick="openAccountSheet()">Log in to get on the leaderboards</button>`;
    if (!me) return `<div class="lbMe">You're not on this board yet.</div>`;
    return `<div class="lbMe">You're <b>#${me.rank}</b> with ${me.n.toLocaleString()} ${me.n === 1 ? "play" : "plays"}.</div>`;
  }

  window.renderLeaderboard = async function () {
    const body = document.getElementById("lbBody");
    if (!body) return;

    if (!account.enabled) {
      body.innerHTML = `
        <p class="acctText">Leaderboards live on the new site.</p>
        <a class="acctPrimary" href="${esc(account.url || "https://trackerplayer.duckdns.org")}">Go to the new site</a>`;
      return;
    }

    const artists = officialArtists();
    if (!artists.length) { body.innerHTML = `<div class="lbEmpty">No trackers loaded.</div>`; return; }

    if (!lbArtist || !artists.some(a => a.key === lbArtist)) {
      lbArtist = (typeof artistKey !== "undefined" && artists.some(a => a.key === artistKey)) ? artistKey : artists[0].key;
    }

    const picker = `
      <select class="lbSelect" id="lbArtistSelect" aria-label="Artist">
        ${artists.map(a => `<option value="${esc(a.key)}"${a.key === lbArtist ? " selected" : ""}>${esc(a.name)}</option>`).join("")}
      </select>`;

    body.innerHTML = `${picker}<div class="lbEmpty">Loading...</div>`;
    document.getElementById("lbArtistSelect").onchange = event => {
      lbArtist = event.target.value;
      lbEra = null;
      window.renderLeaderboard();
    };

    const artistName = (artists.find(a => a.key === lbArtist) || {}).name || lbArtist;

    if (lbEra) {
      const res = await api(`/api/leaderboard?artist=${encodeURIComponent(lbArtist)}&era=${encodeURIComponent(lbEra)}`);
      if (!res.ok) { body.innerHTML = `${picker}<div class="lbEmpty">Couldn't load the leaderboard.</div>`; return; }

      body.innerHTML = `
        ${picker}
        <button class="lbBack" type="button" id="lbBack">‹ All ${esc(artistName)} eras</button>
        <h3 class="lbTitle">${esc(lbEra)}</h3>
        ${meLine(res.data.me)}
        <div class="lbList">${rankRows(res.data.top, res.data.me)}</div>`;
    } else {
      const res = await api(`/api/leaderboard?artist=${encodeURIComponent(lbArtist)}`);
      if (!res.ok) { body.innerHTML = `${picker}<div class="lbEmpty">Couldn't load the leaderboard.</div>`; return; }

      const data = res.data;
      const order = eraOrderFor(lbArtist);
      const eras = data.eras.slice().sort((a, b) => {
        const ia = order.indexOf(a.era), ib = order.indexOf(b.era);
        if (ia === -1 && ib === -1) return b.n - a.n;
        if (ia === -1) return 1;
        if (ib === -1) return -1;
        return ia - ib;
      });

      body.innerHTML = `
        ${picker}
        <h3 class="lbTitle">Top ${esc(artistName)} listeners</h3>
        <div class="lbSub">${data.listeners.toLocaleString()} ${data.listeners === 1 ? "listener" : "listeners"} · counts songs played 30+ seconds</div>
        ${meLine(data.me)}
        <div class="lbList">${rankRows(data.top, data.me)}</div>
        <h3 class="lbTitle">Eras</h3>
        <div class="lbSub">Tap an era for its full board</div>
        <div class="lbEras">${eras.length ? eras.map(row => `
          <button class="lbEra" type="button" data-era="${esc(row.era)}">
            <span class="lbEraName">${esc(row.era)}</span>
            <span class="lbEraTop">👑 ${esc(row.username)} · ${row.n.toLocaleString()}</span>
            ${data.myEras && data.myEras[row.era] ? `<span class="lbEraMine">You: ${data.myEras[row.era].toLocaleString()}</span>` : ""}
          </button>`).join("") : `<div class="lbEmpty">No era plays yet.</div>`}
        </div>`;

      body.querySelectorAll(".lbEra").forEach(btn => {
        btn.onclick = () => { lbEra = btn.dataset.era; window.renderLeaderboard(); };
      });
    }

    const back = document.getElementById("lbBack");
    if (back) back.onclick = () => { lbEra = null; window.renderLeaderboard(); };
    const select = document.getElementById("lbArtistSelect");
    if (select) select.onchange = event => { lbArtist = event.target.value; lbEra = null; window.renderLeaderboard(); };
  };

  window.openLeaderboard = function () {
    lbEra = null;
    show("leaderboardModal");
    window.renderLeaderboard();
  };

  /* ---------------- styles ---------------- */

  const style = document.createElement("style");
  style.textContent = `
    .acctText { font-size: 14px; line-height: 1.45; color: var(--muted, #aaa); margin: 4px 0 14px; }
    .acctText b { color: var(--text, #fff); }
    .acctMsg { font-size: 13px; color: var(--green, #4ce364); margin: 0 0 12px; }
    .acctFine { font-size: 12px; color: var(--dim, #777); margin-top: 12px; }
    .acctTabs { display: flex; gap: 6px; margin: 4px 0 12px; }
    .acctTab { flex: 1; padding: 9px; border-radius: 10px; background: rgba(255,255,255,0.06); color: var(--text, #fff); font-weight: 600; font-size: 14px; }
    .acctTab.on { background: var(--green, #4ce364); color: var(--accent-ink, #000); }
    .acctForm, .acctStack { display: flex; flex-direction: column; gap: 10px; }
    .acctInput { width: 100%; padding: 12px 14px; border-radius: 12px; border: 1px solid rgba(255,255,255,0.14);
      background: rgba(255,255,255,0.06); color: var(--text, #fff); font: inherit; font-size: 16px; }
    .acctInput:focus { outline: none; border-color: var(--green, #4ce364); }
    .acctError { min-height: 16px; margin: 0; font-size: 13px; color: #ff6b6b; }
    .acctPrimary, .acctSecondary, .acctDanger { display: block; width: 100%; padding: 13px; border-radius: 12px;
      font: inherit; font-size: 15px; font-weight: 700; text-align: center; text-decoration: none; cursor: pointer; }
    .acctPrimary { background: var(--green, #4ce364); color: var(--accent-ink, #000); }
    .acctPrimary[disabled] { opacity: 0.6; }
    .acctSecondary { background: rgba(255,255,255,0.08); color: var(--text, #fff); }
    .acctDanger { background: rgba(255,90,90,0.14); color: #ff6b6b; }

    .lbSelect { width: 100%; padding: 11px 12px; border-radius: 12px; border: 1px solid rgba(255,255,255,0.14);
      background: rgba(255,255,255,0.06); color: var(--text, #fff); font: inherit; font-size: 15px; margin: 4px 0 6px; }
    .lbSelect option { color: #000; }
    .lbTitle { font-size: 17px; margin: 18px 0 2px; }
    .lbSub { font-size: 12px; color: var(--dim, #777); margin-bottom: 8px; }
    .lbMe { font-size: 13.5px; color: var(--muted, #aaa); margin: 6px 0 8px; }
    .lbMe b { color: var(--green, #4ce364); }
    .lbLogin { width: 100%; margin: 6px 0 8px; padding: 10px; border-radius: 10px; background: rgba(255,255,255,0.07);
      color: var(--green, #4ce364); font: inherit; font-weight: 600; font-size: 14px; }
    .lbList { display: flex; flex-direction: column; }
    .lbRow { display: flex; align-items: center; gap: 12px; padding: 9px 4px; border-bottom: 1px solid rgba(255,255,255,0.05); }
    .lbRow.mine { background: rgba(255,255,255,0.05); border-radius: 8px; }
    .lbRank { width: 26px; text-align: center; font-weight: 800; color: var(--dim, #777); }
    .lbRank.top1 { color: #ffd54a; } .lbRank.top2 { color: #d6dde6; } .lbRank.top3 { color: #e0a36b; }
    .lbName { flex: 1; min-width: 0; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .lbCount { font-size: 13px; color: var(--muted, #aaa); }
    .lbEmpty { padding: 16px 4px; font-size: 13.5px; color: var(--dim, #777); }
    .lbEras { display: flex; flex-direction: column; gap: 6px; }
    .lbEra { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 10px; width: 100%; text-align: left; padding: 11px 12px;
      border-radius: 12px; background: rgba(255,255,255,0.05); color: var(--text, #fff); font: inherit; cursor: pointer; }
    .lbEraName { flex: 1 1 100%; font-weight: 700; font-size: 14.5px; }
    .lbEraTop { font-size: 12.5px; color: var(--muted, #aaa); }
    .lbEraMine { font-size: 12.5px; color: var(--green, #4ce364); }
    .lbBack { background: none; color: var(--green, #4ce364); font: inherit; font-weight: 600; padding: 8px 0 0; }
    #dtMainSlot .lbList, #dtMainSlot .lbEras, #dtMainSlot .lbSelect { max-width: 640px; }
  `;
  document.head.appendChild(style);

  /* ---------------- start ---------------- */

  async function start() {
    trackListening();

    const config = await api("/api/account-config");
    account.enabled = Boolean(config.ok && config.data.enabled);
    account.url = (config.data && config.data.url) || "";

    if (account.enabled) {
      const me = await api("/api/me");
      account.username = me.ok ? me.data.username : null;
      account.id = me.ok ? me.data.id : null;
      account.created = me.ok ? me.data.created : null;
    }

    // someone already logged in gets linked on this visit
    if (account.username) announceAccount();

    account.ready = true;
    updateAccountButtons();

    if (account.username) {
      const changed = await pullFromAccount("replace");
      if (changed) reloadOnce();
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
