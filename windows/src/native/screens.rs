//! The pages of the app, the sidebar and the player bar. Sizes are the site's.

use super::{customize::{Editor, Part}, app::{App, Playlist, count, grouped, length_of}, look::{Look, PINK, tag}, os, parts::{WHITE, white}, sheets::{Ask, Sheet}, ui::{Rect, Ui, id, rect}};
use crate::{paint::{Ink, ty}, rules::{lyrics::{beyond, letters, line_at, rests}, queue::Origin, song::*, text::{clock, field}, titles::*}};
use std::{collections::{HashMap, HashSet}, sync::Arc, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub enum Tab { Eras, Search, Mix, Recent, Boards, Library, Downloads }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Over { None, Lyrics, Queue, Settings }

pub struct Nav {
    pub tab: Tab,
    pub over: Over,
    pub era: Option<String>,
    pub playlist: Option<String>,
    pub sheet: Option<Sheet>,
    pub ask: Option<Ask>,
    pub menu: bool,
    picking: bool,
    picked: HashSet<String>,
    search_era: usize,
    found: Option<Songs>,
    searched: (String, usize, u64),
    adding: bool,
    mix: Option<HashSet<String>>,
    board_artist: Option<String>,
    board_era: Option<String>,
    board_path: String,
    /// the page of Customize that is open in the settings
    pub custom: Option<Part>,
    /// the group of buttons that has pencils over it
    pub live: Option<&'static str>,
}
impl Default for Nav {
    fn default() -> Nav {
        Nav { tab: Tab::Eras, over: Over::None, era: None, playlist: None, sheet: None, ask: None, menu: false, picking: false, picked: HashSet::new(), search_era: 0, found: None, searched: Default::default(), adding: false, mix: None, board_artist: None, board_era: None, board_path: String::new(), custom: None, live: None }
    }
}
struct Spark { x: f32, y: f32, size: f32, vx: f32, vy: f32, born: Instant }
#[derive(Default)]
struct Following { version: u64, line: Option<usize>, sparks: Vec<Spark> }

pub struct Screen {
    pub ui: Ui,
    pub app: App,
    pub nav: Nav,
    /// how tall each window was when it was last drawn
    pub tall: HashMap<u64, f32>,
    drag: Option<(u64, usize, f32)>,
    held: Option<f64>,
    following: Following,
    pub forms: super::sheets::Forms,
    /// Enter was pressed in a text box
    pub entered: bool,
    /// "Don't show this again" was ticked in the notice that closed last
    pub ticked: bool,
    /// how many of the opening notices have had their turn
    told: u8,
    /// the middle of the button that opens the small menu
    pub dots: (f32, f32),
    pub editor: Option<Editor>,
    pub cutter: Option<super::cutter::Cutter>,
    pub wrapped: Option<super::wrapped::Wrapped>,
    pub undo_ink: bool,
    /// a slider of Customize was moved and not let go yet
    pub unsaved: bool,
    pub adjusted: bool,
    era_songs: (String, u64, EraSort, Songs, usize),
}

const SEARCH: &str = "search box";
const ADD: &str = "add box";
const ROW: f32 = 54.15;
/// A row that shows the cover.
const TALL: f32 = 60.0;

/// What is at the end of a song's row.
#[derive(Clone, Copy, PartialEq)]
pub enum End { Menu, Nothing, Add, Queue, Sized, Stop }
pub struct Row<'a> { pub song: &'a Arc<Song>, pub number: Option<usize>, pub cover: bool, pub era: bool, pub end: End, pub playlist: Option<&'a str>, pub drag: bool }
#[derive(Default, PartialEq)]
pub enum Did { #[default] Nothing, Play, Add, Next, Remove }

impl Screen {
    pub fn new(ui: Ui, app: App) -> Screen { Screen { ui, app, nav: Nav::default(), tall: HashMap::new(), drag: None, held: None, following: Following::default(), forms: Default::default(), entered: false, ticked: false, told: 0, dots: (0.0, 0.0), editor: None, cutter: None, wrapped: None, undo_ink: false, unsaved: false, adjusted: false, era_songs: Default::default() } }

    /// What the site says when it opens: once each time, until someone ticks "Don't show this again".
    fn notices(&mut self) {
        const COUNT: &str = "trackerSessionCount";
        const FIRST: &str = "trackerDisclaimerNextSession";
        const RELEASED: &str = "trackerReleasedNextSession";
        if self.nav.ask.is_some() || self.told > 1 { return; }
        if self.told == 1 && self.app.artist.as_ref().is_none_or(|a| !a.tabs().iter().any(|t| t.key == "released")) { return; }
        if self.told == 0 { let count = self.app.store.number(COUNT) + 1; self.app.store.put(COUNT, count); }
        let (count, key, title, text, rest) = if self.told == 0 { (self.app.store.number(COUNT), FIRST, "Heads up", "Released songs on all platforms or SoundCloud/YouTube etc. are not available unless the OG file or OG version is available.", 10) }
            else { (self.app.store.number(COUNT), RELEASED, "About the Released tab", "Released songs won't always play. Plenty of them are only listed on Spotify, Apple Music or SoundCloud, and those can't be played here \u{2014} only songs with a direct file behind them will. Ones that can't be played are hidden unless you turn on \"Show unavailable\" in Settings.", 50) };
        self.told += 1;
        self.ui.again = true;
        if count < self.app.store.number(key) { return; }
        self.nav.ask = Some(Ask { value: None, no: String::new(), icon: "notice", text: text.into(), tick: Some(false), ..Ask::name(title, "", "Continue", move |screen, _| {
            let until = screen.ticked.then(|| (count + rest).to_string());
            screen.app.store.set(key, until);
        }) });
    }

    /// Everything that is seen.
    pub fn draw(&mut self) {
        let (w, h) = self.ui.size;
        let colors = self.app.designer.state.set.look.colors.clone();
        self.ui.look = match (&colors, &self.app.artist) { (Some(own), _) => Look::picked(own), (None, Some(a)) => Look::of(&a.theme, &a.accent), _ => Look::green() };
        if self.ui.design != self.app.designer.state { self.ui.design = self.app.designer.state.clone(); }
        self.ui.set_font(&self.app.designer.state.set.look.font);
        self.ui.spots = self.nav.live.map(|_| vec![]);
        let look = self.ui.look;
        let cover = self.app.current.clone().map_or(String::new(), |s| self.app.cover_of(&s.era, Some(&s)));
        self.ui.ground(&cover, 0.3);
        let page = rect(236.0, 0.0, w - 236.0, h - 88.0);
        self.app.open_lyrics(self.nav.over == Over::Lyrics);
        self.ui.push(page);
        match self.nav.over {
            Over::Lyrics => self.lyrics(page),
            Over::Queue => self.queue(page),
            Over::Settings => self.settings(page),
            Over::None => match self.nav.tab { Tab::Eras => self.eras(page), Tab::Search => self.search(page), Tab::Mix => self.mix(page), Tab::Recent => self.recent(page), Tab::Boards => self.boards(page), Tab::Library => self.library(page), Tab::Downloads => self.downloads(page) },
        }
        self.ui.pop();
        self.sidebar(rect(0.0, 0.0, 235.0, h - 88.0));
        self.ui.fill(rect(235.0, 0.0, 1.0, h - 88.0), 0.0, look.hair());
        self.bar(rect(0.0, h - 88.0, w, 88.0));
        if self.nav.menu { self.small_menu(); }
        self.draw_live();
        self.notices();
        self.wrapped_news();
        self.sheets();
        self.draw_editor();
        self.entered = false;
        self.toast();
        self.draw_cutter();
        self.tidy_moving();
        self.draw_wrapped();
        self.ui.draw_choices();
        self.ui.draw_picking();
        if self.nav.sheet.is_none() && self.editor.is_none() { self.tall.clear(); }
    }

    // ---- sidebar ----

    pub fn go(&mut self, tab: Tab) {
        // a second click on the page that is open goes back to its start
        if self.nav.tab == tab && self.nav.over == Over::None { self.nav.era = None; self.ui.scroll_to(id(("page", tab)), 0.0, false); }
        if self.nav.tab == Tab::Mix && tab != Tab::Mix { self.nav.mix = None; }
        (self.nav.tab, self.nav.over, self.nav.playlist, self.nav.adding, self.nav.picking) = (tab, Over::None, None, false, false);
        if tab == Tab::Search { let key = id(SEARCH); self.ui.focus(key); }
        self.ui.again = true;
    }
    pub fn show_song(&mut self, song: &Arc<Song>) {
        self.app.open_tracker_of(song);
        (self.nav.tab, self.nav.over, self.nav.era) = (Tab::Eras, Over::None, Some(song.era.clone()));
        self.ui.forget(id(("era", &song.era)));
    }
    fn nav_button(&mut self, key: u64, at: Rect, text: &str, icon: &str, on: bool) -> bool {
        let look = self.ui.look;
        let touch = self.ui.button(key, at);
        if on { self.ui.fill(at, 8.0, look.soft()); } else if touch.over { self.ui.fill(at, 8.0, white(0.06)); }
        let ink = if on { look.bright.into() } else if touch.over { look.text() } else { look.muted() };
        self.ui.faded = !on && icon != "note" && icon != "recent" && icon != "settings";
        self.ui.slot_or(icon, rect(at.x + 10.0, at.y, 18.0, at.h), 18.0, ink);
        self.ui.label(text, rect(at.x + 39.0, at.y, at.w - 47.0, at.h), ty(14.0, 500).space(-0.2), ink);
        touch.clicked
    }
    fn sidebar(&mut self, at: Rect) {
        let look = self.ui.look;
        self.ui.fill(at, 0.0, Ink(0, 0.22));
        // in a low window all of it scrolls
        let up = -self.ui.roll(id("side"), at);
        let (name, key) = self.app.artist.as_ref().map_or(("Tracker Player".into(), String::new()), |a| (a.name.clone(), a.key.clone()));
        let photo = self.app.photos.get(&key).cloned().unwrap_or_default();
        let wide = self.ui.measure(&name, ty(15.0, 700).space(-0.3), 150.0).0;
        let top = rect(12.0, 16.0 + up, wide + 71.0, 38.0);
        let touch = self.ui.button(id("artist"), if self.ui.spots.is_some() { rect(12.0, 16.0 + up, at.w - 24.0, 38.0) } else { top });
        if touch.over { self.ui.fill(top, 8.0, white(0.06)); }
        self.ui.cover(&name, &photo, rect(22.0, 24.0 + up, 22.0, 22.0), 11.0);
        self.ui.label(&name, rect(53.0, 16.0 + up, 150.0, 38.0), ty(15.0, 700).space(-0.3), look.text());
        self.ui.slot_or("pick", rect(62.0 + wide, 16.0 + up, 11.0, 38.0), 11.0, look.muted());
        self.ui.hint(touch, id("artist"), "Switch tracker", top);
        if touch.clicked { self.nav.sheet = Some(Sheet::Artists); }

        let own = self.nav.over == Over::None;
        let mut y = 66.0 + up;
        for (tab, text, icon) in [(Tab::Eras, "Eras", "eras"), (Tab::Search, "Search", "search"), (Tab::Mix, "Mix", "mix"), (Tab::Recent, "Recently played", "recent"), (Tab::Downloads, "Downloads", "offline"), (Tab::Boards, "Leaderboards", "trophy")] {
            if self.nav_button(id(("tab", tab)), rect(12.0, y, 211.0, 34.9), text, icon, own && self.nav.tab == tab) { self.go(tab); }
            y += 35.9;
        }
        let donate = self.app.donate.clone();
        let tall = if donate.as_ref().is_some_and(|d| d.cost > 0.0) { 48.6 } else { 36.0 };
        // an update that waits has a row over Settings
        let (label, note) = self.app.update.text();
        y += 20.1;
        let all = own && self.nav.tab == Tab::Library && self.nav.playlist.is_none();
        let touch = self.ui.button(id("library"), rect(12.0, y, 120.0, 26.0));
        self.ui.label("PLAYLISTS", rect(22.0, y - 0.1, 120.0, 26.0), ty(10.5, 800).space(0.9), if all || touch.over { look.text() } else { look.dim() });
        if touch.clicked { self.go(Tab::Library); }
        if self.ui.round_button(id("new playlist"), (206.0, y + 13.0), 26.0, "plus", 15.0, look.dim(), Ink(0, 0.0), "New playlist").clicked { self.new_playlist(None); }
        y += 33.8;
        if self.app.playlists.is_empty() { self.ui.label("No playlists yet", rect(22.0, y, 200.0, 34.9), ty(14.0, 500).space(-0.2), look.dim()); }
        for (n, (own_id, name)) in self.app.playlists.iter().map(|p| (p.id.clone(), p.name.clone())).collect::<Vec<_>>().into_iter().enumerate() {
            let row = rect(12.0, y + n as f32 * 35.9, 211.0, 34.9);
            if self.ui.sees(row) && self.nav_button(id(("list", &own_id)), row, &name, "note", own && self.nav.tab == Tab::Library && self.nav.playlist.as_ref() == Some(&own_id)) { self.go(Tab::Library); self.nav.playlist = Some(own_id); }
        }
        let asks = if donate.is_some() { tall + 4.0 } else { 0.0 };
        let whole = (y - up + self.app.playlists.len().max(1) as f32 * 35.9 + 17.0 + asks + 96.9).max(at.h);
        let end = whole + up;
        let foot = end - 96.9 - asks;
        if let Some(donate) = &donate {
            let row = rect(12.0, foot, 211.0, tall);
            let touch = self.ui.button(id("donate"), row);
            self.ui.fill(row, 10.0, PINK.a(if touch.over { 0.14 } else { 0.08 }));
            self.ui.icon("heart", rect(22.0, foot, 18.0, tall), 18.0, PINK);
            let lines = if donate.cost > 0.0 { 32.6 } else { 16.3 };
            self.ui.text("Help keep the site up", 51.0, foot + (tall - lines) / 2.0, 170.0, ty(13.0, 600).rows(1.25), look.text());
            if donate.cost > 0.0 { self.ui.text(&format!("{} this month", donate.goal()), 51.0, foot + 25.2, 170.0, ty(11.5, 500).rows(1.25), look.dim()); }
            if touch.clicked { self.ask_donate(); }
        }
        let row = rect(12.0, end - 96.9, 211.0, 45.0);
        let touch = self.ui.button(id("side update"), row);
        if touch.over { self.ui.fill(row, 8.0, white(0.06)); }
        let ink = if touch.over { look.text() } else { look.muted() };
        self.ui.icon("again", rect(22.0, row.y, 18.0, row.h), 18.0, ink);
        self.ui.text(label, 51.0, row.y + 5.0, 165.0, ty(14.0, 500).space(-0.2), ink);
        self.ui.text(&note, 51.0, row.y + 23.9, 165.0, ty(12.0, 400), look.dim());
        if touch.clicked { self.app.wants = Some("update"); }
        if self.nav_button(id("settings"), rect(12.0, end - 48.9, 211.0, 34.9), "Settings", "settings", self.nav.over == Over::Settings) { self.nav.over = Over::Settings; self.nav.custom = None; }
        self.ui.unroll(id("side"), whole);
    }

    // ---- player bar ----

    fn bar_button(&mut self, what: &str, middle: (f32, f32), icon: &str, size: f32, tip: &str, on: bool, dot: bool) -> bool {
        let look = self.ui.look;
        let at = rect(middle.0 - 18.0, middle.1 - 18.0, 36.0, 36.0);
        let touch = self.ui.button(id(("bar", what)), at);
        self.ui.faded = matches!(what, "shuffle" | "loop") && !on;
        self.ui.slot_or(icon, at, size, if on { look.accent() } else if touch.over { look.text() } else { look.muted() });
        if dot { self.ui.fill(rect(middle.0 - 2.0, at.bottom() - 4.0, 4.0, 4.0), 2.0, look.accent()); }
        self.ui.hint(touch, id(("bar", what)), tip, at);
        touch.clicked
    }
    fn bar(&mut self, at: Rect) {
        let look = self.ui.look;
        self.ui.wall(at);
        self.ui.fill(at, 0.0, Ink(look.chrome, 0.86));
        self.ui.cut = Some(look.chrome);
        let corners = self.ui.design.set.look.corners as f32;
        let corner = if corners == 12.0 { 6.0 } else { 56.0 * corners / 100.0 };
        self.ui.line(at.x, at.y, at.w, look.hair());
        let room = at.w - 88.0;
        let edge = (room / 3.4).max(200.0);
        let middle = (room - edge * 2.0).max(300.0);
        let song = self.app.current.clone();

        // what is on
        let art = rect(20.0, at.y + 16.5, 56.0, 56.0);
        match &song {
            Some(song) => {
                self.ui.shadow(art, 12.0, 6.0, 0.5);
                let url = self.app.cover_of(&song.era, Some(song));
                self.ui.cover(&song.era, &url, art, corner);
                self.move_cover(&song.artist, &song.era, art, corner);
                if self.ui.button(id("bar cover"), art).clicked { self.show_song(song); }
            }
            None => { self.ui.fill(art, corner, white(0.06)); self.ui.label("No Cover Art", art.inset(8.0, 0.0), ty(8.0, 600).wrap().rows(1.4).middle(), look.dim()); }
        }
        let (x, wide) = (88.0, edge - 68.0);
        let title = song.as_ref().map_or("Nothing playing".into(), |s| self.app.heading(s));
        let from = self.app.playing_from().to_uppercase();
        let top = at.y + if song.is_some() { 20.2 } else { 22.3 };
        self.ui.text(&from, x, top, wide, ty(10.0, 700).space(0.8), look.muted());
        let long = self.ui.text(&title, x, top + if song.is_some() { 14.5 } else { 20.2 }, wide - 44.0, ty(14.5, 700).space(-0.2).rows(1.2), look.text()).0.min(wide - 44.0);
        let mut most = long;
        if let Some(song) = &song {
            let (w, h) = self.ui.measure(&song.era, ty(12.5, 500).space(-0.1).rows(1.25), wide - 44.0);
            let line = rect(x, top + 32.9, w.min(wide - 44.0), h);
            let touch = self.ui.button(id("bar era"), line);
            self.ui.text(&song.era, line.x, line.y, wide - 44.0, ty(12.5, 500).space(-0.1).rows(1.25), if touch.over { look.bright.into() } else { look.accent() });
            if touch.clicked { self.show_song(song); }
            most = most.max(line.w);
        }
        let dots = (x + most + 29.0, at.y + 51.75);
        self.dots = dots;
        let (ink, ground) = if self.nav.menu { (look.accent(), look.soft()) } else { (look.text(), look.surface_high()) };
        if self.ui.round_button(id("bar more"), dots, 30.0, "more", 15.0, ink, ground, "More options").clicked && song.is_some() { self.nav.menu = !self.nav.menu; }

        // the buttons, with shuffle and loop at the two ends
        let center = 20.0 + edge + 24.0 + middle / 2.0;
        let row = at.y + 35.1;
        let (shuffle, looping) = (self.app.queue.shuffle, self.app.looping);
        if self.bar_button("shuffle", (center - 101.0, row), "shuffle", 18.0, if shuffle { "Shuffle is on" } else { "Shuffle is off" }, shuffle, shuffle) { self.app.toggle_shuffle(); }
        if self.bar_button("back", (center - 51.0, row), "previous", 19.0, "Previous song", false, false) { self.app.previous(); }
        let face = rect(center - 19.0, row - 19.0, 38.0, 38.0);
        let touch = self.ui.button(id("play"), face);
        self.ui.play_face(face, self.app.playing(), touch.over);
        if touch.clicked { self.app.play_pause(); }
        if self.bar_button("next", (center + 51.0, row), "next", 19.0, "Next song", false, false) { self.app.next(); }
        if self.bar_button("loop", (center + 101.0, row), "loop", 18.0, if looping { "Loop is on" } else { "Loop this song" }, looping, looping) { self.app.toggle_loop(); }
        let wide = middle.min(620.0);
        self.seek_bar(rect(center - wide / 2.0, at.y + 58.1, wide, 14.8));

        // the right end
        let end = at.right() - 20.0;
        let volume = rect(end - 106.0, at.y + 31.5, 106.0, 26.0);
        self.volume(volume);
        let muted = self.app.volume == 0.0;
        let speaker = rect(volume.x - 34.0, at.y + 26.5, 28.0, 36.0);
        let touch = self.ui.button(id("mute"), speaker);
        self.ui.slot(if muted { "muted" } else { "volume" }, speaker, 18.0, if touch.over { look.text() } else { look.dim() });
        self.ui.hint(touch, id("mute"), if muted { "Unmute" } else { "Mute" }, speaker);
        if touch.clicked { self.app.toggle_mute(); }
        let swap = |now: Over, to: Over| if now == to { Over::None } else { to };
        if self.bar_button("queue", (speaker.x - 24.0, at.y + 44.5), "queue", 18.0, "Up next", self.nav.over == Over::Queue, false) { self.nav.over = swap(self.nav.over, Over::Queue); }
        if self.bar_button("lyrics", (speaker.x - 62.0, at.y + 44.5), "lyrics", 18.0, "Lyrics", self.nav.over == Over::Lyrics, false) { self.nav.over = swap(self.nav.over, Over::Lyrics); }
        self.ui.cut = None;
    }
    fn seek_bar(&mut self, at: Rect) {
        let look = self.ui.look;
        let end = self.app.seconds.max(1.0);
        let line = rect(at.x + 46.0, at.y, at.w - 92.0, at.h);
        let touch = self.ui.button(id("seek"), line.inset(0.0, -3.0));
        let there = f64::from(((self.ui.mouse.0 - line.x) / line.w).clamp(0.0, 1.0)) * end;
        if touch.held && self.app.current.is_some() { self.held = Some(there); }
        if touch.dropped && let Some(to) = self.held.take() { self.app.seek(to); }
        let now = self.held.unwrap_or(self.app.sound.position()).min(end);
        let part = if self.app.current.is_some() { (now / end) as f32 } else { 0.0 };
        self.ui.fill(rect(line.x, at.middle() - 2.0, line.w, 4.0), 2.0, white(0.16));
        self.ui.fill(rect(line.x, at.middle() - 2.0, line.w * part, 4.0), 2.0, look.accent());
        let spot = rect(line.x + line.w * part, at.middle(), 0.0, 0.0);
        if !touch.over && !touch.held {} else if self.own_slot("knob") { self.ui.slot("knob", spot.center(24.0), 24.0, look.text()); } else { self.ui.fill(spot.center(11.0), 5.5, WHITE); }
        let t = ty(11.0, 600).space(0.2).even();
        self.ui.label(&clock(if self.app.current.is_some() { now } else { 0.0 }), rect(at.x, at.y, 36.0, at.h), t.right(), look.dim());
        let left = if self.app.seconds > 0.0 { format!("-{}", clock((self.app.seconds - now).max(0.0))) } else { "0:00".into() };
        self.ui.label(&left, rect(line.right() + 10.0, at.y, 46.0, at.h), t, look.dim());
    }
    fn own_slot(&self, slot: &str) -> bool { let set = &self.ui.design.set; crate::rules::design::DESIGN.base(slot, set.slots.get(slot), &set.look) != crate::rules::design::Base::new("style", "default") }
    fn volume(&mut self, at: Rect) {
        let run = at.w - 14.0;
        let touch = self.ui.button(id("volume"), at);
        if touch.held { let to = f64::from(((self.ui.mouse.0 - at.x - 7.0) / run).clamp(0.0, 1.0)); if to != self.app.volume { self.app.set_volume(to); } }
        let part = self.app.volume as f32;
        self.ui.fill(rect(at.x, at.middle() - 3.5, at.w, 7.0), 3.5, white(0.16));
        let accent = self.ui.look.accent();
        self.ui.fill(rect(at.x, at.middle() - 3.5, 7.0 + run * part, 7.0), 3.5, accent.a(if part > 0.0 { 1.0 } else { 0.0 }));
        self.ui.fill(rect(at.x + run * part, at.middle() - 7.0, 14.0, 14.0), 7.0, WHITE);
    }
    /// The wheel over the volume changes it.
    pub fn wheel(&mut self, by: f32, held: bool) {
        if self.cutter.is_some() { return self.wheel_cutter(by, held); }
        if self.wrapped.is_some() { return; }
        let (w, h) = self.ui.size;
        if self.nav.sheet.is_none() && rect(w - 170.0, h - 88.0, 170.0, 88.0).has(self.ui.mouse) { let to = self.app.volume + f64::from(by.signum()) * 0.05; self.app.set_volume(to); } else { self.ui.wheel(by); }
    }

    fn toast(&mut self) {
        let Some(toast) = &self.app.toast else { return };
        let (text, action) = (toast.text.clone(), toast.action.as_ref().map(|a| a.0.clone()));
        let age = toast.at.elapsed().as_secs_f32();
        let look = self.ui.look;
        let t = ty(13.5, 600);
        let (wide, high) = self.ui.size;
        let room = 366.0;
        let extra = action.as_ref().map_or(0.0, |a| self.ui.measure(a, ty(13.5, 700), 200.0).0 + 12.0);
        let (w, h) = self.ui.measure(&text, t.wrap(), room - extra);
        let part = (age / 0.16).min(1.0);
        if part < 1.0 { self.ui.again = true; }
        let at = rect((wide - w - extra - 34.0) / 2.0, high - 104.0 - h - 22.0 + 14.0 * (1.0 - part), w + extra + 34.0, h + 22.0);
        self.ui.shadow(at, 26.0, 12.0, 0.6 * part);
        self.ui.fill(at, 14.0, Ink(look.raised, 0.96 * part));
        self.ui.border(at, 14.0, look.hair().a(part));
        self.ui.wall(at);
        self.ui.text(&text, at.x + 17.0, at.y + 11.0, room - extra, t.wrap(), look.text().a(part));
        if let Some(action) = action {
            let spot = rect(at.x + 29.0 + w, at.y, extra, at.h);
            self.ui.label(&action, spot, ty(13.5, 700), look.accent());
            if self.ui.button(id("toast"), spot).clicked && let Some(run) = self.app.toast.take().and_then(|t| t.action) { (run.1)(&mut self.app); }
        }
    }

    // ---- pages ----

    pub fn side(page: Rect) -> f32 { ((page.w - 1100.0) / 2.0).max(36.0) }
    /// The title of a page, with a way back over it. Gives how tall it is and whether the way back was clicked.
    pub fn top(&mut self, x: f32, y: f32, width: f32, title: &str, sub: &str, back: Option<&str>) -> (f32, bool) {
        let look = self.ui.look;
        let mut at = y + 28.0;
        let mut gone = false;
        if let Some(back) = back {
            let spot = rect(x - 4.0, at, 160.0, 28.3);
            let wide = self.ui.label(back, rect(x + 18.0, at, 300.0, 28.3), ty(15.0, 600), look.accent());
            self.ui.slot_or("back", rect(x, at, 15.0, 28.3), 15.0, look.accent());
            gone = self.ui.button(id(("back", back)), Rect { w: wide + 26.0, ..spot }).clicked;
            at += 30.3;
        }
        self.ui.text(title, x, at, width, ty(30.0, 700).space(-0.8), look.text());
        at += 40.5;
        if !sub.is_empty() { at += self.ui.capitals(sub, x, at, width); }
        (at + if sub.is_empty() { 6.0 } else { 12.0 } - y, gone)
    }
    /// The parts of a tracker: unreleased, released and so on. Gives how tall they are.
    fn sections(&mut self, x: f32, y: f32, width: f32) -> f32 {
        let Some(artist) = self.app.artist.clone() else { return 0.0 };
        let tabs = artist.tabs();
        if tabs.len() < 2 { return 0.0; }
        let (mut at, mut row) = (x, y);
        for tab in tabs {
            let wide = self.ui.measure(&tab.name, ty(12.5, 600), 300.0).0 + 28.0;
            if at + wide > x + width && at > x { at = x; row += 39.0; }
            let on = tab.key == self.app.section;
            if self.ui.chip(id(("section", &tab.key)), at, row, &tab.name, on).0.clicked && !on { self.nav.picking = false; self.app.open(&artist, &tab.key); }
            at += wide + 6.0;
        }
        row + 32.9 - y
    }

    fn eras(&mut self, page: Rect) {
        if let Some(name) = self.nav.era.clone() { return self.era(page, &name); }
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let picking = self.nav.picking;
        let list = page;
        let key = id(("page", Tab::Eras));
        let moved = self.ui.roll(key, list);
        let mut y = page.y - moved;
        let eras = self.app.eras.len();
        let sub = if eras == 0 { String::new() } else { format!("{} · {}", count(eras, "era"), count(self.app.playable, "song")) };
        y += self.top(x, y, width, "Eras", &sub, None).0;
        y += self.sections(x, y, width);
        let columns = ((width + 20.0) / 190.0).floor().max(1.0);
        let cell = (width - 20.0 * (columns - 1.0)) / columns;
        let tall = cell + 45.7;
        let place = |n: usize, y: f32| rect(x + (n % columns as usize) as f32 * (cell + 20.0), y + (n / columns as usize) as f32 * (tall + 24.0), cell, cell);
        if eras > 0 {
            y += 12.0;
            if picking {
                let mut at = x;
                let (all, w) = self.ui.link(id("pick all"), at, y, "Select all", look.accent()); at += w + 10.0;
                let (none, w) = self.ui.link(id("pick none"), at, y, "Clear", look.accent()); at += w + 10.0;
                let (stop, _) = self.ui.link(id("pick stop"), at, y, "Cancel", look.accent());
                if all.clicked { self.nav.picked = self.app.eras.iter().map(|e| e.name.clone()).collect(); }
                if none.clicked { self.nav.picked.clear(); }
                if stop.clicked { self.nav.picking = false; }
                let n = self.nav.picked.len();
                self.ui.label(&if n == 0 { "none selected".into() } else { format!("{n} of {eras} selected") }, rect(x + 200.0, y, width - 200.0, 17.5), ty(12.5, 400).right(), look.dim());
            } else {
                let on = self.app.playable > 0;
                let (all, w) = self.ui.pill(id("play all"), x, y, "Play all", "play", true, on);
                let (mixed, more) = self.ui.pill(id("shuffle all"), x + w + 10.0, y, "Shuffle all", "shuffle", false, on);
                let (pick, _) = self.ui.pill(id("pick eras"), x + w + more + 20.0, y, "Pick eras", "", false, on);
                if all.clicked { self.app.play_all(&[], false); }
                if mixed.clicked { self.app.play_all(&[], true); }
                if pick.clicked { self.nav.picking = true; self.nav.picked.clear(); }
            }
            y += if picking { 31.5 } else { 56.0 };
            let owner = self.app.artist.as_ref().map_or(String::new(), |a| a.key.clone());
            // a click on another section has emptied the list by now
            for n in 0..eras.min(self.app.eras.len()) {
                let at = place(n, y);
                if !self.ui.sees(Rect { h: tall, ..at }.inset(-20.0, -20.0)) { continue; }
                let era = &self.app.eras[n];
                let (name, year, text, url) = (era.name.clone(), era.year, era.count_text(), self.app.cover_of(&era.name, era.songs.first().map(|s| &**s)));
                let on = picking && self.nav.picked.contains(&name);
                let touch = self.ui.button(id(("era card", &name)), Rect { h: tall, ..at });
                let lift = self.ui.fade(id(("era card", &name)), touch.over);
                let art = at.moved(0.0, -2.0 * lift);
                self.ui.shadow(art, 20.0, 8.0, 0.42 + 0.15 * lift);
                self.ui.cover(&name, &url, art, 6.0);
                self.move_cover(&owner, &name, art, 6.0);
                if picking {
                    if !on { self.ui.fill(art, 6.0, Ink(look.bg, 0.45)); }
                    let mark = rect(art.right() - 34.0, art.y + 8.0, 26.0, 26.0);
                    self.ui.fill(mark, 8.0, if on { look.accent() } else { Ink(0, 0.55) });
                    if on { self.ui.icon("check", mark, 16.0, look.ink); } else { self.ui.p.border(mark.d(), 8.0, 2.0, Ink(WHITE, 1.0)); }
                }
                self.ui.text(&name, at.x, at.bottom() + 9.0, cell, ty(14.0, 500).space(-0.2), look.text());
                let year_text = year.to_string();
                let parts = [(year_text.as_str(), look.accent(), 700), (" · ", look.muted(), 400), (text.as_str(), look.muted(), 400)];
                self.ui.pieces(if year > 0 { &parts } else { &parts[2..] }, at.x, at.bottom() + 37.1, cell, 12.5);
                if touch.clicked { if !picking { self.ui.forget(id(("era", &name))); self.nav.era = Some(name); } else if on { self.nav.picked.remove(&name); } else { self.nav.picked.insert(name); } }
            }
            y += (eras as f32 / columns).ceil() * (tall + 24.0);
            if let Some(credits) = self.app.artist.as_ref().map(|a| a.credits.clone()).filter(|c| !c.is_empty()) { y += self.ui.text(&format!("Maintained by: {credits}"), x, y + 8.0, width, ty(12.5, 400).wrap(), look.dim()).1 + 16.0; }
        } else if let Some(problem) = self.app.problem.clone() {
            y += self.ui.empty(&problem, rect(x, y, width, 0.0));
            if self.ui.pill(id("again"), x + width / 2.0 - 50.0, y, "Try again", "", false, true).0.clicked { self.app.load(); }
            y += 50.0;
        } else if self.app.loading {
            for n in 0..(columns * 3.0) as usize { let at = place(n, y + 68.0); self.ui.fill(at, 6.0, look.surface()); }
            y = page.bottom() - moved;
        } else { y += self.ui.empty(if self.app.songs.is_empty() { "Nothing here yet." } else { "Nothing here with what you chose to hide." }, rect(x, y, width, 0.0)); }
        self.ui.unroll(key, y + moved - page.y + 48.0);
        if picking {
            let n = self.nav.picked.len();
            let names: Vec<String> = self.app.eras.iter().filter(|e| self.nav.picked.contains(&e.name)).map(|e| e.name.clone()).collect();
            if self.ui.go(id("shuffle picked"), rect(x + (width - width.min(560.0)) / 2.0, page.bottom() - 102.3, width.min(560.0), 46.3), &if n == 0 { "Shuffle".into() } else { format!("Shuffle {}", count(n, "era")) }, n > 0, None, 23.0) { self.nav.picking = false; self.app.play_all(&names, true); }
        }
    }

    fn era(&mut self, page: Rect, name: &str) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let Some(era) = self.app.eras.iter().find(|e| e.name == name).cloned() else {
            let (tall, back) = self.top(x, page.y, width, name, "", Some("Eras"));
            if back { self.nav.era = None; }
            if !self.app.loading { let text = format!("This era isn't in {} right now.", self.app.artist.as_ref().map_or("this tracker", |a| &a.name)); self.ui.empty(&text, rect(x, page.y + tall, width, 0.0)); }
            return;
        };
        let sort = self.app.queue.era_sort;
        if self.era_songs.0 != name || self.era_songs.1 != self.app.index_turn || self.era_songs.2 != sort {
            self.era_songs = (name.into(), self.app.index_turn, sort, sort.sorted(&era.songs), era.songs.iter().filter(|s| self.app.rules.playable(s)).count());
        }
        let (songs, playable) = (self.era_songs.3.clone(), self.era_songs.4);
        let key = id(("era", name));
        let moved = self.ui.roll(key, page);
        let mut y = page.y - moved;
        let sub = self.app.section_name();
        let (tall, back) = self.top(x, y, width, name, &sub, Some("Eras"));
        if back { self.nav.era = None; }
        y += tall + 5.9;
        let url = self.app.cover_of(name, era.songs.first().map(|s| &**s));
        let art = rect(x, y, 190.0, 190.0);
        self.ui.shadow(art, 30.0, 18.0, 0.6);
        self.ui.cover(name, &url, art, 8.0);
        let owner = self.app.artist.as_ref().map_or(String::new(), |a| a.key.clone());
        self.move_cover(&owner, name, art, 8.0);
        let mut lines = vec![];
        if era.more() > 0 { lines.push(format!("{} more from this era", era.more())); }
        if playable < era.songs.len() { lines.push(format!("{playable} playable")); }
        let block = 17.5 * (lines.len() + 1) as f32 + 12.0 + 38.0;
        let (left, mut at) = (x + 208.0, y + (190.0 - block) / 2.0);
        let (year, text) = (era.year.to_string(), era.count_text());
        let parts = [(year.as_str(), look.accent(), 700), (" · ", look.muted(), 500), (text.as_str(), look.muted(), 500)];
        self.ui.pieces(if era.year > 0 { &parts } else { &parts[2..] }, left, at + 8.8, width - 208.0, 13.0);
        at += 17.5;
        for line in &lines { self.ui.text(line, left, at, width - 208.0, ty(13.0, 500), look.muted()); at += 17.5; }
        at += 12.0;
        let (play, w) = self.ui.pill(id("play era"), left, at, "Play", "play", true, playable > 0);
        let (mixed, more) = self.ui.pill(id("shuffle era"), left + w + 10.0, at, "Shuffle", "shuffle", false, playable > 0);
        let _ = more;
        if play.clicked { self.app.play_all(&[name.into()], false); }
        if mixed.clicked { self.app.play_all(&[name.into()], true); }
        y += 200.0;
        if songs.len() > 1 {
            let names: Vec<String> = EraSort::ALL.iter().map(|s| s.2.into()).collect();
            let on = EraSort::ALL.iter().position(|s| s.0 == sort).unwrap_or(0);
            let wide = names.iter().map(|n| self.ui.measure(n, ty(12.5, 600), 300.0).0).fold(0.0, f32::max) + 43.0;
            if let Some(n) = self.ui.select(id("sort"), rect(x, y, wide, 32.9), &names, on, false) { self.app.sort_era(EraSort::ALL[n].0); }
            y += 32.9;
        }
        y += 12.0;
        // the songs that aren't on the album come after a line of their own
        let split = (sort == EraSort::Tracker && era.more() > 0).then(|| songs.windows(2).position(|two| two[0].on_album && !two[1].on_album).map(|n| n + 1)).flatten();
        for (n, song) in songs.iter().enumerate() {
            let below = if split.is_some_and(|s| n >= s) { 48.0 } else { 0.0 };
            let at = rect(x - 10.0, y + n as f32 * ROW + below, width + 20.0, ROW);
            if split == Some(n) { self.ui.text("Also from this era", x, at.y - 28.0, width, ty(16.0, 700), look.text()); }
            if self.ui.sees(at) && self.song_row(at, id((key, n)), Row { song, number: Some(n + 1), cover: false, era: false, end: End::Menu, playlist: None, drag: false }) == Did::Play { self.app.play_in_era(name, song); }
        }
        y += songs.len() as f32 * ROW + if split.is_some() { 48.0 } else { 0.0 };
        self.ui.unroll(key, y + moved - page.y + 48.0);
    }

    /// The line of small facts under a title.
    pub fn facts(&mut self, song: &Song, x: f32, middle: f32, width: f32, era: bool) {
        let look = self.ui.look;
        let mut at = x;
        let other = !song.artist.is_empty() && self.app.artist.as_ref().is_some_and(|a| a.key != song.artist) && !song.artist_name.is_empty();
        if other { at += self.ui.pieces(&[(&song.artist_name, look.muted(), 400), (" ·", look.dim(), 400)], at, middle, width, 12.5) + 7.0; }
        if self.app.is_downloaded(song) { self.ui.icon("here", rect(at, middle - 6.5, 13.0, 13.0), 13.0, look.accent()); at += 18.0; }
        let kind = song.portion();
        if !kind.is_empty() {
            let ink = tag(kind).map_or(look.muted(), Ink::from);
            let text = kind.to_uppercase();
            let t = ty(10.5, 800).space(0.3);
            let w = self.ui.measure(&text, t, 200.0).0;
            let spot = rect(at, middle - 8.1, w + 12.0, 16.2);
            self.ui.fill(spot, 5.0, ink.a(0.16));
            self.ui.label(&text, rect(at + 6.0, middle - 8.1, w + 2.0, 16.2), t, ink);
            at += spot.w + 7.0;
        }
        let length = length_of(&self.app, song);
        let mut first = true;
        for (n, text) in [if era { song.era.as_str() } else { "" }, &length, &song.quality, &song.date].into_iter().enumerate() {
            if text.is_empty() || at > x + width - 12.0 { continue; }
            if !first { at += 6.0 + self.ui.pieces(&[("·", look.dim(), 400)], at + 6.0, middle, 20.0, 12.5) + 6.0; }
            first = false;
            let wide = self.ui.pieces(&[(text, if n == 3 { look.accent() } else { look.muted() }, if n == 3 { 600 } else { 400 })], at, middle, x + width - at, 12.5);
            // the file is not as long as the tracker says
            if n == 1 && self.app.other_length(song) { for dot in 0..(wide / 2.0) as usize { self.ui.fill(rect(at + dot as f32 * 2.0, middle + 7.4, 1.0, 1.0), 0.0, look.dim()); } }
            at += wide;
        }
    }

    pub fn song_row(&mut self, at: Rect, key: u64, row: Row) -> Did {
        let look = self.ui.look;
        let song = row.song;
        let now = self.app.current.as_ref() == Some(song);
        let playable = self.app.rules.playable(song);
        let opens = song.streaming_only && song.original_link.starts_with("http");
        let mut did = Did::Nothing;
        let touch = self.ui.button(id((key, "row")), at);
        let ends: f32 = match row.end { End::Menu => 44.0, End::Add => 44.0, End::Queue => if row.number == Some(0) { 48.0 } else { 88.0 }, End::Nothing => 0.0, End::Sized | End::Stop => 106.0 };
        if touch.over || at.has(self.ui.mouse) && self.ui.clip().has(self.ui.mouse) && self.nav.sheet.is_none() { self.ui.fill(at.inset(0.0, 0.5), 6.0, white(0.05)); }
        let mut x = at.x + 10.0;
        let over = at.has(self.ui.mouse) && self.ui.clip().has(self.ui.mouse);
        if row.drag && row.cover { self.ui.icon("drag", rect(x + 5.0, at.y, 16.0, at.h), 16.0, look.dim()); x += 34.0; }
        if row.cover {
            let own = if matches!(row.end, End::Sized) { self.app.kept_cover(song) } else { None };
            let url = own.unwrap_or_else(|| self.app.cover_of(&song.era, Some(song)));
            self.ui.cover(&song.era, &url, rect(x, at.y + 7.0, 46.0, 46.0), 6.0);
            x += 58.0;
        } else if let Some(n) = row.number {
            // a playlist's songs are moved by their numbers
            if row.drag && over { self.ui.icon("drag", rect(x + 3.0, at.y, 16.0, at.h), 16.0, look.dim()); } else { self.ui.label(&n.to_string(), rect(x, at.y, 22.0, at.h), ty(14.0, 500).middle(), if now { look.accent() } else { look.dim() }); }
            x += 34.0;
        }
        let (title, credits) = list_title(song, &self.app.titles);
        let text = if credits.is_empty() { title } else { format!("{title} {credits}") };
        let mut wide = at.right() - ends - 8.0 - x;
        if !playable && !opens && !song.unavailable.is_empty() {
            let t = ty(10.0, 800).space(0.6);
            let name = song.unavailable.to_uppercase();
            let w = self.ui.measure(&name, t, 200.0).0 + 16.0;
            let spot = rect(at.right() - ends - w - 6.0, at.middle() - 10.0, w, 20.0);
            self.ui.border(spot, 10.0, look.hair());
            self.ui.label(&name, spot.inset(8.0, 0.0).wider(3.0), t, look.dim());
            wide -= w + 12.0;
        }
        let faint = if playable || opens { 1.0 } else { 0.55 };
        let top = at.y + if row.cover { 9.9 } else { 7.0 };
        self.ui.text(&text, x, top, wide, ty(15.0, 500).space(-0.2), if now { look.accent() } else { look.text() }.a(faint));
        self.facts(song, x, top + 31.4, wide, row.era);
        match row.end {
            End::Stop => if self.ui.round_button(id((key, "stop")), (at.right() - 27.0, at.middle()), 34.0, "remove", 15.0, look.muted(), Ink(0, 0.0), "Stop").clicked { return Did::Remove; },
            End::Menu | End::Sized => if self.ui.round_button(id((key, "more")), (at.right() - 27.0, at.middle()), 34.0, "more", 18.0, look.muted(), Ink(0, 0.0), "More options").clicked { self.nav.sheet = Some(Sheet::Menu(song.clone(), row.playlist.map(Into::into))); return did; },
            End::Add => {
                let there = row.playlist.and_then(|p| self.app.playlists.iter().find(|l| l.id == p)).is_some_and(|l| l.songs.contains(song));
                if self.ui.round_button(id((key, "add")), (at.right() - 27.0, at.middle()), 34.0, if there { "check" } else { "plus" }, 17.0, look.accent().a(faint), look.surface_high(), "Add to playlist").clicked { if !there && playable { return Did::Add; } return did; }
            }
            End::Queue => {
                if row.number != Some(0) && self.ui.round_button(id((key, "up")), (at.right() - 67.0, at.middle()), 34.0, "play_next", 18.0, look.muted(), Ink(0, 0.0), "Play next").clicked { return Did::Next; }
                if self.ui.round_button(id((key, "gone")), (at.right() - 27.0, at.middle()), 34.0, "remove", 15.0, look.muted(), Ink(0, 0.0), "Remove from the queue").clicked { return Did::Remove; }
            }
            End::Nothing => {}
        }
        if touch.second { self.nav.sheet = Some(Sheet::Menu(song.clone(), row.playlist.map(Into::into))); }
        if touch.clicked {
            if playable { did = Did::Play; } else if opens { os::open_in_browser(&song.original_link); }
            else { let why = if song.unavailable.is_empty() { "hidden" } else { &song.unavailable }; let text = format!("{} is marked {why}: there is no audio to play.", self.app.heading(song)); self.app.say(text); }
        }
        did
    }
    /// A list that can be put in another order with the mouse. [tops] is where each row starts. Gives from where to where one was let go.
    pub fn dragging(&mut self, list: u64, n: usize, handle: Rect, tops: &[f32], tall: f32, scroll: u64, area: Rect) -> (f32, Option<(usize, usize)>) {
        let touch = self.ui.touch(id((list, n, "drag")), handle);
        let here = self.ui.mouse.1;
        if touch.held && self.drag.is_none() && (here - self.ui.press.1).abs() > 3.0 { self.drag = Some((list, n, self.ui.press.1 - tops[n])); }
        let Some((_, _, grip)) = self.drag.filter(|d| d.0 == list && d.1 == n) else { return (0.0, None) };
        let by = here - grip - tops[n];
        let to = tops.iter().enumerate().min_by(|a, b| (a.1 - tops[n] - by).abs().total_cmp(&(b.1 - tops[n] - by).abs())).map_or(n, |t| t.0);
        if touch.dropped { self.drag = None; return (0.0, (to != n).then_some((n, to))); }
        if !touch.held { self.drag = None; return (0.0, None); }
        // near an edge the list moves along
        let push = if here < area.y + 40.0 { here - area.y - 40.0 } else if here > area.bottom() - 40.0 { here - area.bottom() + 40.0 } else { 0.0 };
        if push != 0.0 { let to = self.ui.scrolled(scroll) + push.clamp(-40.0, 40.0) * self.ui.took * 14.0; self.ui.scroll_to(scroll, to, true); }
        let line = tops[to] + if to > n { tall } else { 0.0 };
        let accent = self.ui.look.accent();
        self.ui.fill(rect(area.x + 26.0, line - 1.0, area.w - 52.0, 2.0), 1.0, accent);
        self.ui.again = true;
        (by, None)
    }

    fn search(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let mut y = page.y + self.top(x, page.y, width, "Search", "", None).0;
        let box_key = id(SEARCH);
        self.ui.search_field(box_key, rect(x, y, width.min(520.0), 42.0), "Songs, eras, producers");
        y += 50.0;
        let mut names = vec!["All eras".to_string()];
        names.extend(self.app.eras.iter().map(|e| e.name.clone()));
        if self.nav.search_era >= names.len() { self.nav.search_era = 0; }
        let room = if names.len() > 2 { 262.0 } else { 0.0 };
        if room > 0.0 && let Some(n) = self.ui.select(id("search era"), rect(x + width - 254.0, y, 254.0, 32.9), &names, self.nav.search_era, false) { self.nav.search_era = n; }
        y += self.sections(x, y, width - room).max(if room > 0.0 { 32.9 } else { 0.0 }) + 10.0;
        let now = (self.ui.typed(box_key).trim().to_string(), self.nav.search_era, self.app.index_turn);
        if self.nav.searched != now {
            self.ui.forget(id("found"));
            self.nav.found = (!now.0.is_empty() || now.1 > 0).then(|| {
                let all = if now.0.is_empty() { self.app.visible.clone() } else { self.app.index.find(&now.0) };
                if now.1 == 0 { all } else { all.into_iter().filter(|s| s.era == names[now.1]).collect() }
            });
            self.nav.searched = now;
        }
        let list = rect(page.x, y, page.w, page.bottom() - y);
        match self.nav.found.clone() {
            Some(found) if !found.is_empty() => {
                let moved = self.ui.roll(id("found"), list);
                for (n, song) in found.iter().take(250).enumerate() {
                    let at = rect(x - 10.0, y + n as f32 * TALL - moved, width + 20.0, TALL);
                    if self.ui.sees(at) && self.song_row(at, id(("found", n)), Row { song, number: None, cover: true, era: true, end: End::Menu, playlist: None, drag: false }) == Did::Play { self.app.play(song); }
                }
                let mut tall = found.len().min(250) as f32 * TALL + 48.0;
                if found.len() > 250 { tall += self.ui.empty(&format!("Showing the first 250 of {}. Type more to narrow it down.", grouped(found.len())), rect(x, y + tall - moved, width, 0.0)); }
                self.ui.unroll(id("found"), tall);
            }
            Some(_) => { self.ui.empty("No songs found.", rect(x, y, width, 0.0)); }
            None => { let text = if self.app.visible.is_empty() && self.app.loading { "Loading the tracker…".into() } else { format!("Search {} by title, era or notes.", count(self.app.visible.len(), "song")) }; self.ui.empty(&text, rect(x, y, width, 0.0)); }
        }
        let _ = look;
    }

    fn mix(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, (page.w - side * 2.0).min(560.0));
        if self.nav.mix.is_none() { self.nav.mix = Some(self.app.mix_picked()); }
        let moved = self.ui.roll(id(("page", Tab::Mix)), page);
        let mut y = page.y - moved;
        y += self.top(x, y, width, "Mix", "Shuffle several trackers together", None).0;
        if !self.app.mixing.is_empty() {
            let at = rect(x, y, width, 54.0);
            self.ui.fill(at, 12.0, white(0.06));
            let more = self.app.mixing.len().saturating_sub(3);
            let names = self.app.mixing.iter().take(3).cloned().collect::<Vec<_>>().join(", ") + &if more > 0 { format!(" +{more} more") } else { String::new() };
            self.ui.pieces(&[("Mixing ", look.text(), 400), (&names, look.text(), 700)], x + 13.0, at.middle(), width - 100.0, 13.0);
            let stop = rect(at.right() - 71.0, at.y + 11.0, 58.0, 32.0);
            let touch = self.ui.button(id("stop mix"), stop);
            self.ui.fill(stop, 16.0, white(if touch.over { 0.18 } else { 0.11 }));
            self.ui.label("Stop", stop, ty(12.5, 500).middle(), look.text());
            if touch.clicked { self.app.stop_mix(); }
            y += 68.0;
        }
        let mut picked = self.nav.mix.take().unwrap_or_default();
        picked.retain(|k| self.app.artists.iter().any(|a| a.key == *k));
        let (all, w) = self.ui.link(id("mix all"), x, y, "Select all", look.accent());
        let (none, _) = self.ui.link(id("mix none"), x + w + 10.0, y, "Clear", look.accent());
        let n = picked.len();
        self.ui.text(&if n == 0 { "none selected".into() } else { format!("{n} of {} selected", self.app.artists.len()) }, x, y + 0.3, page.w - side * 2.0, ty(12.5, 400).right(), look.dim());
        if all.clicked { picked = self.app.artists.iter().map(|a| a.key.clone()).collect(); }
        if none.clicked { picked.clear(); }
        y += 29.5;
        for artist in self.app.artists.clone() {
            let at = rect(x, y, width, 56.4);
            y += 56.4;
            if !self.ui.sees(at) { continue; }
            let on = picked.contains(&artist.key);
            let touch = self.ui.button(id(("mix", &artist.key)), at);
            if touch.over { self.ui.fill(at.inset(-10.0, 0.0), 6.0, white(0.05)); }
            self.ui.check(rect(x, at.y + 17.2, 21.0, 21.0), on);
            self.ui.text(&artist.name, x + 33.0, at.y + 9.0, width - 40.0, ty(15.0, 600), look.text());
            self.ui.text(&count(artist.sections.len(), "section"), x + 33.0, at.y + 30.3, width - 40.0, ty(12.0, 400), look.dim());
            self.ui.line(x, at.bottom() - 1.0, width, white(0.07));
            if touch.clicked { if on { picked.remove(&artist.key); } else { picked.insert(artist.key); } }
        }
        y += 14.0;
        if self.ui.go(id("start mix"), rect(x, y, width, 46.3), &if n > 1 { format!("Shuffle {n} trackers") } else { "Shuffle".into() }, n > 0, None, 23.0) { self.app.start_mix(&picked); }
        y += 55.0;
        let status = self.app.mix_status.clone();
        if !status.is_empty() { self.ui.text(&status, x, y, width, ty(12.5, 400).middle(), look.dim()); y += 24.0; }
        self.nav.mix = Some(picked);
        self.ui.unroll(id(("page", Tab::Mix)), y + moved - page.y + 43.0);
    }

    fn recent(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let y = page.y + self.top(x, page.y, width, "Recently played", "", None).0;
        let songs = self.app.history.clone();
        if songs.is_empty() { self.ui.empty("No listening history yet.", rect(x, y, width, 0.0)); return; }
        if self.ui.link(id("clear history"), x + width - 34.0, page.y + 42.0, "Clear", look.accent()).0.clicked {
            self.app.save_history(vec![]);
            let before = songs.clone();
            self.app.say_or("Recently played cleared", "Undo", move |app| app.save_history(before));
        }
        let key = id(("page", Tab::Recent));
        let moved = self.ui.roll(key, rect(page.x, y, page.w, page.bottom() - y));
        for (n, song) in songs.iter().enumerate() {
            let at = rect(x - 10.0, y + n as f32 * TALL - moved, width + 20.0, TALL);
            if self.ui.sees(at) && self.song_row(at, id(("recent", n)), Row { song, number: None, cover: true, era: true, end: End::Menu, playlist: None, drag: false }) == Did::Play { self.app.play(song); }
        }
        self.ui.unroll(key, songs.len() as f32 * TALL + 48.0);
    }

    fn boards(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, (page.w - side * 2.0).min(640.0));
        let official: Vec<(String, String)> = self.app.artists.iter().filter(|a| !a.custom()).map(|a| (a.key.clone(), a.name.clone())).collect();
        let wanted = self.nav.board_artist.clone().or(self.app.artist.as_ref().map(|a| a.key.clone()));
        let on = official.iter().position(|a| Some(&a.0) == wanted.as_ref()).unwrap_or(0);
        let key = id(("page", Tab::Boards));
        let moved = self.ui.roll(key, page);
        let mut y = page.y - moved;
        y += self.top(x, y, width, "Leaderboards", "Who has played each artist and era the most", None).0;
        let Some((artist, name)) = official.get(on).cloned() else { self.ui.unroll(key, 0.0); return };
        let names: Vec<String> = official.iter().map(|a| a.1.clone()).collect();
        if let Some(n) = self.ui.select(id("board artist"), rect(x, y + 4.0, width, 46.0), &names, on, true) { self.nav.board_artist = Some(official[n].0.clone()); self.nav.board_era = None; }
        y += 74.0;
        let path = format!("/api/leaderboard?artist={}{}", crate::net::encode(&artist), self.nav.board_era.as_ref().map_or(String::new(), |e| format!("&era={}", crate::net::encode(e))));
        // someone else logging in changes what is theirs
        let mark = format!("{path} {:?}", self.app.username);
        if self.nav.board_path != mark { self.nav.board_path = mark; self.app.load_board(path.clone()); }
        let Some((_, reply)) = self.app.board.clone().filter(|b| b.0 == path) else { self.ui.empty("Loading…", rect(x, y, width, 0.0)); self.ui.unroll(key, y + moved - page.y + 80.0); return };
        if !reply.ok() {
            y += self.ui.empty("Couldn't load the leaderboard.", rect(x, y, width, 0.0));
            if self.ui.pill(id("board again"), x + width / 2.0 - 50.0, y, "Try again", "", false, true).0.clicked { self.nav.board_path.clear(); }
            self.ui.unroll(key, y + moved - page.y + 80.0);
            return;
        }
        let found = reply.json;
        let plays = |row: &serde_json::Value| row["n"].as_u64().unwrap_or(0) as usize;
        let top = found["top"].as_array().cloned().unwrap_or_default();
        if self.nav.board_era.is_some() { if self.ui.link(id("all boards"), x, y, &format!("‹ All {name} eras"), look.accent()).0.clicked { self.nav.board_era = None; } y += 26.0; }
        self.ui.text(&self.nav.board_era.clone().unwrap_or(format!("Top {name} listeners")), x, y, width, ty(17.0, 700), look.text());
        let listeners = found["listeners"].as_u64().map_or(top.len(), |n| n as usize);
        self.ui.text(&format!("{} · counts songs played 30+ seconds", count(listeners, "listener")), x, y + 25.0, width, ty(12.0, 400), look.dim());
        y += 55.0;
        let me = self.app.username.clone();
        if me.is_none() { if self.ui.go(id("board login"), rect(x, y, width, 39.0), "Log in to get on the leaderboards", true, Some((look.surface(), look.accent())), 10.0) { self.nav.sheet = Some(Sheet::Account); } y += 47.0; }
        if top.is_empty() { y += self.ui.empty("Nobody is on this board yet.", rect(x, y, width, 0.0)); }
        let mut rows: Vec<(usize, String, usize)> = top.iter().enumerate().map(|(n, row)| (n + 1, field(row, "username"), plays(row))).collect();
        if let (Some(rank), Some(name)) = (found["me"]["rank"].as_u64().filter(|r| *r as usize > top.len()), &me) { rows.push((rank as usize, name.clone(), plays(&found["me"]))); }
        for (rank, who, n) in rows {
            let at = rect(x, y, width, 39.0);
            let medal = match rank { 1 => Ink(0xFFD54A, 1.0), 2 => Ink(0xD6DDE6, 1.0), 3 => Ink(0xE0A36B, 1.0), _ => look.dim() };
            self.ui.label(&rank.to_string(), rect(x + 4.0, y, 36.0, 39.0), ty(15.0, 800), medal);
            self.ui.label(&who, rect(x + 42.0, y, width - 160.0, 39.0), ty(15.0, 600), if Some(&who) == me.as_ref() { look.accent() } else { look.text() });
            self.ui.label(&count(n, "play"), rect(x, y, width - 4.0, 39.0), ty(13.0, 400).right(), look.muted());
            self.ui.line(x, at.bottom() - 1.0, width, white(0.07));
            y += 39.0;
        }
        let eras = found["eras"].as_array().cloned().unwrap_or_default();
        if self.nav.board_era.is_none() && !eras.is_empty() {
            self.ui.text("Eras", x, y + 28.0, width, ty(17.0, 700), look.text());
            self.ui.text("Click an era for its full board", x, y + 53.0, width, ty(12.0, 400), look.dim());
            y += 80.0;
            for era in &eras {
                let (name, at) = (field(era, "era"), rect(x, y, width, 62.0));
                y += 68.0;
                if !self.ui.sees(at) { continue; }
                let touch = self.ui.button(id(("board era", &name)), at);
                self.ui.fill(at, 12.0, white(if touch.over { 0.09 } else { 0.05 }));
                self.ui.text(&name, x + 12.0, at.y + 11.0, width - 24.0, ty(14.5, 700), look.text());
                let (first, own) = (format!("👑 {} · {}", field(era, "username"), grouped(plays(era))), field(&found["myEras"], &name));
                let own = format!("   You: {own}");
                let parts = [(first.as_str(), look.muted(), 400), (own.as_str(), look.accent(), 400)];
                self.ui.pieces(if own.len() > 8 { &parts } else { &parts[..1] }, x + 12.0, at.y + 43.0, width - 24.0, 12.5);
                if touch.clicked { self.nav.board_era = Some(name); self.ui.scroll_to(key, 0.0, true); }
            }
        }
        self.ui.unroll(key, y + moved - page.y + 20.0);
    }

    // ---- playlists ----

    /// The covers of a playlist: four of them, or the first one when there are fewer.
    fn playlist_art(&mut self, list: &Playlist, at: Rect, corner: f32) {
        let mut covers: Vec<(String, String)> = vec![];
        for song in &list.songs {
            let url = self.app.cover_of(&song.era, Some(song));
            if !url.is_empty() && !covers.iter().any(|c| c.1 == url) { covers.push((song.era.clone(), url)); }
            if covers.len() == 4 { break; }
        }
        if covers.len() == 4 {
            let half = at.w / 2.0;
            for (n, (era, url)) in covers.iter().enumerate() { self.ui.cover(era, url, rect(at.x + (n % 2) as f32 * half, at.y + (n / 2) as f32 * half, half, half), 0.0); }
        } else if let Some((era, url)) = covers.first() { self.ui.cover(era, url, at, corner); }
        else { let dim = self.ui.look.dim(); self.ui.fill(at, corner, white(0.08)); self.ui.icon("note", at, at.w * if at.w > 100.0 { 0.26 } else { 0.4 }, dim); }
    }
    pub fn playlist_row(&mut self, list: &Playlist, at: Rect, key: u64, tick: bool) -> bool {
        let look = self.ui.look;
        let touch = self.ui.button(key, at);
        if touch.over { self.ui.fill(at.inset(-8.0, 0.0), 6.0, white(0.05)); }
        self.playlist_art(list, rect(at.x, at.y + 9.0, 52.0, 52.0), 6.0);
        self.ui.text(&list.name, at.x + 64.0, at.y + 15.1, at.w - 100.0, ty(15.5, 500).space(-0.2), look.text());
        self.ui.text(&count(list.songs.len(), "song"), at.x + 64.0, at.y + 38.0, at.w - 100.0, ty(12.5, 400), look.muted());
        if tick { self.ui.icon("check", rect(at.right() - 28.0, at.y, 20.0, at.h), 20.0, look.accent()); }
        if self.app.playlists.last().is_none_or(|l| l.id != list.id) { self.ui.line(at.x, at.bottom() - 1.0, at.w, look.hair()); }
        touch.clicked
    }
    pub fn new_playlist(&mut self, song: Option<Arc<Song>>) {
        let text = if self.app.username.is_some() { "" } else { "Playlists are saved on this PC. Log in (Settings \u{203A} Account) to keep them safe and have them on every device." };
        self.nav.ask = Some(Ask { text: text.into(), ..Ask::name("New Playlist", "", "Create", move |screen, name| {
            let own = screen.app.make_playlist(&name, song.as_slice());
            match &song { Some(_) => { screen.nav.sheet = None; screen.app.say(format!("Added to {name}")); } None => { screen.go(Tab::Library); screen.nav.playlist = Some(own); } }
        }) });
    }
    fn library(&mut self, page: Rect) {
        if let Some(own) = self.nav.playlist.clone() { return self.playlist(page, &own); }
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, full) = (page.x + side, page.w - side * 2.0);
        let width = full.min(620.0);
        let key = id(("page", Tab::Library));
        let moved = self.ui.roll(key, page);
        let mut y = page.y - moved;
        let lists = self.app.playlists.clone();
        let sub = if lists.is_empty() { "Saved on this device".into() } else { format!("{} · {}", count(lists.len(), "playlist"), count(lists.iter().map(|l| l.songs.len()).sum(), "song")) };
        y += self.top(x, y, width, "Library", &sub, None).0;
        self.ui.label("Playlists", rect(x, y, 200.0, 32.0), ty(18.0, 700).space(-0.4), look.text());
        let new = rect(x + width - 74.6, y, 74.6, 32.0);
        let touch = self.ui.button(id("make playlist"), new);
        self.ui.fill(new, 16.0, look.soft().a(if touch.over { 1.5 } else { 1.0 }));
        self.ui.icon("plus", rect(new.x + 13.0, new.y, 14.0, 32.0), 14.0, look.accent());
        self.ui.label("New", rect(new.x + 32.0, new.y, 42.0, 32.0), ty(13.5, 700), look.accent());
        if touch.clicked { self.new_playlist(None); }
        y += 36.0;
        if lists.is_empty() { y += self.ui.empty("No playlists yet.\nMake one and add songs to it.", rect(x, y, width, 0.0)); }
        for list in &lists {
            let at = rect(x, y, full, 71.0);
            if self.ui.sees(at) && self.playlist_row(list, at, id(("library", &list.id)), false) { self.nav.playlist = Some(list.id.clone()); }
            y += 71.0;
        }
        if self.ui.link(id("got code"), x, y + 22.0, "Got a playlist code from a friend?", look.dim()).0.clicked {
            self.nav.ask = Some(Ask { text: "Enter the code your friend sent you.".into(), hint: "Six-character code".into(), ..Ask::name("Get a Shared Playlist", "", "Get", |screen, code| screen.app.get_shared(&code)) });
        }
        self.ui.unroll(key, y + moved - page.y + 60.0);
    }
    fn playlist(&mut self, page: Rect, own: &str) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let Some(list) = self.app.playlists.iter().find(|p| p.id == own).cloned() else { self.nav.playlist = None; return };
        if self.nav.adding { return self.add_songs(page, &list); }
        let key = id(("playlist", own));
        let moved = self.ui.roll(key, page);
        let mut y = page.y - moved;
        let (tall, back) = self.top(x, y, width, &list.name, &count(list.songs.len(), "song"), Some("Library"));
        if back { self.nav.playlist = None; }
        y += tall + 5.9;
        let art = rect(x, y, 190.0, 190.0);
        self.ui.shadow(art, 30.0, 18.0, 0.6);
        self.playlist_art(&list, art, 8.0);
        let (left, at, on) = (x + 208.0, y + 59.3, !list.songs.is_empty());
        let (play, w) = self.ui.pill(id("play list"), left, at, "Play", "play", true, on);
        let (mixed, _) = self.ui.pill(id("shuffle list"), left + w + 10.0, at, "Shuffle", "shuffle", false, on);
        if play.clicked { self.app.play_list(own, None, Some(false)); }
        if mixed.clicked { self.app.play_list(own, None, Some(true)); }
        let mut from = left;
        for (what, ink) in [("Add songs", look.muted()), ("Download", look.muted()), ("Share", look.muted()), ("Rename", look.muted()), ("Delete", Ink(0xFF7B7B, 1.0))] {
            let (touch, w) = self.ui.link(id(("tool", what)), from, at + 52.0, what, ink);
            from += w + 14.0;
            if !touch.clicked { continue; }
            let own = own.to_string();
            match what {
                "Add songs" => { self.nav.adding = true; self.ui.write(id(ADD), ""); }
                "Download" => self.app.download(&list.songs),
                "Share" => { let name = list.name.clone(); self.app.share(&own, move |app, code| { os::copy(&code); app.shared = Some((name, code)); }); }
                "Rename" => self.nav.ask = Some(Ask::name("Rename Playlist", &list.name, "Save", move |screen, name| screen.app.rename_playlist(&own, &name))),
                _ => self.nav.ask = Some(Ask { danger: true, value: None, text: format!("\"{}\" will be removed from this device.", list.name), ..Ask::name("Delete Playlist?", "", "Delete", move |screen, _| { screen.nav.playlist = None; screen.app.delete_playlist(&own); }) }),
            }
        }
        y += 200.0;
        if list.songs.is_empty() { y += self.ui.empty("No songs in here yet.", rect(x, y, width, 0.0)); }
        let tops: Vec<f32> = (0..list.songs.len()).map(|n| y + n as f32 * ROW).collect();
        let mut moves = None;
        for (n, song) in list.songs.iter().enumerate() {
            let at = rect(x - 10.0, tops[n], width + 20.0, ROW);
            let dragged = self.drag.is_some_and(|d| d.0 == key && d.1 == n);
            if !dragged && !self.ui.sees(at) { continue; }
            let (by, done) = self.dragging(key, n, rect(0.0, 0.0, 0.0, 0.0), &tops, ROW, key, page);
            moves = moves.or(done);
            let did = self.song_row(at.moved(0.0, by), id((key, n)), Row { song, number: Some(n + 1), cover: false, era: true, end: End::Menu, playlist: Some(own), drag: true });
            // the grip lies over the row
            let (_, done) = self.dragging(key, n, rect(at.x + 4.0, at.y, 34.0, ROW), &tops, ROW, key, page);
            moves = moves.or(done);
            if did == Did::Play { self.app.play_list(own, Some(song), None); }
        }
        if let Some((from, to)) = moves { self.app.move_in_playlist(own, from, to); }
        y += list.songs.len() as f32 * ROW;
        self.ui.unroll(key, y + moved - page.y + 48.0);
    }
    fn add_songs(&mut self, page: Rect, list: &Playlist) {
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let (tall, back) = self.top(x, page.y, width, "Add Songs", &list.name, Some(&list.name));
        if back { self.nav.adding = false; }
        let mut y = page.y + tall;
        self.ui.search_field(id(ADD), rect(x, y, width.min(520.0), 42.0), "Find songs to add");
        y += 50.0;
        let words = self.ui.typed(id(ADD)).trim().to_lowercase();
        let found: Songs = self.app.visible.iter().filter(|s| words.is_empty() || s.name.to_lowercase().contains(&words)).take(300).cloned().collect();
        if found.is_empty() { self.ui.empty("No songs found.", rect(x, y, width, 0.0)); return; }
        let moved = self.ui.roll(id("adding"), rect(page.x, y, page.w, page.bottom() - y));
        for (n, song) in found.iter().enumerate() {
            let at = rect(x - 10.0, y + n as f32 * TALL - moved, width + 20.0, TALL);
            if !self.ui.sees(at) { continue; }
            match self.song_row(at, id(("adding", n)), Row { song, number: None, cover: true, era: true, end: End::Add, playlist: Some(&list.id), drag: false }) { Did::Play => self.app.play(song), Did::Add => self.app.add_to_playlist(&list.id, song), _ => {} }
        }
        self.ui.unroll(id("adding"), found.len() as f32 * TALL + 48.0);
    }

    // ---- up next ----

    fn queue(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let mut y = page.y + self.top(x, page.y, width, "Up next", "", None).0;
        let area = rect(page.x, y, page.w, page.bottom() - y);
        let key = id("queue");
        let moved = self.ui.roll(key, area);
        y -= moved;
        let head = |screen: &mut Screen, y: f32, text: &str| { screen.ui.text(&text.to_uppercase(), x, y, width - 200.0, ty(12.0, 800).space(0.9), look.muted()); };
        if let Some(song) = self.app.current.clone() {
            head(self, y + 4.0, "Now playing");
            self.song_row(rect(x - 10.0, y + 27.2, width + 20.0, TALL), id("now"), Row { song: &song, number: None, cover: true, era: true, end: End::Nothing, playlist: None, drag: false });
            y += 87.2;
        }
        let items = self.app.queue.items.clone();
        if items.is_empty() { y += self.ui.empty("Nothing up next.", rect(x, y, width, 0.0)); }
        let mut tops = vec![];
        for (n, item) in items.iter().enumerate() {
            if n == 0 || items[n - 1].origin != item.origin {
                let (source, shuffle) = (self.app.source(), self.app.queue.shuffle);
                let (text, note) = match item.origin {
                    Origin::Manual => ("Next in queue".into(), String::new()),
                    Origin::Playlist => (format!("Next from {source}"), if shuffle { "Shuffled" } else { "In order" }.into()),
                    Origin::Auto => ("Autoplay".to_string(), if !shuffle { "Next in order".into() } else if self.app.mixing.is_empty() { format!("Shuffled from {source}") } else { "Shuffled from your mix".into() }),
                };
                head(self, y + 16.0, &text);
                if note.is_empty() { if self.ui.link(id("clear queue"), x + width - 34.0, y + 15.4, "Clear", look.accent()).0.clicked { self.app.clear_manual(); } }
                else { self.ui.text(&note, x, y + 17.0, width, ty(11.0, 600).space(0.2).right(), look.dim()); }
                y += 39.2;
            }
            tops.push(y);
            y += TALL;
        }
        let (mut moves, mut act) = (None, None);
        for (n, item) in items.iter().enumerate() {
            let at = rect(x - 10.0, tops[n], width + 20.0, TALL);
            let dragged = self.drag.is_some_and(|d| d.0 == key && d.1 == n);
            if !dragged && !self.ui.sees(at) { continue; }
            let by = if dragged { let grip = self.drag.unwrap().2; self.ui.mouse.1 - grip - tops[n] } else { 0.0 };
            let did = self.song_row(at.moved(0.0, by), id((key, n)), Row { song: &item.song, number: Some(n), cover: true, era: true, end: End::Queue, playlist: None, drag: true });
            if did != Did::Nothing { act = Some((n, did)); }
            let (_, done) = self.dragging(key, n, rect(at.x + 4.0, at.y, 34.0, TALL), &tops, TALL, key, area);
            moves = moves.or(done);
        }
        if let Some((from, to)) = moves { self.app.move_in_queue(from, to); }
        match act { Some((n, Did::Play)) => self.app.play_at(n), Some((n, Did::Remove)) => self.app.remove_at(n), Some((n, Did::Next)) => { let song = items[n].song.clone(); self.app.play_next(&song); } _ => {} }
        self.ui.unroll(key, y + moved - area.y + 48.0);
    }

    // ---- lyrics ----

    fn lyrics(&mut self, page: Rect) {
        let look = self.ui.look;
        let style = self.app.lyrics_look.clone();
        let Some(song) = self.app.current.clone() else {
            let side = Screen::side(page);
            let tall = self.top(page.x + side, page.y, page.w - side * 2.0, "Lyrics", "", None).0;
            self.ui.empty("Play a song to see its lyrics.", rect(page.x + side, page.y + tall, page.w - side * 2.0, 0.0));
            return;
        };
        let side = ((page.w - if style.cover { 1480.0 } else { 1100.0 }) / 2.0).max(36.0);
        let size = match style.size.as_str() { "small" => 21.0, "large" => 42.0, _ => 30.0 };
        let across = page.w + 236.0;
        let left = (across * 0.3).clamp(200.0, 520.0);
        let gap = (across * 0.04).clamp(28.0, 72.0);
        let mut words = page.inset(side, 0.0);
        if style.cover { words = rect(words.x + left + gap, page.y, words.w - left - gap, page.h); }

        let key = id("lyrics page");
        let timed = self.app.words.timed.clone();
        // which line is sung, and where each one is
        let (main, below) = (ty(size, 700).wrap().rows(1.3), ty((size * 0.66).max(14.0), 500).wrap().rows(1.2));
        let head = if style.cover { 46.2 } else { self.top(0.0, 0.0, 0.0, "", "", None).0 + 61.0 - 14.0 };
        let wide = words.w * 0.92;
        let (time, mut tops, mut y) = (self.app.lyric_time(), vec![], head + 14.0 + 44.0 + 14.0);
        let now = timed.as_ref().and_then(|t| line_at(&t.rows, time));
        // the page sets off a moment before the line does, so the line is in place when it starts
        let ahead = timed.as_ref().and_then(|t| line_at(&t.rows, time + 0.3));
        if let Some(timed) = &timed {
            for row in &timed.rows {
                let mut tall = 14.0;
                if !row.main.is_empty() { tall += self.ui.measure(&row.main, main, wide).1; }
                if !row.adlibs.is_empty() { tall += self.ui.measure(&adlib_line(row), below, wide).1; }
                tops.push((y, tall.max(44.0)));
                y += tall.max(44.0);
            }
            let to = tops.get(ahead.unwrap_or(0)).map_or(0.0, |t| t.0 + t.1 / 2.0 - page.h / 2.0).max(0.0);
            let new = self.following.version != self.app.words.version;
            // someone reading ahead is left alone
            let reading = self.ui.wheeled.elapsed() < Duration::from_secs(4);
            if new { self.ui.scroll_to(key, to, true); self.following.line = ahead; self.following.version = self.app.words.version; self.ui.again = true; }
            else if self.following.line != ahead { self.following.line = ahead; if !reading { self.ui.glide_to(key, to); } }
        }
        let moved = self.ui.roll(key, page);

        if style.cover {
            // stays where it is while the words go by
            let tall = page.h + 88.0 - 150.0;
            let art = left.min(page.h + 88.0 - 330.0).max(120.0);
            let (title, producers) = split_heading(&song, &self.app.titles);
            let big = ty((across * 0.02).clamp(22.0, 34.0), 800).wrap().rows(1.2);
            let lines = [producers, self.app.artist_of(&song), song.era.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
            let small = ty(17.0, 400).wrap();
            let (one, two) = (self.ui.measure(&title, big, left).1, self.ui.measure(&lines, small, left).1);
            let at = rect(page.x + side, page.y + (28.0 - moved).max(0.0) + (tall - art - 22.0 - one - 6.0 - two) / 2.0, art, art);
            let url = self.app.cover_of(&song.era, Some(&song));
            self.ui.cover(&song.era, &url, at, 10.0);
            self.move_cover(&song.artist, &song.era, at, 10.0);
            self.ui.text(&title, at.x, at.bottom() + 22.0, left, big, look.text());
            self.ui.text(&lines, at.x, at.bottom() + 28.0 + one, left, small, look.muted());
        } else { self.top(words.x, page.y - moved, words.w, "Lyrics", "", None); }

        let (note, credit, link, retry, plain) = (self.app.words.note.clone(), self.app.words.credit.clone(), self.app.words.link.clone(), self.app.words.can_retry, self.app.words.plain.clone());
        let start = page.y - moved;
        if !note.is_empty() && plain.is_empty() && timed.is_none() {
            // nothing to read: a line in the middle
            let mut y = start + if style.cover { 28.0 } else { 74.5 } + 26.0;
            y += self.ui.text(&note, words.x, y, words.w, ty(14.0, 400).wrap().rows(1.55).middle(), look.dim()).1 + 12.0;
            if retry && self.ui.small_button(id("lyrics again"), words.x + words.w / 2.0 + 41.0, y + 16.0, "Try again") { self.app.retry_lyrics(); }
            if let Some(link) = link { let t = ty(14.0, 400); let w = self.ui.measure("Open on Genius", t, 300.0).0; if self.ui.link(id("genius"), words.x + (words.w - w) / 2.0, y + if retry { 44.0 } else { 0.0 }, "Open on Genius", look.accent()).0.clicked { os::open_in_browser(&link); } }
            self.ui.unroll(key, page.h);
            return;
        }
        // whose words these are
        let spot = rect(words.x, start + 30.2, words.w, 16.2);
        if style.cover {
            if let Some(link) = &link { let text = format!("{credit} \u{2197}"); let w = self.ui.measure(&text, ty(13.0, 600), 300.0).0; if self.ui.link(id("source"), spot.right() - w, spot.y, &text, look.accent()).0.clicked { os::open_in_browser(link); } }
            else { self.ui.ending(&credit, spot, ty(12.0, 400).space(0.4), look.dim()); }
        } else {
            let top = start + head - 46.0 - 13.0;
            let url = self.app.cover_of(&song.era, Some(&song));
            self.ui.cover(&song.era, &url, rect(words.x, top, 46.0, 46.0), 8.0);
            let heading = self.app.heading(&song);
            self.ui.text(&heading, words.x + 58.0, top + 4.0, words.w - 200.0, ty(15.0, 700).space(-0.2), look.text());
            let artist = self.app.artist_of(&song);
            self.ui.text(&artist, words.x + 58.0, top + 26.0, words.w - 200.0, ty(12.5, 400), look.dim());
            self.ui.ending(&credit, rect(words.x, top, words.w, 46.0), ty(12.0, 400).space(0.4), look.dim());
            self.ui.line(words.x, start + head - 1.0, words.w, white(0.08));
        }
        let Some(timed) = timed else {
            let mut y = start + head + 14.0;
            if !note.is_empty() { y += self.ui.text(&note, words.x, y, words.w, ty(14.0, 400).wrap(), look.muted()).1 + 14.0; }
            y += self.ui.text(&plain, words.x, y, words.w.min(720.0), ty((size * 0.74).max(15.5), 400).wrap().rows(1.62), look.text()).1;
            self.ui.unroll(key, y + moved - page.y + if style.cover { page.h * 0.35 } else { 58.0 });
            return;
        };
        // earlier and later, for a file that starts at another moment
        let shift = self.app.words.shift;
        let bar = start + head + 14.0;
        let label = if shift == 0.0 { "Synced".into() } else { format!("Synced, {:.1}s {}", shift.abs(), if shift > 0.0 { "earlier" } else { "later" }) };
        self.ui.label(&label, rect(words.x, bar, 300.0, 44.0), ty(14.0, 400), look.muted());
        let mut right = words.right();
        for (name, by) in [("Later", -0.5), ("Earlier", 0.5)] {
            let w = self.ui.measure(name, ty(14.0, 400), 100.0).0 + 28.0;
            let at = rect(right - w, bar, w, 44.0);
            let touch = self.ui.button(id(name), at);
            self.ui.fill(at, 8.0, white(if touch.over { 0.13 } else { 0.09 }));
            self.ui.label(name, at, ty(14.0, 400).middle(), look.text());
            if touch.clicked { self.app.nudge(by); }
            right -= w + 8.0;
        }
        let mut spark = None;
        for (n, row) in timed.rows.iter().enumerate() {
            let at = rect(words.x, start + tops[n].0, wide, tops[n].1);
            if !self.ui.sees(at) { continue; }
            let touch = self.ui.button(id((key, n)), at);
            let on = now == Some(n) && !rests(&timed.rows, n, time);
            let soft = |part: f32| part * part * (3.0 - 2.0 * part);
            // the line being sung is a little larger, and the one after it a little brighter than the rest
            let grown = soft(self.ui.fade_over(id((key, n, "now")), on, 0.5));
            let near = soft(self.ui.fade_over(id((key, n, "next")), on || n == now.map_or(0, |now| now + 1), 0.5));
            if grown > 0.0 { self.ui.p.grow(1.0 + 0.08 * grown, (at.x, at.middle())); }
            let mut y = at.y + 7.0;
            if !row.main.is_empty() {
                let (layout, (_, h)) = self.ui.layout(&row.main, main, wide);
                if on {
                    let (rows, edge) = self.ui.p.unrolled(&layout, letters(row, time) as f32);
                    let long: f32 = rows.iter().map(|r| r.0).sum::<f32>().max(1.0);
                    let edge = edge + long * (beyond(row, time) as f32).min(0.19);
                    let (mut before, mut top) = (0.0, 0.0);
                    for (w, line) in rows {
                        let from = at.x - before;
                        let spot = |s: f32| from + edge + s * long;
                        let brush = if style.shimmer { self.ui.p.slope((spot(-0.182), 0.0), (spot(0.202), 0.0), &[(0.0, look.accent()), (0.3125, Ink::from(WHITE)), (0.625, Ink::from(WHITE)), (1.0, look.muted())]).ok() } else { None };
                        self.ui.push(rect(at.x - 4.0, y + top, wide * 1.1, line));
                        match &brush { Some(brush) => self.ui.p.put_with(&layout, at.x, y, brush), None => self.ui.p.put(&layout, at.x, y, look.accent()) }
                        self.ui.pop();
                        if edge < long && edge >= before && edge <= before + w { spark = Some((at.x + (edge - before) * 1.08, at.middle() + (y + top + (line - size * 0.72) / 2.0 - 3.0 - at.middle()) * 1.08)); }
                        before += w;
                        top += line;
                    }
                } else {
                    let (dim, muted) = (look.dim(), look.muted());
                    self.ui.p.put(&layout, at.x, y, if touch.over { look.text() } else { Ink(dim.0, dim.1 + (muted.1 - dim.1) * near) });
                    // the light fades when the line is over
                    if grown > 0.0 { self.ui.p.put(&layout, at.x, y, look.accent().a(grown)); }
                }
                y += h;
            }
            if !row.adlibs.is_empty() {
                // lit one after another
                let said = if on { row.adlibs.iter().filter(|a| a.t <= time).count() } else { 0 };
                let (layout, _) = self.ui.layout(&adlib_line(row), below, wide);
                self.ui.p.put(&layout, at.x, y, look.dim());
                if said == row.adlibs.len() { self.ui.p.put(&layout, at.x, y, look.accent()); }
                else if said > 0 {
                    let units: usize = row.adlibs[..said].iter().map(|a| a.text.encode_utf16().count() + 1).sum();
                    let (x, top, line) = self.ui.p.letter(&layout, units as u32 - 1);
                    for part in [rect(at.x, y, wide, top), rect(at.x, y + top, x, line)] { if part.h > 0.0 { self.ui.push(part); self.ui.p.put(&layout, at.x, y, look.accent()); self.ui.pop(); } }
                }
            }
            if grown > 0.0 { self.ui.p.grow(1.0, (0.0, 0.0)); }
            if touch.clicked { let to = self.app.from_file(row.t - self.app.words.shift); self.ui.wheeled = self.ui.start; self.app.seek(to); }
        }
        if style.sparks { self.sparks(page, spark); }
        self.ui.unroll(key, y + if style.cover { self.ui.size.1 * 0.35 + 58.0 } else { 58.0 });
        if self.app.playing() { self.ui.again = true; }
    }
    fn sparks(&mut self, area: Rect, spot: Option<(f32, f32)>) {
        let now = self.ui.now;
        let some = |from: f32, to: f32| from + (to - from) * crate::rules::text::random(1000) as f32 / 1000.0;
        if let Some((x, y)) = spot.filter(|_| self.app.playing()) && self.following.sparks.last().is_none_or(|s| now.duration_since(s.born).as_secs_f32() > 0.05) {
            self.following.sparks.push(Spark { x, y, size: some(0.9, 1.8), vx: some(-36.0, 24.0), vy: some(-100.0, -50.0), born: now });
        }
        self.following.sparks.retain(|s| { let age = now.duration_since(s.born).as_secs_f32(); s.y + s.vy * age + 260.0 * age * age < area.bottom() });
        for s in &self.following.sparks {
            let age = now.duration_since(s.born).as_secs_f32();
            self.ui.fill(rect(s.x + s.vx * age - s.size, s.y + s.vy * age + 260.0 * age * age - s.size, s.size * 2.0, s.size * 2.0), s.size, white(0.85 + 0.15 * (age * 33.0).sin()));
        }
        if !self.following.sparks.is_empty() { self.ui.again = true; }
    }
}
fn adlib_line(row: &crate::rules::lyrics::Row) -> String { row.adlibs.iter().map(|a| a.text.as_str()).collect::<Vec<_>>().join(" ") }
