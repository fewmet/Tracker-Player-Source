//! What the app knows and does, apart from how it looks. The thread that draws owns it; whatever takes time runs elsewhere and comes back through `away`.

use super::{lyrics::Words, os};
use crate::{cache::{Cache, Kind, ORIGIN, classify}, designer::{self, Designer}, discord::{self, Discord}, net::{Answer, Web, address, encode}, rules::{design_sync::Lyrics, queue::{Item, PlayQueue}, saved::combine, song::*, text::{clock, field, re, scrobble_at, track_seconds}, titles::*},
    sound::{Event, Sound}, store::{Store, now_ms}, update::Status};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::Arc, time::{Duration, Instant}};

pub type Then = Box<dyn FnOnce(&mut App) + Send>;
pub type Post = Arc<dyn Fn(Then) + Send + Sync>;

#[derive(Clone, PartialEq, Debug)]
pub struct Tab { pub key: String, pub name: String, pub gid: String }
#[derive(Clone, PartialEq, Debug)]
pub struct Artist { pub key: String, pub name: String, pub theme: String, pub accent: String, pub credits: String, pub sections: Vec<Tab>, pub sheet: String }
impl Artist {
    pub fn read(raw: &Value) -> Artist {
        let text = |key: &str| field(raw, key);
        let sections = raw["sections"].as_array().into_iter().flatten().map(|s| Tab { key: field(s, "key"), name: field(s, "name"), gid: field(s, "gid") }).collect();
        Artist { key: text("key"), name: text("name"), theme: text("theme"), accent: text("accent"), credits: text("credits"), sections, sheet: text("sheetId") }
    }
    /// Added by the listener, and seen by nobody else.
    pub fn custom(&self) -> bool { !self.sheet.is_empty() }
    /// "All" goes in front when there is a Released one, as on the site.
    pub fn tabs(&self) -> Vec<Tab> {
        let all = self.sections.iter().any(|s| s.key == "released").then(|| Tab { key: "all".into(), name: "All".into(), gid: String::new() });
        all.into_iter().chain(self.sections.iter().cloned()).collect()
    }
    fn section_list(&self) -> Value { self.sections.iter().map(|s| json!({ "key": s.key, "name": s.name, "gid": s.gid })).collect() }
    pub fn query(&self) -> String {
        if !self.custom() { return format!("artist={}", encode(&self.key)); }
        let sheet = json!({ "name": self.name, "sheetId": self.sheet, "sections": self.section_list() }).to_string();
        format!("artist={}&custom={}", encode(&self.key), base64_url(sheet.as_bytes()))
    }
}
fn base64_url(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    bytes.chunks(3).flat_map(|c| {
        let all = c.iter().fold(0u32, |sum, b| sum << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        (0..=c.len()).map(move |n| LETTERS[(all >> (18 - 6 * n) & 63) as usize] as char)
    }).collect()
}
/// The same list as the site's server-blocked.js.
fn blocked(name: &str, sheet: &str) -> bool { sheet == "16JZhKfPIpxjmGvvmgE8fV8H5LWLMFFvV5yvy6UZJccI" || re!(r"(?i)(nine|9)[^A-Za-z0-9_]*vicious").is_match(name) }

#[derive(Clone)]
pub struct Playlist { pub raw: Value, pub id: String, pub name: String, pub songs: Songs }
impl Playlist {
    fn read(raw: &Value) -> Playlist { Playlist { id: field(raw, "id"), name: field(raw, "name"), songs: raw["songs"].as_array().into_iter().flatten().map(|s| Song::new(s.clone())).collect(), raw: raw.clone() } }
}
pub struct Toast { pub text: String, pub action: Option<(String, Box<dyn FnOnce(&mut App)>)>, pub at: Instant }

pub struct App {
    pub web: Arc<Web>,
    pub cache: Arc<Cache>,
    pub store: Store,
    pub designer: Designer,
    pub post: Post,
    pub discord: Option<Discord>,
    pub discord_on: bool,
    pub dir: PathBuf,

    official: Vec<Artist>,
    pub artists: Vec<Artist>,
    pub artist: Option<Artist>,
    pub section: String,
    pub photos: HashMap<String, String>,
    pub songs: Songs,
    pub visible: Songs,
    pub eras: Vec<Era>,
    pub index: Arc<SearchIndex>,
    pub index_turn: u64,
    pub playable: usize,
    pub loading: bool,
    pub problem: Option<String>,
    covers: HashMap<String, Covers>,
    asked_covers: HashSet<String>,
    load_turn: u64,
    sort_turn: u64,

    pub rules: ShowRules,
    pub titles: TitleRules,
    pub separate: bool,
    pub first: String,
    pub playlists: Vec<Playlist>,
    pub lyrics_look: Lyrics,

    pub sound: Sound,
    pub queue: PlayQueue,
    pub current: Option<Arc<Song>>,
    /// the song that is on starts over when it ends
    pub looping: bool,
    pub mixing: Vec<String>,
    pub mix_status: String,
    pub history: Songs,
    pub seconds: f64,
    pub volume: f64,
    loud: f64,
    failures: u32,
    listened: f64,
    counted: bool,
    told: i64,
    last_at: f64,
    last_tick: Instant,
    play_turn: u64,
    play_number: Option<i64>,
    told_discord: (String, f64),
    settled: Instant,
    pub words: Words,

    pub toast: Option<Toast>,
    pub username: Option<String>,
    pub donate: Option<Donate>,
    pub tone: super::tone::Tone,
    pub looks: std::collections::BTreeMap<String, crate::sound::Look>,
    pub downloads: super::downloads::Downloads,
    /// whether Windows has a connection
    pub online: bool,
    pub moving: super::moving::Moving,
    /// the year whose Wrapped has not been seen yet
    pub wrapped: Option<i64>,
    pub edits: Vec<super::cutter::Edit>,
    pub edit_sync: super::cutter::EditSync,
    /// a picture picked for a button, with the button it is for
    pub uploaded: Option<(String, Result<String, String>)>,
    /// a tagged download is being saved
    pub saving: bool,
    /// whether the site can connect to Last.fm; None until it has said so
    pub scrobbler_ready: Option<bool>,
    /// goes with the login at Last.fm that is open in the browser
    pub scrobble_secret: String,
    pub update: Status,
    pub busy: bool,
    pub wrong: String,
    sync_at: Option<Instant>,
    syncing: bool,
    sync_again: bool,
    designing: bool,
    pub board: Option<(String, Answer)>,
    /// a playlist's name and the code it was shared under
    pub shared: Option<(String, String)>,
    /// something only the window's own part can do
    pub wants: Option<&'static str>,
    pub scrobble_key: String,
    scrobbled: bool,
    now_told: bool,
    not_before: Instant,
    ticks: u32,
}

impl App {
    pub fn new(dir: PathBuf, web: Arc<Web>, cache: Arc<Cache>, sound: Sound, discord: Option<Discord>, post: Post) -> App {
        let mut store = Store::open(dir.join("settings.json"));
        let moved = super::moved::bring(&dir, &mut store, |key| { let _ = crate::store::locked::write(&dir.join("lastfm"), key); });
        let files_moved = super::moved_files::bring(&dir);
        let mut app = App {
            designer: Designer::open(dir.join("design.json")), discord_on: !dir.join("discord-off").exists(), scrobble_key: crate::store::locked::read(&dir.join("lastfm")), moving: super::moving::Moving::new(&dir), dir, web, cache, post, discord,
            official: vec![], artists: vec![], artist: None, section: store.get("app.section").unwrap_or("unreleased").into(), photos: HashMap::new(), songs: vec![], visible: vec![], eras: vec![], index: Arc::new(SearchIndex::new(&[])), index_turn: 0, playable: 0, loading: true, problem: None,
            covers: HashMap::new(), asked_covers: HashSet::new(), load_turn: 0, sort_turn: 0, rules: ShowRules::default(), titles: TitleRules::default(), separate: false, first: "yeat".into(), playlists: vec![], lyrics_look: Lyrics::default(),
            sound, queue: PlayQueue::default(), current: None, looping: false, mixing: vec![], mix_status: String::new(), history: vec![], seconds: 0.0, volume: 1.0, loud: 1.0, failures: 0, listened: 0.0, counted: false, told: 0, last_at: 0.0, last_tick: Instant::now(), play_turn: 0, play_number: None, told_discord: Default::default(), settled: Instant::now(), words: Words::default(),
            toast: None, username: None, donate: None, tone: super::tone::Tone::read(""), looks: Default::default(), downloads: Default::default(), online: super::os::online(), uploaded: None, wrapped: None, edits: vec![], edit_sync: Default::default(), saving: false, scrobbler_ready: None, scrobble_secret: String::new(), update: Status::Idle, busy: false, wrong: String::new(), sync_at: None, syncing: false, sync_again: false, designing: false, board: None, shared: None, wants: None, scrobbled: false, now_told: false, not_before: Instant::now(), ticks: 0, store,
        };
        if let Some(saved) = app.store.get("trackerLyricsLook").and_then(|t| serde_json::from_str::<Value>(t).ok()) { app.lyrics_look.take(&saved); }
        let volume = app.store.get("trackerVolume").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
        app.set_volume(volume);
        app.history = Song::list(app.store.get("trackerRecentlyPlayed").unwrap_or("[]"));
        app.read_settings();
        if let Some(text) = app.web.saved("/artists") { app.use_artists(&text); }
        if let Some(text) = app.web.saved("/artist-pics") { app.use_photos(&text); }
        if !moved { app.say("Your playlists from the old version couldn't be read yet. They are still on this PC, and the app tries again at the next start."); }
        else if !files_moved { app.say("Your downloads and edited songs from the old version couldn't be read yet. They are still on this PC, and the app tries again at the next start."); }
        app.read_tone();
        app.open_downloads();
        app.open_edits();
        app.refresh_artists();
        app.log_in_again();
        app.ask_scrobbler();
        app.ask_donations();
        app
    }
    /// Runs [work] on a thread of its own and [then] back here.
    pub fn away<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let post = self.post.clone();
        std::thread::spawn(move || { let made = work(); post(Box::new(move |app| then(app, made))); });
    }
    pub fn say(&mut self, text: impl Into<String>) { self.toast = Some(Toast { text: text.into(), action: None, at: Instant::now() }); }
    pub fn say_or(&mut self, text: impl Into<String>, action: &str, run: impl FnOnce(&mut App) + 'static) { self.toast = Some(Toast { text: text.into(), action: Some((action.into(), Box::new(run))), at: Instant::now() }); }

    // ---- settings ----

    fn list(&self, key: &str) -> Vec<Value> { self.store.get(key).and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default() }
    fn names(&self, key: &str) -> Vec<String> { self.list(key).iter().filter_map(|v| v.as_str().map(Into::into)).collect() }
    fn read_settings(&mut self) {
        self.rules = ShowRules { hide_snippets: self.store.flag("trackerHideSnippets"), hide_partial: self.store.flag("trackerHidePartial"), show_unavailable: self.store.flag("trackerShowUnavailable"), hide_released: self.store.flag("trackerHideReleased") };
        let parts: Value = self.store.get("trackerTitleParts").and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        self.titles = TitleRules { on: std::array::from_fn(|n| parts[TITLE_PARTS[n].id].as_bool().unwrap_or(TITLE_PARTS[n].on)), hide_emoji: self.store.flag("trackerHideEmoji") };
        let sort = EraSort::of(self.store.get("trackerEraSort").unwrap_or(""));
        if self.queue.era_sort != sort { self.queue.sort_era(sort); }
        self.separate = self.store.flag("trackerSeparateData");
        self.first = self.store.get("trackerDefaultArtist").unwrap_or("yeat").into();
        self.read_playlists();
        self.arrange();
    }
    pub fn set_flag(&mut self, key: &str, on: bool) {
        self.store.put(key, u8::from(on));
        let before = self.rules;
        self.read_settings();
        if self.rules != before { self.sort_out(self.songs.clone()); }
    }
    pub fn set_title_part(&mut self, n: usize, on: bool) {
        // names this version doesn't know are kept
        let mut parts: Value = self.store.get("trackerTitleParts").and_then(|t| serde_json::from_str(t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
        for (part, now) in TITLE_PARTS.iter().zip(self.titles.on) { if parts[part.id].is_null() { parts[part.id] = now.into(); } }
        parts[TITLE_PARTS[n].id] = on.into();
        self.store.put("trackerTitleParts", parts);
        self.read_settings();
    }
    pub fn change_lyrics_look(&mut self, change: impl FnOnce(&mut Lyrics)) {
        change(&mut self.lyrics_look);
        self.store.put("trackerLyricsLook", json!(self.lyrics_look));
        self.design_changed();
    }
    pub fn design_changed(&mut self) {
        if !self.designer.changed() { self.say("Your design can't be saved right now. Is the disk full?"); }
        self.follow_design();
    }
    pub fn heading(&self, song: &Song) -> String { song_heading(song, &self.titles) }

    // ---- trackers ----

    fn use_artists(&mut self, text: &str) {
        let found: Value = serde_json::from_str(text).unwrap_or_default();
        let Some(list) = found["artists"].as_array().filter(|a| !a.is_empty()) else { return };
        self.official = list.iter().map(Artist::read).filter(|a| !a.sections.is_empty()).collect();
        self.arrange();
        if self.artist.is_none() {
            let wanted = self.store.get("app.artist").unwrap_or(&self.first).to_string();
            if let Some(one) = self.artists.iter().find(|a| a.key == wanted).or(self.artists.first()).cloned() { let section = self.section.clone(); self.open(&one, &section); }
        }
    }
    fn use_photos(&mut self, text: &str) {
        let found: Value = serde_json::from_str(text).unwrap_or_default();
        if let Some(all) = found["photos"].as_object() { self.photos = all.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into()))).collect(); }
    }
    pub fn refresh_artists(&mut self) {
        let web = self.web.clone();
        self.away(move || (web.newer("/artists", |t| t.contains("\"artists\"")), web.newer("/artist-pics", |t| t.starts_with('{'))), |app, (artists, photos)| {
            match artists {
                Ok(Some(text)) => app.use_artists(&text),
                Err(()) if app.official.is_empty() => { app.loading = false; app.problem = Some("Can't reach the tracker site. Check your connection.".into()); }
                _ => {}
            }
            if let Ok(Some(text)) = photos { app.use_photos(&text); }
        });
    }
    fn custom_trackers(&self) -> Vec<Artist> {
        self.list("trackerCustomArtists").iter().map(Artist::read).filter(|a| re!("^c_[a-z0-9]{4,24}$").is_match(&a.key) && a.custom() && !a.sections.is_empty() && !blocked(&a.name, &a.sheet)).collect()
    }
    pub fn hidden_count(&self) -> usize { self.names("trackerHiddenArtists").len() }
    fn arrange(&mut self) {
        if self.official.is_empty() { return; }
        let hidden: HashSet<String> = self.names("trackerHiddenArtists").into_iter().collect();
        let mut all: Vec<Artist> = self.official.iter().filter(|a| !hidden.contains(&a.key)).cloned().chain(self.custom_trackers()).collect();
        if all.is_empty() { all = vec![self.official[0].clone()]; }
        let order = self.names("trackerArtistOrder");
        all.sort_by_key(|a| order.iter().position(|k| *k == a.key).unwrap_or(usize::MAX));
        self.artists = all;
        if let Some(open) = &self.artist {
            match self.artists.iter().find(|a| a.key == open.key) { Some(same) => self.artist = Some(same.clone()), None => { let one = self.artists[0].clone(); self.open(&one, "unreleased"); } }
        }
    }
    pub fn move_artist(&mut self, from: usize, to: usize) {
        let mut keys: Vec<String> = self.artists.iter().map(|a| a.key.clone()).collect();
        if from == to || from >= keys.len() || to >= keys.len() { return; }
        let one = keys.remove(from);
        keys.insert(to, one);
        self.store.put("trackerArtistOrder", json!(keys));
        self.arrange();
    }
    pub fn reset_order(&mut self) { self.store.put("trackerArtistOrder", "[]"); self.arrange(); self.say("Tracker order reset"); }
    pub fn remove_artist(&mut self, gone: &Artist) {
        if self.artists.len() < 2 { return self.say("Keep at least one tracker in the list."); }
        if gone.custom() {
            let before = self.store.get("trackerCustomArtists").unwrap_or("[]").to_string();
            let left: Vec<Value> = self.list("trackerCustomArtists").into_iter().filter(|a| field(a, "key") != gone.key).collect();
            self.store.put("trackerCustomArtists", json!(left));
            self.arrange();
            return self.say_or(format!("Removed {}", gone.name), "Undo", move |app| { app.store.put("trackerCustomArtists", before); app.arrange(); });
        }
        let mut hidden = self.names("trackerHiddenArtists");
        hidden.retain(|k| *k != gone.key);
        hidden.push(gone.key.clone());
        self.store.put("trackerHiddenArtists", json!(hidden));
        self.arrange();
    }
    pub fn show_removed(&mut self) { self.store.put("trackerHiddenArtists", "[]"); self.arrange(); self.say("Removed trackers are back"); }
    pub fn start_with(&mut self, key: &str) {
        self.store.put("trackerDefaultArtist", key);
        self.first = key.into();
        if let Some(name) = self.artists.iter().find(|a| a.key == key).map(|a| a.name.clone()) { self.say(format!("{name} opens first from now on")); }
    }

    /// Checks the sheet first; what is wrong ends up in `wrong`. Clears `busy` when it is done.
    pub fn add_tracker(&mut self, name: &str, link: &str, tabs: &[(String, String)], key: Option<String>) {
        let sheet = |text: &str| re!(r"/spreadsheets/d/([A-Za-z0-9_-]{20,100})").captures(text).or_else(|| re!("^([A-Za-z0-9_-]{20,100})$").captures(text.trim())).map(|c| c[1].to_string());
        let gid = |text: &str| re!("[#&?]gid=([0-9]{1,12})").captures(text).map(|c| c[1].to_string());
        let name = name.trim().to_string();
        self.wrong.clear();
        let made = (|| -> Result<Artist, String> {
            if name.is_empty() { return Err("Give the tracker a name.".into()); }
            let id = sheet(link).ok_or("That doesn't look like a Google Sheets link.")?;
            if blocked(&name, &id) { return Err("This tracker can't be added to Tracker Player.".into()); }
            let mut sections: Vec<Tab> = vec![];
            for (n, (title, link)) in tabs.iter().filter(|t| !t.1.trim().is_empty()).enumerate() {
                let title = if title.trim().is_empty() { format!("Tab {}", n + 1) } else { title.trim().to_string() };
                if sheet(link).is_some_and(|other| other != id) { return Err(format!("\"{title}\" links to a different sheet.")); }
                let gid = gid(link).ok_or_else(|| format!("The link for \"{title}\" needs the gid= part. Open that tab in Google Sheets and copy the address again."))?;
                let mut short: String = title.to_lowercase().chars().filter(char::is_ascii_alphanumeric).take(40).collect();
                if short.is_empty() { short = format!("tab{}", n + 1); }
                while sections.iter().any(|s| s.key == short) { short.push('x'); }
                sections.push(Tab { key: short, name: title, gid });
            }
            if sections.is_empty() { sections.push(Tab { key: "unreleased".into(), name: "Unreleased".into(), gid: gid(link).ok_or("Add at least one tab link.")? }); }
            let key = key.unwrap_or_else(|| format!("c_{:010x}", now_ms() & 0xFF_FFFF_FFFF));
            Ok(Artist { key, name, theme: "green".into(), accent: String::new(), credits: String::new(), sections, sheet: id })
        })();
        let new = match made { Ok(new) => new, Err(wrong) => return self.wrong = wrong };
        self.busy = true;
        let (web, path) = (self.web.clone(), format!("/songs?{}&section={}", new.query(), encode(&new.sections[0].key)));
        self.away(move || web.get(&path), move |app, reply| {
            app.busy = false;
            let tab = &new.sections[0];
            match reply.json.as_array() {
                Some(found) if reply.ok() && !found.is_empty() => {
                    let mut all: Vec<Value> = app.list("trackerCustomArtists").into_iter().filter(|a| field(a, "key") != new.key).collect();
                    all.push(json!({ "key": new.key, "name": new.name, "sheetId": new.sheet, "sections": new.section_list() }));
                    app.store.put("trackerCustomArtists", json!(all));
                    app.arrange();
                    app.open(&new, &tab.key);
                    app.say(format!("{} added", new.name));
                }
                Some(_) if reply.ok() => app.wrong = format!("Couldn't find songs in \"{}\". Make sure the sheet is shared as \"Anyone with the link\" and the tab link is right.", tab.name),
                _ => app.wrong = "Couldn't open that sheet. Make sure it's shared as \"Anyone with the link\".".into(),
            }
        });
    }

    pub fn open(&mut self, next: &Artist, tab: &str) {
        let same = self.artist.as_ref().is_some_and(|a| a.key == next.key);
        self.section = next.tabs().iter().find(|t| t.key == tab).or(next.sections.iter().find(|t| t.key == "unreleased")).or(next.sections.first()).map_or("unreleased".into(), |t| t.key.clone());
        self.artist = Some(next.clone());
        self.store.put("app.artist", &next.key);
        self.store.put("app.section", &self.section.clone());
        if !same && self.separate { self.read_playlists(); }
        (self.songs, self.visible, self.eras) = (vec![], vec![], vec![]);
        self.queue.leave_era();
        self.load();
        self.load_covers(next);
    }
    pub fn load(&mut self) {
        self.load_turn += 1;
        (self.loading, self.problem) = (true, None);
        let Some(from) = self.artist.clone() else { return self.refresh_artists() };
        let (turn, path) = (self.load_turn, format!("/songs?{}&section={}", from.query(), encode(&self.section)));
        let (web, post, empty) = (self.web.clone(), self.post.clone(), self.songs.is_empty());
        std::thread::spawn(move || {
            let hand = |list: Songs| post(Box::new(move |app: &mut App| if app.load_turn == turn { app.sort_out(list); }));
            if empty && let Some(text) = web.saved(&path) { hand(Song::list(&text)); }
            let newer = web.newer(&path, |t| t.starts_with('['));
            let failed = newer.is_err();
            if let Ok(Some(text)) = newer { hand(Song::list(&text)); }
            post(Box::new(move |app| {
                if app.load_turn != turn { return; }
                app.loading = false;
                if !failed { return; }
                if app.songs.is_empty() { app.problem = Some(format!("Couldn't load {}. Check your connection.", from.name)); } else { app.say(format!("Showing the saved list. {} can't be refreshed right now.", from.name)); }
            }));
        });
    }
    fn sort_out(&mut self, list: Songs) {
        self.sort_turn += 1;
        let (turn, rules) = (self.sort_turn, self.rules);
        self.songs = list.clone();
        self.find_edits(&list);
        self.away(move || {
            let visible = rules.visible(&list);
            let (eras, playable, index) = (eras_of(&visible), visible.iter().filter(|s| rules.playable(s)).count(), SearchIndex::new(&visible));
            (list, visible, eras, playable, index)
        }, move |app, (list, visible, eras, playable, index)| {
            if app.sort_turn != turn { return; }
            (app.visible, app.eras, app.playable, app.index) = (visible, eras, playable, Arc::new(index));
            app.index_turn += 1;
            app.queue.set_songs(&list, rules);
            app.follow();
        });
    }
    pub fn section_name(&self) -> String { self.artist.as_ref().and_then(|a| a.tabs().into_iter().find(|t| t.key == self.section)).map_or("Tracker".into(), |t| t.name) }

    // ---- covers ----

    pub fn load_covers(&mut self, from: &Artist) {
        if !self.asked_covers.insert(from.key.clone()) { return; }
        let (web, post, key, query, custom) = (self.web.clone(), self.post.clone(), from.key.clone(), from.query(), from.custom());
        std::thread::spawn(move || {
            let own = if key == "yeat" { "/cover-links.json".into() } else { format!("/cover-links-{key}.json") };
            let path = format!("/covers?{query}");
            let read = |text: Option<String>, all_of_it: bool| { let all: Value = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(); let inside = all.get("covers").unwrap_or(if all_of_it { &all } else { &Value::Null }); (Links::new(inside), all["pending"] == true) };
            let hand = |found: &Links, by_hand: &Links| { let (covers, key) = (Covers::new(found, by_hand), key.clone()); post(Box::new(move |app: &mut App| { app.covers.insert(key, covers); })) };
            let (mut by_hand, mut found) = (if custom { Links::default() } else { read(web.saved(&own), true).0 }, read(web.saved(&path), false).0);
            hand(&found, &by_hand);
            if !custom && let Ok(Some(text)) = web.newer(&own, |t| t.starts_with('{')) { by_hand = read(Some(text), true).0; hand(&found, &by_hand); }
            // the site reads some covers out of the sheet after the first question: ask again until it has them
            for turn in 1..=20u64 {
                let Ok(Some(text)) = web.newer(&path, |t| !t.contains("\"pending\":true")) else { break };
                let pending;
                (found, pending) = read(Some(text), false);
                hand(&found, &by_hand);
                if !pending { break; }
                std::thread::sleep(Duration::from_millis((1500 * turn).min(6000)));
            }
            let _ = &mut found;
            post(Box::new(move |app| { app.asked_covers.remove(&key); }));
        });
    }
    /// Whether the site has said which covers an artist has.
    pub fn covers_ready(&self, key: &str) -> bool { !self.asked_covers.contains(key) }
    pub fn cover_of(&self, era: &str, song: Option<&Song>) -> String {
        let owner = song.map(|s| s.artist.as_str()).filter(|a| !a.is_empty()).or(self.artist.as_ref().map(|a| a.key.as_str())).unwrap_or("");
        if !self.online && let Some(own) = song.and_then(|s| self.kept_cover(s)) { return own; }
        match self.covers.get(owner) { Some(covers) => covers.of(era, song), None => Covers::default().of(era, song) }
    }
    pub fn artist_of(&self, song: &Song) -> String { if song.artist_name.is_empty() { self.artist.as_ref().map_or(String::new(), |a| a.name.clone()) } else { song.artist_name.clone() } }
    fn owner(&self, song: &Song) -> Option<(Artist, String)> {
        let owner = self.artists.iter().find(|a| a.key == song.artist).or(self.artist.as_ref())?.clone();
        let section = owner.sections.iter().find(|s| s.name == song.section).map_or("unreleased".into(), |s| s.key.clone());
        Some((owner, section))
    }
    pub fn tracker_link(&self) -> String { format!("{ORIGIN}/?artist={}", encode(self.artist.as_ref().map_or("", |a| &a.key))) }
    pub fn link(&self, song: &Song) -> String {
        let Some((owner, section)) = self.owner(song) else { return ORIGIN.into() };
        let from = if song.pillows_id.is_empty() { &song.original_link } else { &song.pillows_id };
        let id = re!("[a-fA-F0-9]{32}").find(from).map_or(String::new(), |m| format!("&id={}", m.as_str()));
        let part = if section == "unreleased" { String::new() } else { format!("&section={}", encode(&section)) };
        format!("{ORIGIN}/?artist={}{part}{id}&song={}", encode(&owner.key), encode(&strip_emoji(&song.name)))
    }
    pub fn open_tracker_of(&mut self, song: &Song) {
        if let Some((owner, section)) = self.owner(song) && (self.artist.as_ref().is_none_or(|a| a.key != owner.key) || !self.eras.iter().any(|e| e.name == song.era)) { self.open(&owner, &section); }
    }

    // ---- playing ----

    /// The line over the title.
    pub fn playing_from(&self) -> String {
        if let Some((_, name)) = &self.queue.playlist { return format!("Playing from {name}"); }
        if !self.mixing.is_empty() { return "Playing from your mix".into(); }
        self.queue.era().map_or(format!("Playing from {}", self.section_name()), |era| format!("{} · {era}", self.section_name()))
    }
    pub fn source(&self) -> String { self.queue.playlist.as_ref().map(|p| p.1.clone()).or_else(|| (!self.mixing.is_empty()).then(|| "Mix".into())).or_else(|| self.queue.era()).unwrap_or_else(|| self.section_name()) }
    pub fn file(song: &Song) -> Option<String> { classify(&format!("{ORIGIN}{}", song.link)).filter(|f| f.0 == Kind::Audio).map(|f| f.1) }

    /// Starts what the queue handed back.
    pub fn start(&mut self, song: Option<Arc<Song>>, already_on: bool) -> bool {
        let Some(song) = song else { self.follow(); return false };
        let done = self.seconds > 0.0 && self.last_at > self.seconds - 3.0;
        self.tell_listened(done);
        self.learn_look();
        self.fresh_play();
        self.find_edits(std::slice::from_ref(&song));
        self.current = Some(song.clone());
        self.seconds = f64::from(track_seconds(&song.length));
        if !already_on {
            match App::file(&song) { Some(key) => self.sound.play(&key, 0.0), None => { self.song_failed(); return true; } }
        }
        if let Some(owner) = self.artists.iter().find(|a| a.key == song.artist && !self.covers.contains_key(&a.key)).cloned() { self.load_covers(&owner); }
        self.lyrics_for_new_song();
        self.settled = Instant::now();
        self.follow();
        self.make_edits();
        true
    }
    fn fresh_play(&mut self) {
        self.play_turn += 1;
        (self.listened, self.counted, self.told, self.last_at, self.play_number) = (0.0, false, 0, 0.0, None);
        (self.scrobbled, self.now_told, self.not_before) = (false, false, Instant::now());
    }
    /// Gets the next song ready, so that it starts without a gap.
    fn follow(&mut self) {
        if self.queue.mix.is_empty() { self.mixing.clear(); }
        let Some(now) = self.current.as_ref().and_then(|s| App::file(s)) else { return };
        // asking for the next song too soon would hold up this one
        if !self.sound.is_here(&now) || self.settled.elapsed() < Duration::from_secs(5) { return self.sound.follow(None); }
        let next = if self.looping { Some(now) } else { self.queue.items.first().and_then(|i| App::file(&i.song)) };
        self.sound.follow(next.as_deref());
    }
    pub fn toggle_loop(&mut self) {
        self.looping = !self.looping;
        self.say(if self.looping { "Looping this song" } else { "Loop off" });
        self.follow();
    }
    pub fn sound_event(&mut self, event: Event) {
        match event {
            Event::Changed => { if self.sound.length() > 0.0 { self.seconds = self.sound.length(); } if self.sound.wanted() && !self.sound.waiting() { self.failures = 0; } }
            Event::Ended(next) => {
                self.remember();
                self.failures = 0;
                if self.looping && let Some(song) = self.current.clone() && let Some(key) = App::file(&song) {
                    self.tell_listened(true);
                    self.fresh_play();
                    if next.as_ref() != Some(&key) { self.sound.play(&key, 0.0); }
                    self.follow();
                    return;
                }
                if next.is_none() && self.next_offline() { return; }
                let song = self.queue.next();
                let on = next.is_some() && song.as_ref().and_then(|s| App::file(s)) == next;
                if !self.start(song, on) { self.sound.pause(); }
            }
            Event::Failed => self.song_failed(),
        }
    }
    fn song_failed(&mut self) {
        let Some(failed) = self.current.clone() else { return };
        self.failures += 1;
        if self.failures <= 10 && self.next_offline() { return; }
        if self.failures > 10 {
            self.sound.pause();
            return self.say_or("Songs won't load right now. Try again in a moment.", "Retry", |app| { app.failures = 0; if let Some(key) = app.current.as_ref().and_then(|s| App::file(s)) { app.sound.play(&key, 0.0); } });
        }
        self.say(format!("{} couldn't be loaded, so it was skipped.", self.heading(&failed)));
        let next = self.queue.next();
        self.queue.forget_last();
        self.start(next, false);
    }
    pub fn playing(&self) -> bool { self.current.is_some() && self.sound.wanted() }
    pub fn seek(&mut self, to: f64) { self.sound.seek(to.clamp(0.0, (self.seconds - 0.2).max(0.0))); self.last_at = self.sound.position(); }
    pub fn play_pause(&mut self) { if self.current.is_none() { let shuffle = self.queue.shuffle; self.play_all(&[], shuffle); } else if self.playing() { self.sound.pause(); } else { self.sound.resume(); } }
    pub fn next(&mut self) { if self.next_offline() { return; } let song = self.queue.next(); if !self.start(song, false) { self.say("Nothing else here can be played."); } }
    pub fn previous(&mut self) {
        if self.sound.position() > 3.0 { return self.seek(0.0); }
        let song = self.queue.previous(&self.history);
        if !self.start(song, false) { self.seek(0.0); }
    }
    pub fn play_all(&mut self, eras: &[String], shuffle: bool) { let song = self.queue.play_all(eras, shuffle); self.start(song, false); }
    pub fn play_in_era(&mut self, era: &str, song: &Arc<Song>) { let song = self.queue.play_from_era(era, song); self.start(song, false); }
    pub fn play(&mut self, song: &Arc<Song>) { let song = self.queue.play_song(song); self.start(song, false); }
    pub fn play_list(&mut self, id: &str, from: Option<&Arc<Song>>, shuffle: Option<bool>) {
        let Some(list) = self.playlists.iter().find(|p| p.id == id).cloned() else { return };
        let song = self.queue.play_playlist(id, &list.name, &list.songs, from, shuffle);
        if !self.start(song, false) { self.say("None of these songs can be played."); }
    }
    pub fn toggle_shuffle(&mut self) {
        let order = self.queue.playlist.as_ref().and_then(|p| self.playlists.iter().find(|l| l.id == p.0)).map_or(vec![], |l| l.songs.clone());
        let on = !self.queue.shuffle;
        self.queue.set_shuffle(on, &order);
        self.follow();
        self.say(if on { "Shuffle on" } else { "Shuffle off, playing in order" });
    }
    pub fn play_next(&mut self, song: &Arc<Song>) { self.queue.add(song, true); self.follow(); self.say(format!("{} plays next", self.heading(song))); }
    pub fn add_to_queue(&mut self, song: &Arc<Song>) { self.queue.add(song, false); self.follow(); self.say("Added to the queue"); }
    pub fn play_at(&mut self, n: usize) { let song = self.queue.play_at(n); self.start(song, false); }
    pub fn remove_at(&mut self, n: usize) {
        let Some(item) = self.queue.items.get(n).cloned() else { return };
        self.queue.remove(n);
        self.follow();
        self.say_or(format!("Removed {}", self.heading(&item.song)), "Undo", move |app| { app.queue.restore(Item { ..item }, n); app.follow(); });
    }
    pub fn move_in_queue(&mut self, from: usize, to: usize) { self.queue.move_item(from, to); self.follow(); }
    pub fn clear_manual(&mut self) { self.queue.clear_manual(); self.follow(); }
    pub fn sort_era(&mut self, how: EraSort) {
        let key = EraSort::ALL.iter().find(|s| s.0 == how).map_or("tracker", |s| s.1);
        self.store.put("trackerEraSort", key);
        self.queue.sort_era(how);
        self.follow();
    }
    pub fn set_volume(&mut self, to: f64) {
        self.volume = to.clamp(0.0, 1.0);
        if self.volume > 0.0 { self.loud = self.volume; }
        self.sound.set_volume(self.volume as f32);
        self.store.put("trackerVolume", (self.volume * 100.0).round() / 100.0);
    }
    pub fn toggle_mute(&mut self) { let to = if self.volume > 0.0 { 0.0 } else { self.loud }; self.set_volume(to); }

    pub fn mix_picked(&self) -> HashSet<String> { self.names("trackerMixArtists").into_iter().collect() }
    pub fn start_mix(&mut self, keys: &HashSet<String>) {
        let picked: Vec<Artist> = self.artists.iter().filter(|a| keys.contains(&a.key)).cloned().collect();
        self.store.put("trackerMixArtists", json!(picked.iter().map(|a| &a.key).collect::<Vec<_>>()));
        self.mix_status = "Loading trackers…".into();
        let (web, wanted) = (self.web.clone(), picked.clone());
        self.away(move || {
            let mut all: Vec<Option<Songs>> = vec![];
            for some in wanted.chunks(4) {
                std::thread::scope(|scope| {
                    let asked: Vec<_> = some.iter().map(|a| { let web = &web; scope.spawn(move || { let path = format!("/songs?{}&section=all", a.query()); web.newer(&path, |t| t.starts_with('[')).ok().flatten().or_else(|| web.saved(&path)).map(|t| Song::list(&t)) }) }).collect();
                    all.extend(asked.into_iter().map(|a| a.join().ok().flatten()));
                });
            }
            all
        }, move |app, all| {
            let failed = all.iter().filter(|a| a.is_none()).count();
            let pool: Songs = all.into_iter().flatten().flatten().collect();
            let song = app.queue.start_mix(&pool);
            if song.is_none() { app.mix_status = if failed > 0 { "Could not load those trackers." } else { "Nothing playable in that selection." }.into(); return; }
            app.mixing = picked.iter().map(|a| a.name.clone()).collect();
            app.mix_status = format!("Playing {} songs from {}{}", grouped(app.queue.mix.len()), count(picked.len(), "tracker"), if failed > 0 { format!(", {failed} could not load") } else { String::new() });
            app.start(song, false);
        });
    }
    pub fn stop_mix(&mut self) { self.mixing.clear(); self.mix_status.clear(); self.queue.stop_mix(); self.follow(); }

    fn remember(&mut self) {
        let Some(song) = &self.current else { return };
        let mut raw = song.raw.clone();
        raw["playedAt"] = now_ms().into();
        let again = Song::new(raw);
        let list: Songs = std::iter::once(again.clone()).chain(self.history.iter().filter(|s| **s != again).cloned()).take(100).collect();
        self.save_history(list);
    }
    pub fn save_history(&mut self, list: Songs) { self.store.put("trackerRecentlyPlayed", Value::Array(list.iter().map(|s| s.raw.clone()).collect())); self.history = list; }

    /// Called a few times a second.
    pub fn tick(&mut self) {
        if self.toast.as_ref().is_some_and(|t| t.at.elapsed() > Duration::from_secs(if t.action.is_some() { 6 } else { 3 })) { self.toast = None; }
        if self.last_tick.elapsed() >= Duration::from_secs(1) {
            self.last_tick = Instant::now();
            let online = super::os::online();
            if online && !self.online { self.online = true; self.try_edits_again(); self.run_downloads(); if self.official.is_empty() { self.refresh_artists(); } }
            self.online = online;
            self.ticks += 1;
            if self.ticks % 15 == 0 && self.playing() { self.learn_look(); }
            if self.playing() && !self.sound.waiting() { self.count_listening(); self.follow(); }
        }
        if self.store.to_sync { self.store.to_sync = false; if self.username.is_some() { self.sync_at = Some(Instant::now() + Duration::from_millis(1200)); } }
        if self.sync_at.is_some_and(|at| at <= Instant::now()) { self.sync_at = None; self.sync(false); }
        self.store.save();
        self.tell_discord();
    }
    /// A play counts for the leaderboards after 30 seconds of real listening.
    fn count_listening(&mut self) {
        let Some(song) = self.current.clone() else { return };
        let at = self.sound.position();
        let step = at - self.last_at;
        self.last_at = at;
        if step > 0.0 && step < 3.0 { self.listened += step; }
        self.tick_scrobble(at);
        if self.counted && self.listened - self.told as f64 >= 60.0 { self.tell_listened(false); }
        if self.counted || self.listened < 30.0 || self.username.is_none() { return; }
        (self.counted, self.told) = (true, self.listened as i64);
        let (web, turn, body) = (self.web.clone(), self.play_turn, json!({ "artist": song.artist, "era": song.era, "song": song.key, "listened": self.told }));
        self.away(move || web.post("/api/plays", body), move |app, reply| if app.play_turn == turn { app.play_number = reply.json["play"].as_i64(); });
    }
    /// Tells the site how long a counted play went on, for the minutes in Wrapped.
    fn tell_listened(&mut self, done: bool) {
        let heard = self.listened as i64;
        let Some(number) = self.play_number.filter(|_| done || heard != self.told) else { return };
        self.told = heard;
        let web = self.web.clone();
        self.away(move || web.post("/api/plays/heard", json!({ "play": number, "seconds": heard, "done": done })), |_, _| {});
    }
    pub fn tell_discord(&mut self) {
        let Some(discord) = &self.discord else { return };
        let Some(song) = self.current.clone().filter(|_| self.playing() && self.discord_on) else {
            if !self.told_discord.0.is_empty() { self.told_discord = Default::default(); discord.show(None); }
            return;
        };
        let start = now_ms() as f64 / 1000.0 - self.sound.position();
        let now = format!("{} {}", song.key, self.seconds as i64);
        if self.sound.waiting() || now == self.told_discord.0 && (start - self.told_discord.1).abs() < 2.0 { return; }
        // trackers people add themselves are private: only the site's own ones get links
        let open = self.artists.iter().any(|a| a.key == song.artist && !a.custom());
        let mut page = self.link(&song);
        if page.len() > 256 && page.contains("&id=") { page = page.split("&song=").next().unwrap_or("").into(); }
        let line = |text: String| text.replace(['\r', '\n'], " ");
        let message = [line(self.heading(&song)), line(self.artist_of(&song)), line(song.era.clone()), address(&self.cover_of(&song.era, Some(&song))), if open { page } else { String::new() }, if open { song.cell_link.clone() } else { String::new() }, format!("{:.0}", self.seconds), format!("{start}"), format!("{}", start + self.seconds)].join("\n");
        discord.show(discord::Song::read(&message));
        self.told_discord = (now, start);
    }
    pub fn set_discord(&mut self, on: bool) {
        self.discord_on = on;
        let off = self.dir.join("discord-off");
        let _ = if on { std::fs::remove_file(off) } else { std::fs::write(off, "") };
        self.tell_discord();
    }
    pub fn quit(&mut self) {
        self.tell_listened(false);
        self.store.save();
        if let Some(discord) = &self.discord { discord.quit(); }
    }

    // ---- Last.fm ----

    fn facts(&self, song: &Song) -> Value {
        let or = |text: &str, other: &str| if text.is_empty() { other.to_string() } else { text.to_string() };
        json!({ "artist": self.artist_of(song), "track": or(&song.name, "Unknown Track"), "era": or(&song.era, "Unknown Era"), "lastfmSessionKey": self.scrobble_key })
    }
    fn ask_scrobbler(&mut self) { let web = self.web.clone(); self.away(move || web.get("/lastfm/status"), |app, reply| if reply.ok() { app.scrobbler_ready = Some(reply.json["configured"] == true); }); }
    /// Last.fm's own page opens in the browser. Its answer comes back as a code that only works together with the secret.
    pub fn connect_scrobbler(&mut self) {
        let Some(secret) = super::os::random() else { return self.say("Windows didn't let the app start the login. Try again.") };
        self.scrobble_secret = secret;
        if !super::os::take_links() { return self.say("Windows didn't let the app register its own links, so Last.fm can't answer it."); }
        super::os::open_in_browser(&address(&format!("/lastfm/login?app={}", crate::net::hexed(&crate::site::sha256(self.scrobble_secret.as_bytes())))));
        self.say("Finish the login in your browser");
    }
    /// A link of the app's own was opened: trackerplayer://lastfm?code=...
    pub fn opened_link(&mut self, link: &str) {
        let Some(code) = link.trim().strip_prefix("trackerplayer://lastfm").and_then(|rest| rest.split_once("code=")).map(|c| c.1.split('&').next().unwrap_or("").to_string()) else { return };
        if self.scrobble_secret.is_empty() || !code.bytes().all(|b| b.is_ascii_hexdigit()) { return self.say("That login has expired. Try again."); }
        let (web, secret) = (self.web.clone(), std::mem::take(&mut self.scrobble_secret));
        self.away(move || web.post("/lastfm/app-session", json!({ "code": code, "secret": secret })), |app, reply| {
            let key = field(&reply.json, "key");
            if reply.ok() && !key.is_empty() { app.keep_scrobbler(&key); app.say("Last.fm connected"); } else { app.say(reply.error()); }
        });
    }
    pub fn auto_scrobble(&self) -> bool { self.store.flag("lastfmAutoScrobble") }
    fn tick_scrobble(&mut self, at: f64) {
        if self.scrobble_key.is_empty() || !self.auto_scrobble() { return; }
        let Some(song) = self.current.clone() else { return };
        if !self.now_told && self.listened >= 25.0 { self.now_told = true; let (web, body) = (self.web.clone(), self.facts(&song)); self.away(move || web.post("/lastfm/now-playing", body), |app, reply| app.scrobble_answer(&reply)); }
        if !self.scrobbled && Instant::now() >= self.not_before && at >= scrobble_at(self.seconds) { self.scrobble(); }
    }
    fn scrobble_answer(&mut self, reply: &Answer) {
        if [400, 401, 403].contains(&reply.status) { self.keep_scrobbler(""); self.say("Last.fm ended the connection. Connect it again in Settings."); }
        else if !reply.ok() { self.say("Couldn't reach Last.fm."); }
    }
    pub fn can_scrobble(&self) -> bool { !self.scrobble_key.is_empty() && !self.auto_scrobble() && !self.scrobbled }
    pub fn scrobble(&mut self) {
        let Some(song) = self.current.clone().filter(|_| !self.scrobbled) else { return };
        self.scrobbled = true;
        let (manual, turn, web, mut body) = (!self.auto_scrobble(), self.play_turn, self.web.clone(), self.facts(&song));
        if manual { self.say("Scrobbling…"); }
        body["album"] = format!("{} Tracker: {}", self.artist_of(&song), if song.era.is_empty() { "Unknown Era" } else { &song.era }).into();
        body["timestamp"] = (now_ms() / 1000 - 120).into();
        if track_seconds(&song.length) > 0 { body["duration"] = track_seconds(&song.length).into(); }
        self.away(move || web.post("/lastfm/scrobble", body), move |app, reply| {
            let ignored = field(&reply.json, "ignored");
            if reply.ok() && (ignored.is_empty() || ignored == "0") { if manual { app.say(format!("Scrobbled {}", app.heading(&song))); } return; }
            if reply.ok() { let why = field(&reply.json, "ignoredMessage"); app.say(format!("Last.fm: {}", if why.is_empty() { "it ignored this song" } else { &why })); } else { app.scrobble_answer(&reply); }
            // once more a little later, unless Last.fm does not want the song at all
            if app.play_turn == turn && (manual || !reply.ok()) { app.scrobbled = false; app.not_before = Instant::now() + Duration::from_secs(60); }
        });
    }
    pub fn keep_scrobbler(&mut self, key: &str) { self.scrobble_key = key.into(); if !crate::store::locked::write(&self.dir.join("lastfm"), key) { self.say("Last.fm is connected, but only until the app closes. Is the disk full?"); } }

    // ---- playlists ----

    fn playlist_key(&self) -> String { match &self.artist { Some(a) if self.separate && a.key != "yeat" => format!("trackerPlaylists:{}", a.key), _ => "trackerPlaylists".into() } }
    fn read_playlists(&mut self) { self.playlists = self.list(&self.playlist_key()).iter().map(Playlist::read).filter(|p| !p.id.is_empty()).collect(); }
    fn save_playlists(&mut self, list: Vec<Value>) { let key = self.playlist_key(); self.store.put(&key, Value::Array(list)); self.read_playlists(); }
    fn raw_playlists(&self) -> Vec<Value> { self.playlists.iter().map(|p| p.raw.clone()).collect() }
    fn edit(&mut self, id: &str, change: impl Fn(&mut Value)) { let mut all = self.raw_playlists(); for raw in all.iter_mut().filter(|r| field(r, "id") == id) { change(raw); } self.save_playlists(all); }
    pub fn make_playlist(&mut self, name: &str, songs: &[Arc<Song>]) -> String {
        let now = now_ms();
        let short = |mut n: u64| { let mut out = vec![]; while n > 0 { out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]); n /= 36; } out.reverse(); String::from_utf8(out).unwrap() };
        let id = format!("pl_{}_{}", short(now), short(60_466_176 + crate::rules::text::random(60_466_176) as u64 * 35 % 2_000_000_000).chars().take(5).collect::<String>());
        let mut all = vec![json!({ "id": id, "name": name, "createdAt": now, "songs": songs.iter().map(|s| s.raw.clone()).collect::<Vec<_>>() })];
        all.extend(self.raw_playlists());
        self.save_playlists(all);
        id
    }
    pub fn rename_playlist(&mut self, id: &str, name: &str) { self.edit(id, |raw| raw["name"] = name.into()); }
    pub fn delete_playlist(&mut self, id: &str) {
        let before = self.raw_playlists();
        let name = self.playlists.iter().find(|p| p.id == id).map_or(String::new(), |p| p.name.clone());
        self.save_playlists(before.iter().filter(|r| field(r, "id") != id).cloned().collect());
        self.say_or(format!("Deleted {name}"), "Undo", move |app| app.save_playlists(before));
    }
    pub fn add_to_playlist(&mut self, id: &str, song: &Arc<Song>) {
        let Some(list) = self.playlists.iter().find(|p| p.id == id).cloned() else { return };
        if list.songs.contains(song) { return self.say(format!("Already in {}", list.name)); }
        self.edit(id, |raw| if let Some(songs) = raw["songs"].as_array_mut() { songs.push(song.raw.clone()); } else { raw["songs"] = json!([song.raw]); });
        self.say(format!("Added to {}", list.name));
    }
    pub fn remove_from_playlist(&mut self, id: &str, song: &Arc<Song>) {
        let Some(list) = self.playlists.iter().find(|p| p.id == id).cloned() else { return };
        let all = |songs: &[Arc<Song>]| Value::Array(songs.iter().map(|s| s.raw.clone()).collect());
        let (before, left) = (all(&list.songs), all(&list.songs.iter().filter(|s| *s != song).cloned().collect::<Songs>()));
        self.edit(id, |raw| raw["songs"] = left.clone());
        let own = id.to_string();
        self.say_or(format!("Removed from {}", list.name), "Undo", move |app| app.edit(&own, |raw| raw["songs"] = before.clone()));
    }
    pub fn move_in_playlist(&mut self, id: &str, from: usize, to: usize) {
        self.edit(id, |raw| if let Some(songs) = raw["songs"].as_array_mut() && from < songs.len() && to < songs.len() { let one = songs.remove(from); songs.insert(to, one); });
    }
    pub fn share(&mut self, id: &str, then: impl FnOnce(&mut App, String) + Send + 'static) {
        let Some(list) = self.playlists.iter().find(|p| p.id == id).cloned() else { return };
        if list.songs.is_empty() { return self.say("Add some songs before sharing."); }
        self.say(format!("Making a code for {}…", list.name));
        let (web, body) = (self.web.clone(), json!({ "playlist": { "name": list.name, "songs": list.raw["songs"] } }));
        self.away(move || web.post("/api/share", body), |app, reply| { let code = field(&reply.json, "code"); if reply.ok() && !code.is_empty() { app.toast = None; then(app, code) } else { app.say(reply.error()) } });
    }
    pub fn get_shared(&mut self, typed: &str) {
        let code: String = typed.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect();
        if code.len() != 6 { return self.say("That code should be six characters."); }
        let web = self.web.clone();
        self.away(move || web.get(&format!("/api/share/{code}")), |app, reply| {
            if reply.status == 404 { return app.say("That code doesn't exist or has expired."); }
            if !reply.ok() || !reply.json["playlist"].is_object() { return app.say(reply.error()); }
            let shared = Playlist::read(&reply.json["playlist"]);
            let name: String = if shared.name.is_empty() { "Shared playlist".into() } else { shared.name.chars().take(100).collect() };
            let taken = |n: &str| app.playlists.iter().any(|p| p.name.to_lowercase() == n.to_lowercase());
            let free = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name} ({n})"))).find(|n| !taken(n)).unwrap();
            app.make_playlist(&free, &shared.songs);
            app.say(format!("Added \"{free}\" to your playlists"));
        });
    }

    // ---- account ----

    fn know(&mut self, me: &Value) { self.store.put("app.account", format!("{} {}", field(me, "id"), field(me, "username"))); }
    fn log_in_again(&mut self) {
        if !self.web.has_session() { return; }
        self.username = self.store.get("app.username").map(Into::into);
        let web = self.web.clone();
        self.away(move || web.get("/api/me"), |app, reply| {
            if !reply.ok() { return; }
            app.username = reply.json["username"].as_str().map(Into::into);
            app.store.set("app.username", app.username.clone());
            if app.username.is_some() { app.know(&reply.json); app.sync(false); app.follow_design(); app.sync_edits(); app.ask_wrapped(); }
        });
    }
    /// What went wrong is put into `wrong`.
    fn ask_account(&mut self, path: &'static str, body: Value, then: impl FnOnce(&mut App, Answer) + Send + 'static) {
        (self.busy, self.wrong) = (true, String::new());
        let web = self.web.clone();
        self.away(move || web.post(path, body), |app, reply| { app.busy = false; if reply.ok() { then(app, reply) } else { app.wrong = reply.error() } });
    }
    pub fn enter(&mut self, name: &str, password: &str, create: bool) {
        self.ask_account(if create { "/api/auth/register" } else { "/api/auth/login" }, json!({ "username": name.trim(), "password": password }), move |app, reply| {
            let who = field(&reply.json, "username");
            app.username = Some(who.clone());
            app.store.put("app.username", &who);
            app.know(&reply.json);
            app.say(if create { format!("Account created - welcome, {who}") } else { format!("Logged in as {who}") });
            app.sync(true);
            app.follow_design();
            app.sync_edits();
            app.ask_wrapped();
        });
    }
    fn forget_account(&mut self) { self.username = None; for key in ["app.username", "app.joined", "app.account"] { self.store.set(key, None); } }
    pub fn log_out(&mut self) { self.ask_account("/api/auth/logout", json!({}), |app, _| { app.forget_account(); app.say("Logged out. Your playlists stay on this PC"); }); }
    pub fn change_password(&mut self, now: &str, next: &str) { self.ask_account("/api/me/password", json!({ "current": now, "next": next }), |app, _| app.say("Password changed")); }
    pub fn delete_account(&mut self, password: &str) { self.ask_account("/api/me/delete", json!({ "password": password }), |app, _| { app.forget_account(); app.say("Account deleted"); }); }

    /// The account's data is saved as one piece, so this always reads it first and puts only this PC's own changes on top. Nothing is ever sent when reading failed.
    pub fn sync(&mut self, first: bool) {
        let Some(name) = self.username.clone() else { return };
        if self.syncing { self.sync_again = true; return; }
        self.syncing = true;
        let (web, seen, device, agreed) = (self.web.clone(), self.store.unsent(), self.store.synced(), self.store.agreed().clone());
        let first = first || self.store.get("app.joined") != Some(&name);
        let sent = seen.clone();
        self.away(move || {
            let reply = web.get("/api/me/data");
            if !reply.ok() { return Err(reply.status); }
            let account: crate::rules::saved::Kept = reply.json["data"].as_object().ok_or(0u16)?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into()))).collect();
            let empty = reply.json["updated"].as_f64().unwrap_or(0.0) == 0.0; // nothing saved there yet: this PC's copy is the one to keep
            let result = combine(&account, &device, &sent.keys().cloned().collect(), first || empty, &agreed);
            if result != account && !web.send("PUT", "/api/me/data", Some(json!({ "data": result }))).ok() { return Err(0); }
            Ok(result)
        }, move |app, result| {
            app.syncing = false;
            match result {
                Ok(all) if app.username.as_deref() == Some(&name) => {
                    app.store.agree(all, &seen);
                    app.store.put("app.joined", &name);
                    let before = app.rules;
                    app.read_settings();
                    if app.rules != before { app.sort_out(app.songs.clone()); }
                }
                Err(401) => { app.forget_account(); }
                _ => {}
            }
            if std::mem::take(&mut app.sync_again) { app.sync(false); }
        });
    }
    pub fn follow_design(&mut self) {
        let Some(user) = self.store.get("app.account").filter(|_| self.username.is_some()).map(String::from) else { return };
        if std::mem::replace(&mut self.designing, true) { return; }
        let (web, sync, who) = (self.web.clone(), self.designer.sync.clone(), user.clone());
        self.away(move || designer::ask(&web, &who, &sync), move |app, reply| {
            app.designing = false;
            let has = app.store.get("trackerLyricsLook").is_some();
            let Some(meeting) = reply.and_then(|r| app.designer.meet(&user, has, r)) else { return };
            if let Some(lyrics) = &meeting.lyrics { app.lyrics_look.take(lyrics); app.store.put("trackerLyricsLook", json!(app.lyrics_look)); }
            if !meeting.send { return; }
            app.designing = true;
            let (web, state, look, sync) = (app.web.clone(), meeting.state, app.lyrics_look.clone(), meeting.sync);
            let kept = (state.clone(), sync.clone());
            app.away(move || designer::send(&web, &state, &look, &sync), move |app, sent| {
                app.designing = false;
                if app.designer.sent(sent, &kept.0, &kept.1) { app.follow_design(); }
                if let Some(problem) = app.designer.problem.clone() { app.say(problem); }
            });
        });
    }

    // ---- the rest ----

    pub fn clear_songs(&mut self) { let cache = self.cache.clone(); self.away(move || cache.clear_songs(), |app, _| app.say("Downloaded songs cleared")); }

    /// Whether the file that plays is clearly longer or shorter than the tracker says.
    pub fn other_length(&self, song: &Song) -> bool {
        let said = song.length.split(':').try_fold(0.0, |all, part| part.trim().parse::<f64>().ok().map(|n| all * 60.0 + n)).unwrap_or(0.0);
        let edited = self.current.as_ref().is_some_and(|c| self.is_edited(c));
        !edited && self.seconds > 0.0 && said > 0.0 && (said - self.seconds).abs() > 3.0 && self.current.as_ref().is_some_and(|c| c.key == song.key)
    }
    fn ask_donations(&mut self) {
        let web = self.web.clone();
        self.away(move || web.get("/donate-config"), |app, reply| {
            let url = field(&reply.json, "url");
            if !reply.ok() || !url.starts_with("https://") { return; }
            let cost = reply.json["monthlyCost"].as_f64().unwrap_or(0.0);
            let text = if cost > 0.0 { format!("This site is free with no ads. Keeping it online costs about ${cost} a month, which I pay myself. If you get use out of it and want to chip in, it all goes to hosting.") }
                else { "This site is free with no ads, and hosting is free right now. If you get use out of it and want to chip in, it helps cover costs if that ever changes.".into() };
            app.donate = Some(Donate { url, text, cost, raised: reply.json["raised"].as_f64().unwrap_or(0.0) });
        });
    }
    pub fn report(&mut self, text: &str, contact: &str, song: Option<Arc<Song>>) {
        let mut body = json!({ "text": text, "contact": contact, "app": format!("Windows app {}, {}", env!("CARGO_PKG_VERSION"), os::windows_version()) });
        if let Some(song) = song {
            body["song"] = json!({ "name": song.name, "artist": self.artist_of(&song), "era": song.era, "section": song.section, "link": song.link });
            if self.current.as_ref() == Some(&song) { body["song"]["at"] = self.sound.position().into(); }
        }
        self.ask_account("/api/reports", body, |app, _| app.say("Report sent. Thanks"));
    }
    pub fn load_board(&mut self, path: String) {
        self.board = None;
        let web = self.web.clone();
        self.away(move || { let reply = web.get(&path); (path, reply) }, |app, found| app.board = Some(found));
    }
}

