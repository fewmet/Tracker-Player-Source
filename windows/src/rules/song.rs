use super::text::{Text, decomposed, field, re};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

/// One row of a tracker. `raw` is the row exactly as the site sent it, so saved playlists lose nothing.
#[derive(Debug)]
pub struct Song {
    pub raw: Value,
    pub name: String,
    pub era: String,
    pub artist: String,
    pub artist_name: String,
    pub section: String,
    pub date: String,
    pub notes: String,
    pub length: String,
    pub kind: String,
    pub quality: String,
    pub available_length: String,
    pub link: String,
    pub original_link: String,
    pub cell_link: String,
    pub cover: String,
    pub pillows_id: String,
    pub key: String,
    pub streaming_only: bool,
    pub on_album: bool,
    /// a leaked version of a song that has come out
    pub is_out: bool,
    pub era_year: i64,
    /// Why there is nothing to play, or "" when there is.
    pub unavailable: String,
}
impl PartialEq for Song {
    fn eq(&self, other: &Song) -> bool { self.key == other.key }
}
impl Song {
    pub fn new(raw: Value) -> Arc<Song> {
        let text = |key: &str| field(&raw, key);
        let mut song = Song {
            name: text("name"), era: text("era"), artist: text("artist"), artist_name: text("artistName"), section: text("section"), date: text("date"),
            notes: text("notes"), length: text("length"), kind: text("type"), quality: text("quality"), available_length: text("availableLength"),
            link: text("link"), original_link: text("originalLink"), cell_link: text("trackerCellLink"), cover: text("cover"), pillows_id: text("pillowsId"),
            streaming_only: raw["streamingOnly"] == true, on_album: raw["onAlbum"] == true, is_out: raw["isOut"] == true, era_year: raw["eraYear"].as_i64().unwrap_or(0),
            key: String::new(), unavailable: String::new(), raw,
        };
        let link = if song.original_link.is_empty() { &song.link } else { &song.original_link };
        song.key = format!("{}|{}|{}|{}|{link}", song.artist, song.section, song.era, song.name);
        let none = |text: &str| ["not available", "confirmed", "rumored", "conflicting sources"].contains(&text.to_lowercase().as_str());
        let (portion, quality, source) = (song.portion().to_string(), song.quality.trimmed().to_string(), song.original_link.to_lowercase());
        song.unavailable = if none(&portion) { portion }
            else if none(&quality) { quality }
            else if source.contains("krakenfiles.com") || source.contains("music.froste.lol") { "Unplayable Link".into() }
            else if song.streaming_only { "Streaming Only".into() } else { String::new() };
        Arc::new(song)
    }
    pub fn portion(&self) -> &str { if self.available_length.is_empty() { &self.kind } else { &self.available_length }.trimmed() }
    pub fn list(text: &str) -> Vec<Arc<Song>> {
        serde_json::from_str::<Vec<Value>>(text).unwrap_or_default().into_iter().map(Song::new).collect()
    }
}
pub type Songs = Vec<Arc<Song>>;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct ShowRules {
    pub hide_snippets: bool,
    pub hide_partial: bool,
    pub show_unavailable: bool,
    pub hide_released: bool,
}
impl ShowRules {
    fn hidden(&self, song: &Song) -> bool {
        if self.hide_released && song.is_out {
            return true;
        }
        if !self.hide_snippets && !self.hide_partial {
            return false;
        }
        let portion = song.portion().to_lowercase();
        self.hide_snippets && portion.contains("snippet") || self.hide_partial && portion.contains("partial")
    }
    pub fn playable(&self, song: &Song) -> bool { song.unavailable.is_empty() && !self.hidden(song) }
    pub fn visible(&self, songs: &[Arc<Song>]) -> Songs {
        songs.iter().filter(|s| !self.hidden(s) && (self.show_unavailable || s.unavailable.is_empty() || s.streaming_only)).cloned().collect()
    }
}

