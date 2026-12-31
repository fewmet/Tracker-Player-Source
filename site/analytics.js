/*
  Usage tracking for the tracker player.

  Everything goes to PostHog. The server proxies it at /ph so the requests come
  from this domain instead of posthog.com, which is what keeps ad blockers and
  Brave/Safari tracker blocking from eating most of the numbers.

  Nothing here runs unless POSTHOG_KEY is set on the server, so a local copy of
  the site stays silent. Set TRACK_LOCALHOST=1 in the Render env if you ever do
  want localhost loads counted too.

  This file never touches index.html's variables - the page's own functions are
  wrapped, the original always runs first, and a failure in the tracking call
  cannot stop playback. If index.html renames a function, the console says which
  one went uncounted instead of the page breaking.

  Events it sends:
    $pageview            every load, with the artist that was opened
    artist_opened        switching trackers, and the first one on load
    song_played          every play, with song / era / link host
    search_used          one per search, not one per keystroke
    play_mode_changed    shuffle / order / etc
    panel_opened         any modal or sheet, by id - this is the feature-usage one
    shuffle_used, lyrics_opened, download_started, tracker_link_opened,
    playlist_created, playlist_song_added, playlists_sent,
    playlists_received, lastfm_connect_clicked
*/

(function () {
  "use strict";

  var LOCAL = /^(localhost|127\.0\.0\.1|\[::1\])$/.test(location.hostname);
  var ready = false;

  // index.html declares its state with "let", which does not put it on window,
  // so the artist and the playing song are mirrored here from the wrapped calls
  var state = { artist: "unknown", song: null };

  function send(event, props) {
    if (!ready || !window.posthog || !window.posthog.capture) return;
    try {
      window.posthog.capture(event, props || {});
    } catch (err) {
      /* tracking must never break the page */
    }
  }

  function initialArtist() {
    try {
      var fromUrl = new URLSearchParams(location.search).get("artist");
      if (fromUrl) return fromUrl.toLowerCase();
      return localStorage.getItem("trackerDefaultArtist") || "yeat";
    } catch (err) {
      return "yeat";
    }
  }

  // "https://api.pillows.su/api/get/abc" -> "pillows.su", so the numbers show
  // which host the plays actually stream from
  function linkHost(url) {
    try {
      return new URL(url, location.origin).hostname.replace(/^www\./, "");
    } catch (err) {
      return "unknown";
    }
  }

  function songProps(song, extra) {
    var props = { artist: state.artist };

    if (song) {
      props.song = song.name || "Unknown";
      props.era = song.era || "Unknown";
      props.host = linkHost(song.link || song.originalLink || "");
    }

    if (extra) {
      for (var key in extra) if (Object.prototype.hasOwnProperty.call(extra, key)) props[key] = extra[key];
    }

    return props;
  }

  /* ---------- wrapping the page's own functions ---------- */

  // Returns false when the function isn't on the page, which is the signal that
  // index.html renamed something.
  function wrap(name, build) {
    var original = window[name];
    if (typeof original !== "function") return false;

    window[name] = function () {
      var result = original.apply(this, arguments);

      try {
        var payload = build.apply(this, arguments);
        if (payload) send(payload[0], payload[1]);
      } catch (err) {
        /* ignore */
      }

      return result;
    };

    return true;
  }

  function instrument() {
    var missing = [];

    if (!wrap("playSong", function (song) {
      state.song = song || null;
      return ["song_played", songProps(song)];
    })) missing.push("playSong");

    if (!wrap("switchArtist", function (key) {
      state.artist = key || state.artist;
      return ["artist_opened", { artist: state.artist, from: "switch" }];
    })) missing.push("switchArtist");

    wrap("shuffleSong", function () {
      return ["shuffle_used", { artist: state.artist }];
    });

    wrap("setPlayMode", function (mode) {
      return ["play_mode_changed", { mode: mode, artist: state.artist }];
    });

    // one wrap covers every panel in the app
    wrap("openModal", function (id) {
      return ["panel_opened", { panel: id, artist: state.artist }];
    });

    wrap("openSearchSheet", function () {
      return ["panel_opened", { panel: "searchModal", artist: state.artist }];
    });

    wrap("openLyricsModal", function () {
      return ["lyrics_opened", songProps(state.song)];
    });

    wrap("openDirectTrackerLink", function () {
      return ["tracker_link_opened", songProps(state.song)];
    });

    wrap("openDirectDownloadLink", function () {
      return ["download_started", songProps(state.song, { via: "direct_link" })];
    });

    wrap("downloadCurrentSong", function () {
      return ["download_started", songProps(state.song, { via: "tagged_file" })];
    });

    wrap("createPlaylist", function () {
      return ["playlist_created", { artist: state.artist }];
    });

    wrap("addSongToPlaylist", function (id, song) {
      return ["playlist_song_added", songProps(song)];
    });

    wrap("sendPlaylistsToDevice", function () {
      return ["playlists_sent", { artist: state.artist }];
    });

    wrap("receivePlaylistsFromDevice", function () {
      return ["playlists_received", { artist: state.artist }];
    });

    wrap("connectLastFm", function () {
      return ["lastfm_connect_clicked", {}];
    });

    // A search is the whole typed phrase, not each letter, so the count says how
    // many searches happened rather than how many keys were pressed.
    var searchTimer = null;
    wrap("handleSearchInput", function () {
      clearTimeout(searchTimer);

      searchTimer = setTimeout(function () {
        var box = document.getElementById("searchBox");
        var text = box ? String(box.value || "").trim() : "";
        if (text.length < 2) return;
        send("search_used", { artist: state.artist, length: text.length });
      }, 1200);

      return null;
    });

    if (missing.length) {
      console.warn("[analytics] not found on the page, so uncounted:", missing.join(", "));
    }
  }

  /* ---------- accounts ----------
    account.js fires "tracker-account" on page load (if logged in), log in,
    sign up, log out and account deletion. Logged in: PostHog identify() ties
    this browser's events - including the ones from before logging in - to one
    person named after the account. Logged out: reset() so the next person on a
    shared device isn't counted as them.
  */
  var identifiedAs = null;

  function applyAccount(info) {
    if (!ready || !window.posthog) return;

    try {
      if (info && info.id) {
        var id = "user-" + info.id;
        if (identifiedAs === id) return;

        var props = { username: info.username, has_account: true };
        var once = info.created ? { account_created: new Date(info.created).toISOString() } : {};
        window.posthog.identify(id, props, once);
        identifiedAs = id;

        if (info.isNew) send("account_created", { username: info.username });
      } else if (identifiedAs) {
        send("logged_out", {});
        window.posthog.reset();
        identifiedAs = null;
      }
    } catch (err) {
      /* tracking must never break the page */
    }
  }

  window.addEventListener("tracker-account", function (event) {
    applyAccount(event.detail);
  });

  /* ---------- startup ---------- */

  function start(config) {
    var base = location.origin + "/ph";
    var script = document.createElement("script");

    script.src = base + "/static/array.js";
    script.async = true;

    script.onerror = function () {
      console.warn("[analytics] PostHog script blocked or unreachable - nothing will be counted.");
    };

    script.onload = function () {
      if (!window.posthog || !window.posthog.init) return;

      window.posthog.init(config.key, {
        api_host: base,
        ui_host: config.uiHost || "https://us.posthog.com",
        person_profiles: "always",
        autocapture: false,        // named events only, so the dashboards stay readable
        capture_pageview: false,   // sent below instead, with the artist attached
        capture_pageleave: true,
        disable_session_recording: true
      });

      ready = true;

      // a login that happened before PostHog finished loading
      if (window.trackerAccount) applyAccount(window.trackerAccount);

      send("$pageview", {
        artist: state.artist,
        layout: window.innerWidth >= 900 ? "desktop" : "mobile",
        standalone: window.matchMedia("(display-mode: standalone)").matches
      });

      send("artist_opened", { artist: state.artist, from: "load" });
    };

    document.head.appendChild(script);
  }

  state.artist = initialArtist();
  instrument();

  fetch("/analytics-config")
    .then(function (res) { return res.json(); })
    .then(function (config) {
      if (!config || !config.key) return;          // no key set on the server
      if (LOCAL && !config.trackLocal) return;     // don't count your own dev loads
      start(config);
    })
    .catch(function () { /* server unreachable, nothing to do */ });
})();
