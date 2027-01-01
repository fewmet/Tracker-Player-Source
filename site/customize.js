/*
  Customize: themes, colors, a background, and a custom icon for every button.

  Everything is saved in this browser's IndexedDB, and in the account when
  somebody is logged in (see "follow the account"). It is kept out of
  localStorage on purpose: "move to the new site" packs all of localStorage into
  a link, and pictures would make that link far too long.

  Icons are swapped with CSS only. The page's own <svg> stays where it is and
  gets a new picture painted over it, so buttons that are drawn later (lists,
  menus) pick it up too, and a reset is just dropping the rule.
*/
(() => {
  "use strict";

  const $ = id => document.getElementById(id);
  const clone = value => JSON.parse(JSON.stringify(value));

  /* ---------------- what can be changed ----------------
     sel   the icons themselves
     btn   the button around them, when a picture may fill it
     tone  the theme color the icon normally has
     off   the switched-off state, which a picture shows by fading */

  const act = name => `#songActionList [data-act="${name}"] svg`;

  const SLOTS = [
    { id: "previous", label: "Previous", group: "player", tone: "text", sel: ['.transport [aria-label="Previous"] svg'], btn: ['.transport [aria-label="Previous"]'] },
    { id: "play", label: "Play", group: "player", tone: "bg", pair: "pause", sel: ["#playIcon .svgPlay", "#miniPlayIcon .svgPlay"], btn: [".playBtn:has(#playIcon.isPlay)"] },
    { id: "pause", label: "Pause", group: "player", tone: "bg", pair: "play", sel: ["#playIcon .svgPause", "#miniPlayIcon .svgPause"], btn: [".playBtn:has(#playIcon.isPause)"] },
    { id: "next", label: "Next", group: "player", tone: "text", sel: ['.transport [aria-label="Next"] svg', '#miniPlayer [aria-label="Next"] svg'], btn: ['.transport [aria-label="Next"]'] },
    { id: "shuffle", label: "Shuffle", group: "player", tone: "green", sel: ["#shuffleModeBtn svg"], btn: ["#shuffleModeBtn"], off: ["#shuffleModeBtn:not(.active) svg"] },
    { id: "loop", label: "Loop", group: "player", tone: "green", sel: ["#loopBtn svg"], btn: ["#loopBtn"], off: ["#loopBtn:not(.active) svg"] },
    { id: "lyrics", label: "Lyrics", group: "player", tone: "text", sel: ["#lyricsBtn svg"], btn: ["#lyricsBtn"] },
    { id: "queue", label: "Up next", group: "player", tone: "text", sel: ["#queueBtn svg"], btn: ["#queueBtn"] },
    { id: "volume", label: "Volume", group: "player", tone: "text", pair: "muted", sel: [".volumeRow:not(.muted) .volIcon"], btn: [".volumeRow:not(.muted) .volMuteBtn"] },
    { id: "muted", label: "Muted", group: "player", tone: "text", pair: "volume", strip: ".volWave", sel: [".volumeRow.muted .volIcon"], btn: [".volumeRow.muted .volMuteBtn"] },
    { id: "more", label: "More", group: "player", tone: "text", sel: [".moreBtn svg", ".rowMoreBtn svg"], btn: [".moreBtn"] },
    { id: "settings", label: "Settings", group: "player", tone: "text", sel: [".npHeaderBtn svg", '.dtNavBtn[data-view="settingsSheet"] svg'], btn: [".npHeaderBtn"] },
    { id: "switch", label: "Switch tracker", group: "player", tone: "text", sel: [".artistPill svg", ".dtBrand svg"] },
    { id: "knob", label: "Progress dot", group: "player", tone: "text", div: true, sel: ["#progressKnob"], art: '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="12" r="10"/></svg>' },

    { id: "eras", label: "Eras", group: "menu", tone: "text", sel: ['.tabBtn[data-tab="erasModal"] svg', '.dtNavBtn[data-view="erasModal"] svg'], off: ['.tabBtn[data-tab="erasModal"]:not(.active) svg'] },
    { id: "search", label: "Search", group: "menu", tone: "text", sel: ['.tabBtn[data-tab="searchModal"] svg', '.dtNavBtn[data-view="searchModal"] svg'], off: ['.tabBtn[data-tab="searchModal"]:not(.active) svg'] },
    { id: "mix", label: "Mix", group: "menu", tone: "text", sel: ['.tabBtn[data-tab="shuffleModal"] svg', '.dtNavBtn[data-view="shuffleModal"] svg'], off: ['.tabBtn[data-tab="shuffleModal"]:not(.active) svg'] },
    { id: "library", label: "Library and playlists", group: "menu", tone: "text", sel: ['.tabBtn[data-tab="libraryModal"] svg', ".dtNavBtn.playlistNav svg"], off: ['.tabBtn[data-tab="libraryModal"]:not(.active) svg'] },
    { id: "history", label: "Recently played", group: "menu", tone: "text", sel: ['.dtNavBtn[data-view="historyModal"] svg', '.libLink[onclick^="openHistoryModal"] svg:not(.chev)'] },
    { id: "leaderboard", label: "Leaderboards", group: "menu", tone: "text", sel: ['.tabBtn[data-tab="leaderboardModal"] svg', '.dtNavBtn[data-view="leaderboardModal"] svg'], off: ['.tabBtn[data-tab="leaderboardModal"]:not(.active) svg'] },
    { id: "newplaylist", label: "New playlist", group: "menu", tone: "text", sel: [".dtNavAdd svg", '.pillAction[onclick^="promptNewPlaylist"] svg'] },

    { id: "actInfo", label: "Song info", group: "options", tone: "green", sel: ["#trackMenuInfoBtn svg", act("info")] },
    { id: "actPlaylist", label: "Add to playlist", group: "options", tone: "green", sel: ["#trackMenuPlaylistBtn svg", act("playlist")] },
    { id: "actEra", label: "Go to era", group: "options", tone: "green", sel: ["#trackMenuEraBtn svg", act("era")] },
    { id: "actLyrics", label: "Lyrics", group: "options", tone: "green", sel: ["#trackMenuLyricsBtn svg", act("lyrics")] },
    { id: "actLink", label: "Copy song link", group: "options", tone: "green", sel: ["#trackMenuShareBtn svg", act("link")] },
    { id: "actScrobble", label: "Scrobble", group: "options", tone: "green", sel: ["#lastfmScrobbleBtn svg", act("scrobble")] },
    { id: "actDownload", label: "Download", group: "options", tone: "green", sel: ["#trackMenuSaveBtn svg", act("download")] },
    { id: "actExternal", label: "Direct download link", group: "options", tone: "green", sel: ["#trackMenuDownloadBtn svg", act("external")] },
    { id: "actTracker", label: "Open in tracker", group: "options", tone: "green", sel: ["#trackMenuTrackerBtn svg", act("tracker")] },
    { id: "actNext", label: "Play next", group: "options", tone: "green", sel: [act("next"), ".queuePlayNextBtn svg"], art: () => ACTION_ICONS.next },
    { id: "actQueue", label: "Add to queue", group: "options", tone: "green", sel: [act("queue")], art: () => ACTION_ICONS.queue },
    { id: "actRemove", label: "Remove", group: "options", tone: "green", sel: [act("remove"), ".removeBtn svg"], art: () => ACTION_ICONS.remove },

    { id: "playAll", label: "Play all", group: "pages", tone: "accent-ink", sel: [".eraActionBtn.primary svg"] },
    { id: "shuffleAll", label: "Shuffle all", group: "pages", tone: "text", sel: [".eraActionBtn:not(.primary) svg"] },
    { id: "close", label: "Close", group: "pages", tone: "text", sel: [".closeBtn svg"], btn: [".closeBtn"] },
    { id: "back", label: "Back", group: "pages", tone: "green", sel: [".sheetBackBtn svg"] },
    { id: "searchField", label: "Search box", group: "pages", tone: "dim", sel: [".searchField .fieldIcon"] },
    { id: "clear", label: "Clear search", group: "pages", tone: "dim", sel: [".fieldClear svg"] },
    { id: "arrow", label: "Row arrow", group: "pages", tone: "dim", sel: [".chev"] },
    { id: "dropdown", label: "Dropdown arrow", group: "pages", tone: "dim", sel: [".selectArrow"] }
  ];

  const GROUPS = { player: "Player", menu: "Menu", options: "Song options", pages: "Pages" };
  const slotById = Object.fromEntries(SLOTS.map(slot => [slot.id, slot]));

  /* ---------------- ready-made icons ---------------- */

  const STYLES = { default: "Default", thin: "Thin", bold: "Bold", outline: "Outline", ring: "Ring", disc: "Disc", tile: "Tile" };

  const SHAPES = {
    triangle: ["Triangle", '<path d="M5 3l16 9-16 9z"/>'],
    bars: ["Bars", '<path d="M5 3h5v18H5zM14 3h5v18h-5z"/>'],
    skipNext: ["Skip forward", '<path d="M4 4l12 8-12 8zM17 4h3v16h-3z"/>'],
    skipBack: ["Skip back", '<path d="M20 4L8 12l12 8zM4 4h3v16H4z"/>'],
    arrowRight: ["Arrow right", '<path d="M13 4l8 8-8 8v-5H3V9h10z"/>'],
    arrowLeft: ["Arrow left", '<path d="M11 4l-8 8 8 8v-5h10V9H11z"/>'],
    heart: ["Heart", '<path d="M12 21S2.5 15 2.5 8.6A5.1 5.1 0 0 1 12 6a5.1 5.1 0 0 1 9.5 2.6C21.5 15 12 21 12 21z"/>'],
    star: ["Star", '<path d="M12 2l3 6.7 7.2.8-5.4 4.9 1.5 7.1L12 17.9l-6.3 3.6 1.5-7.1L1.8 9.5 9 8.7z"/>'],
    bolt: ["Bolt", '<path d="M14 1.5L4 13.5h6.5L9 22.5l11-13h-7z"/>'],
    moon: ["Moon", '<path d="M20.5 14.5A9 9 0 0 1 9.5 3.5a9 9 0 1 0 11 11z"/>'],
    flame: ["Flame", '<path d="M12.5 1.5c.5 4-5.5 6.5-5.5 12.5a6.5 6.5 0 0 0 11 4.7c2.5-2.5 2-6.2.3-8.7-.6 1.700-1.5 2.5-2.6 2.7C16.7 8 15.5 4 12.5 1.5z"/>'],
    crown: ["Crown", '<path d="M2 6.5l5.5 4L12 3.5l4.5 7 5.5-4L20 18H4zM4 19.5h16v2H4z"/>'],
    note: ["Note", '<path d="M9 4l12-2v14.5a3.5 3.5 0 1 1-2.5-3.4V7L11.5 8.2V18.5A3.5 3.5 0 1 1 9 15.1z"/>'],
    vinyl: ["Record", '<path fill-rule="evenodd" d="M12 1.5a10.5 10.5 0 1 0 0 21 10.5 10.5 0 0 0 0-21zm0 6.5a4 4 0 1 1 0 8 4 4 0 0 1 0-8zm0 2.8a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4z"/>'],
    gem: ["Gem", '<path d="M6.5 3h11L22.5 9 12 22 1.5 9z"/>'],
    drop: ["Drop", '<path d="M12 1.5c4 5 7 8.7 7 13a7 7 0 0 1-14 0c0-4.3 3-8 7-13z"/>'],
    ghost: ["Ghost", '<path fill-rule="evenodd" d="M4 22V10a8 8 0 0 1 16 0v12l-2.7-2.5L14.7 22 12 19.5 9.3 22l-2.6-2.5zM9 8.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zm6 0a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3z"/>'],
    face: ["Smile", '<path fill-rule="evenodd" d="M12 1.5a10.5 10.5 0 1 0 0 21 10.5 10.5 0 0 0 0-21zM8.3 7.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm7.4 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM6.5 13.5h11a5.5 5.5 0 0 1-11 0z"/>'],
    bell: ["Bell", '<path d="M12 1.5a1.8 1.8 0 0 1 1.8 1.800v.5c3 .8 4.7 3.4 4.7 6.7 0 4 1 5.7 3 7.500v1.500h-19V18c2-1.8 3-3.5 3-7.5 0-3.3 1.7-5.9 4.7-6.700v-.5A1.8 1.8 0 0 1 12 1.500zM9 20.500h6a3 2.5 0 0 1-6 0z"/>'],
    globe: ["Lyfestyle", '<path fill-rule="evenodd" d="M11.9 23.2C10 23.1 6.9 21.8 4.5 20C4.3 19.9 4.1 19.7 4 19.7C3.6 19.4 3.4 19.2 3.2 19C2.1 17.8 1.3 16.2 0.9 14.1C0.9 14 0.9 13.9 0.9 13.7C0.9 13.5 0.9 13.4 0.9 13.3C0.8 12.9 0.8 11.4 0.9 10.9C1 10.7 1 10.5 1 10.4C1.1 10 1.4 9.1 1.6 8.4C1.9 7.7 2.2 6.9 2.6 6.5C2.6 6.5 2.8 6.3 2.8 6.2C3.1 5.7 4.5 4.4 5.4 3.8C7.4 2.3 9.4 1.4 11.7 0.8C12.5 0.6 12.8 0.7 14.4 1.2C17.2 2.2 18.3 2.9 19.4 4.1C19.6 4.4 19.7 4.5 19.7 4.6C19.8 4.7 19.8 4.8 19.9 4.9C20.1 5.2 20.1 5.3 20.1 5.7C20.1 6.2 20 6.4 19.2 6.8C18.4 7.2 16.8 7.7 15.8 7.9C14.7 8 14.6 7.9 15 7.1L15.1 6.9L15.1 6.5C15.1 6.3 15.1 6.1 15.1 6.1C15.3 5.4 13.9 3.9 12.3 3.1C10.2 2 8.5 2.2 7.2 3.5C6.5 4.3 6.3 4.7 6.5 5.4C6.5 5.5 6.6 5.6 6.6 5.7C6.6 5.8 6.6 6 6.7 6.1C6.7 6.2 6.7 6.3 6.8 6.4C6.8 6.4 6.8 6.6 6.9 6.7C7 6.9 7.1 7.1 7.2 7.2C7.3 7.4 7.3 7.5 7.5 7.6C7.5 7.7 7.6 7.8 7.6 7.9C7.7 8 7.9 8.2 8.2 8.5C8.6 8.9 9.1 9.3 9.6 9.9C9.6 10 9.7 10.1 9.8 10.1C9.9 10.2 10.4 10.8 10.7 11.2C11 11.6 11 11.7 10.9 11.9C10.9 12.1 10.8 12.3 10.8 12.7C10.8 13.3 10.6 13.6 9.8 14.5C9.1 15.2 8.9 15.5 8.7 15.7C8.3 16 7.5 16.9 7.1 17.2C7 17.4 6.8 17.6 6.8 17.6C6.6 17.8 6.6 18 6.8 18.2C7.2 18.5 9 19 10.4 19.2C12.3 19.4 13.5 19.4 15.2 19.2C16.1 19.1 17.1 19 17.8 18.8C18 18.7 18.2 18.7 18.4 18.6C18.5 18.6 18.6 18.6 18.7 18.5C18.8 18.5 19 18.4 19.2 18.3C19.3 18.3 19.6 18.2 19.7 18.1C19.9 18.1 20.1 18 20.2 17.9C20.3 17.9 20.5 17.8 20.6 17.8C20.7 17.7 20.9 17.6 21 17.5C21.2 17.5 21.3 17.4 21.4 17.4C21.9 17.1 21.4 17.9 20.4 19.2C20.3 19.4 20.1 19.5 20.1 19.6C19.7 20.1 18.9 20.9 18.6 21.2C17.3 22.1 14.9 23 13.2 23.2C13 23.2 12.8 23.2 12.8 23.2C12.6 23.2 12.4 23.2 11.9 23.2zM11.9 18.4C10.8 18.3 9.2 18.1 9 17.9C8.6 17.6 9.9 17.1 13.4 16.2C15.4 15.7 15.7 15.7 17 15.7C17.2 15.8 17.7 15.8 18 15.8C19.2 15.9 19.7 15.9 20.6 16.1C20.9 16.1 20.9 16.2 20.7 16.3C20.7 16.4 20.5 16.4 20.4 16.5C20.3 16.6 20.1 16.7 20 16.7C19.8 16.8 19.6 16.9 18.9 17.3C18.5 17.6 18.5 17.6 17.8 17.8C17.2 18 16.8 18.1 16.5 18.1C16.3 18.1 16.1 18.1 16 18.1C15.9 18.2 15.7 18.2 15.5 18.2C15.3 18.2 15.1 18.2 15.1 18.2C15.1 18.3 14.9 18.3 14.7 18.3C14.4 18.3 14.1 18.3 14 18.3C13.6 18.4 12.5 18.4 11.9 18.4zM21.6 16C21.5 16 21.5 16 21.7 15.8C21.9 15.5 21.9 15.5 22.1 15.1L22.3 14.7L22.3 14.5C22.3 14.3 22.3 14.2 22.3 14.1C22.4 13.7 22.1 13.1 21.7 12.9C21.4 12.8 21.2 12.8 20.4 13.2C19 13.8 17.4 14.3 16.7 14.4C16.4 14.4 15.7 14.4 15.4 14.3C15.3 14.3 15.2 14.3 15.1 14.3C13.9 14.1 12.6 13.1 11.9 11.8C11.6 11.2 11.6 11.1 11.6 10.8C11.6 10.6 11.5 10.4 11.3 10L11.2 9.6L11.2 9.3C11.2 9 11.2 8.9 11.4 8.8C11.5 8.8 11.6 8.7 11.6 8.6C11.8 8.4 11.7 8.4 11.9 8.4C12 8.4 12.2 8.4 12.2 8.4C12.5 8.5 13 8.5 13.2 8.6C13.4 8.6 13.6 8.6 13.7 8.6C14.8 8.8 16.7 8.8 17.5 8.6C17.6 8.6 17.8 8.6 17.9 8.5C19.6 8.2 20.4 7.6 20.8 6.2C21 5.9 21 5.9 21.4 5.8C22 5.8 22 5.8 22.4 7C22.6 7.7 22.7 7.8 22.7 8.2C22.7 8.3 22.7 8.5 22.8 8.6C22.9 9.5 22.7 9.7 22 9.4C20.8 9 20.4 8.8 20.3 8.8C19.8 8.6 19.6 8.6 19.2 8.8C18.4 9.2 17.9 9.9 18.1 10.3C18.1 10.4 18.1 10.6 18.2 10.7C18.4 11.2 18.4 11.2 19 11.8C19.3 12 20.1 12.3 20.5 12.3C21.2 12.3 22.2 11.6 22.6 10.8C22.9 10.4 23 10.4 23.1 10.7C23.6 11.7 23.6 15.6 23.1 15.9C23 15.9 22.9 15.9 22.6 15.9C22.3 15.9 22.1 15.9 21.9 16C21.7 16 21.6 16 21.6 16z"/>'],
    bladePlay: ["Blade", '<path d="M5 2.5C11 5.5 17 8.8 21.5 12 17 15.2 11 18.5 5 21.5 7 17.8 7.8 15 7.8 12S7 6.2 5 2.5z"/>'],
    nails: ["Nails", '<path d="M4.5 2.5L11 4.8 9.8 7v10L7.8 22l-2-5V7zM13 2.5l6.5 2.300L18.2 7v10l-2 5-2-5V7z"/>'],
    bladeNext: ["Blade next", '<path d="M1.5 3C7 6.5 10 9.3 12.5 12 10 14.7 7 17.5 1.5 21 4 17.5 5 14.8 5 12S4 6.5 1.5 3zM11.5 3C17 6.5 20 9.3 22.5 12 20 14.7 17 17.5 11.5 21 14 17.5 15 14.8 15 12S14 6.5 11.5 3z"/>'],
    tonkaNext: ["Tonka next", '<path fill-rule="evenodd" d="M.8 6.200h9.400l.6-2.700h5.400l2.5 4.2 4.1.8.5 4.300h-1.200a4.7 4.7 0 0 0-8.4 0h-3.600a4.7 4.7 0 0 0-8.4 0H.8zM12.3 5l-.6 2.700h5.100L15.2 5zM5.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800zM17.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800z"/>'],
    bladeBack: ["Blade back", '<path transform="matrix(-1 0 0 1 24 0)" d="M1.5 3C7 6.5 10 9.3 12.5 12 10 14.7 7 17.5 1.5 21 4 17.5 5 14.8 5 12S4 6.5 1.5 3zM11.5 3C17 6.5 20 9.3 22.5 12 20 14.7 17 17.5 11.5 21 14 17.5 15 14.8 15 12S14 6.5 11.5 3z"/>'],
    tonkaBack: ["Tonka back", '<path transform="matrix(-1 0 0 1 24 0)" fill-rule="evenodd" d="M.8 6.200h9.400l.6-2.700h5.400l2.5 4.2 4.1.8.5 4.300h-1.200a4.7 4.7 0 0 0-8.4 0h-3.600a4.7 4.7 0 0 0-8.4 0H.8zM12.3 5l-.6 2.700h5.100L15.2 5zM5.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800zM17.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800z"/>'],
    truck: ["Tonka", '<path fill-rule="evenodd" d="M1.5 5h11.500v1.500h4.200l3 4.500H22.500v4.500h-1.300a4.8 4.8 0 0 0-8.9 0h-.6a4.8 4.8 0 0 0-8.9 0H1.500zM14.5 8.300V11h3.500l-1.8-2.700zM7.2 13.700a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800zM16.8 13.700a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800z"/>'],
    church: ["Church", '<path fill-rule="evenodd" d="M11.1 1h1.800v1.600h1.700v1.700h-1.700v2L21.5 13v2H20v7.500h-5V18a3 3 0 0 0-6 0v4.500H4V15H2.500v-2l8.6-6.700v-2H9.400V2.600h1.700zM12 9.500a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.400z"/>'],
    bellPlay: ["Ring to play", '<path fill-rule="evenodd" d="M12 .8a2 2 0 0 1 2 2v.4c3.4.9 5.300 3.800 5.300 7.400 0 4 .9 6 3 7.700v1.500H1.700v-1.500c2.100-1.700 3-3.700 3-7.700 0-3.600 1.900-6.500 5.300-7.400v-.4a2 2 0 0 1 2-2zM9.500 7.500v8.400l6.800-4.200zM9.200 20.900h5.600c-.3 1.600-1.400 2.600-2.800 2.600s-2.500-1-2.800-2.600z"/>'],
    trucks: ["Trucks passing", '<g transform="translate(7.2 -2.2) scale(.7)"><path fill-rule="evenodd" d="M.8 6.200h9.400l.6-2.700h5.400l2.5 4.2 4.1.8.5 4.300h-1.200a4.7 4.7 0 0 0-8.4 0h-3.600a4.7 4.7 0 0 0-8.4 0H.8zM12.3 5l-.6 2.700h5.100L15.2 5zM5.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800zM17.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800z"/></g><g transform="matrix(-.7 0 0 .7 16.8 9.6)"><path fill-rule="evenodd" d="M.8 6.200h9.400l.6-2.700h5.400l2.5 4.2 4.1.8.5 4.300h-1.200a4.7 4.7 0 0 0-8.4 0h-3.600a4.7 4.7 0 0 0-8.4 0H.8zM12.3 5l-.6 2.700h5.100L15.2 5zM5.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800zM17.9 11.300a3.9 3.9 0 1 1 0 7.8 3.9 3.9 0 0 1 0-7.800zm0 2.500a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.800z"/></g>'],
    lens: ["Nail search", '<path fill-rule="evenodd" d="M1.6 9.6a8 8 0 1 0 16 0a8 8 0 1 0 -16 0zM4.1 9.6a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0 -11 0z"/><path fill-rule="evenodd" d="M5.8 9.2a1.4 1.4 0 1 0 2.7 0a1.4 1.4 0 1 0 -2.7 0zM10.7 9.2a1.4 1.4 0 1 0 2.7 0a1.4 1.4 0 1 0 -2.7 0z"/><path fill-rule="evenodd" d="M16.9 13.5L18 14.6L17.3 15.2L21.5 19.3L22.8 22.8L19.3 21.5L15.2 17.3L14.6 18L13.5 16.9z"/>'],
    turban: ["Turban", '<path d="M12.6 2.2C18.5 1.6 22.8 5.6 22.6 10.4c-.1 1.4-.5 2.6-1.2 3.6C19.9 9 16.6 5 12.6 2.2zM10.5 2.6C5 3.6 1.3 7.4 1.5 11.9c.1 1 .4 1.9.9 2.7C6.5 13.6 11.5 9.8 13.3 5.2 12.5 4.2 11.5 3.3 10.5 2.6zM14.5 6.7C12.6 11 8 15 3.5 16.2c1 1.1 2.2 2 3.6 2.7C11.9 17.2 15.9 13.5 17.3 9.8 16.5 8.6 15.6 7.6 14.5 6.7zM18.2 11.5c-1.5 3.5-4.9 6.5-8.9 8.3 1 .3 2 .4 3 .4 3.3 0 6-1.4 7.8-3.9C19.7 14.6 19.1 13 18.2 11.5z"/>'],
    watch: ["Iced watch", '<path fill-rule="evenodd" d="M8 1h8l.8 4.2H7.2zM8 23h8l.8-4.2H7.2zM19.3 15L15 19.3L9 19.3L4.7 15L4.7 9L9 4.7L15 4.7L19.3 9zM6.7 12a5.3 5.3 0 1 0 10.6 0a5.3 5.3 0 1 0 -10.6 0z"/><path fill-rule="evenodd" d="M11.1 8h1.8v3.5l2.6 1.5-.9 1.5-3.5-2z"/>'],
    plusBlade: ["Blade plus", '<path fill-rule="evenodd" d="M12 0.8L13.7 3.8L13.7 10.3L20.2 10.3L23.2 12L20.2 13.7L13.7 13.7L13.7 20.2L12 23.2L10.3 20.2L10.3 13.7L3.8 13.7L0.8 12L3.8 10.3L10.3 10.3L10.3 3.8z"/>'],
    crossed: ["Blade shuffle", '<path fill="none" stroke="currentColor" stroke-width="2.1" stroke-linejoin="miter" d="M1.5 6.6H6l8.5 10.8H19M1.5 17.4H6l2.8-3.5M11.7 10.1l2.8-3.5H19"/><path fill-rule="evenodd" d="M17 2.2L23.2 6.6L17 11L18.6 6.6zM17 13L23.2 17.4L17 21.8L18.6 17.4z"/>'],
    bubble: ["Speak", '<path fill-rule="evenodd" d="M1.5 2h21v17H11l-5.5 4.5V19h-4zM8.3 5h2.3v2.3H8.3zM13.4 5h2.3v2.3h-2.3zM8.6 10.2a4 4 0 0 1 7.3 2.2v.8H10.3c.4 1.7 2.6 2.2 4 .9l1.1 1.2c-2.6 2.5-7.3 1.3-7.3-2.7 0-.9.2-1.7.5-2.4zM10.4 12.7h3.3c-.3-1.7-2.9-1.7-3.3 0z"/>'],
    spikes: ["Spike list", '<path fill-rule="evenodd" d="M7.5 3.2L20 3.2L23 4.5L20 5.8L7.5 5.8L8.5 4.5zM7.5 10.7L17 10.7L20 12L17 13.3L7.5 13.3L8.5 12zM7.5 18.2L14 18.2L17 19.5L14 20.8L7.5 20.8L8.5 19.5zM1.7 2.4L4.3 2.4L5.1 3.8L3 6.6L0.9 3.8zM1.7 9.9L4.3 9.9L5.1 11.3L3 14.1L0.9 11.3zM1.7 17.4L4.3 17.4L5.1 18.8L3 21.6L0.9 18.8z"/>'],
    ringing: ["Ringing bell", '<path fill-rule="evenodd" d="M8.5 2.8c0-2 3-2 3 0 3 .8 4.5 3.2 4.5 6.4 0 3.7.8 5.7 2.9 7.3v1.7H1.1v-1.7C3.2 14.9 4 12.9 4 9.2c0-3.2 1.5-5.6 4.5-6.4zM7.3 19.6h5.4c-.3 1.6-1.3 2.5-2.7 2.5s-2.4-.9-2.7-2.5z"/><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="miter" d="M18.3 5.5c1.3 2 1.3 5 0 7M21.2 3.2c2.2 3.4 2.2 8.2 0 11.6"/>'],
    silent: ["Silent bell", '<path fill-rule="evenodd" d="M8.5 2.8c0-2 3-2 3 0 3 .8 4.5 3.2 4.5 6.4 0 3.7.8 5.7 2.9 7.3v1.7H1.1v-1.7C3.2 14.9 4 12.9 4 9.2c0-3.2 1.5-5.6 4.5-6.4zM7.3 19.6h5.4c-.3 1.6-1.3 2.5-2.7 2.5s-2.4-.9-2.7-2.5z"/><path fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="miter" d="M17.8 4.5l5 5M22.8 4.5l-5 5"/>'],
    ice: ["Three stones", '<path fill-rule="evenodd" d="M1.8 9L5.4 9L6.6 10.9L3.6 15L0.6 10.9zM10.2 9L13.8 9L15 10.9L12 15L9 10.9zM18.6 9L22.2 9L23.4 10.9L20.4 15L17.4 10.9z"/>'],
    aperture: ["Shutter", '<path fill-rule="evenodd" d="M0.7 12a11.3 11.3 0 1 0 22.6 0a11.3 11.3 0 1 0 -22.6 0zM2.8 12a9.2 9.2 0 1 0 18.4 0a9.2 9.2 0 1 0 -18.4 0zM9.3 3.1L15.8 4L12.3 8.5zM18.4 5.2L20.8 11.3L15.2 10.5zM21.1 14.1L17 19.3L14.9 14zM14.7 20.9L8.2 20L11.7 15.5zM5.6 18.8L3.2 12.7L8.8 13.5zM2.9 9.9L7 4.7L9.1 10z"/>'],
    fangDown: ["Blade down", '<path fill-rule="evenodd" d="M1.5 6.5L12 12.2L22.5 6.5L12 19.5z"/>'],
    fangLeft: ["Blade left", '<path fill-rule="evenodd" d="M17.5 1.5L11.8 12L17.5 22.5L4.5 12z"/>'],
    fangRight: ["Blade right", '<path fill-rule="evenodd" d="M6.5 1.5L12.2 12L6.5 22.5L19.5 12z"/>'],
    nailX: ["Crossed nails", '<path fill-rule="evenodd" d="M5.1 1.3L6.2 2.4L5.3 3.2L20.1 17.9L21.4 21.4L17.9 20.1L3.2 5.3L2.4 6.2L1.3 5.1z"/><path fill-rule="evenodd" d="M22.7 5.1L21.6 6.2L20.8 5.3L6.1 20.1L2.6 21.4L3.9 17.9L18.7 3.2L17.8 2.4L18.9 1.3z"/>'],
    links: ["Chain links", '<path fill-rule="evenodd" d="M2.7 16.2L7 11.9A3.6 3.6 0 0 1 12.1 17L7.8 21.3A3.6 3.6 0 0 1 2.7 16.2zM4.2 17.7L8.5 13.4A1.5 1.5 0 0 1 10.6 15.5L6.3 19.8A1.5 1.5 0 0 1 4.2 17.7z"/><path fill-rule="evenodd" d="M11.9 7L16.2 2.7A3.6 3.6 0 0 1 21.3 7.8L17 12.1A3.6 3.6 0 0 1 11.9 7zM13.4 8.5L17.7 4.2A1.5 1.5 0 0 1 19.8 6.3L15.5 10.6A1.5 1.5 0 0 1 13.4 8.5z"/><path fill-rule="evenodd" d="M7.7 14.7L13.9 8.5L16.8 7.2L15.5 10.1L9.3 16.3L9.2 14.8z"/>'],
    nailDown: ["Nail down", '<path fill-rule="evenodd" d="M16.2 0.8L16.2 2.3L13.9 2.3L13.9 14.1L12 17.5L10.1 14.1L10.1 2.3L7.8 2.3L7.8 0.8z"/><path fill-rule="evenodd" d="M1.5 14.5h2.6v5.4h15.8v-5.4h2.6v8h-21z"/>'],
    bladeOut: ["Blade out", '<path fill-rule="evenodd" d="M2 5h8v2.6H4.6v11.8h11.8V14H19v8H2zM22.5 1.5L20.8 12.2L18.2 8.4L10.5 15.5L8.5 13.5L15.6 5.8L11.8 3.2z"/>'],
    lyfetech: ["Lyfetech", '<path fill-rule="evenodd" d="M1.5 1.5h21v21h-21zM4 4v16h16v-2.3H9.5V4zM12 4v2.5h8V4zM12 9.2v2.6h8V9.2zM12 14.5v.9h8v-.9z"/>'],
    spikePlay: ["Play next", '<path fill-rule="evenodd" d="M1 3.2L13 3.2L16 4.5L13 5.8L1 5.8L2 4.5zM1 9.7L9 9.7L12 11L9 12.3L1 12.3L2 11zM1 16.2L7 16.2L10 17.5L7 18.8L1 18.8L2 17.5z"/><path fill-rule="evenodd" d="M14 10.5L23 16.5L14 22.5L16.3 16.5z"/>'],
    spikePlus: ["Spike plus", '<path fill-rule="evenodd" d="M1 3.2L13 3.2L16 4.5L13 5.8L1 5.8L2 4.5zM1 9.7L9 9.7L12 11L9 12.3L1 12.3L2 11zM1 16.2L7 16.2L10 17.5L7 18.8L1 18.8L2 17.5z"/><path fill-rule="evenodd" d="M18 9.8L19.3 12L19.3 15.2L22.5 15.2L24 16.5L22.5 17.8L19.3 17.8L19.3 21L18 23.2L16.7 21L16.7 17.8L13.5 17.8L12 16.5L13.5 15.2L16.7 15.2L16.7 12z"/>'],
    podium: ["Bell podium", '<path fill-rule="evenodd" d="M8.3 12.5h7.4v10H8.3zM.8 16.3h6.3v6.2H.8zM16.9 18.3h6.3v4.2h-6.3z"/><path transform="translate(6.1 .4) scale(.59 .52)" d="M8.5 2.8c0-2 3-2 3 0 3 .8 4.5 3.2 4.5 6.4 0 3.7.8 5.7 2.9 7.3v1.7H1.1v-1.7C3.2 14.9 4 12.9 4 9.2c0-3.2 1.5-5.6 4.5-6.4zM7.3 19.6h5.4c-.3 1.6-1.3 2.5-2.7 2.5s-2.4-.9-2.7-2.5z"/>'],
    tire: ["Tonka tire", '<path fill-rule="evenodd" d="M10.1 0.6L13.9 0.6L13.4 4.6L10.6 4.6zM17.2 1.7L20.2 3.9L17.5 6.8L15.2 5.2zM22.3 6.7L23.4 10.3L19.5 11L18.6 8.4zM23.4 13.7L22.3 17.3L18.6 15.6L19.5 13zM20.2 20.1L17.2 22.3L15.2 18.8L17.5 17.2zM13.9 23.4L10.1 23.4L10.6 19.4L13.4 19.4zM6.8 22.3L3.8 20.1L6.5 17.2L8.8 18.8zM1.7 17.3L0.6 13.7L4.5 13L5.4 15.6zM0.6 10.3L1.7 6.7L5.4 8.4L4.5 11zM3.8 3.9L6.8 1.7L8.8 5.2L6.5 6.8z"/><path fill-rule="evenodd" d="M2.8 12a9.2 9.2 0 1 0 18.4 0a9.2 9.2 0 1 0 -18.4 0zM5.8 12a6.2 6.2 0 1 0 12.4 0a6.2 6.2 0 1 0 -12.4 0zM12 12a0 0 0 1 0 0 0a0 0 0 1 0 -0 0z"/><path fill-rule="evenodd" d="M7.6 12a4.4 4.4 0 1 0 8.8 0a4.4 4.4 0 1 0 -8.8 0zM10.3 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0z"/>']
  };

  // the site's own drawing of a slot, read off the page the first time it is needed
  const ownArt = {};

  function siteArt(slot) {
    if (ownArt[slot.id]) return ownArt[slot.id];

    let svg = null;
    if (slot.art) {
      const holder = document.createElement("template");
      holder.innerHTML = typeof slot.art === "function" ? slot.art() : slot.art;
      svg = holder.content.querySelector("svg");
    } else {
      svg = slot.sel.map(sel => document.querySelector(sel.replace(":not(.muted)", "").replace(".muted", ""))).find(Boolean);
    }
    if (!svg) return { box: "0 0 24 24", attrs: "", inner: "" };

    const copy = svg.cloneNode(true);
    if (slot.strip) copy.querySelectorAll(slot.strip).forEach(node => node.remove());

    const attrs = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin"]
      .filter(name => copy.hasAttribute(name))
      .map(name => `${name}="${copy.getAttribute(name)}"`).join(" ");

    return ownArt[slot.id] = { box: copy.getAttribute("viewBox") || "0 0 24 24", attrs, inner: copy.innerHTML };
  }

  function styledArt(slot, style) {
    let { box, attrs, inner } = siteArt(slot);
    const small = Number(box.split(/\s+/)[2]) / 24 || 1;
    const setWidth = (text, width) => text.replace(/stroke-width="[^"]*"/g, `stroke-width="${width * small}"`);

    // solid icons have no line to thin out, so thin draws their edge instead
    const solid = attrs.includes('fill="currentColor"');
    const line = (fill, width) => `fill="${fill}" stroke="currentColor" stroke-width="${width * small}" stroke-linecap="round" stroke-linejoin="round"`;

    if (style === "bold") { attrs = solid ? line("currentColor", 3.2) : setWidth(attrs, 3.2); inner = setWidth(inner, 3.2); }
    if (style === "thin" && !solid) { attrs = setWidth(attrs, 1); inner = setWidth(inner, 1); }
    if (style === "outline" || (style === "thin" && solid)) {
      const width = style === "thin" ? 1 : 1.8;
      attrs = line("none", width);
      inner = setWidth(inner, width).replace(/fill="currentColor"/g, 'fill="none"').replace(/stroke="none"/g, 'stroke="currentColor"');
    }

    const icon = `<svg width="24" height="24" viewBox="${box}" ${attrs}>${inner}</svg>`;
    const inside = `<g transform="translate(5.3 5.3) scale(.56)">${icon}</g>`;
    const cutOut = `<mask id="m"><path fill="#fff" d="M0 0h24v24H0z"/><g color="#000">${inside}</g></mask>`;

    if (style === "ring") return `<circle cx="12" cy="12" r="10.8" fill="none" stroke="currentColor" stroke-width="1.7"/>${inside}`;
    if (style === "disc") return `${cutOut}<circle cx="12" cy="12" r="12" fill="currentColor" mask="url(#m)"/>`;
    if (style === "tile") return `${cutOut}<rect width="24" height="24" rx="6" fill="currentColor" mask="url(#m)"/>`;
    return icon;
  }

  // a base is { t: "style" | "shape" | "img" | "blank", v }
  function baseArt(slot, base) {
    if (base.t === "blank") return "";
    if (base.t === "shape") return `<g fill="currentColor">${SHAPES[base.v][1]}</g>`;
    if (base.t === "img") return `<image width="24" height="24" href="${base.v}"/>`;
    return styledArt(slot, base.v);
  }

  function picture(slot, base, ink, color) {
    // a plain upload is used as it is, so a GIF keeps moving
    if (base.t === "img" && !ink) return base.v;

    const layers = baseArt(slot, base) + (ink ? `<image width="24" height="24" href="${ink}"/>` : "");
    return "data:image/svg+xml," + encodeURIComponent(
      `<svg xmlns="http://www.w3.org/2000/svg" width="192" height="192" viewBox="0 0 24 24" color="${color || "#000"}">${layers}</svg>`);
  }

  /* ---------------- themes ---------------- */

  const FONTS = {
    default: ["Default", ""],
    rounded: ["Rounded", 'ui-rounded, "SF Pro Rounded", "Arial Rounded MT Bold", "Nunito", "Trebuchet MS", sans-serif'],
    serif: ["Serif", 'ui-serif, "New York", Georgia, "Times New Roman", serif'],
    mono: ["Typewriter", 'ui-monospace, "SF Mono", Consolas, "Roboto Mono", monospace'],
    narrow: ["Narrow", '"Avenir Next Condensed", "Arial Narrow", "Roboto Condensed", sans-serif-condensed, sans-serif']
  };

  const BUTTON_SHAPES = {
    circle: ["Circle", "50%"], rounded: ["Rounded", "30%"], square: ["Square", "0"], leaf: ["Leaf", "50% 12%"], wheel: ["Crop circle", "0"], shutter: ["2093 shutter", "0"], chain: ["Chain", "0"], bell: ["Bell", "0"], none: ["No background", ""]
  };

  // play buttons made of a logo ring that turns around the play icon
  const RINGS = {
    wheel: 'M11.1 23.2C11.1 23.2 11 23.2 10.9 23.1C10.8 23.1 10.6 23.1 10.6 23.1C10.4 23.1 9.7 23 9.2 22.8C5.5 21.9 2.5 19.1 1.3 15.4C1.1 14.7 0.9 13.8 0.8 13.2C0.8 13.1 0.8 12.9 0.8 12.8C0.8 12.6 0.8 11.5 0.8 11.1C0.8 11 0.8 10.8 0.8 10.8C0.9 9.5 1.5 7.7 2.2 6.5C2.3 6.4 2.4 6.2 2.4 6.1C3 5.2 4.1 3.9 5.1 3.1C6.4 2.1 7.8 1.5 9.3 1.1C9.7 1 10.3 0.9 10.5 0.9C10.6 0.9 10.7 0.8 10.8 0.8C11.1 0.8 12.9 0.8 13.2 0.8C13.3 0.8 13.4 0.9 13.5 0.9C13.6 0.9 13.7 0.9 13.7 0.9C13.8 0.9 13.9 0.9 13.9 0.9C14.1 0.9 14.5 1 14.7 1.1C14.8 1.1 14.9 1.2 15.1 1.2C16.6 1.6 18.1 2.4 19.3 3.5C19.9 3.9 20.7 4.9 21 5.2C21 5.3 21.1 5.4 21.1 5.4C21.7 6.2 22.6 8 22.9 9.2C22.9 9.3 22.9 9.5 23 9.6C23 9.8 23.1 10.5 23.2 10.8C23.2 10.9 23.2 11.1 23.2 11.3C23.3 12.6 23.1 14.1 22.6 15.5C22.5 15.9 22.5 16 22.3 16.4C21.6 18.1 20.4 19.7 18.9 20.8C18.2 21.4 17.7 21.7 16.9 22.1C16.4 22.3 15.5 22.7 15.1 22.8C15 22.8 14.9 22.8 14.7 22.9C14.5 22.9 14.3 23 13.8 23.1C13.7 23.1 13.5 23.1 13.4 23.1C13.3 23.1 13.2 23.1 13.1 23.2C13 23.2 11.3 23.2 11.1 23.2zM12.4 22.2C12.7 22.2 13.3 22.1 13.4 22.1C13.4 22.1 13.5 22.1 13.6 22C14.6 21.9 15.6 21.6 16.6 21.1C17.2 20.8 17.2 20.7 17.1 20.5C17 20.4 16.8 20.1 16.5 19.6C16.4 19.4 16.3 19.2 16.3 19.1C16.2 19 16.1 18.9 16.1 18.8C16.1 18.8 15.9 18.5 15.8 18.3C15.5 17.7 15.5 17.7 15.6 17.6C16.3 17.2 17.2 16.3 17.2 16.2C17.2 16.1 16.5 15.6 16.4 15.5C16.3 15.5 16.3 15.5 16.1 15.7C16 15.8 15.9 16 15.8 16C15.4 16.4 15.1 16.6 15 16.7C14.9 16.7 14.8 16.7 14.7 16.4C14.3 15.8 14 15.3 13.9 15.1C13.8 15 13.7 14.8 13.6 14.7C13.5 14.6 13.5 14.6 13.3 14.7C12.4 15.1 11.4 15.1 10.6 14.6C10.4 14.5 10.4 14.5 10.2 15C10 15.2 9.9 15.5 9.8 15.6C9.7 15.7 9.5 16 9.4 16.3C9.2 16.7 9.1 16.7 9.1 16.7C8.9 16.7 8.3 16.2 7.9 15.8C7.6 15.5 7.6 15.5 7.4 15.6C6.9 16 6.8 16.1 6.8 16.2C6.8 16.4 7.6 17.2 8.2 17.6C8.5 17.8 8.5 17.8 8.3 18.1C8.2 18.2 8.1 18.5 7.9 18.8C7.5 19.6 7.2 19.9 7 20.3C6.7 20.8 6.7 20.7 7.1 20.9C7.6 21.2 8.3 21.5 8.9 21.7C9.5 21.9 9.7 21.9 10.4 22.1C10.9 22.2 11.8 22.2 12.4 22.2zM11 21.8C10 21.7 8.4 21.2 7.6 20.8C7.4 20.7 7.4 20.7 7.6 20.3C7.9 19.8 7.9 19.8 8.1 19.9C8.6 20.1 8.7 20.1 8.9 20.2C10 20.5 10.7 20.6 10.7 20.4C10.7 20.3 10.6 20.3 10.2 20.2C10 20.2 9.7 20.1 9.6 20.1C9.4 20.1 9.3 20 9.3 20C8.8 19.9 8.1 19.6 8.1 19.6C8 19.5 8.1 19.5 8.4 19C8.5 18.8 8.6 18.5 8.8 18.3C9.1 17.8 9 17.8 9.4 17.9C10.1 18.2 10.6 18.3 11.3 18.4C11.7 18.4 11.7 18.4 11.8 18.5C11.8 18.5 11.8 19.2 11.8 19.2C11.8 19.2 11.7 19.5 11.7 19.8C11.7 20.1 11.7 20.5 11.7 20.6C11.7 20.7 11.7 21 11.7 21.2C11.6 21.9 11.7 21.9 11 21.8zM12.4 21.8C12.3 21.7 12.3 21.7 12.4 21.2C12.4 20.6 12.4 20.6 12.5 20.6C12.7 20.6 13.5 20.5 13.9 20.4C14.8 20.2 14.9 20.1 14.9 20C14.9 19.9 14.8 19.9 14.7 20C13.8 20.2 13.4 20.3 12.8 20.3C12.3 20.4 12.4 20.4 12.3 19.9C12.3 19.4 12.3 19.4 12.7 19.4C13.5 19.3 14.5 19.1 14.5 18.9C14.5 18.9 14.4 18.8 14.2 18.9C13.9 19 13.2 19.1 12.8 19.2C12.3 19.3 12.3 19.3 12.3 18.8C12.3 18.4 12.3 18.4 12.6 18.4C13.3 18.3 13.9 18.1 14.5 17.9C14.6 17.8 14.8 17.8 14.8 17.8C14.9 17.8 14.9 17.9 15.4 18.7C15.5 18.8 15.7 19.1 15.8 19.2C15.9 19.4 16.1 19.7 16.2 19.9C16.3 20 16.5 20.3 16.5 20.4C16.7 20.7 16.8 20.7 16 21C14.9 21.4 14 21.7 13 21.8C12.5 21.8 12.4 21.8 12.4 21.8zM5.4 19.5C5.5 19.5 5.6 19.3 5.7 19.2C6 18.8 6.6 18.1 6.7 18.1C6.8 17.9 6.8 17.9 6.5 17.7C6.4 17.6 6.2 17.4 6.1 17.2C5.9 17 5.8 16.9 5.7 17C5.6 17.1 5.5 17.2 5.3 17.3C4.9 17.7 4.9 17.7 4.5 17.1C4 16.3 4 16.3 4.2 16.1C4.3 16.1 4.6 15.9 4.9 15.8C5.2 15.6 5.6 15.4 5.9 15.3C6.1 15.1 6.5 14.9 6.7 14.8C6.9 14.7 7.4 14.5 7.6 14.3C7.9 14.2 8.2 14 8.3 14C8.4 13.9 8.5 13.8 8.6 13.8C8.7 13.7 8.8 13.7 8.9 13.6C9.1 13.5 9.1 13.5 9.3 13.8C9.4 14 9.4 14 8.8 14.5C8.5 14.8 8.5 14.7 8.8 15C9.1 15.3 9 15.3 9.4 15C9.5 14.8 9.6 14.6 9.7 14.6C10 14.2 10 14.3 9.8 14C9.4 13.5 9.1 13 9 12.5C9 12.2 9 12.2 8.6 12.2C8.4 12.2 8.2 12.3 8 12.3C7.6 12.3 7.6 12.3 7.7 12.7C7.7 13.1 7.7 13.1 8.5 12.9C8.9 12.8 8.9 12.8 9 13C9.1 13.3 9.1 13.3 8.7 13.5C8.7 13.5 8.5 13.5 8.4 13.6C8.2 13.7 8 13.8 7.6 13.9C7.5 14 7.1 14.2 6.9 14.3C6.5 14.5 6.1 14.6 5.8 14.7C5.7 14.8 5.6 14.8 5.5 14.9C5.5 14.9 5.3 15 5.2 15C4.7 15.2 4.5 15.3 4.4 15.4C4.3 15.4 4.2 15.5 4.1 15.5C4 15.5 3.9 15.6 3.8 15.6C3.8 15.6 3.7 15.6 3.7 15.6C3.6 15.5 3.5 15.3 3.4 15.1C3.4 15 3.3 14.9 3.3 14.8C3.2 14.5 3.1 14.3 3.2 14.2C3.2 14.2 3.4 14.2 3.7 14.1C4.3 13.9 4.3 13.9 4.2 13.7C4.2 13.6 4.1 13.2 4.1 12.9C4 12.7 4 12.7 3.9 12.6C3.9 12.6 3.1 12.7 2.3 12.8C2.2 12.8 2 12.8 2 12.8C1.8 12.8 1.8 12.9 1.9 13.4C1.9 13.5 1.9 13.6 1.9 13.7C2 14.1 2.1 14.6 2.3 15.1C2.8 16.6 3.5 17.9 4.7 19.1C5.2 19.7 5.3 19.7 5.4 19.5zM18.8 19.6C18.9 19.5 19.5 18.8 19.7 18.6C19.8 18.5 19.9 18.4 20 18.3C20.4 17.8 21.3 16.3 21.3 16.1C21.3 16.1 21.3 16 21.4 16C21.5 15.8 21.6 15.3 21.8 14.7C21.9 14.5 22 13.9 22 13.8C22 13.7 22 13.6 22.1 13.6C22.1 13.5 22.1 13.4 22.1 13.4C22.1 13.3 22.1 13.2 22.1 13.1C22.2 12.8 22.2 12.6 22.1 12.6C22.1 12.5 22 12.5 20.9 12.5C20.8 12.5 20.7 12.5 20.5 12.5C20.1 12.4 20.1 12.4 20 12.7C20 12.8 20 13 20 13.1C20 13.2 20 13.4 20 13.5C19.9 13.7 19.9 13.8 20.2 13.8C20.9 14 21 14 21 14C21 14.2 20.8 15 20.6 15.3C20.5 15.4 20.5 15.4 20.3 15.3C20.2 15.3 20.1 15.3 20 15.2C19.9 15.2 19.5 15.1 19.2 14.9C19.1 14.9 19 14.8 18.9 14.8C18.8 14.8 18.7 14.7 18.5 14.6C18.4 14.6 18.2 14.5 18.1 14.5C17.9 14.4 17.1 14.1 16.9 14C16.9 14 16.7 13.9 16.6 13.9C16.5 13.8 16.3 13.8 16.3 13.8C16.2 13.7 16.1 13.7 16 13.7C14.9 13.2 15 13.3 15.1 13C15.2 12.7 15.2 12.7 15.8 12.9C16.4 13 16.4 13 16.4 12.7C16.5 12.3 16.5 12.3 16 12.2C15 12.2 15 12.2 15 12.3C14.9 13 14.6 13.7 14.1 14.1C14 14.2 14 14.3 14.2 14.5C14.3 14.6 14.4 14.8 14.5 14.9C14.9 15.3 14.9 15.3 15.1 15.1C15.5 14.7 15.5 14.8 15.1 14.4C14.5 14 14.5 14 14.7 13.8C14.9 13.5 14.9 13.5 15.2 13.7C15.4 13.8 15.6 13.9 15.8 14C16.1 14.2 16.6 14.5 17.2 14.8C17.4 14.9 17.8 15.1 18 15.2C18.3 15.4 18.6 15.5 18.8 15.6C19 15.7 19 15.8 19.5 16C19.9 16.2 19.9 16.2 19.9 16.3C19.9 16.4 19.6 16.8 19.2 17.4C19.1 17.6 19.1 17.6 18.6 17.3C18.1 16.9 18.2 16.9 18 17.1C17.9 17.2 17.7 17.4 17.5 17.6C17.4 17.8 17.2 17.9 17.2 17.9C17.2 18 17.3 18.1 17.6 18.4C17.7 18.6 17.9 18.8 18 18.8C18 18.9 18.5 19.5 18.6 19.6C18.7 19.6 18.7 19.6 18.8 19.6zM10.8 19.3C10.9 19.2 10.8 19.2 10.7 19.2C10.5 19.1 10.1 19.1 9.9 19C9.6 18.9 9.5 18.9 9.5 19.1C9.6 19.1 9.8 19.2 10.2 19.3C10.3 19.3 10.4 19.3 10.5 19.3C10.7 19.4 10.8 19.4 10.8 19.3zM11.3 17.9C10.7 17.9 10.1 17.7 9.6 17.5C9.3 17.4 9.3 17.4 9.5 17.1C9.5 17 9.6 16.8 9.7 16.8C9.7 16.7 9.8 16.5 9.9 16.3C10.2 15.8 10.1 15.8 10.4 15.9C11 16.2 11.3 16.2 11.3 16.1C11.3 16.1 11.3 16.1 11.1 16C10.8 15.9 10.4 15.8 10.3 15.7C10.3 15.6 10.3 15.6 10.4 15.3C10.6 15 10.5 15 10.9 15.1C11.1 15.2 11.4 15.3 11.6 15.3C11.8 15.4 11.8 15.4 11.9 15.4C11.9 15.5 11.8 16.9 11.8 17C11.8 17.1 11.1 17 10.6 16.8C10.4 16.8 10.3 16.8 10.4 16.9C10.4 17 11 17.1 11.5 17.2C11.8 17.2 11.8 17.2 11.8 17.6C11.8 18 11.8 18 11.3 17.9zM12.3 17.9C12.2 17.9 12.2 17.8 12.2 17.5C12.2 17.1 12.2 16.2 12.1 15.8C12.1 15.3 12.1 15.4 12.4 15.3C12.6 15.3 12.9 15.2 13.2 15.1C13.4 14.9 13.4 14.9 13.5 15.1C13.6 15.3 13.6 15.3 13.8 15.9C14 16.2 14.2 16.7 14.4 17C14.6 17.3 14.6 17.3 14.3 17.5C13.6 17.8 12.4 18 12.3 17.9zM13.1 17C13.6 16.9 13.6 16.9 13.4 16.4C13.3 15.8 13.3 15.9 12.9 16C12.6 16.1 12.6 16.1 12.7 16.5C12.7 16.6 12.7 16.7 12.7 16.8C12.8 17.1 12.8 17.1 13.1 17zM12.3 14.4C13.3 14.3 14 13.6 14.3 12.6C14.6 11.9 14.4 11.1 13.8 10.4C13.4 9.9 12.4 9.5 11.8 9.5C11 9.7 10.4 10.1 10 10.6C9.4 11.5 9.4 12.4 10 13.3C10.4 14 11.5 14.5 12.3 14.4zM11.8 14.2C11.8 14.2 11.7 14.1 11.6 14.1C11.1 14 10.4 13.5 10.1 13C9.8 12.5 9.8 12.1 10 11.4C10.1 10.7 10.8 10.1 11.5 9.9C12.3 9.7 13.3 10.2 13.5 10.8C13.5 10.8 13.5 10.8 13.6 10.8C13.7 10.7 13.8 10.8 13.9 11.1C14.1 11.5 14 11.6 13.7 11.4C13.4 11.3 13.4 11.3 13.3 11.3C13.1 11.4 13.1 11.5 13.3 11.7C13.5 12 13.7 12 13.9 11.8C14 11.6 14.1 11.6 14.1 11.8C14.2 12.2 14.1 12.6 13.9 12.7C13.8 12.7 13.6 12.8 13.4 13C13.1 13.1 13.1 13.2 12.8 13.2C12.4 13.3 11.9 13.3 11.5 13.3C11.2 13.2 11.2 13.1 11.7 12.9C11.9 12.9 12.1 12.8 12.2 12.8C12.6 12.6 12.7 12.6 13.2 12.7C13.7 12.7 13.7 12.7 13.8 12.6C13.9 12.4 13.9 12.1 13.7 12.1C13.7 12.1 13.6 12.2 13.4 12.2C12.7 12.6 12.3 12.5 11.9 11.9C11.8 11.7 11.8 11.7 11.8 11.9C11.8 12.1 11.7 12.4 11.3 12.7C10.9 13.2 10.9 13.2 11.3 13.3C12 13.5 13 13.4 13.6 13C13.8 12.8 13.8 12.9 13.6 13.2C13.1 13.8 12.2 14.3 11.8 14.2zM5.8 13.6C6.6 13.4 6.6 13.4 6.5 13.1C6.5 12.9 6.4 11.9 6.4 11.5C6.5 11.3 6.5 11 6.6 10.9C6.7 10.5 6.7 10.5 6.1 10.4C5.6 10.3 5.6 10.3 5.5 10.3C5.4 10.4 5.2 11.3 5.2 11.9C5.2 12.6 5.3 13.4 5.4 13.6C5.5 13.6 5.5 13.6 5.8 13.6zM18.7 13.4C18.7 13.4 18.8 13.3 18.8 13C18.9 12.3 18.9 11.2 18.6 10.5C18.5 10.1 18.5 10.1 18 10.3C17.9 10.3 17.6 10.4 17.6 10.4C17.4 10.5 17.4 10.5 17.5 10.8C17.6 11.4 17.7 12.1 17.6 12.6C17.5 13.3 17.5 13.2 17.8 13.3C18.3 13.4 18.7 13.5 18.7 13.4zM9 11.6C9 11.6 9 11.5 9 11.5C9 11.1 9.4 10.4 9.8 9.9C10 9.7 10.1 9.7 9.6 9.2C9.5 9.1 9.3 8.9 9.2 8.8C9 8.5 9 8.5 8.7 8.7C8.4 9.1 8.4 9 8.9 9.4C9.3 9.8 9.3 9.8 9.2 10C9 10.3 9 10.3 8.6 10C8.4 9.9 8.2 9.8 8 9.8C7.9 9.7 7.8 9.6 7.7 9.6C7.6 9.5 7.3 9.4 6.5 8.9C6.4 8.9 6 8.7 5.6 8.5C5.3 8.3 4.8 8 4.6 7.9C4.4 7.8 4.1 7.7 4.1 7.6C3.9 7.6 3.9 7.5 4 7.4C4.1 7.1 4.6 6.5 4.7 6.3C4.8 6.2 4.8 6.2 5.5 6.8C5.7 6.9 5.7 6.9 6 6.5C6.2 6.3 6.4 6.1 6.5 6.1C6.7 5.8 6.7 5.9 6 5.1C5.3 4.2 5.3 4.3 5.2 4.3C5.1 4.4 4.3 5.2 4 5.6C3.5 6.3 2.7 7.6 2.6 8C2.6 8.2 2.5 8.5 2.4 8.7C2.3 8.9 2.2 9 2.2 9.3C2.1 9.6 2.1 9.7 2 9.8C2 9.9 1.9 10.1 1.9 10.1C1.9 10.2 1.9 10.3 1.9 10.4C1.8 10.8 1.8 11 1.8 11.1C1.9 11.1 1.9 11.1 2.4 11.2C2.5 11.2 2.8 11.2 2.9 11.2C3 11.2 3.3 11.2 3.6 11.3L4 11.3L4 11.2C4.1 11.2 4.1 11.2 4.1 11.1C4.1 10.8 4.2 10.6 4.2 10.3C4.3 9.9 4.4 10 3.8 9.8C3.2 9.7 3.2 9.7 3.3 9.5C3.3 9.4 3.3 9.4 3.3 9.3C3.4 9.2 3.8 8.4 3.8 8.3C3.9 8.3 4 8.3 4.7 8.6C5.1 8.8 5.9 9.2 6.3 9.3C6.5 9.4 6.8 9.5 7 9.6C7.2 9.7 7.6 9.9 7.7 9.9C7.8 10 8.1 10.1 8.2 10.1C8.3 10.2 8.5 10.3 8.6 10.4C9.2 10.6 9.2 10.6 9 10.9C9 11 8.9 11.1 8.9 11.1C8.9 11.1 8.9 11.1 8.4 11C7.8 10.8 7.8 10.8 7.7 11C7.6 11.5 7.6 11.6 8 11.6C8.1 11.6 8.3 11.6 8.5 11.6C8.9 11.7 9 11.7 9 11.6zM11.8 11.4C11.8 11 11.8 11 12.2 11.1C12.9 11.2 13.5 11.1 13.5 10.9C13.5 10.8 13.5 10.8 13.4 10.9C13.2 11 12.6 11.1 12.5 11C12.5 11 12.4 10.9 12.5 10.8C12.6 10.2 11.2 9.8 11 10.4C10.9 10.6 11 10.8 11.3 11.1C11.4 11.2 11.5 11.4 11.6 11.5C11.7 11.6 11.8 11.7 11.8 11.7C11.8 11.7 11.8 11.5 11.8 11.4zM15.4 11.6C15.5 11.6 15.8 11.6 16 11.6C16.5 11.5 16.5 11.5 16.3 11C16.2 10.8 16.3 10.8 15.7 10.9C15.1 11.1 15.1 11.1 15 10.8C14.8 10.6 14.8 10.6 15.2 10.4C15.4 10.3 15.8 10.2 16.1 10C16.4 9.9 16.7 9.7 16.9 9.6C17 9.6 17.2 9.5 17.4 9.4C17.9 9.2 18.4 8.9 18.6 8.8C18.8 8.7 19 8.6 19.1 8.6C19.2 8.5 19.5 8.4 19.7 8.3C20.1 8.1 20.1 8.1 20.4 8.7C20.8 9.5 20.8 9.5 20.5 9.6C20.3 9.6 20.1 9.7 20 9.7C19.6 9.8 19.6 9.8 19.8 10.3C19.8 10.4 19.9 10.5 19.9 10.6C20 11 20 11.1 20 11.1C20.1 11.1 20.3 11.1 21 11C21.2 11 21.5 11 21.7 11C22.2 10.9 22.2 10.9 22.1 10.4C22 10 22 9.9 21.9 9.7C21.9 9.4 21.8 9 21.7 8.7C21.6 8.6 21.6 8.5 21.5 8.4C21.4 7.8 20.6 6.4 20.1 5.8C20.1 5.8 20 5.7 20 5.6C19.8 5.3 18.8 4.4 18.7 4.3C18.6 4.2 18.5 4.2 18.4 4.4C18.3 4.4 18.2 4.6 18.1 4.7C18 4.9 17.8 5.1 17.6 5.2C17.5 5.4 17.4 5.6 17.3 5.6C17.1 5.9 17.1 5.8 17.4 6.2C17.6 6.3 17.8 6.5 17.9 6.6C18 6.8 18.1 6.9 18.1 6.8C18.2 6.8 18.7 6.4 18.8 6.3C19 6.2 19 6.2 19.4 6.8C19.9 7.6 19.9 7.5 19.3 7.9C19.1 7.9 18.9 8 18.9 8.1C18.9 8.1 18.7 8.2 18.6 8.2C18.5 8.3 18.3 8.4 18.2 8.4C18.1 8.5 17.9 8.6 17.8 8.7C17.6 8.7 17.4 8.8 17.3 8.9C17.3 8.9 17.1 9 17 9.1C16.9 9.1 16.7 9.2 16.6 9.3C16.5 9.4 15.3 10 14.9 10.2C14.8 10.2 14.7 10.2 14.7 10.1C14.7 10.1 14.6 10 14.6 10C14.4 9.8 14.4 9.8 14.9 9.4C15.4 9 15.4 9.1 15.1 8.7C14.8 8.4 14.9 8.4 14.2 9.1C13.9 9.5 13.9 9.6 13.9 9.6C13.9 9.6 14 9.7 14.1 9.9C14.6 10.3 14.9 10.9 14.9 11.5C15 11.7 15 11.7 15.4 11.6zM10.6 9.3C11.3 8.9 12.3 8.9 13.2 9.2C13.4 9.3 13.4 9.3 13.5 9.1C13.6 9 13.7 8.9 13.7 8.7C13.8 8.6 13.9 8.4 14 8.4C14 8.3 14.1 8.1 14.3 7.9C14.6 7.2 14.7 7.1 14.8 7.1C14.9 7 15.7 7.7 16.1 8.2C16.3 8.3 16.2 8.4 17 7.8C17.2 7.6 17.2 7.6 16.9 7.3C16.5 6.9 16.2 6.6 15.4 6.1C15.3 6 15.3 6 15.9 5C16 4.9 16.2 4.7 16.2 4.6C16.2 4.5 16.5 4.2 16.7 3.8C16.9 3.5 17 3.2 17 3.2C17 3 15.2 2.2 14.2 2C14.1 2 14.1 2 14.1 2C14 2 14 2 13.8 1.9C13.7 1.9 13.6 1.9 13.6 1.9C13.4 1.8 11.4 1.7 11 1.8C10.9 1.8 10.8 1.8 10.7 1.9C9.5 2 8 2.5 6.9 3.1C6.7 3.2 6.7 3.2 6.9 3.5C7 3.6 7.1 3.9 7.2 4C7.3 4.2 7.5 4.4 7.5 4.6C7.6 4.7 7.7 4.8 7.7 4.9C7.8 4.9 7.8 5 7.8 5C7.8 5 7.9 5.1 8 5.2C8 5.3 8.1 5.5 8.2 5.7C8.4 6 8.4 6 8.3 6.1C7.6 6.6 7 7.1 6.7 7.5C6.6 7.6 6.6 7.6 7.2 8.1C7.5 8.3 7.5 8.3 7.6 8.2C7.8 8 8.1 7.7 8.2 7.7C8.2 7.7 8.2 7.6 8.3 7.5C8.5 7.4 8.9 7.1 9 7.1C9 7.1 9.1 7.1 9.2 7.3C9.2 7.4 9.3 7.5 9.4 7.7C9.5 7.8 9.6 7.9 9.6 8C9.7 8.1 9.7 8.2 9.8 8.4C9.9 8.5 10 8.7 10.1 8.9C10.4 9.4 10.5 9.4 10.6 9.3zM10.5 8.9C10.5 8.9 10.4 8.8 10.4 8.7C10.3 8.5 9.8 7.5 9.6 7.1C9.3 6.6 9.3 6.6 9.5 6.5C10.2 6.2 11.6 5.9 11.7 6.1C11.7 6.1 11.7 6.4 11.7 6.8C11.7 7.2 11.8 7.5 11.8 7.5C11.8 7.5 11.8 7.8 11.8 8C11.8 8.6 11.8 8.6 11.6 8.6C11.2 8.7 10.9 8.8 10.7 8.9C10.6 9 10.5 9 10.5 8.9zM13.1 8.8C12.9 8.7 12.6 8.6 12.3 8.6C12 8.6 12.1 8.6 12.1 8.2C12.1 7.4 12.1 7 12.1 7C12.2 6.9 12.7 6.9 13.4 7.1C13.5 7.2 13.5 7.1 13.5 7.1C13.5 7 12.9 6.8 12.4 6.8C12.1 6.7 12.1 6.7 12.1 6.3C12.1 6 12.1 6 12.4 6C13.1 6.1 14 6.3 14.4 6.5C14.6 6.6 14.6 6.6 14.4 6.9C14.3 7 14.2 7.3 14.1 7.5C13.7 8.2 13.8 8.1 13.5 8C13.1 7.8 12.7 7.7 12.6 7.8C12.5 7.8 12.6 7.9 12.8 7.9C13.1 8 13.6 8.2 13.6 8.3C13.7 8.3 13.4 8.9 13.3 8.9C13.3 8.9 13.2 8.9 13.1 8.8zM10.8 8C10.8 8 11 8 11 8C11.3 7.9 11.3 7.9 11.2 7.3C11.1 6.8 11.1 6.8 10.8 6.9C10.3 7 10.3 7 10.5 7.5C10.7 8.1 10.7 8.1 10.8 8zM9.1 6.1C9 6.1 9 6.1 8.1 4.7C7.1 3.1 7.2 3.3 7.4 3.2C7.5 3.1 8.3 2.8 8.4 2.8C8.4 2.8 8.6 2.7 8.7 2.7C9.5 2.4 10.3 2.2 11.2 2.1C11.6 2.1 11.6 2 11.6 2.7C11.6 3.4 11.6 3.3 11.2 3.4C10.4 3.5 9.1 3.7 9 3.9C9 4 9.1 4 9.2 4C10.2 3.7 11.5 3.5 11.5 3.6C11.6 3.6 11.6 4.4 11.6 4.4C11.6 4.5 11.6 4.5 11.1 4.6C10.3 4.7 9.5 4.9 9.5 5C9.5 5.1 9.6 5.1 9.7 5C10 4.9 11.1 4.7 11.4 4.7C11.6 4.7 11.6 4.8 11.6 5.2C11.7 5.5 11.7 5.5 11.5 5.5C10.9 5.6 10.7 5.7 10.3 5.8C10 5.8 9.5 6 9.3 6.1C9.1 6.2 9.1 6.2 9.1 6.1zM14.5 6C13.9 5.8 13.2 5.6 12.5 5.5C12.4 5.5 12.2 5.5 12.2 5.5L12.2 5.5L12.2 4.9C12.2 4 12.2 3.6 12.3 2.4C12.3 2.1 12.3 2.1 12.9 2.2C13.9 2.3 15.2 2.6 16.2 3.1C16.5 3.2 16.5 3.2 16.5 3.3C16.4 3.6 16.1 4 16.1 4.1C16 4.1 16 4.1 15.6 4C14.6 3.6 13.4 3.4 13.3 3.5C13.3 3.5 13.3 3.6 13.3 3.6C13.3 3.6 13.5 3.7 13.6 3.7C14.3 3.8 14.9 4 15.5 4.2C15.9 4.3 15.9 4.3 15.8 4.5C15.8 4.6 15.7 4.7 15.6 4.8C15.6 5 15.4 5.2 15.3 5.4C15.2 5.6 15 5.9 15 5.9C14.9 6.1 14.9 6.1 14.5 6zM14.4 5C14.5 4.9 14.3 4.8 13.6 4.7C13.1 4.6 13.1 4.6 13.1 4.7C13.1 4.7 13.2 4.8 13.6 4.8C13.8 4.9 14 4.9 14.1 5C14.3 5 14.3 5 14.4 5z',
    shutter: 'M11 23.2C10.2 23 9.6 22.6 9.3 21.9C9.2 21.8 9.1 21.7 8.9 21.7C5.2 20.9 2 17.7 1.1 14C1 13.5 1 13.5 0.8 13.4C-0.4 12.4 -0.4 10.5 0.8 9.6C1 9.4 1 9.4 1.1 9.1C1.3 7.8 1.9 6.5 2.6 5.5C2.7 5.4 2.8 5.3 2.8 5.2C2.9 5.1 3 4.9 3.4 4.5C4.6 2.9 6.8 1.6 8.8 1.2C9.2 1.1 9.2 1.1 9.4 0.8C10.4 -0.7 12.6 -0.7 13.6 0.9C13.7 1.1 13.7 1.1 14 1.2C15.2 1.5 16.2 1.9 17.1 2.6C17.5 2.8 17.8 3 18.4 3.5C19.5 4.4 20.8 6.4 21.3 7.9C21.4 8.2 21.6 8.9 21.6 9C21.6 9 21.7 9.1 21.8 9.2C23.2 9.6 23.8 11.2 23.2 12.5C23 13.1 22.4 13.6 21.8 13.7C21.7 13.8 21.6 13.8 21.6 14C21.3 15.4 20.6 16.7 19.7 17.9C19.4 18.3 19.2 18.5 18.9 18.8C17.6 20.2 15.9 21.1 14.1 21.6C13.7 21.7 13.7 21.7 13.6 21.8C13.3 22.8 12 23.4 11 23.2zM11.8 22.6C13 22.3 13.6 21.1 13.1 20C12.4 18.5 10.1 18.7 9.7 20.3C9.3 21.6 10.5 22.9 11.8 22.6zM11.3 22.2C10.8 22.2 10.3 21.9 10.2 21.7C10.1 21.4 10.2 21.3 10.5 21.4C11 21.6 11.6 21.7 11.8 21.6C12.1 21.4 12.1 21.2 11.9 21.3C11 21.4 9.9 20.9 10 20.4C10 19.8 10.9 19.3 11.7 19.4C13.2 19.7 13.3 21.8 11.8 22.2C11.7 22.2 11.4 22.2 11.3 22.2zM9 20.7C9 20.6 9.1 20.3 9 20.3C9 20.3 8.8 20.2 8.5 20.1C7.3 19.7 6.2 19.1 5.2 18.1C4.9 17.8 4.9 17.9 5.3 17.1C5.6 16.7 6 15.9 6.2 15.6C6.4 15.1 6.8 14.4 7.2 13.7C7.5 13.3 7.6 13.1 7.6 13C7.7 12.8 7.8 12.7 7.9 12.5C8.1 12.2 8.1 12.2 8.1 12C8 11.9 8 11.2 8.1 10.9C8.2 10.4 8.3 10 8.6 9.6C8.8 9.4 8.8 9.4 8 9.4C7.6 9.4 6.8 9.4 6.3 9.4C5.1 9.5 5.2 9.4 5.1 9.7C4.5 10.5 4.6 10.5 4.7 10.8C5.1 12.4 3.9 13.9 2.4 13.9C2 13.9 2 13.9 2.3 14.7C2.7 15.7 3.2 16.7 3.9 17.6C5.1 19 6.7 20.1 8.4 20.6C8.6 20.7 8.8 20.7 8.8 20.7C8.9 20.8 8.9 20.7 9 20.7zM14.4 20.6C16.1 20 17.6 19 18.8 17.6C19.5 16.7 20.2 15.5 20.6 14.4C20.7 13.9 20.7 13.9 20.4 13.8C20.3 13.8 20.1 13.7 19.9 13.6L19.7 13.5L18.6 13.6C17.9 13.6 16.7 13.6 15.8 13.6C14.9 13.6 14.1 13.6 14.1 13.6C14 13.6 13.9 13.7 13.8 13.9C13.1 14.5 12.4 14.9 11.5 14.9C11.2 14.9 11.2 14.9 11.2 15C11.2 15 12.7 17.5 12.9 17.7L12.9 17.7L13.8 17.7C14.2 17.7 15.1 17.7 15.8 17.7C16.8 17.6 17.7 17.6 17.9 17.6C18 17.6 17.9 17.8 17.5 18.1C16.5 19 15.4 19.7 14.2 20.1C13.9 20.2 13.8 20.2 13.8 20.3C13.8 20.3 13.8 20.4 13.8 20.5C13.9 20.7 13.9 20.7 14.4 20.6zM11.7 20.6C12.1 20.6 12.1 20.6 12.1 20.4C12 20 11.1 19.9 10.8 20.3C10.6 20.5 11 20.7 11.7 20.6zM9.2 19.8C9.9 18.4 11.6 18 12.8 18.8C13 18.9 13 18.9 13 18.9C13 18.8 12.2 17.5 11.6 16.4C11.6 16.3 11.4 16.1 11.3 15.9C10.6 14.8 10.6 14.8 10.4 14.8C9.6 14.5 8.8 13.9 8.4 13.1C8.3 12.8 8.2 12.8 8.2 12.9C8.2 12.9 7.8 13.5 7.5 14C6.6 15.7 6.6 15.7 6.6 15.8C6.6 15.9 6.8 16.1 7.1 16.7C7.2 16.8 7.3 17.1 7.4 17.2C7.8 17.9 9 19.8 9 19.9C9.1 20 9.1 20 9.2 19.8zM14 19.5C14 19.4 14.4 19 14.5 18.7C14.8 18 14.8 18 13.8 18.1C13.2 18.1 13.2 18.1 13.2 18.2C13.2 18.2 13.8 19.4 13.8 19.4C13.9 19.5 13.9 19.5 14 19.5zM7.2 17.7C7.2 17.6 7.2 17.6 7.2 17.6C7.2 17.5 6.4 16.3 6.3 16.3C6.3 16.3 6.2 16.4 5.9 17C5.6 17.6 5.6 17.7 5.6 17.7C5.8 17.7 7.1 17.7 7.2 17.7zM11.9 14.2C13.5 13.9 14.5 12.2 14 10.6C13.1 8.2 9.8 8.1 8.8 10.5C8 12.5 9.8 14.7 11.9 14.2zM2.7 13.3C3.7 13.1 4.4 12 4.1 11C3.7 9.6 2 9.1 1 10.2C-0.2 11.5 0.9 13.5 2.7 13.3zM21.5 13.2C22.7 12.9 23.2 11.5 22.5 10.4C21.8 9.3 20.2 9.4 19.5 10.4C18.6 11.8 19.9 13.7 21.5 13.2zM17.4 13.1C17.4 13.1 17.6 12.9 18.2 11.9C18.6 11.2 18.6 11.2 18.7 10.9C18.8 10.4 19.1 9.9 19.4 9.6C19.6 9.5 19.7 9.4 19.8 9.1C20 8.8 20 8.8 20.1 9C20.1 9.2 20.1 9.2 20.4 9.1C20.7 9 20.7 9 20.5 8.4C19.5 5.4 17.3 3.2 14.3 2.2C13.9 2.1 13.9 2.1 13.9 2.4C13.8 2.7 13.8 2.7 14.1 2.8C15.3 3.2 16.6 4 17.4 4.7C17.6 4.9 17.6 4.9 17.3 5.4C17.1 5.7 16.9 6 16.8 6.2C16.7 6.3 16.6 6.6 16.5 6.7C16.4 6.8 16.3 7.1 16.2 7.2C16.1 7.4 16 7.7 15.9 7.8C15.7 8.2 15.4 8.7 14.9 9.6C14.5 10.4 14.5 10.2 14.6 10.7C14.7 11.2 14.8 11.7 14.7 12.1C14.6 12.5 14.6 12.6 14.5 12.8C14.3 13.1 14.3 13.1 14.4 13.2C14.5 13.2 17.3 13.2 17.4 13.1zM19.1 13.1C19.2 13 19.1 13 19 12.8C18.9 12.6 18.8 12.4 18.7 12.2C18.7 12.1 18.6 12.1 18.5 12.4C18.2 12.9 18.1 13 18.2 13.1C18.2 13.1 19.1 13.1 19.1 13.1zM2.2 12.9C1.6 12.9 0.9 12.4 0.8 11.9C0.8 11.8 0.8 11.8 1.3 11.8C1.7 11.8 1.7 11.8 1.8 11.9C1.9 12.2 2.9 12.1 2.9 11.8C2.9 11.7 2.8 11.7 2.5 11.7C2.1 11.6 2.1 11.6 2.1 11.4C2.1 11.1 2.1 11.1 2.5 11.1C2.9 11.1 2.9 11.1 2.9 11C2.9 10.6 2 10.6 1.8 10.9C1.7 11 1.7 11 1.6 11C1.6 11 1.5 11.1 1.4 11.1C1.2 11.1 1 11.1 1 11.1C0.7 11.2 0.7 11.1 0.9 10.8C1.2 10.2 1.8 9.9 2.6 10C3.6 10.2 4.1 10.9 3.6 11.3C3.6 11.4 3.6 11.4 3.6 11.5C4.2 12.1 3.2 13.1 2.2 12.9zM20.8 12.9C20.4 12.8 19.8 12.3 19.6 11.8C19.3 11 20.2 9.9 21.2 10C21.7 10.1 22.3 10.6 22.4 11C22.7 11.9 21.8 13 20.8 12.9zM21.3 12.1C21.5 12 21.6 11.8 21.6 11.4C21.6 11 21.5 10.8 21.1 10.8C20.7 10.8 20.5 11 20.5 11.5C20.5 12 20.9 12.2 21.3 12.1zM4.4 10C4.5 9.9 4.6 9.7 4.6 9.6C4.6 9.4 4.5 9.4 4.2 9.4C3.8 9.5 3.8 9.5 4 9.6C4 9.7 4.2 9.8 4.2 9.9C4.3 10.1 4.4 10.1 4.4 10zM14.4 9.6C14.5 9.5 14.6 9.3 14.7 9C14.9 8.8 15 8.5 15.1 8.4C15.1 8.3 15.3 8.1 15.3 7.9C15.4 7.8 15.6 7.5 15.7 7.2C15.8 6.9 15.9 6.8 15.9 6.7C15.9 6.5 14.8 4.6 14 3.5C13.7 3 13.7 3 13.6 3.2C12.9 4.5 11.3 4.9 10.1 4.1C9.9 4 9.9 4 9.9 4.1C9.9 4.1 10 4.4 10.2 4.6C10.3 4.7 10.4 5 10.5 5.2C10.7 5.4 10.9 5.8 11 5.9C11.1 6.1 11.2 6.4 11.3 6.5C11.5 6.8 11.6 7.1 12 7.6C12 7.7 12.1 7.9 12.2 8C12.3 8.3 12.3 8.3 12.6 8.4C13.2 8.6 13.7 9 14.1 9.5C14.3 9.8 14.3 9.8 14.3 9.8C14.3 9.8 14.4 9.7 14.4 9.6zM2.8 9C2.8 9 3.4 9 4 8.9C10 8.9 9.2 8.9 9.5 8.7C10 8.4 10.6 8.2 11.2 8.2C11.5 8.2 11.6 8.1 11.6 8.1C11.6 8.1 11.6 8 11.1 7.3C10.9 6.9 10.7 6.5 10.6 6.4C9.8 5 9.8 5 9.6 4.9L9.4 4.8L7.4 4.8C6.2 4.9 5.3 4.9 5.3 4.9C5.2 4.8 5.3 4.7 5.7 4.4C6.6 3.7 7.5 3.2 8.5 2.8C9.1 2.7 9.1 2.7 9 2.5C9 2.5 9 2.4 9 2.3C9 2.1 9 2.1 8.6 2.2C5.7 3 3.5 5.1 2.4 7.8C2.2 8.2 2 8.9 2 8.9C2 9 2.4 9 2.8 9zM16.4 6C16.4 6 16.5 5.8 16.6 5.7C16.6 5.6 16.7 5.4 16.8 5.2C17.1 4.8 17.1 4.8 16.7 4.8C16.7 4.8 16.4 4.8 16.2 4.8C15.4 4.7 15.3 4.8 15.8 5.5C16.2 6.2 16.3 6.2 16.4 6zM9.3 4.4C9.4 4.4 9.3 4.3 9.1 3.8C8.8 3.3 8.8 3.3 8.5 3.7C8.5 3.9 8.3 4 8.3 4.1C8.2 4.3 8.1 4.4 8.2 4.4C8.3 4.5 9.3 4.4 9.3 4.4zM11.8 3.9C13.2 3.6 13.7 1.9 12.8 0.9C11.6 -0.3 9.6 0.4 9.6 2.1C9.6 3.3 10.7 4.1 11.8 3.9zM11.1 3.5C10.7 3.4 10.3 3 10.2 2.7C10 2.4 10.1 2.3 10.6 2.1C11.3 1.9 11.8 1.7 11.9 1.6C12.1 1.4 11.7 1.2 11.2 1.3C11.1 1.4 11.1 1.4 10.9 1.6L10.9 1.7L10.5 1.7C10 1.7 9.9 1.6 10.3 1.2C10.9 0.4 11.9 0.4 12.6 1.1C13 1.6 12.9 1.9 11.9 2.3C11.2 2.7 11.6 2.8 12.4 2.5C12.8 2.3 12.8 2.3 12.7 2.8C12.5 3.3 11.7 3.7 11.1 3.5z',
    chain: 'M22.75 11.4L22.75 12.6A1.75 1.75 0 0 1 19.25 12.6L19.25 11.4A1.75 1.75 0 0 1 22.75 11.4zM21.75 11.4L21.75 12.6A0.75 0.75 0 0 1 20.25 12.6L20.25 11.4A0.75 0.75 0 0 1 21.75 11.4zM21.02 15.4L20.28 16.93A0.6 0.6 0 0 1 19.2 16.41L19.94 14.88A0.6 0.6 0 0 1 21.02 15.4zM19.17 20.03L18.23 20.78A1.75 1.75 0 0 1 16.05 18.04L16.99 17.29A1.75 1.75 0 0 1 19.17 20.03zM18.55 19.25L17.61 20A0.75 0.75 0 0 1 16.67 18.82L17.61 18.08A0.75 0.75 0 0 1 18.55 19.25zM14.96 21.17L13.31 21.55A0.6 0.6 0 0 1 13.04 20.38L14.7 20A0.6 0.6 0 0 1 14.96 21.17zM10.19 22.61L9.02 22.35A1.75 1.75 0 0 1 9.8 18.93L10.97 19.2A1.75 1.75 0 0 1 10.19 22.61zM10.42 21.64L9.25 21.37A0.75 0.75 0 0 1 9.58 19.91L10.75 20.18A0.75 0.75 0 0 1 10.42 21.64zM6.68 20.04L5.35 18.98A0.6 0.6 0 0 1 6.1 18.04L7.43 19.1A0.6 0.6 0 0 1 6.68 20.04zM2.57 17.2L2.05 16.12A1.75 1.75 0 0 1 5.21 14.61L5.73 15.69A1.75 1.75 0 0 1 2.57 17.2zM3.48 16.77L2.96 15.69A0.75 0.75 0 0 1 4.31 15.04L4.83 16.12A0.75 0.75 0 0 1 3.48 16.77zM2.4 12.85L2.4 11.15A0.6 0.6 0 0 1 3.6 11.15L3.6 12.85A0.6 0.6 0 0 1 2.4 12.85zM2.05 7.88L2.57 6.8A1.75 1.75 0 0 1 5.73 8.31L5.21 9.39A1.75 1.75 0 0 1 2.05 7.88zM2.96 8.31L3.48 7.23A0.75 0.75 0 0 1 4.83 7.88L4.31 8.96A0.75 0.75 0 0 1 2.96 8.31zM5.35 5.02L6.68 3.96A0.6 0.6 0 0 1 7.43 4.9L6.1 5.96A0.6 0.6 0 0 1 5.35 5.02zM9.02 1.65L10.19 1.39A1.75 1.75 0 0 1 10.97 4.8L9.8 5.07A1.75 1.75 0 0 1 9.02 1.65zM9.25 2.63L10.42 2.36A0.75 0.75 0 0 1 10.75 3.82L9.58 4.09A0.75 0.75 0 0 1 9.25 2.63zM13.31 2.45L14.96 2.83A0.6 0.6 0 0 1 14.7 4L13.04 3.62A0.6 0.6 0 0 1 13.31 2.45zM18.23 3.22L19.17 3.97A1.75 1.75 0 0 1 16.99 6.71L16.05 5.96A1.75 1.75 0 0 1 18.23 3.22zM17.61 4L18.55 4.75A0.75 0.75 0 0 1 17.61 5.92L16.67 5.18A0.75 0.75 0 0 1 17.61 4zM20.28 7.07L21.02 8.6A0.6 0.6 0 0 1 19.94 9.12L19.2 7.59A0.6 0.6 0 0 1 20.28 7.07z'
  };
  const BELL = 'M12 .6c.9 0 1.6.7 1.6 1.600v.4c3.7.8 5.9 3.7 5.9 7.7 0 4.3 1.3 6.3 3.6 8.100v1.700H.9v-1.700c2.3-1.8 3.6-3.8 3.6-8.1 0-4 2.2-6.9 5.9-7.700v-.4C10.4 1.3 11.1.6 12 .6zM8.7 21h6.600c-.3 1.5-1.6 2.4-3.3 2.400S9 22.5 8.7 21z';

  const look = (id, name, colors, font, icons, shape, corners) => ({ id, name, colors, font, icons, shape, corners });
  const colors = (accent, bg, text, panel) => ({ accent, bg, text, panel });
  // corners 12 means "leave the artwork as the site draws it"
  // icons a theme brings along. They stay out of the user's own slots, so
  // theirs win and come back untouched when the theme changes
  const PACKS = {
    yeat: {
      play: "bladePlay", pause: "nails", knob: "truck", shuffle: "crossed", lyrics: "bubble", queue: "spikes",
      volume: "ringing", muted: "silent", more: "ice", settings: "tire", switch: "fangDown",
      eras: "church", search: "lens", mix: "turban", library: "globe", history: "watch", leaderboard: "podium", newplaylist: "plusBlade",
      actPlaylist: "spikePlus", actEra: "church", actLyrics: "bubble", actLink: "links", actScrobble: "aperture", actDownload: "nailDown",
      actExternal: "bladeOut", actTracker: "lyfetech", actNext: "spikePlay", actQueue: "spikes", actRemove: "nailX",
      playAll: "bellPlay", shuffleAll: "trucks", close: "nailX", back: "fangLeft", searchField: "lens", clear: "nailX", arrow: "fangRight", dropdown: "fangDown"
    }
  };

  // the back and next pair is picked on its own, so it lives in look.skip
  const SKIPS = { tonka: ["Tonka", "tonkaBack", "tonkaNext"], blade: ["Blades", "bladeBack", "bladeNext"], plain: ["Plain"] };

  const TRACKER_LOOK = look("tracker", "Match tracker", null, "default", "default", "circle", 12);

  const THEMES = [
    TRACKER_LOOK,
    look("midnight", "Midnight", colors("#7fb2ff", "#060a14", "#eef4ff", "#0f1626"), "default", "thin", "circle", 20),
    look("vinyl", "Vinyl", colors("#e8c48a", "#120c08", "#fff4e2", "#21160f"), "serif", "disc", "circle", 50),
    look("terminal", "Terminal", colors("#3dff7a", "#000500", "#d5ffe0", "#071209"), "mono", "outline", "square", 0),
    look("bloodmoon", "Blood moon", colors("#ff4438", "#0e0303", "#ffeeec", "#1e0a09"), "narrow", "bold", "rounded", 4),
    look("ink", "Ink", colors("#f2f2f2", "#050505", "#ffffff", "#161616"), "default", "ring", "none", 0),
    look("bubblegum", "Bubblegum", colors("#ff8fc4", "#1a0a13", "#fff0f7", "#2b1421"), "rounded", "bold", "leaf", 36),
    look("reef", "Reef", colors("#3fe0c5", "#031213", "#e9fffb", "#0b2224"), "rounded", "default", "rounded", 24),
    look("sunset", "Sunset", colors("#ff9a4a", "#140906", "#fff2e8", "#27140d"), "default", "tile", "circle", 16),
    { ...look("yeat", "Yeat", colors("#d9dde2", "#090909", "#f4f5f6", "#141414"), "default", "default", "wheel", 2), pack: "yeat", skip: "tonka" }
  ];

  const toRgb = hex => [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16));
  const toHex = rgb => "#" + rgb.map(part => Math.round(part).toString(16).padStart(2, "0")).join("");
  const blend = (from, to, amount) => { const a = toRgb(from), b = toRgb(to); return toHex(a.map((part, i) => part + (b[i] - part) * amount)); };
  const alpha = (hex, amount) => `rgba(${toRgb(hex).join(",")},${amount})`;

  function brightness(hex) {
    const [r, g, b] = toRgb(hex).map(part => (part /= 255) <= 0.03928 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }

  function contrast(a, b) {
    const [dark, light] = [brightness(a), brightness(b)].sort((x, y) => x - y);
    return (light + 0.05) / (dark + 0.05);
  }

  const inkOn = hex => contrast(hex, "#0a0a0a") > contrast(hex, "#ffffff") ? "#0a0a0a" : "#ffffff";

  // the site is built dark, so colors that would make it unreadable are pulled back
  function readable(picked) {
    const safe = { ...picked };
    for (let i = 0; i < 20 && brightness(safe.bg) > 0.06; i++) safe.bg = blend(safe.bg, "#000000", 0.15);
    for (let i = 0; i < 20 && brightness(safe.panel) > 0.08; i++) safe.panel = blend(safe.panel, "#000000", 0.15);
    for (let i = 0; i < 20 && Math.min(contrast(safe.text, safe.panel), contrast(safe.text, safe.bg)) < 7; i++) safe.text = blend(safe.text, "#ffffff", 0.2);
    for (let i = 0; i < 20 && Math.min(contrast(safe.accent, safe.panel), contrast(safe.accent, safe.bg)) < 4.5; i++) safe.accent = blend(safe.accent, "#ffffff", 0.12);
    return safe;
  }

  /* ---------------- saved state ---------------- */

  const EMPTY = { v: 1, look: TRACKER_LOOK, slots: {}, bg: null, mine: [] };
  let state = clone(EMPTY);
  let saved = clone(EMPTY);

  const isColor = value => /^#[0-9a-f]{6}$/i.test(value || "");
  const isPicture = value => /^data:image\/(png|jpeg|webp|gif);base64,[a-z0-9+/=]+$/i.test(value || "");
  const within = (value, low, high, fallback) => Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : fallback;
  const has = (list, key) => Object.prototype.hasOwnProperty.call(list, key);

  function cleanBase(base) {
    if (!base) return null;
    if (base.t === "blank") return { t: "blank" };
    if (base.t === "img" && isPicture(base.v)) return { t: "img", v: base.v };
    if (base.t === "shape" && has(SHAPES, base.v)) return { t: "shape", v: base.v };
    if (base.t === "style" && has(STYLES, base.v)) return { t: "style", v: base.v };
    return null;
  }

  function cleanSlot(raw) {
    const out = {};
    const base = cleanBase(raw && raw.base);
    if (base) out.base = base;
    if (raw && isPicture(raw.ink)) out.ink = raw.ink;
    if (raw && isColor(raw.color)) out.color = raw.color;
    if (raw && isColor(raw.bg)) out.bg = raw.bg;
    if (raw && raw.fill) out.fill = true;
    const size = within(raw && raw.size, 0.5, 1.8, 1);
    if (size !== 1) out.size = size;
    return out;
  }

  function cleanLook(raw) {
    raw = raw || {};
    const set = raw.colors;
    const ok = set && ["accent", "bg", "text", "panel"].every(key => isColor(set[key]));
    return {
      id: String(raw.id || "tracker").slice(0, 60),
      name: String(raw.name || "Theme").slice(0, 60),
      colors: ok ? colors(set.accent, set.bg, set.text, set.panel) : null,
      font: has(FONTS, raw.font) ? raw.font : "default",
      icons: has(STYLES, raw.icons) ? raw.icons : "default",
      shape: has(BUTTON_SHAPES, raw.shape) ? raw.shape : "circle",
      corners: within(raw.corners, 0, 50, 12),
      ...(has(PACKS, raw.pack) && { pack: raw.pack, skip: has(SKIPS, raw.skip) ? raw.skip : "tonka" })
    };
  }

  function cleanSet(raw) {
    const slots = {};
    SLOTS.forEach(({ id }) => {
      const conf = cleanSlot(raw.slots && raw.slots[id]);
      if (Object.keys(conf).length) slots[id] = conf;
    });
    const bg = raw.bg && isPicture(raw.bg.src) ? { src: raw.bg.src, dim: within(raw.bg.dim, 0, 0.95, 0.6) } : null;
    return { look: cleanLook(raw.look), slots, bg };
  }

  function cleanState(raw) {
    if (!raw || raw.v !== 1) return clone(EMPTY);
    return { v: 1, ...cleanSet(raw), mine: (Array.isArray(raw.mine) ? raw.mine : []).map(cleanSet) };
  }

  function database(mode, work) {
    return new Promise((resolve, reject) => {
      const open = indexedDB.open("trackerCustomize", 1);
      open.onupgradeneeded = () => open.result.createObjectStore("kv");
      open.onerror = () => reject(open.error);
      open.onsuccess = () => {
        const db = open.result;
        const job = db.transaction("kv", mode);
        let request;
        job.oncomplete = () => { db.close(); resolve(request.result); };
        job.onerror = job.onabort = () => { db.close(); reject(job.error); };
        // an error thrown in here would otherwise never reach the promise
        try { request = work(job.objectStore("kv")); } catch (err) { reject(err); job.abort(); }
      };
    });
  }

  async function save() {
    const copy = clone(state);

    try {
      sync.changed = Date.now();
      await keep(copy);
      saved = copy;
      syncSoon();
    } catch (err) {
      console.warn("Customize could not save:", err);
      state = clone(saved);
      apply();
      renderCustomize();
      const problem = "Couldn't save that. This browser may be out of space or in private mode.";
      showToast(problem, { duration: 5000 });
      // the message above sits behind the pencils while they are up
      if (live.open) live.querySelector(".czBar span").textContent = problem;
    }
  }

  // the design and what is known about the account's copy are saved together, or not at all
  const keep = (copy, known = sync) => database("readwrite", store => { store.put(clone(known), "sync"); return store.put(copy, "state"); });
  // on its own, so it never puts an older design over one that is still being saved
  const keepSync = () => database("readwrite", store => store.put(clone(sync), "sync"));

  // changes the design, with a way back
  function change(message, edit) {
    const before = clone(state), turn = looksTaken;
    edit();
    const made = clone(state);
    apply();
    renderCustomize();
    save();

    if (message) showToast(message, { actionLabel: "Undo", onAction: () => {
      // a newer look from the account stays
      state = { ...(turn === looksTaken ? before : state), mine: undoneThemes(before.mine, made.mine, state.mine) };
      apply();
      renderCustomize();
      save();
    } });
  }

  // takes back only what was done to the saved themes between before and made: what the account added, changed or deleted since then stays
  function undoneThemes(before, made, now) {
    const byId = list => new Map(list.map(set => [set.look.id, set]));
    const [old, mid, last] = [byId(before), byId(made), byId(now)];
    return [
      ...before.filter(({ look: { id } }) => !mid.has(id) || last.has(id)).map(set => same(set, mid.get(set.look.id)) ? last.get(set.look.id) : set),
      ...now.filter(({ look: { id } }) => !old.has(id) && !mid.has(id))
    ];
  }

  /* ---------------- painting it on the page ---------------- */

  const sheet = document.head.appendChild(document.createElement("style"));
  const backdrop = document.createElement("div");
  backdrop.id = "czBackdrop";
  backdrop.hidden = true;
  $("ambientTint").after(backdrop);

  const COLOR_VARS = ["--surface", "--surface-2", "--hair", "--line"];
  const themeVar = name => getComputedStyle(document.body).getPropertyValue(`--${name}`).trim();

  const isPlay = slot => slot.id === "play" || slot.id === "pause";

  // ring, disc and tile shrink the icon, so a theme only uses them where there is room to read it
  const ROOMY = ["previous", "next", "shuffle", "loop", "lyrics", "queue", "volume", "muted"];
  const themeStyle = (slot, theme) => slot.div || (["ring", "disc", "tile"].includes(theme.icons) && !ROOMY.includes(slot.id)) ? "default" : theme.icons;
  const packShape = (slot, theme) => {
    if (!theme.pack) return;
    if (slot.id === "previous") return SKIPS[theme.skip][1];
    if (slot.id === "next") return SKIPS[theme.skip][2];
    // one kind of truck on screen is enough
    if (slot.id === "knob" && theme.skip === "tonka") return "gem";
    return PACKS[theme.pack][slot.id];
  };
  const slotBase = (slot, conf, theme = state.look) => conf.base ||
    (packShape(slot, theme) ? { t: "shape", v: packShape(slot, theme) } : { t: "style", v: themeStyle(slot, theme) });

  function slotColor(slot, conf) {
    if (conf.color) return conf.color;
    if (conf.bg && !conf.fill) return inkOn(conf.bg);
    return themeVar(isPlay(slot) && state.look.shape === "none" ? "text" : slot.tone) || "#ffffff";
  }

  function slotCss(slot, conf) {
    const base = slotBase(slot, conf);
    const icons = slot.sel.join(",");
    const plain = base.t === "style" && base.v === "default" && !conf.ink;
    const flat = base.t !== "img" && !conf.ink;
    const color = conf.color || (conf.bg && !conf.fill ? inkOn(conf.bg) : "");
    let css = "";

    if (color) css += `${icons}{color:${color}!important}`;
    if (conf.size) css += `${icons}{scale:${conf.size}}`;
    if (conf.bg && slot.btn) css += `${slot.btn.join(",")}{background:${conf.bg}!important}`;
    if (plain && !(slot.div && Object.keys(conf).length)) return css;

    const url = `url("${picture(slot, base, conf.ink, flat ? "" : slotColor(slot, conf))}")`;
    css += `${slot.sel.map(sel => `${sel}>*`).join(",")}{display:none!important}`;

    if (flat) {
      css += `${icons}{background:currentColor!important;-webkit-mask:${url} center/contain no-repeat;mask:${url} center/contain no-repeat}`;
    } else {
      // the small player has no round button to fill, so there a filling picture shows as an icon
      css += `${icons}{background:${url} center/contain no-repeat!important}`;
      if (conf.fill && slot.btn) {
        css += `${slot.btn.join(",")}{background:${url} center/cover no-repeat!important}`;
        css += `${slot.btn.map(btn => `${btn} svg`).join(",")}{visibility:hidden}`;
      }
      if (slot.off) css += `${slot.off.join(",")}{opacity:.5}`;
    }

    if (slot.div) css += `${icons}{width:24px!important;height:24px!important;border-radius:0!important;box-shadow:none!important;${color ? "" : "color:var(--text)"}}`;
    return css;
  }

  let trackerColors = { bg: "", text: "", accent: "" };

  function applyColors() {
    const body = document.body;
    COLOR_VARS.forEach(name => body.style.removeProperty(name));
    // at this point the page still has the tracker's own colors
    trackerColors = { bg: themeVar("bg"), text: themeVar("text"), accent: themeVar("green") };
    if (!state.look.colors) return;

    const { accent, bg, text, panel } = readable(state.look.colors);
    const vars = {
      "--bg": bg, "--bg-deep": blend(bg, "#000000", 0.5), "--sheet": panel,
      "--green": accent, "--green-bright": blend(accent, "#ffffff", 0.35), "--green-dim": alpha(accent, 0.17),
      "--text": text, "--muted": alpha(text, 0.66), "--dim": alpha(text, 0.5),
      "--accent-ink": inkOn(accent), "--tint": alpha(accent, 0.11),
      "--surface": alpha(text, 0.07), "--surface-2": alpha(text, 0.13), "--hair": alpha(text, 0.11), "--line": alpha(text, 0.11),
      "--veil": toRgb(bg).join(","), "--chrome": toRgb(blend(bg, panel, 0.6)).join(","),
      "--toast": toRgb(blend(panel, text, 0.08)).join(","), "--dialog": toRgb(blend(panel, text, 0.12)).join(",")
    };
    Object.entries(vars).forEach(([name, value]) => body.style.setProperty(name, value));
  }

  // called by index.html after a tracker sets its own colors, so the chosen theme stays on top
  function paint() {
    applyColors();

    const { font, shape, corners } = state.look;
    let css = "";
    if (font !== "default") css += `body{font-family:${FONTS[font][1]}}`;
    if (corners !== 12) css += `#coverArtBox{border-radius:${corners}%!important}`;
    if (shape === "none") css += ".tBtn.playBtn{background:none!important;box-shadow:none!important;color:var(--text)!important}";
    else if (shape !== "circle") css += `.tBtn.playBtn{border-radius:${BUTTON_SHAPES[shape][1]}}`;

    document.body.classList.toggle("czBell", shape === "bell");
    document.body.classList.toggle("czPack", !!state.look.pack);
    document.body.classList.toggle("czChrome", (shape === "bell" || shape in RINGS) && !!state.look.pack);
    document.body.classList.toggle("czRing", shape in RINGS);
    if (shape in RINGS) css += `body{--ring:url("${ringMask(shape)}")}`;

    SLOTS.forEach(slot => { css += slotCss(slot, state.slots[slot.id] || {}); });
    sheet.textContent = css;

    backdrop.hidden = !state.bg;
    backdrop.style.backgroundImage = state.bg
      ? `linear-gradient(rgba(var(--veil),${state.bg.dim}),rgba(var(--veil),${state.bg.dim})),url("${state.bg.src}")` : "";
  }

  const ringMask = shape => svgUrl(`<mask id="m"><path fill="#fff" d="M0 0h24v24H0z"/><circle cx="12" cy="12" r="6.3"/></mask><path mask="url(#m)" fill-rule="evenodd" d="${RINGS[shape]}"/>`);
  const svgUrl = inner => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">${inner}</svg>`)}`;

  // small drawings for the Yeat button picker
  function playSample(shape) {
    const icon = '<path class="czCut" d="M10.3 8.900v6.200l5-3.100z"/>';
    if (shape === "bell") return `<path d="${BELL}"/>${icon}`;
    if (shape === "circle") return `<circle cx="12" cy="12" r="11"/>${icon}`;
    return `<path fill-rule="evenodd" d="${RINGS[shape]}"/><circle class="czCut" cx="12" cy="12" r="6.3"/><circle cx="12" cy="12" r="5.4"/>${icon}`;
  }

  function packPicker(now) {
    const tile = (data, on, art, label) => `<button type="button" ${data} aria-pressed="${on}">${art}<span>${label}</span></button>`;
    const svg = inner => `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">${inner}</svg>`;
    return `
      <div class="setGroup"><div class="setLabel">Yeat play button</div><div class="czGrid czKit">
        ${["wheel", "shutter", "chain", "bell", "circle"].map(id => tile(`data-play="${id}"`, now.shape === id, svg(playSample(id)), id === "circle" ? "Plain" : BUTTON_SHAPES[id][0])).join("")}
      </div></div>
      <div class="setGroup"><div class="setLabel">Yeat skip buttons</div><div class="czGrid czKit">
        ${Object.entries(SKIPS).map(([id, [label, back, next]]) => tile(`data-skip="${id}"`, now.skip === id,
          back ? `<i>${svg(SHAPES[back][1])}${svg(SHAPES[next][1])}</i>` : `<i>${svg('<path d="M11.5 5v14L2 12zM21.5 5v14L12 12z"/>')}${svg('<path d="M2.5 5v14l9.5-7zM12.5 5v14l9.5-7z"/>')}</i>`, label)).join("")}
      </div></div>`;
  }

  function apply() {
    // put the tracker's own colors back first, in case the theme has none
    clearAccentTheme();
    const artist = getCurrentArtist();
    if (artist && artist.accent) applyAccentTheme(artist.accent);

    paint();

    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", themeVar("bg"));
  }

  /* ---------------- pictures from the device ---------------- */

  function readFile(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(file);
    });
  }

  // resolves to a shrunken data: picture, or throws an Error whose message can be shown
  async function loadPicture(file, longest, type) {
    if (file.size > 30 * 1024 * 1024) throw new Error("That picture is over 30 MB. Pick a smaller one.");

    const url = URL.createObjectURL(file);
    try {
      const img = new Image();
      img.src = url;
      try { await img.decode(); } catch (err) { throw new Error("That file couldn't be opened as a picture. Try a PNG or JPG."); }

      if (file.type === "image/gif" && file.size <= 2 * 1024 * 1024) return await readFile(file);

      const width = img.naturalWidth || longest;
      const height = img.naturalHeight || longest;
      const scale = Math.min(1, longest / Math.max(width, height));
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(width * scale));
      canvas.height = Math.max(1, Math.round(height * scale));
      canvas.getContext("2d").drawImage(img, 0, 0, canvas.width, canvas.height);
      return canvas.toDataURL(type, 0.85);
    } finally {
      URL.revokeObjectURL(url);
    }
  }

  function choosePicture(longest, type) {
    return new Promise((resolve, reject) => {
      const input = document.createElement("input");
      input.type = "file";
      input.accept = "image/*";
      input.hidden = true;
      input.oncancel = () => input.remove();
      input.onchange = () => {
        input.remove();
        if (input.files[0]) loadPicture(input.files[0], longest, type).then(resolve, reject);
      };
      // iPhones can ignore a picker that is not on the page
      (editor.open ? editor : document.body).append(input);
      input.click();
    });
  }

  /* ---------------- the Customize page ---------------- */

  const PENCIL = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 0l.5.5a2.1 2.1 0 0 1 0 3L8.5 19z"/><path d="M14.5 6l3.5 3.5"/></svg>';
  const CHEV = '<svg class="chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 5l7 7-7 7"/></svg>';

  let page = "main";

  // one of everything, for the preview on the Song titles page
  const TITLE_SAMPLE = { name: "⭐ Artist - Song [V2] [Demo]\n(feat. Feature) (with Friend) (ref. Writer) (prod. Producer)\n(Other name)" };

  function iconStyle(slot, conf, theme) {
    const base = slotBase(slot, conf, theme);
    const flat = base.t !== "img" && !conf.ink;
    const url = `url('${picture(slot, base, conf.ink, flat ? "" : slotColor(slot, conf)).replace(/'/g, "%27")}')`;
    const color = conf.color ? `color:${conf.color};` : "";
    return color + (flat
      ? `background:currentColor;-webkit-mask:${url} center/contain no-repeat;mask:${url} center/contain no-repeat`
      : `background:${url} center/contain no-repeat`);
  }

  const iconHtml = (slot, conf, theme) => `<span class="czIcon" style="${escapeHtml(iconStyle(slot, conf, theme))}"></span>`;
  const row = (attr, title, note) => `<button class="formRow rowButton" type="button" ${attr}><span class="rowText"><span>${title}</span><small>${note}</small></span>${CHEV}</button>`;
  const choices = (list, current) => Object.entries(list).map(([key, value]) =>
    `<option value="${key}"${key === current ? " selected" : ""}>${Array.isArray(value) ? value[0] : value}</option>`).join("");

  function pageColors() {
    if (state.look.colors) return state.look.colors;
    const probe = document.body.appendChild(document.createElement("i"));
    const read = name => {
      probe.style.color = `var(--${name})`;
      return toHex((getComputedStyle(probe).color.match(/[\d.]+/g) || [0, 0, 0]).slice(0, 3).map(Number));
    };
    const out = colors(read("green"), read("bg"), read("text"), read("sheet"));
    probe.remove();
    return out;
  }

  function themeTile(theme, attr) {
    const shown = theme.colors ? readable(theme.colors) : trackerColors;
    const style = `background:${shown.bg};color:${shown.text};--dot:${shown.accent};`;
    const on = state.look.id === theme.id;
    return `<button class="czTheme" type="button" ${attr} aria-pressed="${on}" style="${style}${escapeHtml(theme.font !== "default" ? `font-family:${FONTS[theme.font][1]}` : "")}">
      <span class="czThemeIcons">${["previous", "play", "next"].map(id => iconHtml(slotById[id], {}, theme)).join("")}</span>
      <span class="czThemeName">${escapeHtml(theme.name)}</span></button>`;
  }

  function renderCustomize() {
    const body = $("czBody");
    if (!body) return;

    $("czTitle").textContent = { main: "Customize", titles: "Song titles" }[page] || "All buttons";
    $("czBackLabel").textContent = page === "main" ? "Settings" : "Customize";

    if (page === "titles") {
      const toggle = (attr, label, note, on) => `<div class="formRow">
        <span class="rowText"><span>${label}</span><small>${note}</small></span>
        <button class="autoScrobbleToggle${on ? " on" : ""}" type="button" role="switch" aria-checked="${on}" aria-label="${label}" ${attr}>
          <span class="toggleTrack"><span class="toggleKnob"></span></span>
        </button></div>`;
      const parts = TITLE_PARTS.map(part => toggle(`data-title="${part.id}"`, part.label, part.note, titleParts[part.id]));
      const lists = parts.pop();

      body.innerHTML = `
        <div class="setGroup"><div class="setLabel">Preview</div><div class="setCard"><div class="czTitlePreview">${escapeHtml(songHeading(TITLE_SAMPLE))}</div></div></div>
        <div class="setGroup"><div class="setLabel">Show in the title</div><div class="setCard">
          ${parts.join("")}${toggle("data-emoji", "Emoji", "Stars and other markers", !hideEmoji)}
        </div></div>
        <div class="setGroup"><div class="setCard">${lists}</div>
        <p class="setFoot">Song info always shows the full title and credits.</p></div>`;
      return;
    }

    if (page === "all") {
      body.innerHTML = Object.entries(GROUPS).map(([group, name]) => `
        <div class="setGroup"><div class="setLabel">${name}</div><div class="czGrid">${SLOTS.filter(slot => slot.group === group).map(slot =>
          `<button class="czCell" type="button" data-slot="${slot.id}">${iconHtml(slot, state.slots[slot.id] || {})}<span>${slot.label}</span></button>`).join("")}
        </div></div>`).join("");
      return;
    }

    const now = state.look;
    const picked = pageColors();
    const own = state.mine.find(set => set.look.id === now.id);
    const swatch = (key, label) => `<label class="formRow"><span>${label}</span><input class="czColor" type="color" data-color="${key}" value="${picked[key]}"></label>`;
    const select = (key, label, list) => `<div class="formRow"><span>${label}</span><div class="selectWrap"><select data-look="${key}" aria-label="${label}">${choices(list, now[key])}</select>
      <svg class="selectArrow" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5L6 8.5L10 4.5"/></svg></div></div>`;

    body.innerHTML = `
      <div class="setGroup"><div class="setLabel">Buttons</div><div class="setCard">
        ${row('data-area="player"', "Player", "Tap the pencil above any button to change it")}
        ${row('data-area="menu"', "Menu", "Eras, Search, Mix and the rest")}
        ${row('data-area="options"', "Song options", "The list behind the three dots")}
        ${row("data-all", "All buttons", "Every icon on the site in one list")}
      </div></div>

      <div class="setGroup"><div class="setLabel">Text</div><div class="setCard">
        ${row("data-titles", "Song titles", "Features, producers, version numbers and other names")}
      </div></div>

      <div class="setGroup"><div class="setLabel">Themes</div>
        <div class="czThemes">
          ${THEMES.map(theme => themeTile(theme, `data-theme="${theme.id}"`)).join("")}
          ${state.mine.map(set => themeTile(set.look, `data-mine="${escapeHtml(set.look.id)}"`)).join("")}
        </div></div>
      ${now.pack ? packPicker(now) : ""}

      <div class="setGroup"><div class="setLabel">Edit this theme</div><div class="setCard">
        ${swatch("accent", "Accent")}${swatch("bg", "Background color")}${swatch("panel", "Panels")}${swatch("text", "Text")}
        ${select("font", "Font", FONTS)}${select("icons", "Icon style", STYLES)}${select("shape", "Play button", BUTTON_SHAPES)}
        <label class="formRow"><span>Artwork corners</span><input class="czRange" type="range" min="0" max="50" value="${now.corners}" data-corners></label>
      </div>
      <p class="setFoot" id="czNote"></p>
      <div class="czButtons">
        ${own ? '<button type="button" data-update>Save changes</button>' : ""}
        <button type="button" data-save>Save as a new theme</button>
        ${own ? '<button type="button" data-delete>Delete theme</button>' : ""}
      </div></div>

      <div class="setGroup"><div class="setLabel">Background picture</div>
        ${state.bg ? `<div class="setCard"><label class="formRow"><span>Darken</span><input class="czRange" type="range" min="0" max="95" value="${Math.round(state.bg.dim * 100)}" data-dim></label></div>` : ""}
        <div class="czButtons"><button type="button" data-bg>${state.bg ? "Change picture" : "Choose a picture"}</button>
        ${state.bg ? '<button type="button" data-nobg>Remove</button>' : ""}</div></div>

      <div class="czButtons"><button type="button" data-reset>Reset to the normal look</button></div>
      <p class="setFoot">${syncProblem || (window.trackerAccount?.id
        ? "Your design follows your account to every device you log in on. Pictures you upload or draw are stored encrypted with it."
        : "Your design is saved in this browser only. Nothing you upload or draw leaves your device. Log in to use it on your other devices.")}</p>`;
  }

  function openCustomize(which = "main") {
    page = which;
    openModal("customizeSheet");
    renderCustomize();
    const scroller = isDesktop ? $("dtMain") : $("customizeSheet").querySelector(".modalBox");
    scroller.scrollTop = 0;
  }

  $("czBack").onclick = () => page === "main" ? openSettingsSheet() : openCustomize();

  $("czBody").addEventListener("click", async event => {
    const hit = event.target.closest("button");
    if (!hit) return;
    const data = hit.dataset;

    if (data.slot) openEditor(data.slot);
    // after this click is over, or the page's click-away handler closes the song menu again
    else if (data.area) setTimeout(startLive, 0, data.area);
    else if ("all" in data) openCustomize("all");
    else if ("titles" in data) openCustomize("titles");
    else if (data.title || "emoji" in data) {
      if (data.title) setTitlePart(data.title, !titleParts[data.title]);
      else toggleHideEmoji();
      renderCustomize();
      $("czBody").querySelector(data.title ? `[data-title="${data.title}"]` : "[data-emoji]").focus({ preventScroll: true });
    }
    else if (data.theme) {
      const theme = THEMES.find(item => item.id === data.theme);
      change(`${theme.name} is on`, () => { state.look = clone(theme); });
    } else if (data.play) {
      change("Play button changed", () => { state.look.shape = data.play; });
    } else if (data.skip) {
      change("Skip buttons changed", () => { state.look.skip = data.skip; });
    } else if (data.mine) {
      const set = state.mine.find(item => item.look.id === data.mine);
      change(`${set.look.name} is on`, () => { Object.assign(state, clone(set)); });
    } else if ("save" in data) {
      openPromptDialog({
        title: "Save theme", text: "Keeps these colors, your icons and your background picture.", value: "", placeholder: "Theme name",
        onConfirm: name => change("Theme saved", () => {
          state.look = { ...state.look, id: `mine-${Date.now()}`, name: name.slice(0, 60) };
          state.mine.push(clone({ look: state.look, slots: state.slots, bg: state.bg }));
        })
      });
    } else if ("update" in data) {
      change("Theme updated", () => {
        const at = state.mine.findIndex(item => item.look.id === state.look.id);
        state.mine[at] = clone({ look: state.look, slots: state.slots, bg: state.bg });
      });
    } else if ("delete" in data) {
      change("Theme deleted", () => {
        state.mine = state.mine.filter(item => item.look.id !== state.look.id);
        state.look = { ...state.look, id: "custom", name: "Custom" };
      });
    } else if ("reset" in data) {
      change("Back to the normal look. Your saved themes are still here.", () => { state = { ...clone(EMPTY), mine: state.mine }; });
    } else if ("nobg" in data) {
      change("Background removed", () => { state.bg = null; });
    } else if ("bg" in data) {
      try {
        const src = await choosePicture(1600, "image/jpeg");
        change("Background set", () => { state.bg = { src, dim: state.bg ? state.bg.dim : 0.6 }; });
      } catch (err) { showToast(err.message, { duration: 4500 }); }
    }
  });

  // dragging a slider or color shows the result right away; letting go saves it
  $("czBody").addEventListener("input", event => {
    const el = event.target;
    if (el.dataset.color) {
      state.look.colors = { ...pageColors(), [el.dataset.color]: el.value };
      const adjusted = JSON.stringify(readable(state.look.colors)) !== JSON.stringify(state.look.colors);
      $("czNote").textContent = adjusted ? "Adjusted a little so everything stays readable." : "";
    } else if (el.dataset.look) state.look[el.dataset.look] = el.value;
    else if ("corners" in el.dataset) state.look.corners = Number(el.value);
    else if ("dim" in el.dataset) state.bg.dim = Number(el.value) / 100;
    else return;
    apply();
  });
  $("czBody").addEventListener("change", save);

  /* ---------------- pencils over the real page ---------------- */

  const live = document.body.appendChild(document.createElement("dialog"));
  live.id = "czLive";
  live.setAttribute("aria-label", "Pick a button to change");
  let liveArea = null;
  let liveTimer = 0;
  let liveDrawn = "";

  function visibleIcon(slot) {
    return slot.sel.flatMap(sel => [...document.querySelectorAll(sel)]).find(el => {
      const box = el.getBoundingClientRect();
      return el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && box.width > 0 && box.bottom > 0 && box.top < innerHeight && box.right > 0 && box.left < innerWidth;
    });
  }

  function drawLive() {
    const spots = SLOTS.filter(slot => slot.group === liveArea).map(slot => {
      const icon = visibleIcon(slot);
      if (!icon) return null;
      const box = (icon.closest("button") || icon).getBoundingClientRect();
      const mark = icon.getBoundingClientRect();
      const least = isDesktop ? 32 : 44;
      const width = Math.max(box.width, least);
      const height = Math.max(box.height, least);
      return { slot, left: box.left + (box.width - width) / 2, top: box.top + (box.height - height) / 2, width, height, at: mark.left + mark.width / 2 };
    }).filter(Boolean);

    const drawn = JSON.stringify([innerWidth, innerHeight, spots.map(spot => [spot.slot.id, ...[spot.left, spot.top, spot.width, spot.height].map(Math.round)])]);
    if (drawn === liveDrawn) return;
    liveDrawn = drawn;

    // at the bottom of a phone the bar would cover the menu it is meant to be editing
    live.className = liveArea !== "player" || isDesktop ? "top" : "";
    live.innerHTML = `<div class="czBar"><span>Tap a pencil to change that button</span><button type="button" data-done>Done</button></div>` +
      spots.map(({ slot, left, top, width, height, at }) => {
        const above = liveArea === "player";
        const lift = above ? Math.min(18, Math.max(0, top)) : 0;
        return `<button class="czSpot${above ? " above" : ""}" type="button" data-slot="${slot.id}" aria-label="Change ${slot.label}"
          style="left:${left}px;top:${top - lift}px;width:${width}px;height:${height + lift}px;--at:${at - left}px">${PENCIL}</button>`;
      }).join("");
  }

  function startLive(area) {
    if (area === "options" && !currentSong) {
      showToast("Play a song first, or use All buttons");
      return;
    }

    closeAllPanels();
    if (area === "options") isDesktop ? openTrackMenu() : openNowPlayingActions();

    liveArea = area;
    liveDrawn = "";
    live.showModal();
    drawLive();
    // songs, layouts and sliding sheets move the buttons, so the pencils keep up
    liveTimer = setInterval(drawLive, 250);
  }

  function endLive() {
    clearInterval(liveTimer);
    live.close();
    closeTrackMenu();
    closeModal("songActionSheet");
    openCustomize();
  }

  live.addEventListener("cancel", event => { event.preventDefault(); endLive(); });
  live.addEventListener("click", event => {
    const hit = event.target.closest("button");
    if (!hit) return;
    if ("done" in hit.dataset) endLive();
    else openEditor(hit.dataset.slot);
  });

  /* ---------------- the button editor ---------------- */

  const INK_SIZE = 384;
  const INKS = ["#ffffff", "#111111", "#ff4438", "#ff9a4a", "#ffd84a", "#4ce364", "#5cc8ff"];

  const editor = document.body.appendChild(document.createElement("dialog"));
  editor.id = "czEditor";
  editor.setAttribute("aria-labelledby", "czEditTitle");
  editor.innerHTML = `
    <div class="czHead"><h2 id="czEditTitle"></h2><button type="button" data-close aria-label="Close without saving"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg></button></div>
    <div class="czSeg" id="czPair"></div>
    <div id="czStage"><div id="czBase"></div><canvas id="czInk" width="${INK_SIZE}" height="${INK_SIZE}" aria-label="Drawing area"></canvas></div>
    <div class="czSeg" id="czTabs">
      <button type="button" data-tab="icons">Icons</button><button type="button" data-tab="upload">Upload</button>
      <button type="button" data-tab="draw">Draw</button><button type="button" data-tab="look">Style</button>
    </div>
    <div id="czPanel"></div>
    <p id="czError" role="alert"></p>
    <div class="czFoot"><button type="button" data-default>Reset button</button><button type="button" class="main" data-apply>Save</button></div>`;

  const ink = $("czInk");
  const pen = ink.getContext("2d", { willReadFrequently: true });
  let editing = null;      // the slot on screen
  let drafts = {};         // unsaved changes, by slot
  let tab = "icons";
  let undo = [];
  let inkChanged = false;
  let inkToken = 0;
  let closeAsked = false;
  let tool = { mode: "pencil", color: "#ff4438", size: 22 };

  const draft = () => drafts[editing.id];

  function keepInk() {
    if (!inkChanged) return;
    const pixels = pen.getImageData(0, 0, INK_SIZE, INK_SIZE).data;
    let used = false;
    for (let i = 3; i < pixels.length && !used; i += 4) used = pixels[i] > 0;
    if (used) draft().ink = ink.toDataURL("image/png");
    else delete draft().ink;
    inkChanged = false;
  }

  function showInk() {
    const token = ++inkToken;
    pen.clearRect(0, 0, INK_SIZE, INK_SIZE);
    undo = [];
    inkChanged = false;
    if (!draft().ink) return;

    const img = new Image();
    img.onload = () => { if (token === inkToken) pen.drawImage(img, 0, 0, INK_SIZE, INK_SIZE); };
    img.src = draft().ink;
  }

  function drawStage() {
    const conf = draft();
    const solid = isPlay(editing) && state.look.shape !== "none";
    $("czStage").style.background = conf.bg || themeVar(solid ? "text" : "bg");
    $("czBase").style.backgroundImage = `url("${picture(editing, slotBase(editing, conf), "", slotColor(editing, conf))}")`;
  }

  function drawPanel() {
    const conf = draft();
    const base = slotBase(editing, conf);
    const option = (value, label) => `<button type="button" class="czPick" data-base="${value.t}:${value.v}" aria-pressed="${base.t === value.t && base.v === value.v}" title="${label}" aria-label="${label}">${iconHtml(editing, { base: value })}</button>`;
    const fill = editing.btn
      ? `<label class="czLine"><span>Fill the whole button</span><input type="checkbox" data-fill${conf.fill ? " checked" : ""}></label>` : "";

    const panels = {
      icons: () => `<div class="czPicks">${Object.entries(STYLES).map(([v, label]) => option({ t: "style", v }, label)).join("")}${Object.entries(SHAPES).map(([v, item]) => option({ t: "shape", v }, item[0])).join("")}</div>`,
      upload: () => `<div class="czButtons"><button type="button" data-upload>${base.t === "img" ? "Choose another picture" : "Choose a picture"}</button></div>${base.t === "img" ? fill : ""}
        <p class="czHint">PNGs with a see-through background look best. You can draw on top of it after.</p>`,
      draw: () => `<div class="czTools"><div class="czSeg"><button type="button" data-mode="pencil" aria-pressed="${tool.mode === "pencil"}">Pencil</button><button type="button" data-mode="eraser" aria-pressed="${tool.mode === "eraser"}">Eraser</button></div>
          <button type="button" data-undo>Undo</button><button type="button" data-clear>Clear</button></div>
        <div class="czInks">${INKS.map(color => `<button type="button" data-ink="${color}" style="--ink:${color}" aria-pressed="${tool.color === color}" aria-label="Pencil color ${color}"></button>`).join("")}<input class="czColor" type="color" data-inkcolor value="${tool.color}" aria-label="Any pencil color"></div>
        <label class="czLine"><span>Pencil size</span><input class="czRange" type="range" min="4" max="80" value="${tool.size}" data-pensize></label>
        ${fill}
        <div class="czButtons"><button type="button" data-blank>${base.t === "blank" ? "Bring the icon back" : "Hide the icon and draw from scratch"}</button></div>`,
      look: () => `<label class="czLine"><span>Icon color</span><input class="czColor" type="color" data-color value="${conf.color || "#ffffff"}"></label>
        ${editing.btn ? `<label class="czLine"><span>Button color</span><input class="czColor" type="color" data-btncolor value="${conf.bg || "#222222"}"></label>` : ""}
        <label class="czLine"><span>Size</span><input class="czRange" type="range" min="50" max="180" value="${Math.round((conf.size || 1) * 100)}" data-size></label>
        <div class="czButtons"><button type="button" data-themecolors>Use the theme's color and size</button></div>`
    };

    $("czPanel").innerHTML = panels[tab]();
    $("czTabs").querySelectorAll("button").forEach(btn => btn.setAttribute("aria-pressed", btn.dataset.tab === tab));
    editor.classList.toggle("drawing", tab === "draw");
    drawStage();
  }

  function showSlot(id) {
    editing = slotById[id];
    if (!drafts[id]) drafts[id] = clone(state.slots[id] || {});

    $("czEditTitle").textContent = editing.label;
    $("czError").textContent = "";
    $("czPair").hidden = !editing.pair;
    if (editing.pair) {
      $("czPair").innerHTML = SLOTS.filter(slot => slot.id === id || slot.id === editing.pair)
        .map(slot => `<button type="button" data-pair="${slot.id}" aria-pressed="${slot.id === id}">${slot.label}</button>`).join("");
    }
    showInk();
    drawPanel();
  }

  function openEditor(id) {
    drafts = {};
    closeAsked = false;
    tab = "icons";
    editor.showModal();
    showSlot(id);
  }

  function storeDrafts(edits) {
    Object.entries(edits).forEach(([id, conf]) => {
      const clean = cleanSlot(conf);
      if (Object.keys(clean).length) state.slots[id] = clean;
      else delete state.slots[id];
    });
  }

  function closeEditor(keep) {
    keepInk();
    const edits = drafts;
    const dirty = Object.entries(edits).some(([id, conf]) => JSON.stringify(cleanSlot(conf)) !== JSON.stringify(cleanSlot(state.slots[id])));
    if (!keep && dirty && !closeAsked) {
      closeAsked = true;
      $("czError").textContent = "Not saved yet. Tap Save to keep it, or close again to throw it away.";
      return;
    }
    editor.close();
    if (keep) change("", () => storeDrafts(edits));
  }

  function snapshot() {
    undo.push(pen.getImageData(0, 0, INK_SIZE, INK_SIZE));
    if (undo.length > 20) undo.shift();
    inkChanged = true;
  }

  function penTo(event, start) {
    const box = ink.getBoundingClientRect();
    const x = (event.clientX - box.left) / box.width * INK_SIZE;
    const y = (event.clientY - box.top) / box.height * INK_SIZE;

    if (start) {
      pen.globalCompositeOperation = tool.mode === "eraser" ? "destination-out" : "source-over";
      pen.strokeStyle = tool.color;
      pen.lineWidth = tool.size;
      pen.lineCap = pen.lineJoin = "round";
      pen.lastX = x;
      pen.lastY = y;
    }
    pen.beginPath();
    pen.moveTo(pen.lastX, pen.lastY);
    pen.lineTo(x, y);
    pen.stroke();
    pen.lastX = x;
    pen.lastY = y;
  }

  let penId = null;
  ink.addEventListener("pointerdown", event => {
    if (tab !== "draw" || penId !== null || event.button > 0) return;
    event.preventDefault();
    penId = event.pointerId;
    try { ink.setPointerCapture(penId); } catch (err) {}
    closeAsked = false;
    $("czError").textContent = "";
    snapshot();
    penTo(event, true);
  });
  ink.addEventListener("pointermove", event => {
    if (event.pointerId === penId) penTo(event, false);
  });
  ["pointerup", "pointercancel"].forEach(type => ink.addEventListener(type, event => {
    if (event.pointerId !== penId) return;
    penId = null;
    pen.globalCompositeOperation = "source-over";
  }));

  function undoInk() {
    if (!undo.length) return;
    pen.putImageData(undo.pop(), 0, 0);
    inkChanged = true;
  }

  editor.addEventListener("cancel", event => { event.preventDefault(); closeEditor(false); });
  editor.addEventListener("click", async event => {
    const hit = event.target.closest("button");
    if (!hit) return;
    const data = hit.dataset;
    $("czError").textContent = "";

    if ("close" in data) return closeEditor(false);
    closeAsked = false;
    if ("apply" in data) return closeEditor(true);
    if (data.pair) { keepInk(); return showSlot(data.pair); }
    if ("undo" in data) return undoInk();
    if ("clear" in data) { snapshot(); pen.clearRect(0, 0, INK_SIZE, INK_SIZE); return; }

    if ("default" in data) { drafts[editing.id] = {}; showInk(); }
    else if (data.tab) tab = data.tab;
    else if (data.mode) tool.mode = data.mode;
    else if (data.ink) { tool.color = data.ink; tool.mode = "pencil"; }
    else if (data.base) {
      const [t, v] = data.base.split(":");
      draft().base = { t, v };
      // choosing what the theme already uses means "follow the theme" again
      const usual = slotBase(editing, {});
      if (t === usual.t && v === usual.v) delete draft().base;
    } else if ("blank" in data) {
      if (slotBase(editing, draft()).t === "blank") delete draft().base;
      else draft().base = { t: "blank" };
    } else if ("themecolors" in data) { delete draft().color; delete draft().bg; delete draft().size; }
    else if ("upload" in data) {
      const target = draft();
      try {
        target.base = { t: "img", v: await choosePicture(256, "image/png") };
      } catch (err) { $("czError").textContent = err.message; }
    }
    drawPanel();
  });

  editor.addEventListener("input", event => {
    const el = event.target;
    const data = el.dataset;
    closeAsked = false;
    if ("pensize" in data) tool.size = Number(el.value);
    else if ("inkcolor" in data) { tool.color = el.value; tool.mode = "pencil"; }
    else if ("fill" in data) { if (el.checked) draft().fill = true; else delete draft().fill; }
    else if ("color" in data) draft().color = el.value;
    else if ("btncolor" in data) draft().bg = el.value;
    else if ("size" in data) draft().size = Number(el.value) / 100;
    drawStage();
  });

  // the page's own shortcuts and click-away handlers must not fire from in here
  [live, editor].forEach(box => {
    ["click", "keydown"].forEach(type => box.addEventListener(type, event => event.stopPropagation()));
  });
  editor.addEventListener("keydown", event => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z" && tab === "draw") { event.preventDefault(); undoInk(); }
  });

  /* ---------------- follow the account ----------------
     The newest change wins. A design that loses is added to the saved themes, so
     nothing somebody made is gone. On a device's first login the account's wins,
     unless that is still the normal look and this device has a design. */

  const MAX_BYTES = 6 * 1024 * 1024;   // the server's limit too
  // user: whose account this device last matched. rev: the account's copy it has.
  // changed: when this device changed something the account doesn't have yet. mine: the saved themes both had
  let sync = { user: "", rev: 0, changed: 0, mine: [] };
  let syncProblem = "";
  let looksTaken = 0;   // how often another look came from the account
  let syncTimer = null;
  let syncing = false;

  const partsOf = ({ look, slots, bg }) => ({ look, slots, bg });
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  // the id and name of a theme don't change how it looks
  const looks = set => { const { id, name, ...rest } = set.look; return JSON.stringify([rest, set.slots, set.bg]); };
  const lyricsNow = () => { const { cover, size, shimmer, sparks } = lyricsLook; return { cover, size, shimmer, sparks }; };

  function together(win, lose, shared) {
    const ids = list => new Set(list.map(set => set.look.id));
    const [a, b, before] = [ids(win.mine), ids(lose.mine), new Set(shared)];
    // a theme both had and one side lacks now was deleted there
    const mine = [...win.mine, ...lose.mine.filter(set => !a.has(set.look.id))]
      .filter(({ look: { id } }) => !before.has(id) || (a.has(id) && b.has(id)));
    if (![win, EMPTY, ...THEMES.map(theme => ({ look: theme, slots: {}, bg: null })), ...mine].some(set => looks(set) === looks(lose))) {
      mine.push(clone({ ...partsOf(lose), look: { ...lose.look, id: `mine-${Date.now()}`, name: "Before syncing" } }));
    }
    return { ...clone(win), mine: clone(mine) };
  }

  // false when something was changed here meanwhile: that is saved with the old sync, and goes first next time
  async function takeOver(known, design, lyrics) {
    const before = clone(state), { changed } = sync;
    if (lyrics) {
      Object.keys(lyricsNow()).forEach(name => { if (typeof lyrics[name] === typeof lyricsLook[name]) lyricsLook[name] = lyrics[name]; });
      if (!["small", "medium", "large"].includes(lyricsLook.size)) lyricsLook.size = "medium";
      localStorage.setItem(LYRICS_LOOK_KEY, JSON.stringify(lyricsLook));
      applyLyricsLook();
    }
    // saved first: if that fails, this device goes on with what it had
    await keep(clone(design), known);
    if (!same(state, before) || sync.changed !== changed) return false;
    sync = known;
    if (!same(partsOf(state), partsOf(design))) looksTaken++;
    state = design;
    saved = clone(state);
    apply();
    renderCustomize();
    return true;
  }

  function syncSoon(wait = 1500) {
    clearTimeout(syncTimer);
    syncTimer = setTimeout(syncDesign, wait);
  }

  // never swap the design under somebody's pencil, or while a slider or color is still moving
  const busy = () => live.open || editor.open || !same(state, saved);

  async function syncDesign() {
    const user = window.trackerAccount?.id ? `${window.trackerAccount.id} ${window.trackerAccount.username}` : "";
    if (!user) return;
    if (syncing || busy()) return syncSoon(4000);

    syncing = true;
    try {
      const known = sync.user === user;
      const res = await window.trackerApi(`/api/me/design${known && sync.rev ? `?rev=${sync.rev}` : ""}`);
      if (!res.ok) return;
      if (busy()) return syncSoon(4000);

      const { rev, age, design } = res.data;
      let send = known ? Boolean(sync.changed) : !rev && (!same(state, EMPTY) || localStorage.getItem(LYRICS_LOOK_KEY) !== null);

      if (design) {
        const theirs = cleanState(design);
        const first = !known && looks(theirs) === looks(EMPTY) && looks(state) !== looks(EMPTY);
        const newer = first || (known && sync.changed && Date.now() - sync.changed < age);
        const mixed = !known || sync.changed ? together(newer ? state : theirs, newer ? theirs : state, known ? sync.mine : []) : theirs;
        send = Boolean(newer) || !same(mixed, theirs);
        const changed = newer ? sync.changed || Date.now() : Date.now() - age;
        const lyrics = newer && !(first && localStorage.getItem(LYRICS_LOOK_KEY) === null) ? null : design.lyrics;
        if (!await takeOver({ user, rev, changed: send ? changed : 0, mine: theirs.mine.map(set => set.look.id) }, mixed, lyrics)) return syncSoon();
      } else {
        const news = !known || sync.rev !== rev;
        sync = { ...sync, user, rev, ...(!known && { changed: send ? Date.now() : 0, mine: [] }) };
        if (news) await keepSync();
      }
      if (send) await sendDesign();
    } catch (err) {
      console.warn("Customize could not sync:", err);
    } finally {
      syncing = false;
    }
  }

  async function sendDesign() {
    const { changed, rev } = sync;
    const design = { ...clone(state), lyrics: lyricsNow() };
    const size = new Blob([JSON.stringify(design)]).size;
    const res = size > MAX_BYTES ? { status: 413 }
      : await window.trackerApi("/api/me/design", { method: "PUT", body: { design, rev, age: Date.now() - changed } });

    const before = syncProblem;
    syncProblem = res.status === 413
      ? `Your design is ${(size / 1048576).toFixed(1)} MB, and an account holds ${MAX_BYTES / 1048576} MB. It stays on this device only until you remove a picture or a saved theme.` : "";
    if (syncProblem !== before) renderCustomize();
    if (res.status === 409) return syncSoon(500);
    if (!res.ok) return;

    // a change made while this was on its way still has to go
    sync = { ...sync, rev: res.data.rev, changed: sync.changed === changed ? 0 : sync.changed, mine: design.mine.map(set => set.look.id) };
    await keepSync();
    if (sync.changed) syncSoon();
  }

  window.lyricsLookChanged = () => { sync.changed = Date.now(); keepSync().catch(() => {}); syncSoon(); };

  /* ---------------- start ---------------- */

  window.paintCustomLook = paint;
  window.renderCustomize = renderCustomize;
  window.openCustomize = openCustomize;

  Promise.all(["state", "sync"].map(name => database("readonly", store => store.get(name)))).then(([raw, known]) => {
    if (known) sync = known;
    if (!raw) paint();
    else {
      state = cleanState(raw);
      saved = clone(state);
      apply();
      renderCustomize();
    }
    // only now: a sync before the saved design is loaded would take this device for an empty one
    window.addEventListener("tracker-account", () => { renderCustomize(); syncSoon(0); });
    document.addEventListener("visibilitychange", () => { if (!document.hidden || sync.changed) syncSoon(0); });
    syncSoon(0);
  }).catch(err => console.warn("Customize could not load:", err));
})();