#[derive(Clone, Debug)]
pub struct Era {
    pub name: String,
    pub songs: Songs,
    pub year: i64,
    pub count: usize,
}
impl Era {
    pub fn more(&self) -> usize { self.songs.len() - self.count }
    pub fn count_text(&self) -> String { format!("{} {}", self.count, if self.count == 1 { "song" } else { "songs" }) }
}
/// Sorting inside an era. Songs that come out equal keep the tracker's own order, and playing the era in order follows what the list shows.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum EraSort {
    #[default]
    Tracker,
    Leak,
    Quality,
    Length,
    Name,
}
impl EraSort {
    /// what is saved, and what the list calls it
    pub const ALL: [(EraSort, &str, &str); 5] =
        [(EraSort::Tracker, "tracker", "Tracker order"), (EraSort::Leak, "leak", "By leak type"), (EraSort::Quality, "quality", "By quality"), (EraSort::Length, "length", "Longest first"), (EraSort::Name, "name", "A to Z")];
    pub fn of(key: &str) -> EraSort { EraSort::ALL.iter().find(|s| s.1 == key).map_or(EraSort::Tracker, |s| s.0) }
    pub fn sorted(self, songs: &[Arc<Song>]) -> Songs {
        let rank = |words: &[&str], value: &str| { let value = value.to_lowercase(); words.iter().position(|w| value.contains(w)).unwrap_or(words.len()) as i64 };
        let leak = |s: &Song| rank(&["og file", "full", "tagged", "edited", "stem", "partial", "vocals", "beat", "snippet"], s.portion());
        let quality = |s: &Song| rank(&["lossless", "cd", "high", "low", "recording", "performance"], &s.quality);
        let gone = |s: &Song| !s.unavailable.is_empty();
        let mut songs = songs.to_vec();
        match self {
            EraSort::Tracker => {}
            EraSort::Leak => songs.sort_by_cached_key(|s| (gone(s), leak(s), quality(s))),
            EraSort::Quality => songs.sort_by_cached_key(|s| (gone(s), quality(s), leak(s))),
            EraSort::Length => songs.sort_by_cached_key(|s| (gone(s), -i64::from(super::text::track_seconds(&s.length)))),
            EraSort::Name => songs.sort_by_cached_key(|s| search_text(&s.name)),
        }
        songs
    }
}
pub fn eras_of(visible: &[Arc<Song>]) -> Vec<Era> {
    let (mut eras, mut place): (Vec<Era>, HashMap<&str, usize>) = Default::default();
    for song in visible.iter().filter(|s| !s.era.is_empty()) {
        let at = *place.entry(&song.era).or_insert_with(|| {
            eras.push(Era { name: song.era.clone(), songs: Vec::new(), year: 0, count: 0 });
            eras.len() - 1
        });
        eras[at].songs.push(song.clone());
    }
    for era in &mut eras {
        era.year = era.songs.iter().map(|s| s.era_year).find(|y| *y != 0).unwrap_or(0);
        let album = era.songs.iter().filter(|s| s.on_album).count();
        era.count = if album > 0 { album } else { era.songs.len() };
    }
    eras
}

/// Without accents, in small letters; [other] says what becomes of everything that is not a-z or 0-9.
fn plain(text: &str, other: impl Fn(char) -> Option<char>) -> String {
    let mut out = String::new();
    for c in decomposed(text, false).to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)) {
        if c.is_ascii_digit() || c.is_ascii_lowercase() {
            out.push(c);
        } else if let Some(kept) = other(c) && (kept != ' ' || !out.ends_with(' ')) {
            out.push(kept);
        }
    }
    out.trimmed().into()
}
pub fn search_text(text: &str) -> String { plain(text, |c| (c != '\'' && c != '’').then_some(' ')) }
pub fn loose_era_name(era: &str) -> String { plain(era, |_| None) }
fn normal_era_name(era: &str) -> String { plain(era, |c| Some(if c.is_whitespace() || c == '\u{feff}' { ' ' } else { c })) }