pub fn grouped(n: usize) -> String {
    let text = n.to_string();
    text.bytes().enumerate().fold(String::new(), |mut out, (i, b)| { if i > 0 && (text.len() - i) % 3 == 0 { out.push(','); } out.push(b as char); out })
}
pub fn count(n: usize, one: &str) -> String { format!("{} {one}{}", grouped(n), if n == 1 { "" } else { "s" }) }
/// The song's own length while it plays, as on the site.
/// What keeping the site up costs, and what came in this month.
#[derive(Clone)]
pub struct Donate { pub url: String, pub text: String, pub cost: f64, pub raised: f64 }
impl Donate { pub fn goal(&self) -> String { format!("{} of {}", money(self.raised), money(self.cost)) } }
pub fn money(n: f64) -> String { if n.fract() == 0.0 { format!("${n}") } else { format!("${n:.2}") } }
pub fn length_of(app: &App, song: &Song) -> String { if app.seconds > 0.0 && app.current.as_ref().is_some_and(|c| c.key == song.key) { clock(app.seconds) } else if song.length.is_empty() { "?:??".into() } else { song.length.clone() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_and_sheets() {
        assert_eq!((grouped(7), grouped(1336), grouped(1_000_000)), ("7".into(), "1,336".into(), "1,000,000".into()));
        assert_eq!((count(1, "era"), count(2, "era")), ("1 era".into(), "2 eras".into()));
        assert_eq!((base64_url(b"a"), base64_url(b"ab"), base64_url(b"abc>?")), ("YQ".into(), "YWI".into(), "YWJjPj8".into()));
        assert!(blocked("9 Vicious", "") && !blocked("Yeat", "x"));
    }
}
