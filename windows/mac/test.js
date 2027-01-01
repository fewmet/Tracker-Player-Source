// Compiled in only for tests on GitHub's Macs, see .github/workflows/mac.yml.
if (window === top) addEventListener("DOMContentLoaded", async () => {
  const say = (...a) => window.ipc.postMessage("test:" + Date.now() + " " + a.join(" "));
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const till = async (f, ms) => { const t = Date.now(); while (!f() && Date.now() - t < ms) await wait(50); return Boolean(f()); };
  addEventListener("error", e => say("PAGE ERROR", e.message, e.filename, e.lineno));
  addEventListener("unhandledrejection", e => say("REJECTED", e.reason));
  const run = localStorage.testRun || "reload";
  say(run, "page ready", location.href, "scripts from network:", document.querySelectorAll("script[src^='/']").length);
  requestAnimationFrame(() => requestAnimationFrame(() => say("page drawn")));
  await till(() => songs.length, 40000);
  say("songs", songs.length, "cards", document.querySelectorAll(".eraCard").length, "label", document.querySelector("#settingsSheet .setGroup:last-of-type .setLabel")?.textContent);
  localStorage.shimmerTest = "kept";
  if (run === "start") return say("start done");
  if (run === "reloaded") { localStorage.testRun = "close"; say("reload done"); return location.reload(); }
  document.querySelectorAll(".alertOverlay").forEach(x => x.remove());
  const player = document.getElementById("player");
  const song = songs.filter(isSongPlayable)[20];
  playSong(song);
  say("playing", await till(() => player.currentTime > 1, 25000), player.src, player.currentTime, player.duration, player.error?.message);
  say("metadata", navigator.mediaSession.metadata?.title, "|", navigator.mediaSession.metadata?.artist);
  player.currentTime = player.duration * 0.8;
  await wait(4000);
  say("after a seek", player.currentTime, "of", player.duration, "paused", player.paused, player.error?.message);
  if (run === "reload") { await wait(500); localStorage.testRun = "reloaded"; return location.reload(); }
  say("lyrics", (await (await fetch("/lyrics?title=Sorry%20Bout%20That&artist=Yeat")).text()).slice(0, 60));
  say("private page", (await fetch("/api/me")).status, "missing page", (await fetch("/nothing-here")).status);
  localStorage.testRun = "start";
  await downloadCurrentSong();
  say("saved a file:", document.getElementById("status")?.innerText);
  say("system asks for less motion:", stillCoversOnly());
  // GitHub's Macs may have it on; people who don't must get moving covers
  const real = window.matchMedia;
  window.matchMedia = q => q.includes("reduced-motion") ? { matches: false, addEventListener() {} } : real.call(window, q);
  await animateEraArt(document);
  [...document.querySelectorAll(".eraCard")].find(c => c.innerText.includes("2 Alivë"))?.scrollIntoView();
  await wait(7000);
  document.querySelectorAll("video").forEach(v => say("video", v.closest(".eraCard")?.innerText.split("\n")[0], v.paused, v.currentTime, v.readyState, v.error?.message));
  const got = await fetch("/animated-covers?" + artistParams("yeat"));
  say("list", got.status, (await got.text()).slice(0, 150));
  say("moving covers playing", [...document.querySelectorAll("video")].filter(v => !v.paused && v.currentTime > 0).length);
  say("READY FOR CLOSE");
  await wait(9000);
  // the window is closed now: does the next song start by itself?
  const before = currentSongKey;
  player.currentTime = player.duration - 3;
  say("next song by itself", await till(() => currentSongKey !== before && player.currentTime > 2, 30000), "visible", document.visibilityState, player.currentTime);
  await wait(1000);
  say("close done");
});
