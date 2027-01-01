/** The song editor, made by tools/editor.py from editor/app.html and the site's editor.js. Do not change it here. */
let editorPage = #"""
<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, viewport-fit=cover">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; media-src blob:">
<title>Edit song</title>
<style>html, body { margin: 0; height: 100%; background: #101113; overflow: hidden; -webkit-tap-highlight-color: transparent; -webkit-touch-callout: none; }</style>
<body>
<script>/*
  The song editor: cut the start, the end or anything in between, move the pieces and line them up on the beat, with fades. The file itself is never changed.
  One editor with two layouts: one works like LabBand on a phone (https://github.com/Blueturboguy07/labband), the other like the
  Playlist of LYNX SHARE (https://github.com/Ka1-S/LYNX-SHARE). Both are drawn here from scratch.
  The same file is in the phone apps. What the place it runs in has to give is described at openSongEditor.
  SPDX-License-Identifier: AGPL-3.0-or-later
*/
(function () {
  const LEAST = 0.05;     // the shortest part, in seconds
  const SEAM = 0.004;     // so that a cut never clicks
  const RULER = 30;
  const STRIP = 24;       // the top of a part
  const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
  const esc = text => String(text).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  /* ---------------- an edit: the parts of the song that stay, in the order they play: [{ a, b, in, out, gap, track }] ----------------
     a and b are seconds of the file, gap is the silence before the part. Below zero it starts while the one before it still plays,
     on the other track: then both are heard */

  const gapOf = part => part.gap || 0;
  // parts that go on where the last one ended, without a fade between them, are one part
  function joined(parts) {
    const out = [];
    for (const part of parts) {
      const last = out[out.length - 1];
      if (last && !gapOf(part) && (last.track || 0) === (part.track || 0) && Math.abs(part.a - last.b) < 0.001 && !last.out && !part.in) out[out.length - 1] = { ...last, b: part.b, out: part.out };
      else out.push({ ...part });
    }
    return out;
  }
  const whole = (parts, length) => { const all = joined(parts); return all.length === 1 && all[0].a < 0.001 && all[0].b > length - 0.001 && !all[0].in && !all[0].out; };
  const lengthOf = parts => { let at = 0, end = 0; for (const part of parts) { at += gapOf(part) + part.b - part.a; end = Math.max(end, at); } return end; };
  // where a moment of the edited song is in the file
  function toSource(parts, at) {
    for (const part of parts) {
      at -= gapOf(part);
      if (at < part.b - part.a) return part.a + Math.max(at, 0);
      at -= part.b - part.a;
    }
    return parts.length ? parts[parts.length - 1].b : 0;
  }
  // where a moment of the file is in the edited song. A moment that was cut is where the song goes on after it
  function toEdited(parts, at) {
    let before = 0, next = null;
    for (const part of parts) {
      before += gapOf(part);
      if (at >= part.a && at < part.b) return before + at - part.a;
      if (next === null && at < part.a) next = before;
      before += part.b - part.a;
    }
    return next === null ? before : next;
  }

  /* ---------------- the beat ---------------- */

  // how much louder every thousandth of a second is than the ones before it: the hits of the drums stand out
  function hitsOf(sound) {
    const size = sound.sampleRate / 1000, loud = new Float32Array(Math.ceil(sound.length / size));
    for (let way = 0; way < Math.min(sound.numberOfChannels, 2); way++) {
      const data = sound.getChannelData(way);
      for (let i = 0; i < data.length; i++) loud[(i / size) | 0] += Math.abs(data[i]);
    }
    const hits = new Float32Array(loud.length);
    let now = 0, was = 0;
    for (let i = 20; i < loud.length; i++) {
      now += loud[i] - loud[i - 10]; was += loud[i - 10] - loud[i - 20];
      hits[i] = Math.max(Math.log(1 + Math.max(now, 0)) - Math.log(1 + Math.max(was, 0)), 0);
    }
    return hits;
  }
  // how alike the hits around two moments of the file are, from 0 to 1. Everything in thousandths of a second
  function alike(hits, one, two, low, high) {
    low = Math.max(low, -one, -two); high = Math.min(high, hits.length - one, hits.length - two);
    let both = 0, first = 0, second = 0;
    for (let i = low; i < high; i++) { const a = hits[one + i], b = hits[two + i]; both += a * b; first += a * a; second += b * b; }
    return first && second ? both / Math.sqrt(first * second) : 0;
  }
  // the length of a beat and the moment of one, in seconds, or null for a song without a steady beat
  function beatOf(hits) {
    const step = 10, small = new Float32Array(Math.floor(hits.length / step));
    for (let i = 0; i < small.length * step; i++) small[(i / step) | 0] += hits[i];
    const mean = small.reduce((sum, v) => sum + v, 0) / Math.max(small.length, 1);
    for (let i = 0; i < small.length; i++) small[i] -= mean;
    const echo = lag => { let sum = 0; for (let i = lag; i < small.length; i++) sum += small[i] * small[i - lag]; return sum / Math.max(small.length - lag, 1); };
    const all = echo(0);
    if (!(all > 0) || small.length < 800) return null;
    const echoes = Array.from({ length: 402 }, (_, lag) => lag < 32 ? 0 : echo(lag) / all);
    const near = lag => Math.max(echoes[lag - 1], echoes[lag], echoes[lag + 1]);
    let best = 0, most = 0;
    for (let lag = 33; lag <= 100; lag++) { const score = near(lag) + near(lag * 2) + near(lag * 4); if (score > most) { most = score; best = lag; } }
    if (most / 3 < 0.08) return null;
    // the further apart two beats are, the more exact the length between them
    let size = best * step;
    for (let far = 1; far <= 128 && far * size < hits.length / 2; far *= 2) {
      const middle = Math.round(far * size), reach = Math.max(Math.min(Math.round(size / 8), 24), 6);
      let top = 0, found = middle;
      for (let lag = middle - reach; lag <= middle + reach; lag++) {
        let sum = 0;
        for (let i = lag; i < hits.length; i += 1) sum += hits[i] * (hits[i - lag] + 0.5 * ((hits[i - lag - 1] || 0) + (hits[i - lag + 1] || 0)));
        if (sum > top) { top = sum; found = lag; }
      }
      size = found / far;
    }
    let start = 0, top = 0;
    for (let first = 0; first < size; first += 2) {
      let sum = 0;
      for (let at = first; at < hits.length - 2; at += size) { const i = Math.round(at); sum += hits[i] + hits[i + 1]; }
      if (sum > top) { top = sum; start = first; }
    }
    return { size: size / 1000, start: start / 1000 };
  }

  // 16-bit sound without any compression
  function toWav(sound, parts) {
    const rate = sound.sampleRate;
    const ways = Math.min(sound.numberOfChannels, 2);
    const from = Array.from({ length: ways }, (_, i) => sound.getChannelData(i));
    const spans = joined(parts).map(part => {
      const start = Math.round(part.a * rate);
      const end = Math.min(Math.round(part.b * rate), sound.length);
      return { start, size: end - start, quiet: Math.round(gapOf(part) * rate), rise: Math.round(edge(part, "in", sound) * rate), fall: Math.round(edge(part, "out", sound) * rate) };
    });
    let at = 0, size = 0;
    for (const span of spans) { span.at = at + span.quiet; at = span.at + span.size; size = Math.max(size, at); }
    const bytes = size * ways * 2, out = new Int16Array(size * ways);
    const head = new DataView(new ArrayBuffer(44));
    const text = (to, word) => [...word].forEach((c, i) => head.setUint8(to + i, c.charCodeAt(0)));
    text(0, "RIFF"); head.setUint32(4, 36 + bytes, true); text(8, "WAVEfmt "); head.setUint32(16, 16, true); head.setUint16(20, 1, true);
    head.setUint16(22, ways, true); head.setUint32(24, rate, true); head.setUint32(28, rate * ways * 2, true); head.setUint16(32, ways * 2, true); head.setUint16(34, 16, true);
    text(36, "data"); head.setUint32(40, bytes, true);
    for (const { start, size, at, rise, fall } of spans) {
      for (let i = 0, to = at * ways; i < size; i++) {
        let level = 1;
        if (i < rise) level = i / rise;
        if (size - i < fall) level = Math.min(level, (size - i) / fall);
        for (let way = 0; way < ways; way++, to++) out[to] = clamp(out[to] + Math.round(from[way][start + i] * level * 32768), -32768, 32767);
      }
    }
    return new Blob([head, out], { type: "audio/wav" });
  }
  // the fade at one end of a part, or the short one that keeps a cut from clicking
  function edge(part, side, sound) {
    const cut = side === "in" ? part.a > 0.001 : part.b < sound.duration - 0.001;
    return Math.min(part[side] || (cut ? SEAM : 0), part.b - part.a);
  }

  // the rate of a file, so that opening it doesn't change it
  function rateOf(bytes) {
    const at = new DataView(bytes);
    const read = Math.min(bytes.byteLength, 65536);
    const text = String.fromCharCode(...new Uint8Array(bytes, 0, Math.min(read, 512)));
    if (text.startsWith("RIFF")) return at.getUint32(24, true);
    if (text.startsWith("fLaC")) return (at.getUint8(18) << 12) | (at.getUint8(19) << 4) | (at.getUint8(20) >> 4);
    if (text.startsWith("OggS")) return text.includes("OpusHead") ? 48000 : text.includes("\x01vorbis") ? at.getUint32(text.indexOf("\x01vorbis") + 12, true) : 44100;
    let from = 0;
    if (text.startsWith("ID3")) from = 10 + ((at.getUint8(6) << 21) | (at.getUint8(7) << 14) | (at.getUint8(8) << 7) | at.getUint8(9));
    for (let i = from; i < Math.min(from + 8192, bytes.byteLength - 4); i++) {
      if (at.getUint8(i) !== 0xff || (at.getUint8(i + 1) & 0xe6) !== 0xe2) continue;
      const kind = (at.getUint8(i + 1) >> 3) & 3;
      const rate = [44100, 48000, 32000][(at.getUint8(i + 2) >> 2) & 3];
      if (rate && kind !== 1) return rate >> (kind === 3 ? 0 : kind === 2 ? 1 : 2);
    }
    return 44100;
  }
  async function decode(bytes) {
    let rate = rateOf(bytes);
    if (!(rate >= 8000 && rate <= 96000)) rate = 48000;
    return new OfflineAudioContext(2, 1, rate).decodeAudioData(bytes);
  }

  /* ---------------- the editor ---------------- */

  const draw = path => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`;
  const ICONS = {
    close: draw(`<path d="M6 6l12 12M18 6L6 18"/>`), play: `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5.2v13.6a.8.8 0 0 0 1.2.7l10.6-6.8a.8.8 0 0 0 0-1.4L9.2 4.5a.8.8 0 0 0-1.2.7z"/></svg>`,
    pause: `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6.5" y="5" width="4" height="14" rx="1"/><rect x="13.5" y="5" width="4" height="14" rx="1"/></svg>`,
    begin: draw(`<path d="M6 5v14M18 6l-8 6 8 6z"/>`), select: draw(`<path d="M6 4l5 15 2.3-6.2L19.5 10.5z"/>`), slice: draw(`<path d="M12 3v18M8 8l-4 4 4 4M16 8l4 4-4 4"/>`),
    remove: draw(`<path d="M5 7h14M10 7V4.5h4V7M7 7l1 12.5h8L17 7"/>`), first: draw(`<path d="M12 4v16M20 6v12M8 8l-4 4 4 4"/><path d="M4 12h5" />`), last: draw(`<path d="M12 4v16M4 6v12M16 8l4 4-4 4"/><path d="M20 12h-5"/>`),
    fade: draw(`<path d="M3 18L9 7h6l6 11z"/>`), undo: draw(`<path d="M9 7L4.5 11.5 9 16"/><path d="M5 11.5h9a5 5 0 0 1 0 10h-2" transform="translate(0 -2.5)"/>`), redo: draw(`<path d="M15 7l4.5 4.5L15 16"/><path d="M19 11.5h-9a5 5 0 0 0 0 10h2" transform="translate(0 -2.5)"/>`),
    out: draw(`<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4M8.5 11h5"/>`), into: draw(`<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4M8.5 11h5M11 8.5v5"/>`), snap: draw(`<path d="M5 4v8a7 7 0 0 0 14 0V4h-4.5v8a2.5 2.5 0 0 1-5 0V4zM5 8.5h4.5M14.5 8.5H19"/>`), join: draw(`<path d="M3 12h7M7 8.5l3.5 3.5L7 15.5M21 12h-7M17 8.5L13.5 12l3.5 3.5"/>`),
    fit: draw(`<path d="M4 6v12M20 6v12M8 12h8M10 9.5L7.5 12l2.5 2.5M14 9.5l2.5 2.5-2.5 2.5"/>`)
  };

  /*
    place: { title, look ("lab" or "lynx"), parts (of the last edit, or null), file: () => Promise<ArrayBuffer>, other: () => Promise<ArrayBuffer>
             (a second try, when this browser can't read the first), keepLook(look), save(parts or null, wav or null, length) => Promise, closed() }
  */
  function openSongEditor(place) {
    const before = document.activeElement;
    const root = document.createElement("div");
    root.className = "songEditor";
    root.setAttribute("role", "dialog");
    root.setAttribute("aria-modal", "true");
    root.setAttribute("aria-label", `Edit ${place.title}`);
    const button = (name, label, icon, text) => `<button type="button" data-do="${name}" aria-label="${label}" title="${label}">${ICONS[icon]}${text ? `<span>${text}</span>` : ""}</button>`;
    root.innerHTML = `
      <header>
        ${button("close", "Close", "close")}
        <h2>${esc(place.title)}</h2>
        <div class="seLooks" role="group" aria-label="Layout"><button type="button" data-look="lab">LabBand</button><button type="button" data-look="lynx">LYNX SHARE</button></div>
        <button type="button" class="seSave" data-do="save">Save</button>
      </header>
      <div class="seTools">
        <div class="seGroup sePlay">${button("begin", "Back to the start", "begin")}${button("play", "Play", "play")}<output class="seTime"></output></div>
        <div class="seGroup seModes" role="group" aria-label="Tool">${button("mode-select", "Select (E)", "select")}${button("mode-slice", "Slice (C)", "slice")}${button("mode-remove", "Delete (D)", "remove")}</div>
        <div class="seGroup seActs">${button("first", "Cut everything before the line", "first", "Cut start")}${button("last", "Cut everything after the line", "last", "Cut end")}${button("slice", "Slice at the line (S)", "slice", "Slice")}${button("remove", "Delete the selected part", "remove", "Delete")}${button("fade", "Fade the selected part", "fade", "Fade")}</div>
        <div class="seGroup seBeat">${button("snap", "Moved parts land on the beat", "snap", "Snap to beat")}${button("join", "Close the gaps between the parts, on the beat", "join", "Join parts")}</div>
        <div class="seGroup seMore">${button("undo", "Undo", "undo")}${button("redo", "Redo", "redo")}${button("out", "Zoom out", "out")}${button("into", "Zoom in", "into")}${button("fit", "Show the whole song", "fit")}</div>
      </div>
      <div class="seStage"><div class="seTracks"><div class="seTrack"><strong>${esc(place.title)}</strong><i></i></div><div class="seTrack" hidden><strong>Track 2</strong><i></i></div></div><canvas tabindex="0" role="application" aria-label="The song. Space plays, the arrow keys move the line, S slices, Delete removes the selected part, Alt with the left and right arrow keys moves it, with up and down it goes to the other track."></canvas><p class="seWait" role="status">Opening the song</p></div>
      <div class="seFades" hidden><label><span>Fade in</span><input type="range" min="0" max="10" step="0.1" data-fade="in"><output></output></label><label><span>Fade out</span><input type="range" min="0" max="10" step="0.1" data-fade="out"><output></output></label></div>
      <footer><p class="seHint" role="status"></p><button type="button" data-do="reset">Whole song again</button></footer>
      <div class="seAsk" hidden role="alertdialog" aria-label="Unsaved changes"><p>Close without saving your changes?</p><div><button type="button" data-do="stay">Keep editing</button><button type="button" data-do="leave">Don't save</button></div></div>`;
    document.body.appendChild(root);
    const $ = one => root.querySelector(one);
    const canvas = $("canvas");
    const pen = canvas.getContext("2d");

    let look = place.look === "lynx" ? "lynx" : "lab";
    let sound = null, peaks = null, length = 0;
    let parts = [], first = "", chosen = 0, mode = "select";   // in here a part has "at", the second of the edited song it starts at, in place of "gap", and always a "track", 0 or 1. They are in the order they start
    let hits = null, beat = null, snap = true;
    let past = [], future = [];
    let head = 0, from = 0, zoom = 0;           // seconds, seconds at the left edge, pixels per second
    let wide = 0, high = 0, busy = true, gone = false, frame = 0;
    let context = null, playing = null;

    const said = seconds => { seconds = Math.max(seconds, 0); return `${Math.floor(seconds / 60)}:${(seconds % 60).toFixed(1).padStart(4, "0")}`; };
    const endOfPart = part => part.at + part.b - part.a;
    const begin = () => Math.min(...parts.map(part => part.at)), last = () => Math.max(...parts.map(endOfPart));
    const inOrder = all => [...all].sort((one, two) => one.at - two.at);
    const lanes = () => parts.length > 1 ? 2 : 1; // a part can only be next to another one when there are two
    // the silence before every part, where nothing on either track plays
    const quiet = () => { let end = begin(); return inOrder(parts).map(part => { const gap = part.at - end; end = Math.max(end, endOfPart(part)); return Math.max(gap, 0); }); };
    // what is kept: the song starts with its first part
    const flat = () => {
      const all = [];
      for (const part of inOrder(parts)) {
        const before = all.filter(one => one.track === part.track).pop();
        if (before && Math.abs(part.at - endOfPart(before)) < 0.0005 && Math.abs(part.a - before.b) < 0.001 && !before.out && !part.in) { before.b = part.b; before.out = part.out; }
        else all.push({ ...part });
      }
      return all.map(({ at, track, ...part }, i) => { const gap = i ? at - endOfPart(all[i - 1]) : 0; return { ...part, ...(Math.abs(gap) > 0.0005 && { gap }), ...(track && { track }) }; });
    };
    const changed = () => JSON.stringify(flat()) !== first;
    const at = (seconds, track) => parts.findIndex(part => seconds >= part.at && seconds < endOfPart(part) && (track === undefined || part.track === track));
    const span = () => parts.length ? Math.max(length, last()) : length;
    const fit = () => (wide - 24) / Math.max(span(), 1);
    const hint = text => { $(".seHint").textContent = text; };

    /* ---- changes ---- */
    function change(next, pick) {
      stop();
      past.push({ parts, chosen });
      if (past.length > 200) past.shift();
      future = [];
      parts = inOrder(next.length > 1 ? next : next.map(part => ({ ...part, track: 0 })));
      chosen = pick ? Math.max(parts.indexOf(pick), 0) : Math.min(chosen, parts.length - 1);
      show();
    }
    function swap(one, other) {
      if (!one.length) return;
      stop();
      other.push({ parts, chosen });
      ({ parts, chosen } = one.pop());
      show();
    }
    function slice(seconds, i = at(seconds, parts[chosen].track) === chosen ? chosen : at(seconds)) {
      const part = parts[i];
      if (!part || seconds - part.at < LEAST || endOfPart(part) - seconds < LEAST) return hint("Put the line inside a part to slice it");
      const there = part.a + seconds - part.at;
      const after = { ...part, a: there, at: seconds, in: 0 };
      change([...parts.filter(one => one !== part), { ...part, b: there, out: 0 }, after], after);
    }
    function remove(i) {
      if (!parts[i]) return hint("Tap a part to select it first");
      if (parts.length === 1) return hint("This is the only part left. Slice it first, or pull its ends");
      change(parts.filter((_, k) => k !== i));
      chosen = Math.min(i, parts.length - 1); // the part after it is the one to move over
      show();
    }
    function keep(low, high) {
      const next = parts.filter(part => endOfPart(part) > low + LEAST && part.at < high - LEAST).map(part => {
        const early = Math.max(low - part.at, 0), late = Math.max(endOfPart(part) - high, 0);
        return { ...part, a: part.a + early, at: part.at + early, b: part.b - late };
      });
      if (!next.length) return hint("Nothing would be left of the song");
      if (JSON.stringify(next) === JSON.stringify(parts)) return hint("Move the line to where the song should " + (low ? "start" : "end"));
      change(next);
    }

    /* ---- moving parts ---- */
    // Two parts are on one beat when the time between them in the song differs from that in the file by whole beats. The tempo says
    // where that is, and where a song isn't steady, the drums around both moments of the file do.
    const exact = new Map();
    function onBeat(there, shift) {
      const count = Math.round(shift / beat.size);
      if (!count) return { shift: 0, score: 1 };
      const key = `${Math.round(there * 1000)} ${count}`;
      if (!exact.has(key)) {
        const one = Math.round(there * 1000), about = Math.round(count * beat.size * 1000), most = Math.min(Math.round(beat.size * 125), 40);
        let score = 0, best = about, grid = 0;
        for (let off = -most; off <= most; off++) {
          const now = one + about + off < 0 || one + about + off > hits.length ? 0 : alike(hits, one, one + about + off, -4000, 4000);
          if (now > score) { score = now; best = about + off; }
          if (Math.abs(off) < 3) grid = Math.max(grid, now);
        }
        // in a quiet place the drums say little: then the tempo of the whole song is right
        exact.set(key, score > 0.5 && score > grid + 0.1 ? { shift: best / 1000, score } : { shift: count * beat.size, score: grid });
      }
      return exact.get(key);
    }
    // the part it will sit next to: the one before it, or for the first one the one after it
    function besides(part, others) {
      const before = others.filter(one => one.at < part.at).pop(), after = others.find(one => one.at >= part.at);
      return before && after && after.at - endOfPart(part) < Math.min(Math.abs(part.at - endOfPart(before)), 1) && after.at >= endOfPart(part) ? { after } : before ? { before } : { after };
    }
    function snapped(part, others) {
      const { before, after } = besides(part, others), next = before || after;
      if (!snap || !beat || !next) return part;
      const { shift } = onBeat(before ? part.a : part.b, part.at - part.a - (next.at - next.a));
      return { ...part, at: Math.max(part.a + next.at - next.a + shift, 0) };
    }
    // put down on the others, a part covers what is under it on its own track
    function lay(part, others, both) {
      const from = part.at, to = endOfPart(part), out = [part];
      for (const one of others) {
        const end = endOfPart(one);
        if (end <= from || one.at >= to || (!both && one.track !== part.track)) { out.push(one); continue; }
        if (from - one.at >= LEAST) out.push({ ...one, b: one.a + from - one.at, out: 0 });
        if (end - to >= LEAST) out.push({ ...one, a: one.a + to - one.at, at: to, in: 0 });
      }
      return out.sort((one, two) => one.at - two.at);
    }
    // less than this much silence next to a part on the beat is filled with what the file has there
    function fill(all, i, most) {
      const part = all[i], before = all.slice(0, i).reduce((most, one) => most && endOfPart(most) >= endOfPart(one) ? most : one, null), gap = before ? part.at - endOfPart(before) : 0;
      if (gap <= 0 || gap > most) return all;
      return all.map((one, k) => k === i && part.a >= gap ? { ...part, a: part.a - gap, at: part.at - gap } : one === before && part.a < gap ? { ...one, b: Math.min(one.b + gap, length) } : one);
    }
    function drop(part, others) {
      let next = lay(part, others);
      if (snap && beat) { const i = next.indexOf(part), after = Boolean(besides(part, others).after); next = fill(next, after ? i + 1 : i, next[after ? i + 1 : i] ? beat.size * 1.01 : 0); }
      change(next, next.find(one => one.track === part.track && Math.abs(endOfPart(one) - endOfPart(part)) < 0.001));
    }
    // one beat, or a hundredth of a second without snapping
    function nudge(way) {
      if (parts.length < 2) return;
      const part = parts[chosen], others = parts.filter((_, i) => i !== chosen), to = part.at + way * (snap && beat ? beat.size : 0.01);
      if (to >= 0) drop(snapped({ ...part, at: to }, others), others);
    }
    // to the other track, at the same moment
    function other(track) {
      if (parts.length > 1 && parts[chosen].track !== track) drop({ ...parts[chosen], track }, parts.filter((_, i) => i !== chosen));
    }
    function join() {
      let all = [parts[0]], by = 0; // how far everything after a closed gap goes along
      for (const old of parts.slice(1)) {
        const part = { ...old, at: old.at + by }, before = all.reduce((most, one) => endOfPart(most) >= endOfPart(one) ? most : one), end = endOfPart(before);
        if (part.at - end < 0.0005) { all.push(part); continue; }
        let best = { ...part, at: end };
        if (snap && beat) {
          // the beat of the bar where the drums are most alike, no further than two beats from where the parts would touch
          let most = -1;
          for (let count = -2; count <= 2; count++) {
            const { shift, score } = onBeat(part.a, end - part.a - (before.at - before.a) + count * beat.size), start = part.a + before.at - before.a + shift;
            if (Math.abs(start - end) > beat.size * 2.1 || start < before.at + LEAST || score - Math.abs(count) * 0.02 <= most) continue;
            most = score - Math.abs(count) * 0.02; best = { ...part, at: start };
          }
        }
        by += best.at - part.at;
        all = lay(best, all, true);
        all = fill(all, all.indexOf(best), beat ? beat.size * 2.2 : 0);
      }
      if (JSON.stringify(all) === JSON.stringify(parts)) return hint("There is no gap between the parts");
      const seam = quiet().findIndex(gap => gap > 0.0005);
      change(all);
      chosen = Math.min(seam, parts.length - 1);
      head = Math.max(parts[chosen].at - 3, begin()); // so that play lets the seam be heard
      show();
      hint(snap && beat ? "Joined on the beat. Press play to hear it" : "Joined. Press play to hear it");
    }

    /* ---- sound ---- */
    function play() {
      if (playing) return stop();
      if (busy) return;
      if (navigator.audioSession) navigator.audioSession.type = "playback"; // or an iPhone with its ringer off stays silent
      context ||= new AudioContext();
      context.resume();
      const all = flat(), zero = begin();
      let start = Math.max(head - zero, 0);
      if (start >= lengthOf(all) - 0.05) start = 0;
      const now = context.currentTime + 0.06;
      const nodes = [];
      let when = -start;
      for (const part of all) {
        const size = part.b - part.a;
        when += gapOf(part);
        if (when + size > 0) {
          const skip = Math.max(-when, 0), starts = now + Math.max(when, 0), rise = edge(part, "in", sound), fall = edge(part, "out", sound);
          const node = context.createBufferSource(), level = context.createGain();
          const loud = t => Math.min(rise ? t / rise : 1, fall ? (size - t) / fall : 1, 1);
          node.buffer = sound;
          level.gain.setValueAtTime(clamp(loud(skip), 0, 1), starts);
          [rise, size - fall, size].filter(t => t > skip).sort((a, b) => a - b).forEach(t => level.gain.linearRampToValueAtTime(clamp(loud(t), 0, 1), starts + t - skip));
          node.connect(level).connect(context.destination);
          node.start(starts, part.a + skip, size - skip);
          nodes.push(node);
        }
        when += size;
      }
      playing = { nodes, zero, now, start, end: lengthOf(all) };
      show();
    }
    function stop() {
      if (!playing) return;
      playing.nodes.forEach(node => { try { node.stop(); } catch (err) { /* it had ended */ } });
      playing = null;
      show();
    }
    function go(seconds) {
      const again = Boolean(playing);
      stop();
      head = clamp(seconds, 0, span());
      if (again) play();
      show();
    }

    /* ---- drawing ---- */
    const COLORS = {
      lab: { back: "#101113", ruler: "#17181b", line: "rgba(255,255,255,.07)", text: "#a4a7ad", part: "#1f7a4d", top: "#2a9a62", wave: "#d5f5e3", gone: "#1a1b1e", goneWave: "#46494f", head: "#ffffff", edge: "#ffffff" },
      lynx: { back: "#16191e", ruler: "#1d2127", line: "rgba(255,255,255,.08)", text: "#c3c8cf", part: "#2b4452", top: "#54839c", wave: "#cfe5f0", gone: "#1a1d22", goneWave: "#3d444c", head: "#e5484d", edge: "#f0b440" }
    };
    const x = seconds => (seconds - from) * zoom;
    const stageTop = () => RULER + (look === "lynx" ? 1 : 14), stageEnd = () => high - (look === "lynx" ? 8 : 14);
    const laneOf = py => lanes() > 1 && py > (stageTop() + stageEnd()) / 2 ? 1 : 0;
    const topOf = track => track ? (stageTop() + stageEnd()) / 2 + 2 : stageTop();
    const endOf = track => track || lanes() < 2 ? stageEnd() : (stageTop() + stageEnd()) / 2 - 2;
    // a and b are seconds of the edited song, off is how far those of the file are from them
    function wave(a, b, off, top, end, color) {
      const mid = (top + end) / 2, tall = (end - top) / 2 - 3, low = Math.max(Math.floor(x(a)), 0), far = Math.min(Math.ceil(x(b)), wide);
      pen.fillStyle = color;
      pen.beginPath();
      for (let px = low; px < far; px++) {
        const one = Math.floor((from + px / zoom - off) * peaks.rate), two = Math.max(Math.ceil((from + (px + 1) / zoom - off) * peaks.rate), one + 1);
        let most = 0;
        for (let i = Math.max(one, 0); i < two && i < peaks.all.length; i++) most = Math.max(most, peaks.all[i]);
        const h = Math.max(most * tall, 0.5);
        pen.rect(px, mid - h, 1, h * 2);
      }
      pen.fill();
    }
    function paint() {
      frame = 0;
      if (gone) return;
      if (playing) {
        const now = playing.start + Math.max(context.currentTime - playing.now, 0);
        head = playing.zero + now;
        if (now >= playing.end) { playing = null; head = begin(); buttons(); } else frame = requestAnimationFrame(paint);
        if (look === "lynx" && (x(head) > wide - 30 || x(head) < 0)) from = clamp(head - 30 / zoom, 0, span());
      }
      if (act?.kind === "move" && act.moved && (act.px < 48 || act.px > wide - 48) && !(act.part && act.was.some((one, i) => i !== act.i && one.track === act.part.track && one.at < endOfPart(act.part) && endOfPart(one) > act.part.at))) {
        // held at the side, the song scrolls along until the part meets another one
        const by = (act.px < 48 ? act.px - 48 : act.px - wide + 48) / 8 / zoom;
        if (look === "lab") head = clamp(head + by, 0, span()); else from = clamp(from + by, -12 / zoom, Math.max(span() - (wide - 12) / zoom, -12 / zoom));
        move();
        frame = frame || requestAnimationFrame(paint);
      }
      if (look === "lab") from = head - wide / 2 / zoom;
      const c = COLORS[look], sharp = devicePixelRatio || 1;
      pen.setTransform(sharp, 0, 0, sharp, 0, 0);
      pen.fillStyle = c.back; pen.fillRect(0, 0, wide, high);
      pen.fillStyle = c.ruler; pen.fillRect(0, 0, wide, RULER);
      pen.font = "12px system-ui, sans-serif"; pen.textBaseline = "middle"; pen.textAlign = "left";
      const step = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600].find(one => one * zoom >= 64) || 1200;
      for (let i = Math.max(Math.ceil(from / step), 0); i * step <= span() + 0.001 && x(i * step) < wide; i++) {
        const px = Math.round(x(i * step));
        pen.fillStyle = c.line; pen.fillRect(px, 0, 1, high);
        pen.fillStyle = c.text; pen.fillText(step < 1 ? said(i * step) : said(i * step).slice(0, -2), px + 5, RULER / 2);
      }
      if (!sound) return;
      pen.fillStyle = c.gone;
      for (let track = 0; track < lanes(); track++) pen.fillRect(Math.max(x(0), 0), topOf(track), Math.min(x(span()), wide) - Math.max(x(0), 0), endOf(track) - topOf(track));
      // while an end is pulled, what the file has beyond it
      if (act?.kind === "end") { const part = parts[act.i], off = part.at - part.a; wave(off, off + length, off, topOf(part.track) + 18, endOf(part.track), c.goneWave); }
      const lifted = act?.kind === "move" ? chosen : -1;
      parts.map((part, i) => [part, i]).sort((one, two) => (one[1] === lifted) - (two[1] === lifted)).forEach(([part, i]) => {
        const l = x(part.at), r = x(endOfPart(part)), off = part.at - part.a, top = topOf(part.track), end = endOf(part.track);
        if (r < 0 || l > wide) return;
        pen.save();
        if (i === lifted) pen.globalAlpha = 0.72; // so that the drums underneath can be seen
        pen.beginPath(); pen.roundRect(l + 0.5, top, Math.max(r - l - 1, 2), end - top, look === "lab" ? 8 : 3); pen.clip();
        pen.fillStyle = c.part; pen.fillRect(l, top, r - l, end - top);
        pen.fillStyle = c.top; pen.fillRect(l, top, r - l, STRIP);
        pen.fillStyle = "#fff";
        if (look === "lynx") pen.fillText(place.title, Math.max(l, 0) + 8, top + STRIP / 2);
        else if (parts.length > 1) for (let k = -2; k <= 2; k++) pen.fillRect((Math.max(l, 0) + Math.min(r, wide)) / 2 + k * 6 - 1, top + 7, 2, STRIP - 14);
        if (beat && beat.size * zoom >= 7) {
          pen.fillStyle = "rgba(255,255,255,.2)";
          for (let k = Math.ceil((Math.max(part.a, from - off) - beat.start) / beat.size); ; k++) {
            const px = x(beat.start + k * beat.size + off);
            if (px > Math.min(r, wide)) break;
            pen.fillRect(Math.round(px), top + STRIP, 1, end - top);
          }
        }
        wave(part.at, endOfPart(part), off, top + STRIP, end, c.wave);
        pen.fillStyle = "rgba(0,0,0,.55)";
        for (const [size, near, far] of [[part.in, l, l + part.in * zoom], [part.out, r, r - part.out * zoom]]) {
          if (!size) continue;
          pen.beginPath(); pen.moveTo(near, end); pen.lineTo(near, top); pen.lineTo(far, top); pen.closePath(); pen.fill();
        }
        pen.restore();
        if (i !== chosen) return;
        pen.strokeStyle = c.edge; pen.lineWidth = 2;
        pen.beginPath(); pen.roundRect(l + 1, top + 1, Math.max(r - l - 2, 2), end - top - 2, look === "lab" ? 8 : 3); pen.stroke();
        pen.fillStyle = c.edge;
        for (const px of [l, r - 6]) { pen.beginPath(); pen.roundRect(px, (top + end) / 2 - 22, 6, 44, 3); pen.fill(); }
      });
      pen.fillStyle = c.head;
      pen.fillRect(Math.round(x(head)) - 1, 0, 2, high);
      pen.beginPath(); pen.moveTo(x(head) - 7, 0); pen.lineTo(x(head) + 7, 0); pen.lineTo(x(head), 10); pen.closePath(); pen.fill();
      $(".seTime").textContent = `${said(clamp(head, begin(), last()) - begin())} / ${said(last() - begin())}`;
    }
    function buttons() {
      root.classList.toggle("lynx", look === "lynx");
      root.classList.toggle("lab", look === "lab");
      root.querySelectorAll("[data-look]").forEach(one => one.setAttribute("aria-pressed", String(one.dataset.look === look)));
      ["select", "slice", "remove"].forEach(one => $(`[data-do="mode-${one}"]`).setAttribute("aria-pressed", String(one === mode)));
      const playButton = $(`[data-do="play"]`), word = playing ? "Pause" : "Play";
      if (playButton.title !== word || !playButton.dataset.set) { playButton.innerHTML = playing ? ICONS.pause : ICONS.play; playButton.title = word; playButton.setAttribute("aria-label", word); playButton.dataset.set = "1"; }
      root.querySelectorAll(".seTools button, .seSave, [data-do=reset]").forEach(one => { one.disabled = busy; });
      if (busy) return;
      root.querySelectorAll(".seTrack")[1].hidden = lanes() < 2;
      $(`[data-do="undo"]`).disabled = !past.length;
      $(`[data-do="redo"]`).disabled = !future.length;
      $(`[data-do="remove"]`).disabled = $(`[data-do="join"]`).disabled = parts.length < 2;
      $(`[data-do="snap"]`).disabled = !beat;
      $(`[data-do="snap"]`).setAttribute("aria-pressed", String(Boolean(snap && beat)));
      $(`[data-do="reset"]`).disabled = whole(flat(), length);
      $(".seSave").disabled = !changed();
      canvas.style.cursor = look === "lynx" && mode !== "select" ? "crosshair" : "default";
      const part = parts[chosen];
      root.querySelectorAll("[data-fade]").forEach(input => {
        input.max = Math.min(10, Math.floor((part.b - part.a) * 5) / 10);
        input.value = part[input.dataset.fade];
        input.nextElementSibling.textContent = `${Number(part[input.dataset.fade]).toFixed(1)} s`;
      });
    }
    function show() {
      buttons();
      const silent = busy ? 0 : quiet().reduce((sum, gap) => sum + gap, 0);
      if (!busy && act?.kind !== "move") hint(silent > 0.0005 ? `${said(silent)} of silence. Move the next part over, or press Join parts`
        : parts.length > 1 ? (look === "lab" ? "Hold a part to move it, also under another one. Where two overlap, both play" : "Drag a clip to move it, also under another one. Where two overlap, both play")
        : look === "lab" ? "Drag the song under the line. Slice it where a part should go" : "Slice the clip where a part should go, or pull its ends to cut it");
      if (!frame) frame = requestAnimationFrame(paint);
    }
    function measure() {
      const box = canvas.getBoundingClientRect(), sharp = devicePixelRatio || 1;
      const all = zoom && Math.abs(zoom - fit()) < 0.001;
      wide = box.width; high = box.height;
      canvas.width = Math.round(wide * sharp); canvas.height = Math.round(high * sharp);
      if (sound && (all || !zoom || zoom < fit())) { zoom = fit(); from = -12 / zoom; }
      show();
    }
    function zoomTo(next, around) {
      const middle = around === undefined ? (look === "lab" ? wide / 2 : x(head)) : around, there = from + middle / zoom;
      zoom = clamp(next, fit(), 2000);
      from = clamp(there - middle / zoom, -12 / zoom, Math.max(span() - (wide - 12) / zoom, -12 / zoom));
      show();
    }

    /* ---- fingers and the mouse ---- */
    const fingers = new Map();
    let act = null;
    const middle = () => { const all = [...fingers.values()]; return (all[0] + all[1]) / 2; };
    const spread = () => { const [one, two] = [...fingers.values()]; return Math.max(Math.abs(one - two), 10); };
    // the end of a part at this place, if there is one
    function endAt(px, py, reach) {
      let best = null;
      parts.forEach((part, i) => {
        if (part.track !== laneOf(py) || look === "lab" && i !== chosen) return;
        for (const side of ["a", "b"]) {
          const off = Math.abs(x(side === "a" ? part.at : endOfPart(part)) - px), inside = side === "a" ? px >= x(part.at) : px <= x(endOfPart(part));
          if (off <= reach && (!best || off < best.off || (off === best.off && inside))) best = { i, side, off };
        }
      });
      return best;
    }
    // a part that is held goes where the finger goes
    function lift(i, px, py) {
      stop();
      chosen = i;
      act = { kind: "move", i, px, py, was: parts, hold: from + px / zoom - parts[i].at, moved: false };
      show();
    }
    function move() {
      const part = act.was[act.i], others = act.was.filter((_, i) => i !== act.i);
      act.part = snapped({ ...part, track: laneOf(act.py), at: clamp(from + act.px / zoom - act.hold, 0, Math.max(span() - (part.b - part.a), part.at)) }, others);
      parts = act.was.map((one, i) => i === act.i ? act.part : one);
      if (snap && beat) hint("On the beat");
    }
    const over = to => { clearTimeout(act?.wait); if (act?.was) parts = act.was; act = to; };
    canvas.addEventListener("pointerdown", event => {
      if (busy) return;
      const box = canvas.getBoundingClientRect(), px = event.clientX - box.left, py = event.clientY - box.top, seconds = from + px / zoom;
      canvas.setPointerCapture(event.pointerId);
      fingers.set(event.pointerId, px);
      if (fingers.size === 2) { over({ kind: "zoom", size: spread(), zoom, middle: middle() }); return; }
      if (fingers.size > 2) return;
      const i = at(seconds, laneOf(py));
      if (look === "lynx") {
        if (py < RULER) { act = { kind: "line" }; return go(seconds); }
        if (event.button === 2 || mode === "remove") return i < 0 ? undefined : remove(i);
        if (mode === "slice") return slice(seconds, i);
      }
      if (event.button) return;
      const found = py > RULER && endAt(px, py, event.pointerType === "mouse" ? 8 : 22);
      if (found) { stop(); chosen = found.i; act = { kind: "end", ...found, was: parts, moved: false }; return show(); }
      if (i >= 0 && parts.length > 1 && (look === "lynx" && event.pointerType === "mouse" || py > RULER && py < topOf(laneOf(py)) + 34)) return lift(i, px, py);
      if (look === "lynx" && i >= 0) { chosen = i; show(); }
      act = { kind: "pan", px, py, from, head, i, moved: false, again: Boolean(playing) };
      if (i >= 0 && parts.length > 1 && py > RULER) act.wait = setTimeout(() => { if (act?.kind !== "pan" || act.moved) return; navigator.vibrate?.(12); lift(i, act.px, act.py); }, 280);
    });
    canvas.addEventListener("pointermove", event => {
      const box = canvas.getBoundingClientRect(), px = event.clientX - box.left, py = event.clientY - box.top;
      if (!fingers.has(event.pointerId)) {
        if (!busy && event.pointerType === "mouse" && (look === "lab" || mode === "select")) canvas.style.cursor = endAt(px, py, 8) ? "ew-resize" : "default";
        return;
      }
      fingers.set(event.pointerId, px);
      if (!act) return;
      if (act.kind === "zoom") { if (fingers.size > 1) {
        // two fingers move the song too
        const now = middle(), by = (act.middle - now) / zoom;
        act.middle = now;
        if (look === "lab") head = clamp(head + by, 0, span()); else from += by;
        zoomTo(act.zoom * spread() / act.size, look === "lab" ? wide / 2 : now);
      } return; }
      if (act.kind === "move") { if (Math.abs(px - act.px) > 2 || laneOf(py) !== act.was[act.i].track) act.moved = true; if (!act.moved) return; act.px = px; act.py = py; move(); return show(); }
      if (act.kind === "line") return go(from + px / zoom);
      if (act.kind === "end") {
        const part = act.was[act.i], off = part.at - part.a, to = from + px / zoom - off, lane = act.was.filter(one => one.track === part.track), place = lane.indexOf(part);
        const low = Math.max(place ? endOfPart(lane[place - 1]) - off : -off, 0), far = Math.min(lane[place + 1] ? lane[place + 1].at - off : length, length);
        const start = clamp(to, low, part.b - LEAST), next = act.side === "a" ? { ...part, a: start, at: start + off } : { ...part, b: clamp(to, part.a + LEAST, far) };
        const most = (next.b - next.a) / 2;
        next.in = Math.min(next.in, most); next.out = Math.min(next.out, most);
        act.moved = true;
        parts = act.was.map((one, i) => i === act.i ? next : one);
        return show();
      }
      if (Math.abs(px - act.px) > 5) act.moved = true;
      if (!act.moved) return;
      if (look === "lab") { stop(); head = clamp(act.head - (px - act.px) / zoom, 0, span()); }
      else from = clamp(act.from - (px - act.px) / zoom, -12 / zoom, Math.max(span() - (wide - 12) / zoom, -12 / zoom));
      show();
    });
    const letGo = event => {
      if (!fingers.delete(event.pointerId) || !act) return;
      const done = act;
      clearTimeout(done.wait);
      if (!fingers.size || done.kind !== "zoom") act = null;
      if (done.kind === "move") { parts = done.was; if (done.part && event.type === "pointerup" && (Math.abs(done.part.at - parts[done.i].at) > 0.0005 || done.part.track !== parts[done.i].track)) drop(done.part, parts.filter((_, i) => i !== done.i)); else show(); }
      if (done.kind === "end" && done.moved) { const next = parts; parts = done.was; change(next, next[done.i]); }
      if (done.kind === "pan" && !done.moved && done.i >= 0) { chosen = done.i; show(); }
      if (done.kind === "pan" && done.moved && done.again && look === "lab") play();
    };
    canvas.addEventListener("pointerup", letGo);
    canvas.addEventListener("pointercancel", letGo);
    canvas.addEventListener("contextmenu", event => event.preventDefault());
    canvas.addEventListener("wheel", event => {
      if (busy) return;
      event.preventDefault();
      if (event.ctrlKey || event.metaKey) return zoomTo(zoom * Math.exp(-event.deltaY / 300), look === "lab" ? undefined : event.clientX - canvas.getBoundingClientRect().left);
      const by = (Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY) / zoom;
      if (look === "lab") return go(head + by);
      from = clamp(from + by, -12 / zoom, Math.max(span() - (wide - 12) / zoom, -12 / zoom));
      show();
    }, { passive: false });

    /* ---- buttons and keys ---- */
    function leave() {
      gone = true;
      stop();
      context?.close();
      sizes.disconnect();
      document.removeEventListener("keydown", keys, true);
      root.remove();
      before?.focus?.({ preventScroll: true });
      place.closed?.();
    }
    const close = () => { if (!sound || !changed()) return leave(); stop(); $(".seAsk").hidden = false; $(`[data-do="stay"]`).focus(); };
    async function save() {
      stop();
      busy = true;
      buttons();
      $(".seWait").textContent = "Saving";
      $(".seWait").hidden = false;
      await new Promise(done => setTimeout(done, 50)); // so that the word shows
      try {
        const all = flat(), none = whole(all, length);
        await place.save(none ? null : all, none ? null : toWav(sound, all), length);
        leave();
      } catch (err) {
        busy = false;
        $(".seWait").hidden = true;
        buttons();
        hint(err?.name === "QuotaExceededError" ? "There is not enough room left on this device" : "Couldn't save it. Check the free space and try again");
      }
    }
    const does = {
      close, save, leave, stay: () => { $(".seAsk").hidden = true; canvas.focus(); }, play, begin: () => go(begin()),
      "mode-select": () => { mode = "select"; show(); }, "mode-slice": () => { mode = "slice"; show(); }, "mode-remove": () => { mode = "remove"; show(); },
      first: () => keep(head, Infinity), last: () => keep(0, head), slice: () => slice(head), remove: () => remove(chosen),
      fade: () => { $(".seFades").hidden = !$(".seFades").hidden; $(`[data-do="fade"]`).setAttribute("aria-expanded", String(!$(".seFades").hidden)); measure(); },
      undo: () => swap(past, future), redo: () => swap(future, past), out: () => zoomTo(zoom / 1.6), into: () => zoomTo(zoom * 1.6), fit: () => zoomTo(0),
      snap: () => { snap = !snap; show(); hint(snap ? "Moved parts land on the beat" : "Parts go exactly where you put them"); }, join,
      reset: () => change([{ a: 0, b: length, at: 0, in: 0, out: 0, track: 0 }])
    };
    root.addEventListener("click", event => {
      const one = event.target.closest("[data-do], [data-look]");
      if (!one || one.disabled) return;
      if (one.dataset.look) { look = one.dataset.look; mode = "select"; place.keepLook?.(look); buttons(); measure(); if (!busy) zoomTo(look === "lab" ? Math.max(fit(), 12) : 0); return; }
      does[one.dataset.do]();
    });
    let fading = null;
    root.querySelectorAll("[data-fade]").forEach(input => {
      input.addEventListener("input", () => {
        if (!fading) { stop(); fading = parts; }
        parts = parts.map((part, i) => i === chosen ? { ...part, [input.dataset.fade]: Number(input.value) } : part);
        show();
      });
      input.addEventListener("change", () => { if (fading) { const next = parts; parts = fading; fading = null; change(next); } });
    });
    // the page underneath has keys of its own
    function keys(event) {
      const typing = event.target.matches?.("input"), key = event.key.toLowerCase(), asking = !$(".seAsk").hidden;
      event.stopPropagation();
      if (key === "tab") {
        const all = [...(asking ? $(".seAsk") : root).querySelectorAll("button, input, canvas")].filter(one => !one.disabled && one.offsetParent);
        const now = all.indexOf(document.activeElement);
        event.preventDefault();
        return all[(now + (event.shiftKey ? -1 : 1) + all.length) % all.length]?.focus();
      }
      if (key === "escape") { event.preventDefault(); return asking ? does.stay() : close(); }
      if (asking || busy) return;
      const run = work => { event.preventDefault(); work(); };
      if (event.ctrlKey || event.metaKey) {
        if (key === "z") run(event.shiftKey ? does.redo : does.undo); else if (key === "y") run(does.redo); else if (key === "s") run(() => changed() && save());
        return;
      }
      if (typing || (key === " " && event.target.matches?.("button"))) return;
      if (key === " ") run(play);
      else if (key === "delete" || key === "backspace") run(does.remove);
      else if (event.altKey && (key === "arrowleft" || key === "arrowright")) run(() => nudge(key === "arrowleft" ? -1 : 1));
      else if (event.altKey && (key === "arrowup" || key === "arrowdown")) run(() => other(key === "arrowup" ? 0 : 1));
      else if (key === "arrowleft" || key === "arrowright") run(() => go(head + (key === "arrowleft" ? -1 : 1) * (event.shiftKey ? 0.1 : 1)));
      else if (key === "home") run(does.begin);
      else if (key === "end") run(() => go(last()));
      else if (key === "s") run(does.slice);
      else if (look === "lynx" && { e: 1, c: 1, d: 1 }[key]) run(does[{ e: "mode-select", c: "mode-slice", d: "mode-remove" }[key]]);
    }
    document.addEventListener("keydown", keys, true);
    const sizes = new ResizeObserver(measure);
    sizes.observe(canvas);
    buttons();
    canvas.focus({ preventScroll: true });

    (async () => {
      try {
        try { sound = await decode(await place.file()); } catch (err) { if (!place.other) throw err; sound = await decode(await place.other()); }
        if (gone) return;
        length = sound.duration;
        // the loudest moment of every 5 thousandths of a second
        const size = Math.max(Math.round(sound.sampleRate / 200), 1), all = new Float32Array(Math.ceil(sound.length / size));
        for (let way = 0; way < Math.min(sound.numberOfChannels, 2); way++) {
          const data = sound.getChannelData(way);
          for (let i = 0; i < data.length; i++) { const v = Math.abs(data[i]), k = (i / size) | 0; if (v > all[k]) all[k] = v; }
        }
        peaks = { all, rate: sound.sampleRate / size };
        parts = (place.parts || []).map(part => ({ a: clamp(part.a, 0, length), b: clamp(part.b, 0, length), in: part.in || 0, out: part.out || 0, gap: gapOf(part), track: part.track ? 1 : 0 })).filter(part => part.b - part.a >= LEAST);
        let start = parts.length ? parts[0].a : 0; // room to pull a start that was cut out again
        parts = parts.length ? parts.map((part, i) => { const { gap, ...rest } = part; start += i ? gap : 0; const one = { ...rest, at: start }; start = endOfPart(one); return one; }) : [{ a: 0, b: length, at: 0, in: 0, out: 0, track: 0 }];
        parts = inOrder(parts);
        first = JSON.stringify(flat());
        hits = hitsOf(sound);
        beat = beatOf(hits);
        head = parts[0].at;
        busy = false;
        $(".seWait").hidden = true;
        measure();
        if (look === "lab") zoomTo(Math.max(fit(), 12));
      } catch (err) {
        if (gone) return;
        console.warn("The song editor couldn't open the song", err);
        $(".seWait").textContent = navigator.onLine === false ? "Connect to the internet to edit this song, or download it first" : "This song couldn't be opened for editing";
      }
    })();
    return { close };
  }

  window.trackerEditor = { open: openSongEditor, toSource, toEdited, joined, whole, lengthOf, toWav, decode, rateOf, hitsOf, beatOf };

  const style = document.createElement("style");
  style.textContent = `
    .songEditor { position: fixed; inset: 0; z-index: 100000; display: flex; flex-direction: column; color: #f3f4f5; background: #101113; font: 15px/1.35 system-ui, -apple-system, "Segoe UI", sans-serif; padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); user-select: none; -webkit-user-select: none; }
    .songEditor.lynx { background: #1d2127; }
    .songEditor [hidden] { display: none !important; }
    .songEditor button { font: inherit; color: inherit; background: none; border: 0; margin: 0; padding: 0 10px; min-width: 44px; min-height: 44px; border-radius: 8px; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; gap: 8px; }
    .songEditor button:disabled { opacity: .38; cursor: default; }
    .songEditor button:focus-visible, .songEditor canvas:focus-visible { outline: 2px solid #fff; outline-offset: -2px; }
    .songEditor button svg { width: 22px; height: 22px; flex: none; }
    .songEditor header { display: flex; align-items: center; gap: 8px; padding: 8px; order: 0; }
    .songEditor h2 { flex: 1 1 0; min-width: 0; margin: 0; font-size: 16px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .seLooks { display: flex; padding: 2px; border-radius: 10px; background: rgba(255,255,255,.08); }
    .songEditor .seLooks button { font-size: 14px; white-space: nowrap; color: #b6bac0; }
    .songEditor .seLooks [aria-pressed=true] { background: rgba(255,255,255,.16); color: #fff; }
    .songEditor .seSave { padding: 0 18px; font-weight: 600; background: #f3f4f5; color: #101113; }
    .seTools { display: flex; align-items: center; gap: 8px; }
    .seGroup { display: flex; align-items: center; gap: 2px; }
    .seTime { font-size: 14px; font-variant-numeric: tabular-nums; white-space: nowrap; padding: 0 8px; }
    .seStage { flex: 1 1 0; min-height: 0; position: relative; display: flex; order: 2; }
    .seStage canvas { flex: 1 1 0; min-width: 0; width: 100%; height: 100%; touch-action: none; }
    @media (pointer: coarse) { .songEditor canvas:focus-visible { outline: 0; } }
    .seWait { position: absolute; inset: 0; margin: 0; display: grid; place-items: center; text-align: center; padding: 24px; font-size: 16px; background: rgba(16,17,19,.86); }
    .seFades { display: flex; flex-wrap: wrap; gap: 4px 24px; padding: 8px 16px; order: 3; background: rgba(255,255,255,.05); }
    .seFades label { flex: 1 1 260px; display: flex; align-items: center; gap: 12px; min-height: 44px; }
    .seFades span { flex: 0 0 66px; } .seFades input { flex: 1; min-width: 0; height: 32px; accent-color: #f3f4f5; } .seFades output { flex: 0 0 48px; text-align: right; font-variant-numeric: tabular-nums; }
    .songEditor footer { display: flex; align-items: center; gap: 8px; padding: 4px 8px 4px 16px; order: 5; }
    .seHint { flex: 1; margin: 0; font-size: 14px; color: #b6bac0; } .songEditor footer button { font-size: 14px; }
    .seAsk { position: absolute; inset: 0; display: grid; place-content: center; gap: 16px; padding: 24px; text-align: center; font-size: 16px; background: rgba(10,10,12,.92); }
    .seAsk p { margin: 0; } .seAsk div { display: flex; gap: 8px; justify-content: center; } .songEditor .seAsk button { padding: 0 18px; background: rgba(255,255,255,.12); }
    .seTracks { display: none; }
    .lynx .seTools { order: 1; overflow-x: auto; scrollbar-width: none; padding: 4px 8px; background: #262b32; border-top: 1px solid #111; border-bottom: 1px solid #111; }
    .lynx .seGroup { flex: none; }
    .lynx .seGroup + .seGroup { border-left: 1px solid rgba(255,255,255,.12); padding-left: 8px; }
    .songEditor.lynx button { border-radius: 4px; } .songEditor.lynx .seTools button { font-size: 14px; }
    .lynx .seModes [aria-pressed=true], .lynx .seActs [aria-expanded=true] { background: #7c2a30; }
    .lynx .seActs [data-do=slice], .lynx .seActs [data-do=remove] { display: none; }
    .lynx .seTracks { display: flex; flex: 0 0 136px; min-width: 0; margin-top: ${RULER}px; flex-direction: column; gap: 1px; background: #111; }
    .lynx .seTrack { display: flex; flex: 1 1 0; min-height: 0; overflow: hidden; padding: 12px; flex-direction: column; justify-content: space-between; background: #47525a; border-right: 1px solid #111; font-size: 14px; min-width: 0; }
    .lynx .seTrack strong { font-weight: 600; overflow-wrap: anywhere; } .lynx .seTrack i { width: 10px; height: 10px; border-radius: 50%; background: #3ddc84; align-self: flex-end; }
    .lab .seTools { order: 4; flex-direction: column; align-items: stretch; padding: 8px; gap: 8px; }
    .lab .seModes { display: none; }
    .lab .seActs { order: 1; justify-content: space-between; border-radius: 12px; background: #1c1d21; padding: 4px; }
    .songEditor.lab .seActs button { flex: 1 1 0; flex-direction: column; gap: 2px; min-height: 56px; padding: 4px 2px; font-size: 14px; white-space: nowrap; }
    .lab .seActs [aria-expanded=true] { background: rgba(255,255,255,.14); }
    .lab .sePlay { order: 2; justify-content: center; position: relative; } .songEditor.lab [data-do=play] { width: 64px; min-height: 56px; background: #f3f4f5; color: #101113; border-radius: 12px; } .lab [data-do=play] svg { width: 28px; height: 28px; }
    .lab .seTime { min-width: 118px; }
    .lab .seMore { order: 3; justify-content: center; }
    .lab .seBeat { order: 1; gap: 8px; } .songEditor.lab .seBeat button { flex: 1; background: #1c1d21; font-size: 14px; } .songEditor.lab .seBeat [aria-pressed=true] { background: rgba(255,255,255,.18); }
    .lynx .seBeat [aria-pressed=true] { background: #7c2a30; }
    @media (max-width: 640px) {
      .songEditor header { flex-wrap: wrap; } .seLooks { order: 5; flex: 1 0 100%; } .songEditor .seLooks button { flex: 1; }
      .lynx .seTracks { flex-basis: 84px; } .lynx .seTrack { padding: 8px; }
    }
    @media (min-width: 900px) { .lab .seTools { width: min(720px, 100%); align-self: center; } }
    @media (max-height: 520px) { .lab .seTools { flex-direction: row; justify-content: center; width: auto; } .songEditor.lab .seActs button { min-height: 44px; } .songEditor.lab .seActs span, .songEditor.lab .seBeat span { display: none; } .seLooks { order: 0; flex: none; } .songEditor header { flex-wrap: nowrap; } }
  `;
  document.head.appendChild(style);
})();
</script>
<script>
// Between the site's song editor and the app: the app gives the song, and keeps the parts and the finished sound.
const send = (does, more) => {
  const text = JSON.stringify({ does, ...more });
  if (window.webkit?.messageHandlers?.TrackerApp) webkit.messageHandlers.TrackerApp.postMessage(text); else TrackerApp.send(text);
};
const get = async name => { const res = await fetch(name); if (!res.ok) throw new Error(`no ${name}`); return res.arrayBuffer(); };
const base64 = blob => new Promise((done, fail) => { const read = new FileReader(); read.onload = () => done(read.result.slice(read.result.indexOf(",") + 1)); read.onerror = () => fail(read.error); read.readAsDataURL(blob); });
let editor = null, saved = () => {};
function openEditor({ title, look, parts }) {
  editor = trackerEditor.open({
    title, look, parts, file: () => get("song"), other: () => get("song.wav"),
    keepLook: look => send("look", { data: look }),
    save: give,
    closed: () => send("close")
  });
  return true;
}
async function give(parts, wav, length) {
  send("begin");
  // in pieces that can be divided by three, so that they join without gaps
  for (let at = 0; wav && at < wav.size; at += 786432) send("piece", { data: await base64(wav.slice(at, at + 786432)) });
  const done = new Promise(tell => { saved = tell; });
  send("save", { data: JSON.stringify({ parts, length }) });
  if (!await done) throw new Error("the app couldn't keep it");
}
// the sound of an edit from another device, without showing anything
function makeEdit(parts) {
  (async () => {
    let sound;
    try { sound = await trackerEditor.decode(await get("song")); } catch (err) { sound = await trackerEditor.decode(await get("song.wav")); }
    await give(parts, trackerEditor.toWav(sound, parts), sound.duration);
  })().catch(() => send("failed"));
  return true;
}
</script>

"""#