/// What search looks through, worked out once because search runs on every letter typed.
pub struct SearchIndex(Vec<(Arc<Song>, String, String, String)>);
impl SearchIndex {
    pub fn new(songs: &[Arc<Song>]) -> SearchIndex {
        SearchIndex(songs.iter().map(|song| {
            let (name, era) = (search_text(&song.name), search_text(&song.era));
            let all = format!("{name} {era} {}", search_text(&song.notes));
            (song.clone(), name, era, all)
        }).collect())
    }
    pub fn find(&self, query: &str) -> Songs {
        let query = search_text(query);
        let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
        let Some(first) = words.first() else { return self.0.iter().map(|row| row.0.clone()).collect() };
        let has = |text: &str| words.iter().all(|word| text.contains(word));
        let mut hits: Vec<(i32, &Arc<Song>)> = self.0.iter().filter(|row| has(&row.3))
            .map(|(song, name, era, _)| (if has(name) { 10 } else { 0 } + if name.starts_with(first) { 4 } else { 0 } + if has(era) { 3 } else { 0 }, song)).collect();
        hits.sort_by_key(|hit| -hit.0); // keeps the tracker's order among equals
        hits.into_iter().map(|hit| hit.1.clone()).collect()
    }
}

/// Names and links in the order the site wrote them: the first of two alike names counts.
#[derive(Clone, Default, Debug)]
pub struct Links(Vec<(String, String)>);
impl Links {
    pub fn new(value: &Value) -> Links {
        Links(value.as_object().into_iter().flatten().filter_map(|(name, link)| link.as_str().filter(|l| !l.is_empty()).map(|l| (name.clone(), l.into()))).collect())
    }
}

/// The same cover, sharp enough for the player and the lyrics page. Lists keep the light one.
pub fn large_cover(url: &str) -> String {
    if url.starts_with("/sheet-image?") { return format!("{url}&large=1"); }
    url.strip_suffix("/600x600bb.jpg").map_or(url.into(), |start| format!("{start}/1200x1200bb.jpg"))
}

/// Era pictures of one tracker: `found` by the site, `hand` picked by a person (which win).
#[derive(Default)]
pub struct Covers {
    all: HashMap<String, String>,
    by_hand: HashMap<String, String>,
    normal: HashMap<String, String>,
    loose: HashMap<String, String>,
}
impl Covers {
    pub fn new(found: &Links, hand: &Links) -> Covers {
        let mut covers = Covers { all: found.0.iter().chain(&hand.0).cloned().collect(), ..Default::default() };
        for (name, link) in &hand.0 {
            covers.by_hand.entry(loose_era_name(name)).or_insert_with(|| link.clone());
        }
        for (name, _) in found.0.iter().chain(&hand.0) {
            let link = &covers.all[name];
            covers.normal.entry(normal_era_name(name)).or_insert_with(|| link.clone());
            covers.loose.entry(loose_era_name(name)).or_insert_with(|| link.clone());
        }
        covers
    }
    pub fn of(&self, era: &str, song: Option<&Song>) -> String {
        let squeezed = loose_era_name(era);
        let known = |map: &HashMap<String, String>| if squeezed.is_empty() { None } else { map.get(&squeezed).cloned() };
        let url = known(&self.by_hand).or_else(|| self.all.get(era).cloned()).or_else(|| self.normal.get(&normal_era_name(era)).cloned()).or_else(|| known(&self.loose))
            .or_else(|| song.map(|s| s.cover.trimmed()).filter(|c| c.starts_with("http")).map(Into::into)).unwrap_or_default();
        re!(r"(?i)^https?://a[0-9]+\.mzstatic\.com/(?:[a-z]{2}/)?r[0-9]+/(?:[0-9]+/)?(Music[0-9]*/v4/.+/[^/?#]+\.(?:jpe?g|png))$")
            .replace(&url, "https://is1-ssl.mzstatic.com/image/thumb/$1/600x600bb.jpg").into_owned()
    }
}
pub fn moving_cover(covers: &Links, era: &str) -> String {
    let wanted = loose_era_name(era);
    if wanted.is_empty() {
        return String::new();
    }
    let named = |name: &dyn Fn(&str) -> String| covers.0.iter().find(|(n, _)| name(n) == wanted);
    named(&loose_era_name).or_else(|| named(&|n| loose_era_name(&re!(r"(?i)\s*\[V[0-9]+\]\s*$").replace(n, "")))).map_or(String::new(), |c| c.1.clone())
}
