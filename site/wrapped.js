/*
  Wrapped: a listener's year as a row of cards.

  Every card is drawn on a canvas by one function, so what is on the screen, the
  picture people copy and the video are the same thing. The server works out the
  year (server-wrapped.js) and leaves out what it can't know; a card without its
  numbers doesn't show, so a new year gets its cards by itself.

  Each card takes its colour from the cover it shows.
*/
(function () {
  const W = 1080, H = 1440, EDGE = 84, WIDE = W - EDGE * 2, FOOT = H - 70;
  const SITE = "https://trackerplayer.duckdns.org";
  const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
  const FONT = '-apple-system, BlinkMacSystemFont, "SF Pro Display", "Segoe UI", Roboto, Helvetica, Arial, sans-serif';
  const still = matchMedia("(prefers-reduced-motion: reduce)");

  let year = null, cards = [], at = 0, frame = 0, pictures = new Map(), film = null;

  // The iPhone and Android apps show this page over themselves (openWrapped with the year in it).
  // Sharing and the clipboard are theirs, and no login is needed here
  const app = window.TrackerApp || (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.TrackerApp);
  const toApp = message => { const text = JSON.stringify(message); app.send ? app.send(text) : app.postMessage(text); };
  const fileToApp = async (does, name, blob) => {
    const data = await new Promise((done, fail) => {
      const reader = new FileReader();
      reader.onload = () => done(reader.result.split(",")[1]);
      reader.onerror = () => fail(reader.error);
      reader.readAsDataURL(blob);
    });
    toApp({ does, name, type: blob.type, data });
  };

  /* ---------------- words ---------------- */

  const number = n => Number(n).toLocaleString("en-US");
  const count = (n, one, many = one + "s") => `${number(n)} ${n === 1 ? one : many}`;
  const date = (at, zone) => new Date(at).toLocaleDateString("en-US", { month: "long", day: "numeric", timeZone: zone });
  const hourName = hour => `${hour % 12 || 12} ${hour < 12 ? "AM" : "PM"}`;
  const songName = song => songHeading({ name: song.name, era: song.era, artist: song.artist });
  const list = names => names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
  const ranked = one => one.of > 1 ? `Number ${number(one.rank)} of ${number(one.of)} listeners` : "";

  /* ---------------- covers and colours ---------------- */

  const pictureKey = one => one.photo ? `${one.artist}|the artist` : `${one.artist}|${one.era}`;
  const pause = ms => new Promise(done => setTimeout(done, ms));

  // a picture the canvas may be saved with, or null
  async function readPicture(url, again = true) {
    if (!url) return null;
    try {
      const res = await fetch(url, { mode: "cors", credentials: "same-origin", signal: AbortSignal.timeout(8000) });
      if (res.ok) return await createImageBitmap(await res.blob());
    } catch (err) { /* tried once more below */ }
    if (!again) return null;
    await pause(600);
    return readPicture(url, false);
  }

  async function loadPictures(wanted) {
    const artists = [...new Set(wanted.map(one => one.artist))];
    artists.forEach(key => ensureCoversFor(key));
    for (let i = 0; i < 20 && artists.some(key => !COVERS_BY_ARTIST[key]); i++) await pause(250);

    const unique = [...new Map(wanted.map(one => [pictureKey(one), one])).values()];
    await Promise.all(unique.map(async (one, index) => {
      const url = getCoverForEra(one.era, { artist: one.artist, era: one.era });
      const image = (index === 0 && await readPicture(largeCover(url))) || await readPicture(url);
      pictures.set(pictureKey(one), { image, tint: image ? tintOf(image) : { h: eraNameHash(String(one.era).toLowerCase()) % 360, s: 0.4 } });
    }));
  }

  // photos of the artists, for the lists with their names
  async function loadPhotos(artists) {
    await loadArtistPhotos();
    await Promise.all(artists.map(async ({ artist }) => {
      const image = await readPicture(ARTIST_PHOTOS[artist]);
      if (image) pictures.set(pictureKey({ artist, photo: true }), { image, tint: tintOf(image) });
    }));
  }

  // the colour a cover is remembered by: its most common strong hue
  function tintOf(image) {
    const size = 32, small = Object.assign(document.createElement("canvas"), { width: size, height: size });
    const pen = small.getContext("2d", { willReadFrequently: true });
    pen.drawImage(image, 0, 0, size, size);
    const pixels = pen.getImageData(0, 0, size, size).data, hues = Array(24).fill(0);
    let strong = 0;

    for (let i = 0; i < pixels.length; i += 4) {
      const [r, g, b] = [pixels[i] / 255, pixels[i + 1] / 255, pixels[i + 2] / 255];
      const most = Math.max(r, g, b), spread = most - Math.min(r, g, b);
      if (spread < 0.12) continue;
      const hue = (most === r ? (g - b) / spread + 6 : most === g ? (b - r) / spread + 2 : (r - g) / spread + 4) % 6;
      hues[Math.floor(hue * 4) % 24] += spread;
      strong += spread;
    }

    const best = hues.indexOf(Math.max(...hues));
    return { h: best * 15 + 7, s: Math.min(strong / (size * size) * 4, 0.62) };
  }

  // an artist without a photo keeps the cover of their top era
  const pictureOf = one => (one && (pictures.get(pictureKey(one)) || pictures.get(pictureKey({ ...one, photo: false })))) || { image: null, tint: { h: 0, s: 0 } };

  // "deep" is a dark ground, "full" a strong one. Both are dark enough for white text
  function ground(one, kind) {
    const { h, s } = pictureOf(one).tint;
    const strong = kind === "full" && s > 0.08 ? Math.max(s, 0.42) : s;
    const yellow = h > 40 && h < 190 ? 0.72 : 1;      // these hues look lighter than they measure
    return `hsl(${h} ${Math.round(strong * 100)}% ${Math.round(kind === "deep" ? 13 : 33 * yellow)}%)`;
  }

  /* ---------------- drawing ---------------- */

  const INK = "#f7f5f0", SOFT = "rgba(247, 245, 240, 0.74)", LINE = "rgba(247, 245, 240, 0.2)";
  const ease = t => 1 - Math.pow(1 - Math.min(Math.max(t, 0), 1), 3);
  const turn = (t, i) => ease((t - i * 0.08) / 0.55);

  const type = (pen, size, weight) => { pen.font = `${weight} ${size}px ${FONT}`; };

  function cut(pen, text, width) {
    if (pen.measureText(text).width <= width) return text;
    const letters = Array.from(text);
    while (letters.length && pen.measureText(letters.join("").trimEnd() + "…").width > width) letters.pop();
    return letters.join("").trimEnd() + "…";
  }

  function wrap(pen, text, width) {
    const lines = [""];
    String(text).split(/\s+/).forEach(word => {
      const last = lines.length - 1, longer = lines[last] ? `${lines[last]} ${word}` : word;
      if (pen.measureText(longer).width <= width || !lines[last]) lines[last] = longer;
      else lines.push(word);
    });
    return lines;
  }

  // writes text from its top, as big as fits in the lines it may take. Returns where it ends
  function write(pen, text, x, y, { size, least = 44, weight = 700, width = WIDE, lines = 1, ink = INK, lead = 1.08 }) {
    let rows;
    for (; ; size -= 4) {
      type(pen, size, weight);
      rows = wrap(pen, text, width);
      if (size <= least || (rows.length <= lines && rows.every(row => pen.measureText(row).width <= width))) break;
    }
    if (rows.length > lines) rows = [...rows.slice(0, lines - 1), rows.slice(lines - 1).join(" ")];
    pen.fillStyle = ink;
    pen.textBaseline = "alphabetic";
    rows.forEach((row, i) => pen.fillText(cut(pen, row, width), x, y + size * 0.8 + i * size * lead));
    return y + size * 0.8 + (rows.length - 1) * size * lead + size * 0.24;
  }

  function cover(pen, one, x, y, size) {
    const { image, tint } = pictureOf(one);
    pen.save();
    pen.beginPath();
    pen.roundRect(x, y, size, size, size > 400 ? 20 : 10);
    pen.clip();
    if (image) {
      const side = Math.min(image.width, image.height);
      pen.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, x, y, size, size);
    } else {
      pen.fillStyle = `hsl(${tint.h} 30% 26%)`;
      pen.fillRect(x, y, size, size);
      if (size <= 300) write(pen, Array.from(one.era || artistLetter(one))[0] || "", x + size * 0.32, y + size * 0.24, { size: size * 0.56, least: size * 0.56, width: size });
      else write(pen, one.era, x + size * 0.09, y + size * 0.09, { size: size * 0.16, least: size * 0.07, width: size * 0.82, lines: 4 });
    }
    pen.restore();
  }

  const artistLetter = one => (year.artists.find(artist => artist.artist === one.artist) || { name: "" }).name;

  // moves and fades what is drawn inside in
  function enter(pen, amount, draw, from = 36) {
    pen.save();
    pen.globalAlpha *= amount;
    pen.translate(0, (1 - amount) * from);
    draw();
    pen.restore();
  }

  function rows(pen, t, items, top) {
    const step = 196, size = 156;
    items.forEach((item, i) => enter(pen, turn(t, i + 1), () => {
      const y = top + i * step;
      cover(pen, item.cover, EDGE, y, size);
      type(pen, 46, 600);
      const plays = number(item.n), playsWidth = pen.measureText(plays).width;
      pen.fillStyle = INK;
      pen.fillText(plays, W - EDGE - playsWidth, y + 76);
      const x = EDGE + size + 36, width = W - EDGE - x - playsWidth - 32;
      write(pen, item.title, x, y + (item.sub ? 30 : 54), { size: 52, width });
      if (item.sub) write(pen, item.sub, x, y + 92, { size: 40, least: 40, weight: 400, width, ink: SOFT });
    }));
  }

  // one series, with the highest bar in full white
  function bars(pen, t, values, labels, top, bottom) {
    const most = Math.max(...values), step = WIDE / values.length, wide = step * 0.72;
    pen.fillStyle = LINE;
    pen.fillRect(EDGE, bottom, WIDE, 3);
    values.forEach((value, i) => {
      const tall = (bottom - top) * value / most * ease(t * 1.5 - i / values.length * 0.4);
      pen.fillStyle = value === most ? INK : "rgba(247, 245, 240, 0.42)";
      if (tall > 1) { pen.beginPath(); pen.roundRect(EDGE + i * step + (step - wide) / 2, bottom - tall, wide, tall, [8, 8, 0, 0]); pen.fill(); }
      if (labels[i]) {
        type(pen, 40, value === most ? 700 : 400);
        pen.fillStyle = value === most ? INK : SOFT;
        const width = pen.measureText(labels[i]).width;
        pen.fillText(labels[i], Math.min(Math.max(EDGE + (i + 0.5) * step - width / 2, EDGE), W - EDGE - width), bottom + 58);
      }
    });
  }

  function paint(pen, card, t) {
    pen.globalAlpha = 1;
    pen.fillStyle = card.ground;
    pen.fillRect(0, 0, W, H);
    card.draw(pen, t);
    if (card.bare) return;
    type(pen, 40, 500);
    pen.fillStyle = SOFT;
    pen.textBaseline = "alphabetic";
    pen.fillText("Tracker Player", EDGE, FOOT);
    pen.fillText(String(year.year), W - EDGE - pen.measureText(String(year.year)).width, FOOT);
  }

  /* ---------------- the cards ---------------- */

  function makeCards(y) {
    const all = [], top = y.eras[0], bestArtist = { artist: y.artists[0].artist, era: y.artists[0].era };
    const add = (kind, one, label, draw, more = {}) => all.push({ ground: ground(one, kind), label, draw, ...more });
    const pick = i => y.eras[i % y.eras.length] || bestArtist;
    const heading = (pen, t, text) => enter(pen, turn(t, 0), () => write(pen, text, EDGE, 96, { size: 88, lines: 2 }));

    // a big number or name with a line or two under it
    const figure = (pen, t, above, big, below) => {
      enter(pen, turn(t, 0), () => write(pen, above, EDGE, 96, { size: 56, weight: 500, lines: 3, lead: 1.2 }));
      let end = 0;
      enter(pen, turn(t, 1), () => { end = write(pen, big, EDGE, 430, { size: 300, least: 96, weight: 800, lines: 2, lead: 0.98 }); });
      enter(pen, turn(t, 3), () => write(pen, below, EDGE, end + 48, { size: 56, weight: 500, lines: 6, lead: 1.25 }));
    };
    // a large cover with a name and what there is to say about it
    const portrait = (pen, t, one, above, title, below) => {
      enter(pen, turn(t, 0), () => write(pen, above, EDGE, 80, { size: 56, weight: 500 }));
      enter(pen, turn(t, 1), () => cover(pen, one, EDGE, 172, WIDE));
      enter(pen, turn(t, 3), () => {
        const end = write(pen, title, EDGE, 1112, { size: 76, least: 56, weight: 800, lines: 2 });
        write(pen, below, EDGE, end + 8, { size: 46, weight: 500, ink: SOFT, lines: 1 });
      });
    };

    const until = y.over ? "" : `So far, up to ${date(y.today, "UTC")}`;
    const since = y.since ? `Counted from ${date(y.since)}, when you made your account` : until || "January to December";
    add("deep", top || bestArtist, `${y.username}, your ${y.year}. ${since}`, (pen, t) => {
      enter(pen, turn(t, 0), () => write(pen, y.username, EDGE, 84, { size: 72, weight: 500 }));
      enter(pen, turn(t, 1), () => write(pen, String(y.year), EDGE, 160, { size: 392, weight: 800 }));
      enter(pen, turn(t, 2), () => write(pen, since, EDGE, 552, { size: 44, weight: 500, ink: SOFT, lines: 2, lead: 1.25 }));
      const across = y.eras.length >= 6 ? 3 : y.eras.length >= 2 ? 2 : 1, gap = 24, size = (W - EDGE * 2 - gap * (across - 1)) / across;
      const shown = y.eras.length ? y.eras.slice(0, across === 3 ? 6 : across) : [bestArtist];
      shown.forEach((era, i) => enter(pen, turn(t, i + 2), () =>
        cover(pen, era, EDGE + (i % across) * (size + gap), 716 + Math.floor(i / across) * (size + gap), size), 90));
    }, { bare: true, film: 2 });

    add("full", pick(1), `${count(y.total, "play")}, ${count(y.artistCount, "artist")}, ${count(y.eraCount, "era")}`, (pen, t) =>
      figure(pen, t, `Your plays in ${y.year}`, number(Math.round(y.total * (0.6 + 0.4 * ease(t * 1.4)))),
        `from ${count(y.artistCount, "artist")}${y.eraCount ? ` and ${count(y.eraCount, "era")}` : ""}`), { film: 1.8 });

    if (y.minutes) add("deep", pick(2), `${count(y.minutes, "minute")} listened`, (pen, t) =>
      figure(pen, t, "Time spent listening", number(Math.round(y.minutes * (0.6 + 0.4 * ease(t * 1.4)))),
        `minutes, or ${y.minutes >= 2880 ? count(Math.round(y.minutes / 1440), "full day") : count(Math.round(y.minutes / 60), "hour")}. You played ${y.finished}% of songs to the end`), { film: 1.8 });

    if (y.eras.length >= 3) {
      const choices = y.eras.slice(0, 3).sort((a, b) => a.era.localeCompare(b.era));
      add("deep", null, "Which era did you play most?", (pen, t) => {
        heading(pen, t, "Which era did you play most?");
        choices.forEach((era, i) => enter(pen, turn(t, i + 1), () => {
          const place = 372 + i * 320, right = guess.done && era === top;
          pen.globalAlpha *= guess.done && !right ? 0.4 : 1;
          pen.fillStyle = right ? ground(era, "full") : "rgba(247, 245, 240, 0.09)";
          pen.beginPath(); pen.roundRect(EDGE, place, WIDE, 288, 24); pen.fill();
          cover(pen, era, EDGE + 28, place + 28, 232);
          write(pen, era.era, EDGE + 300, place + (guess.done ? 64 : 92), { size: 60, width: WIDE - 340, lines: 2 });
          if (guess.done) write(pen, `${count(era.n, "play")}${era === guess.pick ? ", your guess" : ""}`, EDGE + 300, place + 204, { size: 42, least: 40, weight: 500, width: WIDE - 340, ink: SOFT });
        }));
      }, { choices: choices.map((era, i) => ({ name: era.era, era, top: (372 + i * 320) / H, height: 288 / H })), bare: true });
    }

    if (top) add("full", top, `Top era: ${top.era} by ${top.artistName}, ${count(top.n, "play")}. ${ranked(top)}`, (pen, t) =>
      portrait(pen, t, top, "Your top era", top.era, [count(top.n, "play"), ranked(top)].filter(Boolean).join(". ")), { film: 2 });

    if (y.eras.length >= 3) {
      const five = y.eras.slice(0, 5);
      add("deep", pick(1), `Top eras: ${five.map(era => `${era.era}, ${number(era.n)}`).join("; ")}`, (pen, t) => {
        heading(pen, t, "Top eras");
        rows(pen, t, five.map(era => ({ cover: era, title: era.era, sub: era.artistName, n: era.n })), 268);
      }, { film: 2.2 });
    }

    if (y.songs) {
      const song = y.songs[0];
      add("full", song, `Top song: ${songName(song)} by ${song.artistName}, ${count(song.n, "play")}`, (pen, t) =>
        portrait(pen, t, song, "Your top song", songName(song), `${song.artistName}. ${count(song.n, "play")}`), { film: 2 });
      if (y.songs.length >= 3) add("deep", y.songs[1], `Top songs: ${y.songs.map(one => `${songName(one)}, ${number(one.n)}`).join("; ")}`, (pen, t) => {
        heading(pen, t, "Top songs");
        rows(pen, t, y.songs.map(one => ({ cover: one, title: songName(one), sub: one.artistName, n: one.n })), 268);
      }, { film: 2.2 });
    }

    if (y.artists.length >= 2) add("full", { artist: y.artists[1].artist, era: y.artists[1].era }, `Top artists: ${y.artists.map(one => `${one.name}, ${number(one.n)}`).join("; ")}`, (pen, t) => {
      heading(pen, t, "Top artists");
      rows(pen, t, y.artists.map((one, i) => ({ cover: { artist: one.artist, era: one.era, photo: true }, title: one.name, sub: i ? "" : ranked(one), n: one.n })), 268);
    }, { film: 2.2 });

    if (y.newArtists && y.newArtists.length) add("deep", pick(3), `New to you: ${y.newArtists.join(", ")}`, (pen, t) =>
      figure(pen, t, "Artists you hadn't played here before", number(y.newArtists.length),
        y.newArtists.length > 6 ? `${y.newArtists.slice(0, 5).join(", ")} and ${y.newArtists.length - 5} more` : list(y.newArtists)));

    if (y.months && y.months.filter(Boolean).length >= 2) {
      const best = y.months.indexOf(Math.max(...y.months));
      add("full", pick(2), `Busiest month: ${MONTHS[best]}, ${count(y.months[best], "play")}`, (pen, t) => {
        figureTop(pen, t, "Your busiest month", MONTHS[best], count(y.months[best], "play"));
        bars(pen, t, y.months, MONTHS.map(name => name[0]), 620, 1220);
      }, { film: 1.8 });
    }

    if (y.hours) {
      const best = y.hours.indexOf(Math.max(...y.hours));
      add("deep", pick(4), `You listen most around ${hourName(best)}`, (pen, t) => {
        figureTop(pen, t, "You listen most around", hourName(best), `${Math.round(y.hours[best] / y.total * 100)}% of your plays start in that hour`);
        bars(pen, t, y.hours, y.hours.map((_, hour) => hour % 6 ? "" : hourName(hour)), 620, 1220);
      });
    }

    if (y.streak >= 3) add("full", pick(3), `Longest run: ${y.streak} days in a row. Busiest day: ${date(y.busiest.day, "UTC")}, ${count(y.busiest.n, "play")}`, (pen, t) =>
      figure(pen, t, "Your longest run", `${y.streak} days`, `in a row. You listened on ${count(y.days, "day")}, and played the most on ${date(y.busiest.day, "UTC")}, with ${count(y.busiest.n, "play")}`));

    if (y.first) add("deep", y.first, `First song of ${y.year}: ${songName(y.first)}, ${date(y.first.at)}`, (pen, t) =>
      portrait(pen, t, y.first, `Your first song of ${y.year}`, songName(y.first), `${y.first.artistName}. ${date(y.first.at)}`));

    if (y.made) add("full", pick(1), `Most of your music comes from ${y.made.year}`, (pen, t) =>
      figure(pen, t, "The year your music comes from", String(y.made.year), `${Math.round(y.made.share * 100)}% of your plays are from eras of that year, more than any other`));

    add("deep", top || bestArtist, `How you listen: ${y.type.name}. ${y.type.why}`, (pen, t) =>
      figure(pen, t, "How you listen", y.type.name, y.type.why), { film: 1.8 });

    if (y.closest) add("full", y.closest.eras[1], `Closest taste to yours: ${y.closest.username}`, (pen, t) => {
      figure(pen, t, "Closest taste to yours", y.closest.username, `You are both on the leaderboards of ${y.closest.eras.length} of your top ${y.closest.of} eras`);
      const size = (WIDE - 72) / 4;
      y.closest.eras.slice(0, 4).forEach((era, i) => enter(pen, turn(t, i + 3), () => cover(pen, era, EDGE + i * (size + 24), 1076, size)));
    });

    add("deep", top || bestArtist, summaryText(), summary, { bare: true, last: true, film: 3 });
    return all;
  }

  // a figure that leaves room for a chart
  function figureTop(pen, t, above, big, below) {
    enter(pen, turn(t, 0), () => write(pen, above, EDGE, 96, { size: 56, weight: 500 }));
    enter(pen, turn(t, 1), () => write(pen, big, EDGE, 190, { size: 170, weight: 800 }));
    enter(pen, turn(t, 2), () => write(pen, below, EDGE, 400, { size: 46, weight: 500, ink: SOFT, lines: 2, lead: 1.25 }));
  }

  // everything on one card, the one people post
  function summary(pen, t) {
    const y = year, best = y.artists[0], top = y.eras[0] || { artist: best.artist, era: best.era }, half = (WIDE - 48) / 2;
    enter(pen, turn(t, 0), () => {
      cover(pen, top, EDGE, 84, 432);
      const x = EDGE + 432 + 44, width = W - EDGE - x;
      write(pen, y.username, x, 92, { size: 56, weight: 500, width });
      write(pen, String(y.year), x, 160, { size: 172, weight: 800, width });
      write(pen, y.minutes ? count(y.minutes, "minute") : count(y.total, "play"), x, 366, { size: 60, width });
      write(pen, `${count(y.artistCount, "artist")}, ${count(y.eraCount, "era")}`, x, 446, { size: 42, least: 40, weight: 500, width, ink: SOFT });
    });

    const column = (title, names, x, i) => enter(pen, turn(t, i), () => {
      write(pen, title, x, 584, { size: 42, weight: 500, width: half, ink: SOFT });
      names.slice(0, 5).forEach((name, line) => write(pen, name, x, 656 + line * 78, { size: 50, least: 44, width: half }));
    });
    const songs = y.songs && y.songs.length >= 3;
    column("Top eras", y.eras.map(era => era.era), EDGE, 2);
    column(songs ? "Top songs" : "Top artists", songs ? y.songs.map(songName) : y.artists.map(one => one.name), EDGE + half + 48, 3);

    enter(pen, turn(t, 4), () => {
      pen.fillStyle = LINE;
      pen.fillRect(EDGE, 1080, WIDE, 3);
      write(pen, "How I listen", EDGE, 1120, { size: 42, weight: 500, width: half, ink: SOFT });
      write(pen, y.type.name, EDGE, 1184, { size: 58, width: half, least: 44 });
      write(pen, best.of > 1 ? `${best.name} rank` : `${best.name} plays`, EDGE + half + 48, 1120, { size: 42, least: 40, weight: 500, width: half, ink: SOFT });
      write(pen, best.of > 1 ? `${number(best.rank)} of ${number(best.of)}` : number(best.n), EDGE + half + 48, 1184, { size: 58, width: half, least: 44 });
      write(pen, SITE.replace("https://", ""), EDGE, FOOT - 32, { size: 40, least: 40, weight: 500, ink: SOFT });
    });
  }

  function summaryText() {
    const y = year, best = y.artists[0];
    // names could hold Discord's formatting signs
    const plain = text => String(text).replace(/([\\*_~`|>])/g, "\\$1");
    return [
      `**My ${y.year} on Tracker Player**`,
      `${count(y.total, "play")}${y.minutes ? `, ${count(y.minutes, "minute")}` : ""}, ${count(y.artistCount, "artist")}`,
      `Top artist: ${plain(best.name)}${best.of > 1 ? ` (number ${number(best.rank)} of ${number(best.of)} listeners)` : ""}`,
      y.eras.length ? `Top eras: ${y.eras.slice(0, 3).map(era => plain(era.era)).join(", ")}` : "",
      y.songs ? `Top song: ${plain(songName(y.songs[0]))}` : "",
      `<${SITE}>`
    ].filter(Boolean).join("\n");
  }

  /* ---------------- the screen ---------------- */

  const icon = path => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${path}"/></svg>`;
  const guess = { done: false, pick: null };
  let box, canvas, pen, say;

  function ensureBox() {
    if (box) return;
    box = document.createElement("dialog");
    box.id = "wrapped";
    box.setAttribute("aria-label", "Wrapped");
    box.innerHTML = `
      <div class="wrTop"><div class="wrSteps" aria-hidden="true"></div>
        <button type="button" class="wrIcon" data-do="music" hidden></button>
        <button type="button" class="wrIcon" data-do="close" aria-label="Close">${icon("M6.5 6.5l11 11M17.5 6.5l-11 11")}</button></div>
      <div class="wrStage"><div class="wrCard"><canvas width="${W}" height="${H}" role="img"></canvas><div class="wrPicks"></div></div>
        <div class="wrWait" role="status"></div></div>
      <div class="wrSay" role="status"></div>
      <div class="wrFoot">
        <button type="button" class="wrIcon" data-do="back" aria-label="Previous card">${icon("M15 5l-7 7 7 7")}</button>
        <div class="wrActions">
          <button type="button" data-do="copy">Copy image</button><button type="button" data-do="save">Save image</button>
          <button type="button" data-do="film" class="wrLast">Make video</button><button type="button" data-do="text" class="wrLast">Copy text</button>
        </div>
        <button type="button" class="wrIcon" data-do="next" aria-label="Next card">${icon("M9 5l7 7-7 7")}</button>
      </div>`;
    document.body.appendChild(box);
    canvas = box.querySelector("canvas");
    pen = canvas.getContext("2d");
    say = box.querySelector(".wrSay");

    const does = { close: () => box.close(), back: () => go(at - 1), next: () => go(at + 1), copy: copyImage, save: saveImage, film: video, text: copyText, music: switchMusic };
    box.addEventListener("click", event => {
      const button = event.target.closest("[data-do]");
      if (button) does[button.dataset.do]();
      playMusic();
    });
    // the left third of a card goes back, the rest goes on
    canvas.addEventListener("click", event => {
      const place = canvas.getBoundingClientRect();
      if (!cards[at] || cards[at].choices && !guess.done) return;
      go(event.clientX - place.left < place.width / 3 ? at - 1 : at + 1);
    });
    box.addEventListener("keydown", event => {
      event.stopPropagation();      // the player has keys of its own
      if (event.key === "ArrowRight") go(at + 1);
      if (event.key === "ArrowLeft") go(at - 1);
    });
    box.addEventListener("close", () => { stopMusic(); cancelAnimationFrame(frame); if (film && film.stop) film.stop(); if (app) toApp({ does: "close" }); });
  }

  function tell(text) {
    say.textContent = text;
    clearTimeout(tell.timer);
    tell.timer = setTimeout(() => { say.textContent = ""; }, 4000);
  }

  function go(to) {
    if (!cards[to] || !box.open) return;
    at = to;
    say.textContent = "";
    const card = cards[at];
    box.querySelector(".wrSteps").innerHTML = cards.map((_, i) => `<i${i <= at ? ' class="on"' : ""}></i>`).join("");
    box.querySelector('[data-do="back"]').disabled = at === 0;
    box.querySelector('[data-do="next"]').disabled = at === cards.length - 1;
    box.classList.toggle("atLast", Boolean(card.last));
    box.querySelector(".wrActions").hidden = Boolean(card.choices);
    canvas.setAttribute("aria-label", card.last ? card.label.replace(/[*<>\\]/g, "") : card.label);
    drawPicks(card);

    cancelAnimationFrame(frame);
    const start = performance.now();
    const step = time => {
      const t = still.matches ? 1 : Math.min((time - start) / 1300, 1);
      paint(pen, card, t);
      if (t < 1) frame = requestAnimationFrame(step);
    };
    step(start);
  }

  function drawPicks(card) {
    const picks = box.querySelector(".wrPicks");
    picks.innerHTML = "";
    if (!card.choices || guess.done) return;
    card.choices.forEach(choice => {
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("aria-label", choice.name);
      button.style.top = `${choice.top * 100}%`;
      button.style.height = `${choice.height * 100}%`;
      button.onclick = () => {
        Object.assign(guess, { done: true, pick: choice.era });
        const right = choice.era === year.eras[0];
        card.label = right ? `Right, it was ${choice.name}` : `It was ${year.eras[0].era}`;
        picks.innerHTML = "";
        paint(pen, card, 1);
        tell(card.label);
        box.querySelector('[data-do="next"]').focus();
      };
      picks.appendChild(button);
    });
  }

  window.openWrapped = async function (given) {
    if (!given && (!window.trackerAccount || !window.trackerAccount.id)) {
      if (window.openAccountSheet) openAccountSheet();
      showToast("Log in to see your Wrapped");
      return;
    }

    ensureBox();
    if (box.open) return;
    const wait = box.querySelector(".wrWait");
    box.className = "waiting";
    wait.textContent = "Adding up your year";
    box.showModal();

    const res = given ? { ok: true, data: given } : await window.trackerApi(`/api/me/wrapped?zone=${encodeURIComponent(Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC")}`);
    if (!box.open) return;
    if (!res.ok) { wait.textContent = "Couldn't load your Wrapped. Try again in a minute."; return; }
    if (!res.data.enough) {
      wait.textContent = `Your ${res.data.year} has ${count(res.data.total, "play")} so far. Wrapped needs at least ${res.data.needed}. A play counts after 30 seconds while you are logged in.`;
      return;
    }

    year = res.data;
    Object.assign(guess, { done: false, pick: null });
    film = null;
    box.querySelector('[data-do="film"]').textContent = "Make video";
    box.querySelector('[data-do="film"]').hidden = !filmType();
    await Promise.all([
      loadPictures([...year.eras, ...year.artists.filter(one => one.era), ...(year.songs || []), ...(year.first ? [year.first] : [])]),
      loadPhotos(year.artists)
    ]);
    if (!box.open) return;
    cards = makeCards(year);
    box.className = "";
    go(0);
    startMusic();
  };

  /* ---------------- music ---------------- */

  // Songs from the year play behind the cards, on a player of their own, so they never count as plays.
  // Listening from before goes on when Wrapped is closed
  const music = new Audio();
  const player = document.getElementById("player");
  let tunes = [], tune = 0, resume = false, off = false;
  try { off = localStorage.getItem("wrappedMusic") === "off"; } catch (err) { /* private mode */ }

  // the most played songs when the year has them, or one of the best songs of each top era
  async function findTunes(year) {
    const wanted = year.songs && year.songs.length ? year.songs : year.eras.slice(0, 5);
    const lists = {};
    await Promise.all([...new Set(wanted.map(one => one.artist))].map(async key => {
      lists[key] = await fetch(`/songs?${artistParams(key)}`).then(res => res.ok ? res.json() : []).catch(() => []);
    }));
    return wanted.map(one => {
      const good = lists[one.artist].filter(song => looseEraName(song.era) === looseEraName(one.era) && String(song.link).startsWith("/") &&
        !unavailableReason(song) && (one.name ? song.name === one.name : /^(cd quality|lossless|high quality)$/i.test(song.quality) && /^(og file|full)$/i.test(song.availableLength)));
      const best = [/\u{1F3C6}/u, /\u2B50/, /./].map(mark => good.filter(song => mark.test(song.name))).find(some => some.length) || [];
      return best[Math.floor(Math.random() * best.length)];
    }).filter(Boolean);
  }

  function playMusic() {
    if (!tunes.length || off || !box.open || document.hidden || !music.paused || (film && !film.blob)) return;
    if (!music.src) music.src = tunes[tune].link;
    music.volume = player.volume;
    music.play().then(() => {
      if (!box.open || off) music.pause();
      else if (music.dataset.told !== music.src) { music.dataset.told = music.src; tell(`Playing ${songName(tunes[tune])}`); }
    }).catch(() => { /* some browsers wait for a tap: every tap in here tries again */ });
  }

  function nextTune() {
    tune = (tune + 1) % tunes.length;
    music.src = tunes[tune].link;
    playMusic();
  }
  let bad = 0;
  music.addEventListener("playing", () => { bad = 0; });
  music.addEventListener("ended", nextTune);
  music.addEventListener("error", () => { if (box.open && ++bad < tunes.length) nextTune(); });

  function showMusic() {
    const button = box.querySelector('[data-do="music"]');
    button.hidden = !tunes.length;
    button.setAttribute("aria-label", off ? "Turn music on" : "Turn music off");
    button.innerHTML = icon(off ? "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5" : "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11");
  }

  function switchMusic() {
    off = !off;
    try { localStorage.setItem("wrappedMusic", off ? "off" : "on"); } catch (err) { /* private mode */ }
    if (off) music.pause(); else playMusic();
    showMusic();
  }

  async function startMusic() {
    resume = !player.paused;
    player.pause();
    const found = await findTunes(year);
    if (!box.open) return;
    tunes = found; tune = 0; bad = 0;
    showMusic();
    playMusic();
  }

  function stopMusic() {
    music.pause();
    music.removeAttribute("src");
    tunes = [];
    if (resume) player.play().catch(() => {});
    resume = false;
  }
  document.addEventListener("visibilitychange", () => { if (box && box.open) document.hidden ? music.pause() : playMusic(); });

  /* ---------------- sharing ---------------- */

  const fileName = end => `tracker-player-${year.year}${end}`;
  const byHand = matchMedia("(pointer: coarse)");

  function finished(card) {
    const page = Object.assign(document.createElement("canvas"), { width: W, height: H });
    paint(page.getContext("2d"), card, 1);
    return new Promise((done, fail) => page.toBlob(blob => blob ? done(blob) : fail(new Error("no picture")), "image/png"));
  }

  async function copyImage() {
    try {
      if (app) { await fileToApp("copy", fileName(".png"), await finished(cards[at])); return tell("Image copied"); }
      // Safari only allows this when the picture is promised right in the tap
      await navigator.clipboard.write([new ClipboardItem({ "image/png": finished(cards[at]) })]);
      tell("Image copied. Paste it in Discord");
    } catch (err) {
      tell("This browser can't copy images. Use Save image");
    }
  }

  async function copyText() {
    try {
      if (app) toApp({ does: "text", data: summaryText() });
      else await navigator.clipboard.writeText(summaryText());
      tell("Text copied");
    } catch (err) {
      tell("Couldn't copy the text");
    }
  }

  // an iPhone gets its share sheet, where a picture can go to Photos. Android's has no way to save
  async function hand(blob, name) {
    if (app) return fileToApp("share", name, blob);
    const file = new File([blob], name, { type: blob.type });
    if (byHand.matches && !/Android/.test(navigator.userAgent) && navigator.canShare && navigator.canShare({ files: [file] })) {
      try { await navigator.share({ files: [file] }); return; }
      catch (err) { if (err.name === "AbortError") return; }
    }
    const link = Object.assign(document.createElement("a"), { href: URL.createObjectURL(blob), download: name });
    box.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(link.href), 60000);
    tell("Saved to your downloads");
  }

  async function saveImage() {
    try { await hand(await finished(cards[at]), fileName(cards[at].last ? ".png" : `-${at + 1}.png`)); }
    catch (err) { tell("Couldn't save the image"); }
  }

  function filmType(sound) {
    if (!window.MediaRecorder || !canvas.captureStream) return "";
    return [...(sound ? ["video/mp4;codecs=avc1.640028,mp4a.40.2", "video/mp4;codecs=avc1.42E028,mp4a.40.2", "video/mp4", "video/webm;codecs=vp9,opus"] : []),
      "video/mp4;codecs=avc1.640028", "video/mp4;codecs=avc1.42E028", "video/mp4", "video/webm;codecs=vp9", "video/webm"].find(kind => MediaRecorder.isTypeSupported(kind)) || "";
  }

  // plays the main cards on a canvas nobody sees and records it. Small enough for Discord's 10 MB
  // The song that plays behind the cards, for the video. It starts a fifth in, past the intro.
  // The first play() has to come right after the tap, or a phone's browser refuses it
  async function filmSound(seconds) {
    const Sound = window.AudioContext || window.webkitAudioContext;
    if (!Sound || !tunes.length) return null;
    const context = new Sound(), song = new Audio(), level = context.createGain(), out = context.createMediaStreamDestination();
    const stop = () => { song.pause(); song.removeAttribute("src"); context.close(); };
    const inTime = work => Promise.race([work, new Promise((_, fail) => setTimeout(fail, 12000, new Error("too slow")))]);
    context.resume();
    level.gain.value = 0;
    context.createMediaElementSource(song).connect(level);
    level.connect(out);
    if (!off) {
      const loud = context.createGain();
      loud.gain.value = player.volume;
      level.connect(loud);
      loud.connect(context.destination);
    }
    for (let i = 0; i < Math.min(3, tunes.length); i++) {
      try {
        song.src = tunes[(tune + i) % tunes.length].link;
        await inTime(song.play());
        const from = Math.min(song.duration * 0.2, song.duration - seconds - 1);
        if (from > 0 && Number.isFinite(from)) {
          const there = new Promise(done => song.addEventListener("seeked", done, { once: true }));
          song.currentTime = from;
          await inTime(there);
        }
        return {
          track: out.stream.getAudioTracks()[0], stop,
          start: () => {
            const now = context.currentTime;
            level.gain.setValueAtTime(0, now);
            level.gain.linearRampToValueAtTime(1, now + 0.4);
            level.gain.setValueAtTime(1, now + seconds - 1.8);
            level.gain.linearRampToValueAtTime(0, now + seconds - 0.1);
          }
        };
      } catch (err) { /* the next song */ }
    }
    stop();
    return null;
  }

  async function video() {
    const button = box.querySelector('[data-do="film"]');
    if (film && film.blob) return hand(film.blob, fileName(film.blob.type.includes("mp4") ? ".mp4" : ".webm"));
    if (film) return;

    const page = Object.assign(document.createElement("canvas"), { width: W, height: H }), ink = page.getContext("2d");
    const scenes = cards.filter(card => card.film), sum = scenes.reduce((all, card) => all + card.film, 0);
    // about half a minute, and never too big for Discord's 10 MB
    const total = Math.min(sum * 2, 40), pace = total / sum;
    let stopped = false;
    film = { stop: () => { stopped = true; } };
    button.textContent = "Making video 0%";
    music.pause();
    const sound = await filmSound(total);
    paint(ink, scenes[0], 0);
    const stream = page.captureStream(30);
    if (sound) stream.addTrack(sound.track);
    const recorder = new MediaRecorder(stream, { mimeType: filmType(sound), videoBitsPerSecond: Math.min(3500000, 66000000 / total - 160000), audioBitsPerSecond: 160000 }), parts = [];
    recorder.ondataavailable = event => { if (event.data.size) parts.push(event.data); };
    const ended = new Promise(done => { recorder.onstop = done; });
    recorder.start(1000);
    if (sound) sound.start();

    const start = performance.now();
    await new Promise(done => {
      const step = () => {
        let seconds = (performance.now() - start) / 1000;
        if (document.hidden) stopped = true;
        if (stopped || seconds >= total) return done();
        button.textContent = `Making video ${Math.floor(seconds / total * 100)}%`;
        const scene = scenes.find(card => seconds < card.film * pace || (seconds -= card.film * pace, false)) || scenes[scenes.length - 1];
        paint(ink, scene, seconds / 1.3);
        requestAnimationFrame(step);
      };
      // a hidden page gets no more frames, so that is noticed here
      document.addEventListener("visibilitychange", () => { if (document.hidden && film && !film.blob) { stopped = true; done(); } }, { once: true });
      step();
    });

    recorder.stop();
    await ended;
    if (sound) sound.stop();
    if (stopped) {
      film = null;
      button.textContent = "Make video";
      playMusic();
      if (box.open) tell("The video needs this screen open until it is done");
      return;
    }
    film = { blob: new Blob(parts, { type: recorder.mimeType.split(";")[0] }) };
    button.textContent = "Save video";
    playMusic();
    // a phone only opens its share sheet from a tap
    if (!sound && tunes.length) tell("The song didn't load, so this video has no sound");
    else if (byHand.matches) tell("Your video is ready. Tap Save video");
    if (byHand.matches) return;
    hand(film.blob, fileName(film.blob.type.includes("mp4") ? ".mp4" : ".webm"));
  }

  /* ---------------- the one-time pop-up ---------------- */

  const busy = () => document.hidden || document.querySelector(".alertOverlay.show, dialog[open]") ||
    (typeof topOpenOverlay === "function" && topOpenOverlay());

  async function announce() {
    const res = await window.trackerApi("/api/me/wrapped/status");
    if (!res.ok || !res.data.show) return;
    while (busy()) await pause(1500);
    if (!window.trackerAccount || document.getElementById("wrappedAlert")) return;

    const note = document.createElement("div");
    note.id = "wrappedAlert";
    note.className = "alertOverlay show";
    note.innerHTML = `
      <div class="alertBox" role="dialog" aria-modal="true" aria-labelledby="wrappedAlertTitle">
        <h2 class="alertTitle" id="wrappedAlertTitle">Your ${res.data.year} Wrapped is here</h2>
        <p class="alertText">Your top eras and artists, and where you rank. You can always find it in Settings.</p>
        <div class="alertActions"><button type="button" class="alertBtn ghost">Not now</button><button type="button" class="alertBtn">See it</button></div>
      </div>`;
    const [later, see] = note.querySelectorAll("button");
    const close = () => { note.remove(); document.removeEventListener("keydown", keys); };
    const keys = event => { if (event.key === "Escape") close(); };
    later.onclick = close;
    see.onclick = () => { close(); openWrapped(); };
    note.onclick = event => { if (event.target === note) close(); };
    document.addEventListener("keydown", keys);
    document.body.appendChild(note);
    see.focus();
    window.trackerApi("/api/me/wrapped/seen", { body: { year: res.data.year } });
  }

  window.addEventListener("tracker-account", event => { if (event.detail) announce(); });

  const style = document.createElement("style");
  style.textContent = `
    #wrapped { width: 100vw; height: 100dvh; max-width: none; max-height: none; margin: 0; border: 0; background: #0c0c0c; color: #f7f5f0;
      padding: calc(10px + env(safe-area-inset-top)) 14px calc(12px + env(safe-area-inset-bottom)); overflow: hidden; }
    #wrapped[open] { display: flex; flex-direction: column; gap: 10px; }
    #wrapped::backdrop { background: #0c0c0c; }
    .wrTop, .wrFoot { width: 100%; max-width: 560px; margin: 0 auto; display: flex; align-items: center; gap: 12px; flex: none; }
    .wrSteps { flex: 1; display: flex; gap: 4px; }
    .wrSteps i { flex: 1; height: 3px; border-radius: 2px; background: rgba(247, 245, 240, 0.24); }
    .wrSteps i.on { background: #f7f5f0; }
    .wrIcon { flex: none; width: 48px; height: 48px; border-radius: 12px; background: rgba(247, 245, 240, 0.1); color: inherit; display: grid; place-items: center; }
    .wrIcon[hidden] { display: none; }
    .wrIcon svg { width: 22px; height: 22px; }
    .wrStage { flex: 1; min-height: 0; display: grid; place-items: center; container-type: size; }
    .wrCard { position: relative; width: min(100cqw, 75cqh); aspect-ratio: 3 / 4; }
    .wrCard canvas { width: 100%; height: 100%; display: block; border-radius: 12px; cursor: pointer; }
    .wrPicks button { position: absolute; left: 7.8%; width: 84.4%; border-radius: 12px; background: transparent; }
    .wrPicks button:hover { background: rgba(247, 245, 240, 0.07); }
    .wrWait { display: none; max-width: 340px; text-align: center; font-size: 16px; line-height: 1.5; }
    .wrSay { flex: none; min-height: 20px; text-align: center; font-size: 15px; line-height: 20px; }
    .wrActions { flex: 1; display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
    .wrActions[hidden] { display: block !important; visibility: hidden; }
    .wrActions button { height: 48px; border-radius: 12px; background: rgba(247, 245, 240, 0.1); color: inherit; font: inherit; font-size: 15px; font-weight: 600; font-variant-numeric: tabular-nums; }
    .wrActions button:first-child { background: #f7f5f0; color: #0c0c0c; }
    #wrapped:not(.atLast) .wrLast { display: none; }
    #wrapped button { transition: opacity 0.15s ease, background-color 0.15s ease; }
    #wrapped button:active { opacity: 0.7; }
    #wrapped button:disabled { opacity: 0.3; }
    #wrapped button:focus-visible, .wrPicks button:focus-visible { outline: 3px solid #f7f5f0; outline-offset: 2px; }
    #wrapped.waiting .wrCard, #wrapped.waiting .wrFoot, #wrapped.waiting .wrSteps { visibility: hidden; }
    #wrapped.waiting .wrCard { position: absolute; }
    #wrapped.waiting .wrWait { display: block; }
    #wrappedAlert .alertText { font-size: 15px; }
  `;
  document.head.appendChild(style);
})();
