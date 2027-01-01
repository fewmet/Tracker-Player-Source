/*
  How songs sound: LabBand's mastering and an equalizer, between the player and the speakers.
  LabBand (https://github.com/Blueturboguy07/labband) takes its effects from openDAW (https://github.com/andremichelle/openDAW).
  The engine is sound-engine.js. The settings are the same text as in the phone apps, and stay on this device.
  SPDX-License-Identifier: AGPL-3.0-or-later
*/
(function () {
  const KEY = "trackerSound";
  const LOOKS = "trackerSoundLooks";
  const EXAMPLE = 8;
  const player = document.getElementById("player");
  const esc = text => String(text).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  // a browser on an iPhone stops sound that goes through the page when the screen locks
  const onIPhone = /iPhone|iPad|iPod/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
  const able = Boolean(window.AudioWorkletNode && window.WebAssembly && window.TRACKER_SOUND_ENGINE);

  const HERTZ = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
  const PRESETS = [
    ["Flat", [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]],
    ["Bass boost", [6, 5.5, 4, 2, 0, 0, 0, 0, 0, 0]],
    ["Deep 808s", [8, 6, 2, -1, -2, -1, 0, 0, 1, 1]],
    ["Less bass", [-7, -5.5, -3.5, -1.5, 0, 0, 0, 0, 0, 0]],
    ["Vocals", [-3, -2.5, -1, 0, 1.5, 3, 3.5, 2.5, 1, 0]],
    ["Bright", [0, 0, 0, 0, 0, 0.5, 1.5, 3, 4.5, 5.5]],
    ["Soft highs", [0, 0, 0, 0, 0, 0, -1, -2.5, -4, -5.5]],
    ["Hip-hop", [5, 4.5, 2, 0.5, -1, -0.5, 1, 1.5, 2, 2.5]],
    ["Rock", [4, 3, 1.5, 0, -1, -0.5, 1, 2.5, 3, 3]],
    ["Quiet listening", [6, 4.5, 2, 0, -1, -0.5, 0.5, 2, 4, 4.5]],
    ["Small speakers", [-8, -4, 3, 3.5, 1.5, 0, 1, 2, 2, 1]]
  ].map(([name, bars]) => ({ name, bars }));
  // LabBand's styles, in the order of the engine. The last one follows an example
  const STYLES = [
    ["Universal", "Full and clear, right for almost any song"], ["Fire", "Heavy bass, loud and aggressive"],
    ["Clarity", "Lighter lows, so voices and details stand out"], ["Tape", "Warm middle and a little grit, like old tape"],
    ["Natural", "Close to the file, only evened out"], ["Spatial", "Wide, with more space left and right"],
    ["Cinematic", "Smooth and roomy, the least pushed"], ["Punch", "Hard drums, bright and wide"],
    ["Like a song", "Follows the sound of a song you picked"]
  ];

  /* ---------------- settings ---------------- */

  function clean(raw) {
    raw = raw && typeof raw === "object" ? raw : {};
    const on = (key, or) => typeof raw[key] === "boolean" ? raw[key] : or;
    const part = key => Number.isFinite(raw[key]) ? Math.min(Math.max(raw[key], 0), 1) : 0.5;
    const row = (list, size) => Array.isArray(list) && list.length === size && list.every(Number.isFinite) ? list : null;
    const tame = list => list.map(value => Math.min(Math.max(value, -12), 12));
    const other = row(raw.other, 8) || [];
    const style = Number.isInteger(raw.style) ? Math.min(Math.max(raw.style, 0), EXAMPLE) : 0;
    return {
      eq: on("eq", false), bars: tame(row(raw.bars, 10) || PRESETS[0].bars), preset: typeof raw.preset === "string" ? raw.preset : "Flat",
      own: (Array.isArray(raw.own) ? raw.own : []).filter(one => one && row(one.bars, 10)).map(one => ({ name: String(one.name || ""), bars: tame(one.bars) })),
      master: on("master", false), style: style === EXAMPLE && !other.length ? 0 : style,
      level: part("level"), low: part("low"), mid: part("mid"), high: part("high"), even: on("even", true), other, otherName: String(raw.otherName || "")
    };
  }
  function read(key) {
    try { return JSON.parse(localStorage.getItem(key)); } catch (err) { return null; }
  }
  let now = clean(read(KEY));

  // in the order of master.h
  const numbers = () => [+now.eq, ...now.bars, +now.master, now.style, now.level, now.low, now.mid, now.high, +now.even, ...(now.other.length ? now.other : Array(8).fill(0))];

  function change(what) {
    now = clean({ ...now, ...what });
    try { localStorage.setItem(KEY, JSON.stringify(now)); } catch (err) { /* then it lasts until the page closes */ }
    if (graph) graph.node.port.postMessage({ set: numbers() });
    else if (!player.paused) start();
  }

  // what earlier plays measured, so that a song starts at the right loudness the next time
  let looks = new Map(Object.entries(read(LOOKS) || {}));
  function learn(key, look) {
    const seconds = player.duration || 0;
    const enough = look[7] >= 90 || (seconds > 0 && look[7] >= seconds * 0.6 && look[7] >= 5);
    if (!key || !enough || look[0] <= -50 || !look.every(Number.isFinite) || look[7] <= (looks.get(key)?.[7] || 0) + 5) return;
    looks.delete(key);
    looks.set(key, look.map(value => Math.round(value * 100) / 100));
    if (looks.size > 600) looks.delete(looks.keys().next().value);
    try { localStorage.setItem(LOOKS, JSON.stringify(Object.fromEntries(looks))); } catch (err) { /* playlists need the room more */ }
  }

  /* ---------------- the engine ---------------- */

  // runs in the browser's sound thread
  const WORKLET = `registerProcessor("tracker-sound", class extends AudioWorkletProcessor {
    constructor({ processorOptions }) {
      super();
      const e = this.e = new WebAssembly.Instance(new WebAssembly.Module(processorOptions.engine), { env: Math }).exports;
      this.m = (e.__heap_base.value + 15) & ~15;
      const io = this.io = (this.m + e.tp_size() + 15) & ~15;
      const more = io + 8192 - e.memory.buffer.byteLength;
      if (more > 0) e.memory.grow(Math.ceil(more / 65536));
      const at = (from, size) => new Float32Array(e.memory.buffer, from, size);
      this.l = at(io, 1024); this.r = at(io + 4096, 1024);
      e.tp_start(this.m, sampleRate);
      this.set(processorOptions.settings); this.song(processorOptions.song);
      this.port.onmessage = ({ data }) => {
        if (data.set) this.set(data.set);
        if (data.song && data.song.key !== this.key) { this.tell(); this.song(data.song); }
        if (data.ask) this.tell(data.ask);
      };
    }
    set(all) { this.l.set(all); this.e.tp_set(this.m, this.io); }
    song({ key, look }) { this.key = key; if (look) this.l.set(look); this.e.tp_song(this.m, look ? this.io : 0); }
    tell(ask) { this.e.tp_look(this.m, this.io); this.port.postMessage({ key: this.key, look: [...this.l.subarray(0, 8)], ask }); }
    process([input], [[left, right]]) {
      if (!input.length) return true;
      const n = left.length;
      this.l.set(input[0]); this.r.set(input[1] || input[0]);
      this.e.tp_run(this.m, this.io, this.io + 4096, n, 1);
      left.set(this.l.subarray(0, n)); right.set(this.r.subarray(0, n));
      return true;
    }
  });`;

  let graph = null;
  let starting = false;
  let sleep = 0;
  let silent = 0;
  const outside = link => /^https?:/i.test(link || "") && !link.startsWith(location.origin + "/");
  const song = () => ({ key: currentSong?.link || "", look: looks.get(currentSong?.link) });

  // The song goes on untouched until everything is ready, and stays so when anything here fails
  async function start() {
    if (graph || starting || !able || !(now.eq || now.master) || outside(currentSong?.link)) return;
    starting = true;
    let context = null;
    try {
      if (navigator.audioSession) navigator.audioSession.type = "playback"; // or an iPhone with its ringer off stays silent
      context = new AudioContext({ latencyHint: "balanced" });
      const code = URL.createObjectURL(new Blob([WORKLET], { type: "text/javascript" }));
      await context.audioWorklet.addModule(code);
      URL.revokeObjectURL(code);
      // a browser that still waits for a tap never answers this
      await Promise.race([context.resume(), new Promise((_, fail) => setTimeout(fail, 3000, new Error("no tap yet")))]);
      if (context.state !== "running") throw new Error("not running");
      const node = new AudioWorkletNode(context, "tracker-sound", { outputChannelCount: [2], processorOptions: {
        engine: Uint8Array.from(atob(window.TRACKER_SOUND_ENGINE), c => c.charCodeAt(0)), settings: numbers(), song: song() } });
      if (outside(currentSong?.link)) throw new Error("another song came");
      node.port.onmessage = ({ data }) => {
        learn(data.key, data.look);
        if (data.ask) answers.get(data.ask)?.(data.look);
      };
      const volume = context.createGain();
      let level = player.volume;
      volume.gain.value = level;
      context.createMediaElementSource(player).connect(node).connect(volume).connect(context.destination);
      // the volume comes after the engine, or a quiet setting would count as a quiet song
      player.volume = 1;
      Object.defineProperty(player, "volume", { configurable: true, get: () => level, set: value => {
        level = Math.min(Math.max(Number(value) || 0, 0), 1);
        volume.gain.setTargetAtTime(level, context.currentTime, 0.015);
      } });
      graph = { context, node };
      context.addEventListener("statechange", heard);
    } catch (err) {
      context?.close();
    }
    starting = false;
  }

  // A phone can stop the engine while the song counts on without a sound. It is started again,
  // and when that fails the song is paused, so that Play on the lock screen brings the sound back
  function heard() {
    const { context } = graph;
    if (player.paused || context.state === "running") return;
    context.resume().catch(() => {});
    clearTimeout(silent);
    silent = setTimeout(() => { if (!player.paused && context.state !== "running") player.pause(); }, 3000);
  }

  const answers = new Map();
  function measured() {
    if (!graph) return Promise.resolve(null);
    const ask = Math.random();
    return new Promise(done => {
      answers.set(ask, done);
      setTimeout(done, 1000, null);
      graph.node.port.postMessage({ ask });
    }).finally(() => answers.delete(ask));
  }

  if (able) {
    player.addEventListener("play", () => {
      clearTimeout(sleep);
      if (graph) heard(); else start();
    });
    player.addEventListener("playing", start);
    player.addEventListener("loadstart", () => {
      if (graph) graph.node.port.postMessage({ song: song() });
    });
    player.addEventListener("pause", () => {
      clearTimeout(sleep);
      if (graph) sleep = setTimeout(() => { if (player.paused) graph.context.suspend(); }, 15000);
    });
    setInterval(() => { if (graph && !player.paused) measured(); }, 15000);
    // after a call or another device took the sound
    ["pointerdown", "keydown"].forEach(type => addEventListener(type, () => {
      if (player.paused) return;
      if (graph?.context.state !== "running") graph ? graph.context.resume() : start();
    }, { passive: true }));
  }

  // A file on another site stays silent in the engine unless that site allows it. So it is asked for that way,
  // and when the other site refuses, the player says so and goes on.
  // shortcut: such a song can't play until the page is opened again with the sound off; there are 5 in 28,000
  window.trackerSoundFor = link => {
    if (graph) player.crossOrigin = outside(link) ? "anonymous" : null;
    return link;
  };

  /* ---------------- the page ---------------- */

  const said = value => value === 0 ? "0" : (value > 0 ? "+" : "-") + String(Math.abs(value));
  const part = value => `${said(Math.round((value - 0.5) * 24) / 2)} dB`;
  const ARROW = `<svg class="selectArrow" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5L6 8.5L10 4.5"/></svg>`;
  const CHEV = `<svg class="chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 5l7 7-7 7"/></svg>`;

  const toggle = (key, name, note) => `
    <div class="formRow">
      <span class="rowText"><span>${name}</span><small>${note}</small></span>
      <button class="autoScrobbleToggle${now[key] ? " on" : ""}" type="button" role="switch" aria-checked="${now[key]}" aria-label="${name}" data-toggle="${key}"><span class="toggleTrack"><span class="toggleKnob"></span></span></button>
    </div>`;
  const slide = (key, name) => `
    <label class="formRow soundSlide"><span>${name}</span><input type="range" min="0" max="1" step="0.01" value="${now[key]}" data-slide="${key}"><output>${slid(key)}</output></label>`;
  const slid = key => key === "level" ? ["Light", "Normal", "Heavy"][Math.min(Math.floor(now.level * 3), 2)] : part(now[key]);
  const picks = (name, id, options, value) => `
    <label class="formRow"><span>${name}</span><span class="selectWrap"><select data-pick="${id}">${options.map(([key, text]) =>
      `<option value="${esc(key)}"${String(key) === String(value) ? " selected" : ""}>${esc(text)}</option>`).join("")}</select>${ARROW}</span></label>`;

  function sheet() {
    let el = document.getElementById("soundSheet");
    if (el) return el;
    el = document.createElement("div");
    el.id = "soundSheet";
    el.className = "modalOverlay";
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", "Sound");
    el.innerHTML = `
      <div class="modalBox">
        <div class="sheetGrabber"></div>
        <div class="modalHeader">
          <h2>Sound</h2>
          <button class="closeBtn" type="button" aria-label="Close"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg></button>
        </div>
        <div id="soundBody"></div>
      </div>`;
    document.body.appendChild(el);
    el.addEventListener("click", event => { if (event.target === el) closeModal("soundSheet"); });
    el.querySelector(".closeBtn").onclick = () => closeModal("soundSheet");

    const body = el.querySelector("#soundBody");
    body.addEventListener("click", event => {
      const btn = event.target.closest("button");
      if (!btn) return;
      if (btn.dataset.toggle) { change({ [btn.dataset.toggle]: !now[btn.dataset.toggle] }); draw(`[data-toggle="${btn.dataset.toggle}"]`); }
      if (btn.dataset.do) actions[btn.dataset.do]();
    });
    body.addEventListener("input", event => {
      const { slide: key, bar } = event.target.dataset;
      const value = Number(event.target.value);
      if (key) {
        change({ [key]: Math.abs(value - 0.5) < 0.025 ? 0.5 : value });
        event.target.nextElementSibling.textContent = slid(key);
      }
      if (bar) {
        const fresh = !now.eq || now.preset;
        change({ bars: now.bars.map((was, i) => i === Number(bar) ? value : was), preset: "", eq: true });
        if (fresh) freshen(); // not drawn anew: that would take the bar out of the hand
        level(event.target);
      }
    });
    body.addEventListener("change", event => {
      const { pick } = event.target.dataset;
      if (pick === "style") change({ style: Number(event.target.value) });
      if (pick === "preset") { const one = [...PRESETS, ...now.own].find(one => one.name === event.target.value); if (one) use(one); }
      if (pick) draw(`[data-pick="${pick}"]`);
    });
    return el;
  }

  const use = one => change({ bars: one.bars, preset: one.name, eq: true });
  function level(bar) {
    const value = Number(bar.value);
    const box = bar.closest(".soundBar");
    box.style.setProperty("--v", value);
    box.querySelector("output").textContent = said(value);
    bar.setAttribute("aria-valuetext", `${said(value)} decibels`);
  }
  // the parts around the bars, when a pull is what turned the equalizer on or left a preset
  function freshen() {
    const body = document.getElementById("soundBody");
    const btn = body.querySelector('[data-toggle="eq"]');
    btn.classList.add("on");
    btn.setAttribute("aria-checked", "true");
    body.querySelector(".soundBars").classList.add("on");
    const pick = body.querySelector('[data-pick="preset"]');
    if (!pick.querySelector('[value=""]')) pick.prepend(new Option("Your own", ""));
    pick.value = "";
    body.querySelector('[data-do="forget"]')?.remove();
  }

  const actions = {
    async like() {
      const look = looks.get(currentSong?.link) || await measured();
      if (!currentSong || !look || look[0] <= -50 || look[7] < 20) return showToast("Play the song you like for 20 seconds first");
      change({ other: look, otherName: songHeading(currentSong), style: EXAMPLE, master: true });
      draw('[data-do="like"]');
    },
    save() {
      openPromptDialog({ title: "Save Preset", value: "", placeholder: "Name", confirmLabel: "Save", onConfirm: typed => {
        const name = typed.slice(0, 24).trim();
        if (PRESETS.some(one => one.name.toLowerCase() === name.toLowerCase())) return showToast("Pick another name for it");
        change({ own: [...now.own.filter(one => one.name !== name), { name, bars: now.bars }], preset: name });
        draw();
      } });
    },
    forget() { change({ own: now.own.filter(one => one.name !== now.preset), preset: "" }); draw(); },
    reset() { use(PRESETS[0]); draw('[data-do="reset"]'); }
  };

  function draw(focus) {
    const styles = STYLES.map(([name], i) => [i, name]).filter(([i]) => i !== EXAMPLE || now.other.length);
    const presets = [...(now.preset ? [] : [["", "Your own"]]), ...[...PRESETS, ...now.own].map(one => [one.name, one.name])];
    const body = sheet().querySelector("#soundBody");
    body.innerHTML = !able ? `<p class="soundNote">This browser can't change how songs sound. A newer one can, and so can the app.</p>` : `
      <div class="setGroup">
        <div class="setLabel">Mastering</div>
        <div class="setCard">
          ${toggle("master", "Master every song", "Gives old leaks and finished songs the same full sound")}
          ${!now.master ? "" : `
          ${picks("Style", "style", styles, now.style)}
          <p class="soundHint">${now.style === EXAMPLE ? `Follows ${esc(now.otherName)}` : STYLES[now.style][1]}</p>
          ${slide("level", "Intensity")}${slide("low", "Low")}${slide("mid", "Middle")}${slide("high", "High")}
          ${toggle("even", "Same loudness", "No more reaching for the volume between songs")}
          <button class="formRow rowButton" type="button" data-do="like"><span class="rowText"><span>Sound like the song that's on</span><small>${now.otherName ? `Now following ${esc(now.otherName)}` : "Every song then follows it as closely as it can"}</small></span>${CHEV}</button>`}
        </div>
      </div>
      <div class="setGroup">
        <div class="setLabel">Equalizer</div>
        <div class="setCard">
          ${toggle("eq", "Equalizer", "Pull the bars, or start from a preset")}
          ${picks("Preset", "preset", presets, now.preset)}
          <div class="soundBars${now.eq ? " on" : ""}">${now.bars.map((value, i) => `
            <label class="soundBar" style="--v:${value}"><output>${said(value)}</output><span class="soundWay"><i></i><b></b><input type="range" min="-12" max="12" step="0.5" value="${value}" data-bar="${i}" aria-label="${HERTZ[i]} hertz" aria-orientation="vertical" aria-valuetext="${said(value)} decibels"></span><small>${HERTZ[i]}</small></label>`).join("")}</div>
          <div class="soundTools">
            <button type="button" data-do="save">Save as preset</button>
            ${now.own.some(one => one.name === now.preset) ? `<button type="button" data-do="forget">Delete preset</button>` : ""}
            <button type="button" data-do="reset">Reset</button>
          </div>
        </div>
      </div>
      ${onIPhone ? `<p class="soundNote">In a browser on an iPhone, music can stop when the screen locks while any of this is on. The iPhone app doesn't have that.</p>` : ""}
      <p class="soundNote">The files stay as they are. Only what you hear changes.<br>Mastering by <a href="https://github.com/Blueturboguy07/labband" target="_blank" rel="noopener">LabBand</a>, free software under the <a href="https://www.gnu.org/licenses/agpl-3.0.html" target="_blank" rel="noopener">AGPL-3.0</a>. <a href="https://github.com/fewmet/Tracker-Player-Source" target="_blank" rel="noopener">Source code</a> of this site and the apps.</p>`;
    if (focus) body.querySelector(focus)?.focus({ preventScroll: true });
  }

  window.openSound = function () {
    draw();
    openModal("soundSheet");
  };

  const style = document.createElement("style");
  style.textContent = `
    #soundSheet .rowText small, #soundSheet .soundHint, .soundNote { font-size: 14px; line-height: 1.4; color: var(--muted); }
    #soundSheet .soundHint { margin: 0; padding: 0 0 12px; border-bottom: 1px solid rgba(255, 255, 255, 0.06); }
    #soundSheet .formRow:has(+ .soundHint) { border-bottom: 0; }
    .soundNote { margin: 0 4px 16px; }
    .soundNote a { color: var(--green); }
    #soundSheet .soundSlide > span { flex: 0 0 76px; }
    .soundSlide input { flex: 1 1 auto; min-width: 0; height: 32px; accent-color: var(--green); cursor: pointer; }
    .soundSlide output { flex: 0 0 60px; text-align: right; font-size: 14px; color: var(--muted); font-variant-numeric: tabular-nums; }
    .soundBars { display: flex; gap: 2px; padding: 14px 0; border-bottom: 1px solid rgba(255, 255, 255, 0.06); }
    .soundBar { flex: 1 1 0; min-width: 0; display: flex; flex-direction: column; align-items: center; gap: 6px; font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }
    .soundBar small { font-size: 12px; }
    .soundWay { position: relative; width: 100%; height: 176px; display: block; }
    .soundWay::before { content: ""; position: absolute; left: 50%; top: 0; bottom: 0; width: 5px; margin-left: -2.5px; border-radius: 3px; background: linear-gradient(rgba(255, 255, 255, 0.24), rgba(255, 255, 255, 0.24)) center / 100% 1px no-repeat rgba(255, 255, 255, 0.1); }
    .soundWay i, .soundWay b { position: absolute; left: 50%; pointer-events: none; }
    .soundWay i { width: 5px; margin-left: -2.5px; border-radius: 3px; background: var(--dim); height: calc(max(var(--v), -1 * var(--v)) / 24 * 166px); top: calc(88px - max(var(--v), 0) / 24 * 166px); }
    .soundWay b { width: 24px; height: 10px; margin-left: -12px; border-radius: 4px; background: var(--dim); top: calc(83px - var(--v) / 24 * 166px); }
    .soundBars.on i { background: var(--green); }
    .soundBars.on b { background: var(--text); }
    .soundWay input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: ns-resize; touch-action: none; writing-mode: vertical-lr; direction: rtl; appearance: none; -webkit-appearance: none; }
    .soundWay input::-webkit-slider-thumb { appearance: none; -webkit-appearance: none; width: 24px; height: 10px; }
    .soundWay input::-moz-range-thumb { width: 24px; height: 10px; border: 0; }
    .soundWay:has(input:focus-visible) b { outline: 2px solid var(--green); outline-offset: 3px; }
    .soundTools { display: flex; flex-wrap: wrap; gap: 10px; padding: 10px 0; }
    .soundTools button { min-height: 44px; padding: 0 16px; border-radius: 12px; background: var(--surface-2); font-size: 15px; font-weight: 500; }
    .soundTools button:last-child { margin-left: auto; }
    #soundSheet .modalBox { scrollbar-width: thin; scrollbar-color: rgba(255, 255, 255, 0.24) transparent; }
    body.isDesktop #soundSheet .modalBox { max-width: 520px; }
  `;
  document.head.appendChild(style);
})();
