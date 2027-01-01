//! The windows over a page: the song menu, song info, the trackers, the account, questions; and the settings.

use super::{app::{Artist, count, money}, look::{RED, PINK, over}, os, parts::white, screens::{Over, Screen, Tab}, ui::{Rect, id, rect}};
use crate::{paint::{Ink, ty}, rules::{song::Song, titles::list_title}, update::Status};
use std::sync::Arc;

#[derive(Clone)]
pub enum Sheet { Artists, Account, Info(Arc<Song>), AddTo(Arc<Song>), Tracker(Option<Artist>), Menu(Arc<Song>, Option<String>), Report(Option<Arc<Song>>), Tone }

/// A small window in the middle: a name to type, a question, or a notice.
pub struct Ask {
    pub title: String,
    pub text: String,
    /// what the box starts with; None when there is nothing to type
    pub value: Option<String>,
    pub hint: String,
    pub button: String,
    pub no: String,
    pub danger: bool,
    pub pink: bool,
    pub icon: &'static str,
    pub run: Box<dyn FnOnce(&mut Screen, String)>,
    pub started: bool,
    /// what came in and what is needed
    pub goal: Option<(f64, f64)>,
    /// "Don't show this again", and whether it is ticked
    pub tick: Option<bool>,
}
impl Ask {
    pub fn name(title: &str, value: &str, button: &str, run: impl FnOnce(&mut Screen, String) + 'static) -> Ask {
        Ask { title: title.into(), text: String::new(), value: Some(value.into()), hint: "Playlist name".into(), button: button.into(), no: "Cancel".into(), danger: false, pink: false, icon: "", run: Box::new(run), started: false, goal: None, tick: None }
    }
}
/// How tall a row of the settings with a note is.
const NOTED: f32 = 60.8;
/// The dark strip between two parts of the small menu.
const GAP: &str = "gap";
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Mode { #[default] Login, New, Password, Delete }
#[derive(Default)]
pub struct Forms { pub mode: Mode, edit: bool, tabs: Vec<u64>, tracker: Option<Option<String>>, with_song: bool, wrong: String, waiting: bool }

const DARK: Ink = Ink(0, 0.55);

impl Screen {
    pub fn ask_donate(&mut self) {
        let Some(donate) = self.app.donate.clone() else { return };
        let (url, goal) = (donate.url, (donate.cost > 0.0).then_some((donate.raised, donate.cost)));
        self.nav.ask = Some(Ask { value: None, text: donate.text, goal, pink: true, icon: "heart", no: "Not now".into(), ..Ask::name("Help keep the site up", "", "Donate", move |_, _| os::open_in_browser(&url)) });
    }
    /// Escape, or a click beside: the topmost thing goes away. Says whether there was one.
    pub fn close_top(&mut self) -> bool {
        if self.cutter.is_some() { self.close_cutter(); return true; }
        if self.wrapped.is_some() { self.close_wrapped(); return true; }
        if self.ui.picking.is_some() { self.ui.close_picking(); } else if self.ui.choices.is_some() { self.ui.choices = None; } else if self.editor.is_some() { self.close_editor(false); } else if self.nav.ask.is_some() { self.nav.ask = None; } else if self.nav.sheet.is_some() { self.close_sheet(); } else if self.nav.live.is_some() { self.end_live(); } else if self.nav.menu { self.nav.menu = false; } else if self.nav.over != Over::None { self.nav.over = Over::None; } else { return false; }
        self.ui.again = true;
        true
    }
    fn close_sheet(&mut self) {
        if matches!(self.nav.sheet, Some(Sheet::Account | Sheet::Tracker(_))) {
            for name in ["user", "pass", "next", "again", "tracker name", "tracker link"] { self.ui.drop_field(id(name)); }
            for n in std::mem::take(&mut self.forms.tabs) { self.ui.drop_field(id(("tab name", n))); self.ui.drop_field(id(("tab link", n))); }
        }
        self.ui.drop_field(id("find artist"));
        self.nav.sheet = None;
        self.forms = Forms::default();
        self.app.wrong.clear();
    }

    pub fn sheets(&mut self) {
        // a shared playlist's code, when it has come
        if let Some((name, code)) = self.app.shared.take() { self.nav.ask = Some(Ask { value: None, no: String::new(), text: format!("Anyone with this code can add \"{name}\" to their playlists. The code is copied."), ..Ask::name(&code, "", "Done", |_, _| {}) }); }
        if let Some(sheet) = self.nav.sheet.clone() {
            let wide = match sheet { Sheet::Artists => 380.0, Sheet::Info(_) => 440.0, Sheet::Menu(..) => 360.0, Sheet::Tone => 520.0, _ => 400.0 };
            let (w, h) = self.ui.size;
            let key = match &sheet { Sheet::Artists => 1, Sheet::Account => 2, Sheet::Info(_) => 3, Sheet::AddTo(_) => 4, Sheet::Tracker(_) => 5, Sheet::Menu(..) => 6, Sheet::Report(_) => 7, Sheet::Tone => 8 };
            let known = self.tall.get(&key).copied();
            let tall = known.unwrap_or(400.0).min(if matches!(sheet, Sheet::Artists | Sheet::Menu(..)) { h - 64.0 } else { h * 0.8 });
            let beside = self.ui.cover_page(DARK, 4.0);
            let at = rect(((w - wide) / 2.0).round(), ((h - tall) / 2.0).round(), wide, tall);
            let ground = self.ui.look.sheet;
            self.ui.shadow(at, 40.0, 20.0, 0.8);
            self.ui.fill(at, 18.0, ground);
            self.ui.touch(id("sheet"), at);
            if matches!(sheet, Sheet::Artists) { self.ui.grabber(at); }
            self.ui.push(at.inset(1.0, 1.0));
            let inside = match sheet {
                Sheet::Artists => { self.artists(at); h }
                Sheet::Account => self.rolled(at, "Account", "", Screen::account),
                Sheet::Info(song) => self.rolled(at, "Song info", "", move |s, x, y, w| s.info(&song, x, y, w)),
                Sheet::AddTo(song) => self.rolled(at, "Add to playlist", "", move |s, x, y, w| s.add_to(&song, x, y, w)),
                Sheet::Tracker(artist) => self.rolled(at, if artist.is_none() { "Add a Tracker" } else { "Edit Tracker" }, "Only you see trackers you add", move |s, x, y, w| s.tracker(artist.as_ref(), x, y, w)),
                Sheet::Tone => self.rolled(at, "Sound", "", Screen::tone_sheet),
                Sheet::Menu(song, list) => self.song_menu(at, &song, list),
                Sheet::Report(song) => self.rolled(at, "Report a problem", "", move |s, x, y, w| s.report(song.as_ref(), x, y, w)),
            };
            self.ui.pop();
            let hair = self.ui.look.hair();
            self.ui.border(at, 18.0, hair);
            if known.is_none_or(|k| (k - inside).abs() > 0.5) { self.tall.insert(key, inside); self.ui.again = true; }
            if beside.clicked { self.close_sheet(); }
        }
        if let Some(ask) = self.nav.ask.take() { self.question(ask); }
    }
    /// A window with a title and a cross, and what is in it under that. Gives how tall it wants to be.
    fn rolled(&mut self, at: Rect, title: &str, sub: &str, inside: impl FnOnce(&mut Screen, f32, f32, f32) -> f32) -> f32 {
        let look = self.ui.look;
        // the title goes along with the rest
        let key = id(("sheet", title));
        let area = rect(at.x, at.y + 1.0, at.w, at.h - 2.0);
        let at = at.moved(0.0, -self.ui.roll(key, area));
        self.ui.grabber(at);
        self.ui.label(title, rect(at.x + 21.0, at.y + 30.2, at.w - 90.0, 29.7), ty(22.0, 700).space(-0.5), look.text());
        if self.ui.round_button(id("close sheet"), (at.right() - 37.0, at.y + 45.1), 32.0, "close", 15.0, look.muted(), look.surface_high(), "Close").clicked { self.close_sheet(); }
        let mut top = 72.0;
        if !sub.is_empty() { self.ui.capitals(sub, at.x + 21.0, at.y + 66.0, at.w - 42.0); top += 22.2; }
        let tall = top + inside(self, at.x + 21.0, at.y + top, at.w - 42.0) + 25.0;
        self.ui.unroll(key, tall - 2.0);
        tall
    }

    fn question(&mut self, mut ask: Ask) {
        let look = self.ui.look;
        let beside = self.ui.cover_page(Ink(0, 0.58), 8.0);
        let (w, h) = self.ui.size;
        let t = ty(13.5, 400).wrap().middle().rows(1.45);
        let words = if ask.text.is_empty() { 0.0 } else { self.ui.measure(&ask.text, t, 278.0).1 };
        let title = ty(17.0, 700).space(-0.3).wrap().middle();
        let head = self.ui.measure(&ask.title, title, 278.0).1 + 8.0;
        let tall = 23.0 + if ask.icon.is_empty() { 0.0 } else { 57.0 } + head + words + if ask.value.is_some() { 62.0 } else { 0.0 } + if ask.goal.is_some() { 45.9 } else { 0.0 } + if ask.tick.is_some() { 76.0 } else { 16.0 } + 46.0 + 19.0;
        let at = rect(((w - 320.0) / 2.0).round(), ((h - tall) / 2.0).round(), 320.0, tall);
        self.ui.shadow(at, 60.0, 24.0, 0.8);
        self.ui.fill(at, 20.0, Ink(look.dialog, 0.94));
        self.ui.border(at, 20.0, white(0.12));
        self.ui.touch(id("question"), at);
        let mut y = at.y + 23.0;
        if !ask.icon.is_empty() {
            let spot = rect(at.x + 138.0, y, 44.0, 44.0);
            self.ui.fill(spot, 22.0, if ask.pink { PINK.a(0.16) } else { look.soft() });
            self.ui.icon(ask.icon, spot, 24.0, if ask.pink { PINK } else { look.accent() });
            y += 57.0;
        }
        self.ui.text(&ask.title, at.x + 21.0, y, 278.0, title, look.text());
        y += head;
        if words > 0.0 { self.ui.text(&ask.text, at.x + 21.0, y, 278.0, t, look.muted()); y += words; }
        if let Some((raised, cost)) = ask.goal {
            let small = ty(12.5, 400);
            self.ui.text("This month", at.x + 21.0, y + 16.0, 100.0, small, look.muted());
            let (have, of) = (money(raised), format!(" of {}", money(cost)));
            let wide = self.ui.measure(&have, ty(12.5, 700), 100.0).0 + self.ui.measure(&of, small, 100.0).0;
            self.ui.pieces(&[(&have, look.text(), 700), (&of, look.muted(), 400)], at.right() - 21.0 - wide, y + 24.4, 140.0, 12.5);
            self.ui.fill(rect(at.x + 21.0, y + 39.8, 278.0, 6.0), 3.0, white(0.1));
            let part = (raised / cost).clamp(0.0, 1.0) as f32;
            if part > 0.0 { self.ui.fill(rect(at.x + 21.0, y + 39.8, 278.0 * part, 6.0), 3.0, PINK); }
            y += 45.9;
        }
        if let Some(on) = ask.tick {
            let row = rect(at.x + 21.0, y + 18.0, 278.0, 44.0);
            let touch = self.ui.button(id("not again"), row);
            self.ui.fill(row, 12.0, white(if touch.over { 0.09 } else { 0.06 }));
            let spot = rect(row.x + 12.0, row.y + 11.0, 22.0, 22.0);
            if on { self.ui.fill(spot, 6.0, look.accent()); self.ui.icon("check", spot, 13.0, look.ink); } else { self.ui.p.border(spot.d(), 6.0, 1.5, white(0.3)); }
            self.ui.label("Don't show this again", rect(row.x + 45.0, row.y, 220.0, 44.0), ty(13.5, 500).space(-0.1), look.text());
            if touch.clicked { ask.tick = Some(!on); self.ui.again = true; }
            y += 60.0;
        }
        let key = id("question box");
        if ask.value.is_some() {
            self.ui.input(key, rect(at.x + 21.0, y + 16.0, 278.0, 42.0), &ask.hint, false, 60, look.dialog);
            if !ask.started { let value = ask.value.clone().unwrap_or_default(); self.ui.write(key, &value); self.ui.focus(key); }
            y += 62.0;
        }
        ask.started = true;
        y += 16.0;
        let typed = self.ui.typed(key).trim().to_string();
        let on = ask.value.is_none() || !typed.is_empty();
        let ground = if ask.pink { (PINK, Ink(0x2A0510, 1.0)) } else if ask.danger { (Ink(0xFF5A5A, 1.0), Ink(0x240505, 1.0)) } else { (look.accent(), look.ink.into()) };
        let (left, wide) = if ask.no.is_empty() { (0.0, 278.0) } else { (144.0, 134.0) };
        let mut stay = !(beside.clicked && !ask.no.is_empty());
        self.ticked = ask.tick == Some(true);
        if left > 0.0 && self.ui.go(id("question no"), rect(at.x + 21.0, y, 134.0, 46.0), &ask.no.clone(), true, Some((white(0.1), look.text())), 12.0) { stay = false; }
        let yes = self.ui.go(id("question yes"), rect(at.x + 21.0 + left, y, wide, 46.0), &ask.button, true, Some(ground), 12.0);
        if yes && !on { self.ui.focus(key); }
        if on && (yes || std::mem::take(&mut self.entered)) { self.ui.drop_field(key); (ask.run)(self, typed); return; }
        if stay { self.nav.ask = Some(ask); } else { self.ui.drop_field(key); self.ui.again = true; }
    }
    /// The Enter key in a text box: does what the button under it does.
    pub fn enter(&mut self) { self.entered = true; self.ui.again = true; }

    // ---- what can be done with a song ----

    fn actions(&self, song: &Arc<Song>, list: Option<&str>, small: bool) -> Vec<(String, &'static str, bool)> {
        let on = self.app.current.as_ref() == Some(song);
        let playable = self.app.rules.playable(song);
        let mut all: Vec<(String, &'static str, bool)> = vec![("Song info".into(), "info", false)];
        let mut add = |text: &str, icon: &'static str| all.push((text.into(), icon, false));
        let own = song.artist.is_empty() || self.app.artist.as_ref().is_some_and(|a| a.key == song.artist);
        if playable && !on { add("Play next", "play_next"); add("Add to queue", "to_queue"); }
        add("Add to playlist", "add_to_playlist");
        if let Some(list) = list.and_then(|l| self.app.playlists.iter().find(|p| p.id == l)) { add(&format!("Remove from {}", list.name), "delete"); }
        let edit = self.app.can_edit(song).then(|| if self.app.is_edited(song) { "Change your edit" } else { "Edit song" });
        if !small { if let Some((text, icon)) = self.download_action(song) { add(text, icon); } if let Some(edit) = edit { add(edit, "scissors"); } }
        if !song.era.is_empty() && own { add(&if small { "Go to era".into() } else { format!("Go to {}", song.era) }, "eras"); }
        if small { add("Lyrics", "lyrics"); }
        add("Copy song link", "link");
        if small && self.app.can_scrobble() { add("Scrobble", "scrobble"); }
        if small {
            add("Sound", "sound");
            add("", GAP);
            if let Some(edit) = edit { add(edit, "scissors"); }
            if let Some((text, icon)) = self.download_action(song) { add(text, icon); }
            if !song.link.is_empty() || !song.original_link.is_empty() { add("Download (tagged)", "save"); }
        }
        if small && song.original_link.starts_with("http") { add("Direct download link", "open_out"); }
        if song.cell_link.starts_with("https://") { add("Open in tracker", "tracker"); }
        add("Report a problem", "flag");
        for one in &mut all { one.2 = one.1 == "delete"; }
        all
    }
    fn act(&mut self, icon: &str, song: &Arc<Song>, list: Option<&str>) {
        self.nav.sheet = None;
        self.nav.menu = false;
        match icon {
            "info" => self.nav.sheet = Some(Sheet::Info(song.clone())),
            "play_next" => self.app.play_next(song),
            "to_queue" => self.app.add_to_queue(song),
            "add_to_playlist" => self.nav.sheet = Some(Sheet::AddTo(song.clone())),
            "delete" => if let Some(list) = list { self.app.remove_from_playlist(list, song); },
            "eras" => self.show_song(song),
            "lyrics" => self.nav.over = Over::Lyrics,
            "link" => { let link = self.app.link(song); self.copied(&link, "Song link copied"); }
            "scrobble" => self.app.scrobble(),
            "sound" => self.open_tone(),
            "scissors" => self.open_cutter(song),
            "save" => self.app.save_tagged(),
            "offline" => self.app.download(std::slice::from_ref(song)),
            "gone" => {
                let had = self.app.is_downloaded(song);
                self.app.remove_download(song);
                if had { let again = song.clone(); self.app.say_or("Download removed", "Undo", move |app| app.download(&[again])); }
            }
            "tracker" => os::open_in_browser(&song.cell_link),
            "open_out" => os::open_in_browser(&song.original_link),
            _ => self.nav.sheet = Some(Sheet::Report(Some(song.clone()))),
        }
        self.ui.again = true;
    }
    fn copied(&mut self, text: &str, say: &str) { let done = os::copy(text); self.app.say(if done { say } else { "Windows didn't let the app copy that. Try again." }); }
    /// The small one over the player bar.
    pub fn small_menu(&mut self) {
        let Some(song) = self.app.current.clone() else { self.nav.menu = false; return };
        let look = self.ui.look;
        if self.ui.cover_page(Ink(0, 0.0), 0.0).clicked { self.nav.menu = false; self.ui.again = true; return; }
        let all = self.actions(&song, None, true);
        let gap = |icon: &str| if icon == GAP { 6.0 } else { 46.0 };
        let long: f32 = all.iter().map(|a| gap(a.1)).sum();
        let bottom = self.ui.size.1 - 59.3;
        let tall = (long + 2.0).min(bottom - 12.0).min(460.0);
        let at = rect(self.dots.0 - 15.0, bottom - tall, 250.0, tall);
        self.ui.shadow(at, 46.0, 20.0, 0.75);
        self.ui.p.frost(at.d(), 14.0, 26.0);
        self.ui.fill(at, 14.0, Ink(look.dialog, 0.86));
        self.ui.border(at, 14.0, white(0.12));
        self.ui.wall(at);
        let key = id("small menu");
        let moved = self.ui.roll(key, at.inset(1.0, 1.0));
        let mut y = at.y + 1.0 - moved;
        for (n, (text, icon, _)) in all.iter().enumerate() {
            let row = rect(at.x + 1.0, y, 248.0, gap(icon));
            y += row.h;
            if *icon == GAP { self.ui.fill(row, 0.0, Ink(0, 0.22)); continue; }
            let touch = self.ui.button(id(("small", icon)), row);
            if touch.over { self.ui.fill(row, 0.0, white(0.07)); }
            if n > 0 && all[n - 1].1 != GAP { self.ui.line(row.x, row.y, row.w, white(0.08)); }
            self.ui.label(text, rect(row.x + 14.0, row.y, 195.0, row.h), ty(14.5, 500).space(-0.2), look.text());
            self.ui.slot_or(action_slot(icon), rect(row.right() - 31.0, row.y, 17.0, row.h), 17.0, look.accent());
            if touch.clicked { self.act(icon, &song, None); }
        }
        self.ui.unroll(key, long);
    }
    fn song_menu(&mut self, at: Rect, song: &Arc<Song>, list: Option<String>) -> f32 {
        let look = self.ui.look;
        let url = self.app.cover_of(&song.era, Some(song));
        let title = self.app.heading(song);
        let t = ty(15.0, 600).space(-0.2).wrap();
        let grown = self.ui.measure(&title, t, at.w - 106.0).1 - 20.25;
        self.ui.cover(&song.era, &url, rect(at.x + 21.0, at.y + 13.0 + (grown / 2.0).max(0.0), 52.0, 52.0), 6.0);
        self.ui.text(&title, at.x + 85.0, at.y + 18.9, at.w - 106.0, t, look.text());
        self.facts(song, at.x + 85.0, at.y + 50.3 + grown, at.w - 106.0, true);
        self.ui.line(at.x + 21.0, at.y + 79.0 + grown, at.w - 42.0, look.hair());
        let all = self.actions(song, list.as_deref(), false);
        let area = rect(at.x, at.y + 86.0 + grown, at.w, at.h - 87.0 - grown);
        let moved = self.ui.roll(id("song menu"), area);
        for (n, (text, icon, danger)) in all.iter().enumerate() {
            let row = rect(at.x + 21.0, area.y + n as f32 * 42.0 - moved, at.w - 42.0, 42.0);
            let touch = self.ui.button(id(("act", icon)), row);
            if touch.over { self.ui.fill(row, 10.0, white(0.06)); }
            self.ui.slot_or(action_slot(icon), rect(row.x + 10.0, row.y, 21.0, 42.0), 21.0, if *danger { RED } else { look.muted() });
            self.ui.label(text, rect(row.x + 45.0, row.y, row.w - 55.0, 42.0), ty(14.5, 500).space(-0.2), if *danger { RED } else { look.text() });
            if touch.clicked { self.act(icon, song, list.as_deref()); }
        }
        let tall = all.len() as f32 * 42.0;
        self.ui.unroll(id("song menu"), tall + 11.0);
        tall + 99.0 + grown
    }

    /// A heading and a card under it. Give the rows to `card` once their height is known.
    pub fn group(&mut self, title: &str, x: f32, y: f32, width: f32, tall: f32) -> f32 {
        let dim = self.ui.look.dim();
        let h = self.ui.text(&title.to_uppercase(), x + 4.0, y, width, ty(12.0, 700).space(0.6), dim).1;
        let surface = self.ui.look.surface();
        self.ui.fill(rect(x, y + h + 7.0, width, tall), 14.0, surface);
        y + h + 7.0
    }
    fn info(&mut self, song: &Arc<Song>, x: f32, mut y: f32, w: f32) -> f32 {
        let (look, start) = (self.ui.look, y);
        let url = self.app.cover_of(&song.era, Some(song));
        self.ui.cover(&song.era, &url, rect(x, y, 112.0, 112.0), 10.0);
        let (title, credits) = list_title(song, &self.app.titles);
        let big = ty(20.0, 700).space(-0.3).wrap().rows(1.25);
        let below = [credits, format!("{} · {}", self.app.artist_of(song), song.era)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        let small = ty(14.0, 400).wrap().rows(1.4);
        let (tall, more) = (self.ui.measure(&title, big, w - 128.0).1, self.ui.measure(&below, small, w - 128.0).1);
        let all = (tall + more + 5.0).max(112.0);
        let top = y + (all - tall - more - 5.0) / 2.0;
        self.ui.text(&title, x + 128.0, top, w - 128.0, big, look.text());
        self.ui.text(&below, x + 128.0, top + tall + 5.0, w - 128.0, small, look.muted());
        y += all + 18.0;
        if !song.notes.is_empty() {
            let t = ty(15.0, 400).wrap().rows(1.45);
            let h = self.ui.measure(&song.notes, t, w - 28.0).1;
            let top = self.group("Notes", x, y, w, h + 26.0);
            self.ui.text(&song.notes, x + 14.0, top + 13.0, w - 28.0, t, look.text());
            y = top + h + 26.0 + 18.0;
        }
        let facts: Vec<(&str, &str)> = [("Era", song.era.as_str()), ("Type", &song.kind), ("Quality", &song.quality), ("Available", &song.available_length), ("Length", &song.length), ("Date", &song.date), ("Section", &song.section)].into_iter().filter(|f| !f.1.is_empty()).collect();
        let t = ty(15.0, 400).wrap().right();
        let heights: Vec<f32> = facts.iter().map(|f| self.ui.measure(f.1, t, w - 130.0).1 + 25.0).collect();
        let mut row = self.group("Details", x, y, w, heights.iter().sum());
        for (n, (name, value)) in facts.iter().enumerate() {
            if n > 0 { self.ui.line(x + 14.0, row - 1.0, w - 28.0, white(0.06)); }
            self.ui.text(name, x + 14.0, row + 12.0, 100.0, ty(15.0, 400), look.text());
            self.ui.text(value, x + 116.0, row + 12.0, w - 130.0, t, look.muted());
            row += heights[n];
        }
        let links: Vec<(&str, &str)> = [(song.original_link.as_str(), "Open the file link"), (&song.cell_link, "Open in tracker")].into_iter().filter(|l| l.0.starts_with("http")).collect();
        if !links.is_empty() {
            row = self.group("Links", x, row + 18.0, w, links.len() as f32 * 48.0);
            for (n, (link, name)) in links.iter().enumerate() {
                let spot = rect(x + 14.0, row, w - 28.0, 48.0);
                let touch = self.ui.button(id(("info link", n)), spot);
                self.ui.label(name, spot, ty(15.0, 400), if touch.over { look.bright.into() } else { look.accent() });
                if n + 1 < links.len() { self.ui.line(spot.x, spot.bottom() - 1.0, spot.w, white(0.06)); }
                if touch.clicked { os::open_in_browser(link); }
                row += 48.0;
            }
        }
        row - start
    }
    fn add_to(&mut self, song: &Arc<Song>, x: f32, mut y: f32, w: f32) -> f32 {
        let (look, start) = (self.ui.look, y);
        let title = self.app.heading(song);
        y += self.ui.text(&title, x, y - 6.0, w, ty(13.0, 600).space(-0.1), look.muted()).1 + 6.0;
        let row = rect(x, y, w, 70.0);
        let touch = self.ui.button(id("add new"), row);
        if touch.over { self.ui.fill(row.inset(-8.0, 0.0), 6.0, white(0.05)); }
        let spot = rect(x, y + 9.0, 52.0, 52.0);
        self.ui.fill(spot, 6.0, look.surface_high());
        self.ui.icon("plus", spot, 22.0, look.accent());
        self.ui.label("New playlist", rect(x + 64.0, y, w, 70.0), ty(15.5, 500), look.text());
        if touch.clicked { self.new_playlist(Some(song.clone())); }
        y += 75.0;
        let lists = self.app.playlists.clone();
        if lists.is_empty() { y += self.ui.empty("No playlists yet.", rect(x, y, w, 0.0)); }
        for list in &lists {
            let at = rect(x, y, w, 71.0);
            if self.ui.sees(at) && self.playlist_row(list, at, id(("add to", &list.id)), list.songs.contains(song)) { self.nav.sheet = None; self.app.add_to_playlist(&list.id, song); }
            y += 71.0;
        }
        y - start
    }

    // ---- trackers ----

    fn artists(&mut self, at: Rect) {
        let look = self.ui.look;
        self.ui.label("Trackers", rect(at.x + 21.0, at.y + 30.2, 200.0, 29.7), ty(22.0, 700).space(-0.5), look.text());
        let edit = self.forms.edit;
        let text = if edit { "Done" } else { "Edit" };
        let wide = self.ui.measure(text, ty(13.0, 600), 100.0).0;
        if self.ui.link(id("edit artists"), at.right() - 67.0 - wide, at.y + 36.2, text, look.accent()).0.clicked { self.forms.edit = !edit; }
        if self.ui.round_button(id("close sheet"), (at.right() - 37.0, at.y + 45.1), 32.0, "close", 15.0, look.muted(), look.surface_high(), "Close").clicked { self.close_sheet(); }
        let mut y = at.y + 72.0;
        if edit {
            let mut x = at.x + 21.0;
            for (what, on) in [("+ Add your own tracker", true), ("Show removed", self.app.hidden_count() > 0), ("Reset order", true)] {
                if !on { continue; }
                let (touch, w) = self.ui.link(id(("artists", what)), x, y + 4.0, what, look.accent());
                x += w + 14.0;
                if touch.clicked { match what { "Show removed" => self.app.show_removed(), "Reset order" => self.app.reset_order(), _ => { self.close_sheet(); self.nav.sheet = Some(Sheet::Tracker(None)); return; } } }
            }
            y += 31.5;
        } else { let ground = id("find artist"); self.ui.search_field(ground, rect(at.x + 21.0, y, at.w - 42.0, 42.0), "Find an artist"); y += 46.0; }
        let words = if edit { String::new() } else { self.ui.typed(id("find artist")).trim().to_lowercase() };
        let all: Vec<Artist> = self.app.artists.iter().filter(|a| a.name.to_lowercase().contains(&words)).cloned().collect();
        let area = rect(at.x, y, at.w, at.bottom() - y - 1.0);
        let key = id("artist list");
        if all.is_empty() { self.ui.empty("No artists found.", rect(at.x + 21.0, y, at.w - 42.0, 0.0)); return; }
        let moved = self.ui.roll(key, area);
        let room = 338.0 - if edit { 134.0 } else { 50.0 };
        let small = ty(14.0, 400).wrap();
        let extra: Vec<f32> = all.iter().map(|a| if a.credits.is_empty() { 0.0 } else { self.ui.measure(&format!("Maintained by: {}", a.credits), small, room - 32.0).1 + 2.0 }).collect();
        let base = if edit { 78.0 } else { 66.8 };
        let (mut tops, mut talls, mut top) = (vec![], vec![], y - moved);
        for more in &extra { let tall = (66.8 + more).max(base); tops.push(top); talls.push(tall); top += tall; }
        for (n, artist) in all.iter().enumerate() {
            let row = rect(at.x + 11.0, tops[n], at.w - 22.0, talls[n]);
            let mut by = 0.0;
            if edit {
                let (moved, done) = self.dragging(key, n, rect(row.x + 10.0, row.y, 38.0, row.h), &tops, talls[n], key, area);
                by = moved;
                if let Some((from, to)) = done { self.app.move_artist(from, to); }
            }
            if !self.ui.sees(row.moved(0.0, by)) { continue; }
            let row = row.moved(0.0, by);
            let on = self.app.artist.as_ref().is_some_and(|a| a.key == artist.key);
            let touch = if edit { Default::default() } else { self.ui.button(id(("artist", &artist.key)), row) };
            if touch.over { self.ui.fill(row.inset(0.0, 1.0), 10.0, white(0.05)); }
            let photo = self.app.photos.get(&artist.key).cloned().unwrap_or_default();
            self.ui.cover(&artist.name, &photo, rect(row.x + 10.0, row.y + (row.h - 1.0 - 38.0) / 2.0, 38.0, 38.0), 19.0);
            let first = if self.app.first == artist.key { " · opens by default" } else { "" };
            let below = count(artist.sections.len(), "section") + first;
            let top = row.y + (row.h - 1.0 - 39.8 - extra[n]) / 2.0;
            self.ui.text(&artist.name, row.x + 60.0, top, room, ty(15.5, 500).space(-0.2), look.text());
            if extra[n] > 0.0 { self.ui.text(&format!("Maintained by: {}", artist.credits), row.x + 60.0, top + 22.9, room - 32.0, small, look.muted()); }
            self.ui.text(&below, row.x + 60.0, top + 22.9 + extra[n], room, ty(12.5, 400), look.muted());
            self.ui.line(row.x + 10.0, row.bottom() - 1.0, row.w - 20.0, look.hair());
            if edit {
                for (down, icon) in [(false, "up"), (true, "down")] {
                    let spot = rect(row.right() - 40.0, row.middle() - 26.0 + if down { 27.0 } else { 0.0 }, 30.0, 24.0);
                    let can = if down { n + 1 < all.len() } else { n > 0 };
                    let touch = if can { self.ui.button(id(("move artist", &artist.key, down)), spot) } else { Default::default() };
                    let part = if can { 1.0 } else { 0.28 };
                    self.ui.fill(spot, 7.0, look.surface().a(if touch.over { 1.8 } else { part }));
                    self.ui.border(spot, 7.0, look.hair().a(part));
                    self.ui.icon(icon, spot, 13.0, look.text().a(part));
                    if touch.clicked { self.app.move_artist(n, if down { n + 1 } else { n - 1 }); }
                }
                if self.ui.round_button(id(("remove artist", &artist.key)), (row.right() - 67.0, row.middle() - 0.5), 30.0, "remove", 15.0, RED, white(0.08), "Remove").clicked { self.app.remove_artist(artist); }
                if artist.custom() && self.ui.round_button(id(("edit artist", &artist.key)), (row.right() - 105.0, row.middle() - 0.5), 30.0, "edit", 15.0, look.muted(), Ink(0, 0.0), "Edit").clicked { self.close_sheet(); self.nav.sheet = Some(Sheet::Tracker(Some(artist.clone()))); break; }
            } else if on { self.ui.icon("check", rect(row.right() - 30.0, row.y, 20.0, row.h - 1.0), 20.0, look.accent()); }
            if touch.clicked {
                self.close_sheet();
                (self.nav.era, self.nav.tab, self.nav.over) = (None, Tab::Eras, Over::None);
                if !on { self.app.open(artist, "unreleased"); }
            }
        }
        self.ui.unroll(key, top + moved - y + 24.0);
    }
    fn tracker(&mut self, artist: Option<&Artist>, x: f32, mut y: f32, w: f32) -> f32 {
        let (look, start) = (self.ui.look, y);
        let key = artist.map(|a| a.key.clone());
        let fresh = self.forms.tracker.as_ref() != Some(&key);
        let address = |gid: &str| format!("https://docs.google.com/spreadsheets/d/{}/edit#gid={gid}", artist.map_or("", |a| &a.sheet));
        if fresh { self.forms.tracker = Some(key.clone()); self.forms.tabs = (0..artist.map_or(1, |a| a.sections.len()) as u64).collect(); }
        for (name, hint, limit) in [("tracker name", "e.g. Lil Tecca", 60), ("tracker link", "https://docs.google.com/spreadsheets/d/...", 400)] {
            self.ui.text(if limit == 60 { "Name" } else { "Google Sheet link" }, x, y, w, ty(13.0, 600), look.muted());
            self.ui.input_of(id(name), rect(x, y + 23.6, w, 44.3), hint, false, limit, look.sheet, 11.0, 15.0);
            y += 79.8;
        }
        y += self.ui.text("Open the tracker in Google Sheets and copy the address. For each tab you want (Unreleased, Released...), click that tab and copy the address again. It ends in gid= and a number.", x, y, w, ty(12.5, 400).wrap().rows(1.45), look.dim()).1 + 12.0;
        for (n, tab) in self.forms.tabs.clone().into_iter().enumerate() {
            let (name, link) = (id(("tab name", tab)), id(("tab link", tab)));
            self.ui.input_of(name, rect(x, y, 121.7, 44.3), "Tab name", false, 60, look.sheet, 11.0, 15.0);
            self.ui.input_of(link, rect(x + 129.7, y, w - 167.7, 44.3), "Link to that tab (ends in gid=...)", false, 400, look.sheet, 11.0, 15.0);
            if fresh { if let Some(one) = artist.and_then(|a| a.sections.get(n)) { self.ui.write(name, &one.name); self.ui.write(link, &address(&one.gid)); } else { self.ui.write(name, "Unreleased"); } }
            if self.ui.round_button(id(("tab gone", tab)), (x + w - 15.0, y + 22.1), 30.0, "remove", 11.0, RED, white(0.08), "Remove tab").clicked && self.forms.tabs.len() > 1 { self.forms.tabs.remove(n); self.ui.drop_field(name); self.ui.drop_field(link); }
            y += 52.3;
        }
        if fresh { let (name, link) = artist.map_or(Default::default(), |a| (a.name.clone(), address(&a.sections[0].gid))); self.ui.write(id("tracker name"), &name); self.ui.write(id("tracker link"), &link); }
        if self.ui.link(id("more tabs"), x, y + 16.0, "+ Add another tab", look.accent()).0.clicked { let new = self.forms.tabs.iter().max().map_or(0, |t| t + 1); self.forms.tabs.push(new); self.ui.again = true; }
        y += 77.5;
        let wrong = self.app.wrong.clone();
        y += self.ui.problem(&wrong, x, y, w);
        let busy = self.app.busy;
        let go = self.ui.go(id("save tracker"), rect(x, y, w, 46.3), if busy { "Checking the sheet..." } else { "Save tracker" }, !busy, None, 12.0);
        if (go || std::mem::take(&mut self.entered)) && !busy {
            let tabs: Vec<(String, String)> = self.forms.tabs.iter().map(|t| (self.ui.typed(id(("tab name", t))).into(), self.ui.typed(id(("tab link", t))).into())).collect();
            let (name, link) = (self.ui.typed(id("tracker name")).to_string(), self.ui.typed(id("tracker link")).to_string());
            self.app.add_tracker(&name, &link, &tabs, key);
            self.forms.waiting = true;
        } else if self.forms.waiting && !busy {
            self.forms.waiting = false;
            if self.app.wrong.is_empty() { self.close_sheet(); (self.nav.era, self.nav.tab, self.nav.over) = (None, Tab::Eras, Over::None); }
        }
        y + 46.3 - start
    }

    fn report(&mut self, song: Option<&Arc<Song>>, x: f32, mut y: f32, w: f32) -> f32 {
        let (look, start) = (self.ui.look, y);
        self.ui.big_input(id("report text"), rect(x, y, w, 141.9), "What went wrong?", 1500, look.sheet);
        self.ui.input(id("report contact"), rect(x, y + 151.9, w, 47.6), "Discord name, if you want an answer", false, 80, look.sheet);
        y += 209.5;
        // on unless it was turned off
        if let Some(song) = song {
            let on = !self.forms.with_song;
            let touch = self.ui.button(id("report song"), rect(x, y, w, 44.0));
            self.ui.check(rect(x, y + 12.0, 20.0, 20.0), on);
            let title = self.app.heading(song);
            self.ui.pieces(&[("Include the song: ", look.muted(), 400), (&title, look.text(), 700)], x + 32.0, y + 22.0, w - 32.0, 14.0);
            if touch.clicked { self.forms.with_song = on; }
            y += 54.0;
        }
        let what = format!("Also sends {}the app's version and your Windows version.", if self.app.username.is_none() { "" } else { "your username, " });
        y += self.ui.text(&what, x, y, w, ty(14.0, 400).wrap().rows(1.45), look.muted()).1 + 36.0;
        let wrong = if self.forms.wrong.is_empty() { self.app.wrong.clone() } else { self.forms.wrong.clone() };
        y += self.ui.problem(&wrong, x, y, w);
        let busy = self.app.busy;
        if (self.ui.go(id("send report"), rect(x, y, w, 46.3), if busy { "Sending..." } else { "Send report" }, !busy, None, 12.0) || std::mem::take(&mut self.entered)) && !busy {
            let (text, contact) = (self.ui.typed(id("report text")).trim().to_string(), self.ui.typed(id("report contact")).trim().to_string());
            self.forms.wrong.clear();
            if text.is_empty() { self.forms.wrong = "Write what went wrong first.".into(); }
            else { self.app.report(&text, &contact, song.filter(|_| !self.forms.with_song).cloned()); self.forms.waiting = true; }
        } else if self.forms.waiting && !busy {
            self.forms.waiting = false;
            if self.app.wrong.is_empty() { self.ui.write(id("report text"), ""); self.close_sheet(); }
        }
        y + 46.3 - start
    }

    fn account(&mut self, x: f32, mut y: f32, w: f32) -> f32 {
        let (look, start, mode) = (self.ui.look, y, self.forms.mode);
        let t = ty(14.0, 400).wrap().rows(1.45);
        let busy = self.app.busy;
        let plain = Some((white(0.08), look.text()));
        let red = Some((RED.a(0.14), RED));
        let who = self.app.username.clone();
        let mut to = None;
        let note = match (&who, mode) {
            (Some(_), Mode::Password) => "Changing your password logs you out everywhere else.".into(),
            (Some(_), Mode::Delete) => "This deletes your account, synced playlists, your saved design, synced edited songs and leaderboard spots for good. Playlists, edited songs and the design already on this PC stay here.".into(),
            (Some(who), _) => format!("Logged in as {who}. Your playlists, settings, design and edited songs follow you to any device you log in on. The songs you play are counted for the leaderboards and your yearly Wrapped."),
            (None, Mode::New) => "Pick a username. It shows on the leaderboards. No email needed.".into(),
            (None, _) => "Log in to get your playlists, settings, design and edited songs on this device.".into(),
        };
        if who.is_none() {
            for (n, (name, one)) in [("Log in", Mode::Login), ("Create account", Mode::New)].into_iter().enumerate() {
                let on = (mode == Mode::New) == (one == Mode::New);
                let half = (w - 6.0) / 2.0;
                if self.ui.go(id(("account", name)), rect(x + n as f32 * (half + 6.0), y, half, 37.0), name, true, Some(if on { (look.accent(), look.ink.into()) } else { (white(0.06), look.text()) }), 10.0) { to = Some(one); }
            }
            y += 51.0;
        }
        y += self.ui.text(&note, x, y, w, t, look.muted()).1 + 14.0;
        let boxes: &[(&str, &str, bool)] = match (&who, mode) {
            (Some(_), Mode::Password) => &[("pass", "Current password", true), ("next", "New password (8+ characters)", true), ("again", "New password again", true)],
            (Some(_), Mode::Delete) => &[("pass", "Password", true)],
            (Some(_), _) => &[],
            (None, Mode::New) => &[("user", "Username", false), ("pass", "Password (8+ characters)", true), ("again", "Type the password again", true)],
            (None, _) => &[("user", "Username", false), ("pass", "Password", true)],
        };
        for (name, hint, secret) in boxes { self.ui.input(id(name), rect(x, y, w, 47.0), hint, *secret, if *secret { 200 } else { 20 }, look.sheet); y += 57.0; }
        let wrong = if self.forms.wrong.is_empty() { self.app.wrong.clone() } else { self.forms.wrong.clone() };
        y += self.ui.problem(&wrong, x, y, w);
        let mut button = |screen: &mut Screen, text: &str, ground| { let hit = screen.ui.go(id(("account do", text)), rect(x, y, w, 46.0), text, !busy, ground, 12.0); y += 56.0; hit };
        let get = |screen: &Screen, name: &str| screen.ui.typed(id(name)).to_string();
        let entered = std::mem::take(&mut self.entered) && !busy;
        match (&who, mode) {
            (Some(_), Mode::Password) => {
                if button(self, "Change password", None) || entered {
                    self.forms.wrong.clear();
                    let (now, next) = (get(self, "pass"), get(self, "next"));
                    if next != get(self, "again") { self.forms.wrong = "The new passwords don't match.".into(); } else { self.app.change_password(&now, &next); self.forms.waiting = true; }
                }
                if button(self, "Back", plain) { to = Some(Mode::Login); }
            }
            (Some(_), Mode::Delete) => {
                if button(self, "Delete my account", red) { let word = get(self, "pass"); self.app.delete_account(&word); self.forms.waiting = true; }
                if button(self, "Back", plain) { to = Some(Mode::Login); }
            }
            (Some(_), _) => {
                if button(self, "Change password", plain) { to = Some(Mode::Password); }
                if button(self, "Log out", plain) { self.app.log_out(); }
                if button(self, "Delete account", red) { to = Some(Mode::Delete); }
            }
            (None, _) => {
                let new = mode == Mode::New;
                let text = match (busy, new) { (true, true) => "Creating...", (true, false) => "Logging in...", (false, true) => "Create account ", (false, false) => "Log in " };
                if button(self, text, None) || entered {
                    let (name, word) = (get(self, "user"), get(self, "pass"));
                    self.forms.wrong = if name.trim().is_empty() || word.is_empty() { "Type your username and password.".into() } else if new && word != get(self, "again") { "The passwords don't match.".into() } else { String::new() };
                    if self.forms.wrong.is_empty() { self.app.enter(&name, &word, new); self.forms.waiting = true; }
                }
                if new { self.ui.text("Forgotten passwords can't be reset by email, so keep it somewhere safe.", x, y - 2.0, w, ty(12.0, 400).wrap(), look.dim()); y += 32.0; }
            }
        }
        if self.forms.waiting && !busy && !self.app.busy {
            self.forms.waiting = false;
            if self.app.wrong.is_empty() { if who.is_none() || mode == Mode::Delete { self.close_sheet(); } else { to = Some(Mode::Login); } }
        }
        if let Some(to) = to { self.forms.mode = to; self.forms.wrong.clear(); self.app.wrong.clear(); for name in ["pass", "next", "again"] { self.ui.write(id(name), ""); } self.ui.again = true; }
        y - 10.0 - start
    }

    // ---- settings ----

    /// One row of a card. Gives whether it was clicked.
    pub fn set_row(&mut self, key: &str, x: f32, y: f32, w: f32, text: &str, note: &str, first: bool) -> bool {
        let look = self.ui.look;
        let at = rect(x, y, w, if key.starts_with("account") { 55.0 } else if note.is_empty() { 52.0 } else { NOTED });
        let touch = self.ui.button(id(("set", key)), at);
        if touch.over { self.ui.fill(at.inset(4.0, 3.0), 10.0, white(0.04)); }
        if !first { self.ui.line(x + 14.0, y - 1.0, w - 28.0, look.hair()); }
        if note.is_empty() { self.ui.label(text, rect(x + 14.0, y, w - 90.0, at.h - 1.0), ty(15.0, 500), look.text()); }
        else { self.ui.text(text, x + 14.0, y + 11.0, w - 90.0, ty(15.0, 500), look.text()); self.ui.text(note, x + 14.0, y + 33.25, w - 90.0, ty(12.0, 400).rows(1.3), look.dim()); }
        touch.clicked
    }
    pub fn settings(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = ((page.w - 1100.0) / 2.0).max(36.0);
        let (x, w) = (page.x + side, (page.w - side * 2.0).min(620.0));
        if let Some(part) = self.nav.custom { return self.customize(part, page, x, w); }
        let key = id("settings page");
        let moved = self.ui.roll(key, page);
        let mut y = page.y - moved + 28.0;
        self.ui.text("Settings", x, y, w, ty(30.0, 700).space(-0.8), look.text());
        y += 46.5;
        let arrow = |s: &mut Screen, y: f32, tall: f32| { let dim = s.ui.look.dim(); s.ui.slot_or("forward", rect(x + w - 29.0, y, 15.0, tall - 1.0), 15.0, dim) };
        let rules = self.app.rules;
        let style = self.app.lyrics_look.clone();
        let flags: [(&str, Vec<(&str, &str, &str, bool)>); 5] = [
            ("Account", vec![("account", "", "", false), ("wrapped", "Wrapped", "Your year in eras, artists and plays", false), ("trackerSeparateData", "Separate playlists per tracker", "", self.app.separate)]),
            ("Look", vec![("customize", "Customize", "Themes, colors, song titles and your own buttons", false)]),
            ("Listening", vec![("tone", "Sound", "Equalizer, mastering and one loudness for all songs", false), ("downloads", "Downloads and storage", "Songs that play without a connection", false)]),
            ("What shows up", vec![
                ("trackerHideSnippets", "Hide snippets", "Short clips never play or appear", rules.hide_snippets),
                ("trackerHidePartial", "Hide partial", "Songs with parts missing", rules.hide_partial),
                ("trackerHideReleased", "Hide released songs", "Leaves out older versions of songs that are on streaming", rules.hide_released),
                ("trackerShowUnavailable", "Show unavailable", "List songs that have no file, greyed out", rules.show_unavailable),
                ("emoji", "Emoji in titles", "", !self.app.titles.hide_emoji)]),
            ("Lyrics", vec![("cover", "Big cover", "Large cover art and title beside the lyrics", style.cover), ("size", "Text size", "", false), ("shimmer", "Shimmer", "White light that moves across the words", style.shimmer), ("sparks", "Falling sparks", "Small dots that fall from the words", style.sparks)]),
        ];
        for (title, rows) in flags {
            let tall = |r: &(&str, &str, &str, bool)| if r.0 == "account" { 55.0 } else if r.2.is_empty() { 52.0 } else { NOTED };
            y = self.group(title, x, y, w, rows.iter().map(tall).sum());
            for (n, row) in rows.iter().enumerate() {
                let (name, text, note, on) = *row;
                let label = if name == "account" { self.app.username.as_ref().map_or("Account".into(), |u| format!("Account · {u}")) } else { text.to_string() };
                let hit = self.set_row(name, x, y, w, &label, note, n == 0);
                match name {
                    "account" => { let text = if self.app.username.is_none() { "Log in" } else { "Manage" }; if self.ui.small_button(id("account button"), x + w - 14.0, y + 27.0, text) || hit { self.nav.sheet = Some(Sheet::Account); } }
                    "wrapped" => { arrow(self, y, NOTED); if hit { self.open_wrapped(); } }
                    "customize" => { arrow(self, y, NOTED); if hit { self.nav.custom = Some(super::customize::Part::Main); self.ui.forget(id(("customize", 0u8))); } }
                    "tone" => { arrow(self, y, NOTED); if hit { self.open_tone(); } }
                    "downloads" => { arrow(self, y, NOTED); if hit { self.go(Tab::Downloads); } }
                    "size" => {
                        let names = ["Small".to_string(), "Medium".into(), "Large".into()];
                        let n = ["small", "medium", "large"].iter().position(|s| *s == style.size).unwrap_or(1);
                        if let Some(n) = self.ui.plain_select(id("lyrics size"), x + w - 14.0, rect(x, y, w, 51.0), &names, n) { self.app.change_lyrics_look(|l| l.size = ["small", "medium", "large"][n].into()); }
                    }
                    _ => {
                        self.ui.switch(id(("set", name)), x + w - 58.0, y + (tall(row) - 1.0) / 2.0, on);
                        if hit { match name { "cover" => self.app.change_lyrics_look(|l| l.cover = !on), "shimmer" => self.app.change_lyrics_look(|l| l.shimmer = !on), "sparks" => self.app.change_lyrics_look(|l| l.sparks = !on), "emoji" => self.app.set_flag("trackerHideEmoji", on), _ => self.app.set_flag(name, !on) } }
                    }
                }
                y += tall(row);
            }
            y += 20.0;
        }
        // the tracker
        let credits = self.app.artist.as_ref().map(|a| a.credits.clone()).unwrap_or_default();
        let t = ty(13.0, 400).wrap().rows(1.5);
        let more = if credits.is_empty() { 0.0 } else { self.ui.measure(&credits, t, w - 28.0).1 + 51.0 };
        y = self.group("Tracker", x, y, w, 156.0 + more);
        self.set_row("start", x, y, w, "Open on start", "", true);
        let names: Vec<String> = self.app.artists.iter().map(|a| a.name.clone()).collect();
        let on = self.app.artists.iter().position(|a| a.key == self.app.first).unwrap_or(0);
        if let Some(n) = self.ui.plain_select(id("first tracker"), x + w - 14.0, rect(x, y, w, 51.0), &names, on) { let key = self.app.artists[n].key.clone(); self.app.start_with(&key); }
        arrow(self, y + 52.0, 52.0);
        if self.set_row("copy", x, y + 52.0, w, "Copy link to this tracker", "", false) { let link = self.app.tracker_link(); self.copied(&link, "Tracker link copied"); }
        arrow(self, y + 104.0, 52.0);
        if self.set_row("reload", x, y + 104.0, w, "Reload tracker", "", false) { self.app.refresh_artists(); self.app.load(); self.nav.over = Over::None; }
        if more > 0.0 { self.ui.line(x + 14.0, y + 155.0, w - 28.0, look.hair()); self.ui.text("Maintained by:", x + 14.0, y + 169.0, w, ty(15.5, 500), look.text()); self.ui.text(&credits, x + 14.0, y + 193.9, w - 28.0, t, look.muted()); }
        y += 176.0 + more;
        y = self.group("Last.fm", x, y, w, 55.0 + NOTED);
        let there = !self.app.scrobble_key.is_empty();
        let text = if self.app.scrobbler_ready == Some(false) { "Not set up" } else if there { "Connected" } else { "Connect" };
        if self.set_row("account lastfm", x, y, w, "Last.fm", "", true) | self.ui.small_button(id("connect lastfm"), x + w - 14.0, y + 27.0, text) {
            if text == "Not set up" { self.app.say("Last.fm isn't set up on this server yet."); }
            else if there { self.nav.ask = Some(Ask { danger: true, value: None, text: "Songs will stop scrobbling from this PC. You can connect again any time.".into(), ..Ask::name("Disconnect Last.fm?", "", "Disconnect", |screen, _| { screen.app.keep_scrobbler(""); screen.app.say("Last.fm disconnected"); }) }); }
            else { self.app.connect_scrobbler(); }
        }
        y += 55.0;
        let auto = self.app.auto_scrobble();
        if self.set_row("lastfm auto", x, y, w, "Scrobble automatically", "Off: use Scrobble in the song's \u{22EF} menu", false) { self.app.set_flag("lastfmAutoScrobble", !auto); }
        self.ui.switch(id("lastfm auto"), x + w - 58.0, y + 29.9, auto);
        y += NOTED + 20.0;
        // this PC
        let discord = self.app.discord.is_some();
        y = self.group("Windows app", x, y, w, NOTED * 2.0 + if discord { NOTED } else { 0.0 });
        if discord {
            let on = self.app.discord_on;
            if self.set_row("discord", x, y, w, "Show songs on Discord", "Your status says what you're listening to", true) { self.app.set_discord(!on); }
            self.ui.switch(id("discord"), x + w - 58.0, y + 30.0, on);
            y += NOTED;
        }
        let (button, line) = self.app.update.text();
        if self.set_row("update", x, y, w, button, &line, !discord) { self.app.wants = Some("update"); }
        if matches!(self.app.update, Status::Ready(_)) { self.ui.fill(rect(x + w - 44.0, y + 26.0, 8.0, 8.0), 4.0, look.accent()); }
        if self.set_row("clear songs", x, y + NOTED, w, "Clear downloaded songs", "Frees the space of songs kept for faster starts", false) { self.app.clear_songs(); }
        y += NOTED * 2.0 + 20.0;
        y = self.group("Help", x, y, w, NOTED);
        arrow(self, y, NOTED);
        if self.set_row("report", x, y, w, "Report a problem", "Wrong lyrics, songs that won't play", true) { self.nav.sheet = Some(Sheet::Report(self.app.current.clone())); }
        y += NOTED + 20.0;
        if self.app.donate.is_some() {
            let at = rect(x, y, w, 67.1);
            let touch = self.ui.button(id("donate card"), at);
            self.ui.fill(at, 14.0, PINK.a(if touch.over { 0.14 } else { 0.09 }));
            self.ui.icon("heart", rect(x + 14.0, y, 24.0, 67.1), 24.0, PINK);
            self.ui.text("Help keep the site up", x + 50.0, y + 14.0, w - 64.0, ty(15.0, 700), look.text());
            self.ui.text("Free, no ads. Hosting is paid out of pocket.", x + 50.0, y + 36.3, w - 64.0, ty(12.5, 400), look.muted());
            if touch.clicked { self.ask_donate(); }
            y += 85.1;
        }
        y += self.ui.text("Shortcuts: Space play/pause \u{b7} Shift+\u{2190}/\u{2192} previous/next \u{b7} \u{2190}/\u{2192} seek \u{b7} / search", x + 4.0, y, w, ty(12.0, 400).wrap().rows(1.5), look.dim()).1 + 48.0;
        self.ui.unroll(key, y + moved - page.y);
    }

    pub fn is_open(&self) -> bool { self.nav.sheet.is_some() || self.nav.ask.is_some() || self.editor.is_some() || self.cutter.is_some() || self.wrapped.is_some() || self.nav.live.is_some() }
    pub fn page_color(&self) -> u32 { over(self.ui.look.bg, Ink(0, 0.1)) }
}
fn action_slot(icon: &str) -> &str {
    match icon { "info" => "actInfo", "add_to_playlist" => "actPlaylist", "eras" => "actEra", "lyrics" => "actLyrics", "link" => "actLink", "scrobble" => "actScrobble", "open_out" => "actExternal", "save" => "actDownload", "gone" => "actRemove", "tracker" => "actTracker", "play_next" => "actNext", "to_queue" => "actQueue", "delete" => "actRemove", other => other }
}
