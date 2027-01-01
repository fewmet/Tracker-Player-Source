//! Finds the words of the song that is on, and when each of them is sung.

use super::app::App;
use crate::{net::{Web, encode}, rules::{lyrics::{Timed, choose_lyrics, genius_lyrics, heard_lyrics, time_lyrics}, song::Song, text::{clock, field, re, track_seconds}}};
use serde_json::{Value, json};
use std::{sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};

#[derive(Default)]
pub struct Words {
    pub open: bool,
    shown_for: String,
    /// changes with every song, so that a slow answer for the last one is dropped
    pub turn: Arc<AtomicU64>,
    /// changes with every new set of rows
    pub version: u64,
    pub timed: Option<Arc<Timed>>,
    pub plain: String,
    /// where the words come from, when that needs saying
    pub credit: String,
    /// what is being looked up, what is missing, why nothing follows
    pub note: String,
    pub link: Option<String>,
    pub can_retry: bool,
    pub shift: f64,
}

/// What came back so far. Lives on the thread that asks.
struct Search { web: Arc<Web>, data: Value, times: Value, seconds: f64 }
#[derive(Default)]
struct Found { timed: Timed, plain: String, credit: String, note: String, link: Option<String>, can_retry: bool }

fn genius(web: &Web, page: &str) -> String {
    if page.is_empty() || !page.bytes().all(|b| b.is_ascii_digit()) { return String::new(); }
    let reply = web.get(&format!("https://genius.com/songs/{page}/embed.js"));
    if reply.ok() { genius_lyrics(&reply.text) } else { String::new() }
}
fn merge(into: &mut Value, from: &Value) { if let (Some(into), Some(from)) = (into.as_object_mut(), from.as_object()) { for (k, v) in from { into.insert(k.clone(), v.clone()); } } }

impl Search {
    /// The lyrics as they came with a download.
    fn kept(web: &Arc<Web>, saved: &Value) -> Search { Search { web: web.clone(), data: saved["data"].clone(), times: saved["times"].clone(), seconds: saved["seconds"].as_f64().unwrap_or(0.0) } }
    /// A song can have several versions with other words: keeps the lyrics that are sung in this one.
    fn settle(&mut self) {
        if self.times["ears"].is_null() { return; }
        let mut all = vec![self.data.clone()];
        all.extend(self.data["others"].as_array().into_iter().flatten().map(|o| json!({ "lyrics": o, "source": "lrclib", "embedId": "", "url": "" })));
        let choose = |all: &[Value]| { let texts: Vec<String> = all.iter().map(|a| field(a, "lyrics")).collect(); choose_lyrics(&texts.iter().map(String::as_str).collect::<Vec<_>>(), &self.times, self.seconds) };
        let mut best = choose(&all);
        let own = field(&self.data, "embedId");
        for page in self.data["embeds"].as_array().cloned().unwrap_or_default() {
            if best.as_ref().is_some_and(|b| b.score >= 0.4) || field(&page, "embedId") == own { continue; }
            let words = genius(&self.web, &field(&page, "embedId"));
            if words.is_empty() { continue; }
            let mut one = page;
            one["lyrics"] = words.into();
            all.push(one);
            best = choose(&all);
        }
        match best {
            Some(best) => { let from = all[best.index].clone(); merge(&mut self.data, &from); self.data["lyrics"] = best.text.into(); }
            // no timed file for this length either: what was heard is better than nothing
            None if time_lyrics(&self.data, self.seconds, &Value::Null).rows.is_empty() => {
                let heard = heard_lyrics(&self.times);
                if !heard.is_empty() { merge(&mut self.data, &json!({ "lyrics": heard, "source": "heard", "embedId": "", "url": "" })); }
            }
            None => {}
        }
    }
    fn found(&self) -> Found {
        let timed = time_lyrics(&self.data, self.seconds, &self.times);
        let (plain, source, url) = (field(&self.data, "lyrics"), field(&self.data, "source"), field(&self.data, "url"));
        let others: Vec<String> = self.data["synced"].as_array().into_iter().flatten().filter_map(|s| s["duration"].as_f64()).map(clock).collect();
        let note = if !timed.rows.is_empty() { String::new() }
            else if plain.is_empty() { "The words didn't load from Genius.".into() }
            else if !self.times["ears"].is_null() { "These lyrics don't match what is sung in this version, so they can't follow it.".into() }
            else if others.is_empty() { "These lyrics aren't timed yet, so they can't follow the song.".into() }
            else { format!("Not synced: this file is {}, and the timed lyrics are for {}.", clock(self.seconds), others.join(", ")) };
        Found { note, can_retry: plain.is_empty(), link: (source == "genius").then(|| if url.is_empty() { "https://genius.com".into() } else { url }),
            credit: match source.as_str() { "genius" => "Genius", "heard" => "Written down by ear, so some words can be wrong", _ => "LRCLIB" }.into(), plain, timed }
    }
}

/// Everything about a song's lyrics, for a download. The first time, the site has to listen to the song, which takes a few seconds. None when the site can't be reached.
pub fn for_keeping(web: &Arc<Web>, song: &Song, artist: &str) -> Option<Value> {
    let file = song_file(&song.link);
    let words = web.get(&format!("/lyrics?title={}&artist={}&versions=1", encode(&song.name), encode(artist)));
    if !words.ok() { return None; }
    let mut data = words.json;
    if data["found"] != true { return Some(json!({ "data": data, "times": null, "seconds": 0 })); }
    let page = field(&data, "embedId");
    if !page.is_empty() { data["lyrics"] = genius(web, &page).into(); }
    let seconds = file.as_ref().filter(|f| f.0 == "stream").and_then(|f| web.get(&format!("/song-length/{}", f.1)).json["seconds"].as_f64()).filter(|s| *s > 0.0).unwrap_or_else(|| f64::from(track_seconds(&song.length)));
    let mut times = Value::Null;
    if let Some((kind, id)) = &file {
        let ready = web.get(&times_of(kind, id));
        if ready.ok() && ready.json.is_object() { times = ready.json; }
        let until = Instant::now() + Duration::from_secs(180);
        while times.is_null() && Instant::now() < until {
            let reply = web.get(&format!("/lyric-ears/{kind}/{id}"));
            match (reply.ok(), field(&reply.json, "state").as_str()) { (true, "ready") => times = reply.json, (true, "listening") => std::thread::sleep(Duration::from_millis(1500)), _ => break }
        }
    }
    let mut search = Search { web: web.clone(), data, times, seconds };
    search.settle();
    Some(json!({ "data": search.data, "times": search.times, "seconds": seconds }))
}
fn song_file(link: &str) -> Option<(String, String)> { re!(r"(?i)^/(stream|imgur|pixeldrain|exoshare)/([A-Za-z0-9_-]+)$").captures(link).map(|c| (c[1].to_lowercase(), c[2].to_string())) }
fn times_of(kind: &str, id: &str) -> String { format!("/lyric-times/{}{id}.json", if kind == "stream" { String::new() } else { format!("{kind}-") }) }

impl App {
    pub fn open_lyrics(&mut self, on: bool) { if self.words.open == on { return; } self.words.open = on; if on { self.load_lyrics(); } }
    pub fn lyrics_for_new_song(&mut self) {
        self.words.turn.fetch_add(1, Relaxed);
        self.words = Words { open: self.words.open, turn: self.words.turn.clone(), version: self.words.version + 1, ..Default::default() };
        if self.words.open { self.load_lyrics(); }
    }
    pub fn retry_lyrics(&mut self) { self.words.shown_for.clear(); self.load_lyrics(); }
    fn load_lyrics(&mut self) {
        let Some(song) = self.current.clone().filter(|s| s.key != self.words.shown_for) else { return };
        let turn = self.words.turn.fetch_add(1, Relaxed) + 1;
        self.words = Words { open: self.words.open, turn: self.words.turn.clone(), version: self.words.version + 1, shown_for: song.key.clone(), note: "Looking up the lyrics…".into(), ..Default::default() };
        if !self.online && let Some(saved) = self.kept_words(&song) {
            let search = Search::kept(&self.web, &saved);
            let found = if search.data["found"] == true { search.found() } else { let why = field(&search.data, "reason"); Found { note: if why.is_empty() { "No lyrics found.".into() } else { why }, ..Default::default() } };
            return self.show_lyrics(&song, found);
        }
        let (web, post, now, artist, known) = (self.web.clone(), self.post.clone(), self.words.turn.clone(), self.artist_of(&song), self.file_seconds());
        std::thread::spawn(move || {
            let gone = || now.load(Relaxed) != turn;
            let tell = |found: Found| { let song = song.clone(); post(Box::new(move |app: &mut App| if app.words.turn.load(Relaxed) == turn { app.show_lyrics(&song, found); })) };
            let file = song_file(&song.link);
            let (words, length, times) = std::thread::scope(|scope| {
                let words = scope.spawn(|| web.get(&format!("/lyrics?title={}&artist={}&versions=1", encode(&song.name), encode(&artist))));
                let length = scope.spawn(|| file.as_ref().filter(|f| f.0 == "stream").map(|f| web.get(&format!("/song-length/{}", f.1))));
                let times = scope.spawn(|| file.as_ref().map(|f| web.get(&times_of(&f.0, &f.1))));
                (words.join().unwrap_or_default(), length.join().ok().flatten(), times.join().ok().flatten())
            });
            if gone() { return; }
            if !words.ok() { return tell(Found { note: words.error(), can_retry: true, ..Default::default() }); }
            let mut data = words.json;
            if data["found"] != true {
                let or = |text: String, other: &str| if text.is_empty() { other.to_string() } else { text };
                let query = or(field(&data, "query"), &song.name);
                return tell(Found { note: or(field(&data, "reason"), "No lyrics found."), link: Some(or(field(&data, "url"), &format!("https://genius.com/search?q={}", encode(&format!("{artist} {query}"))))), ..Default::default() });
            }
            let page = field(&data, "embedId");
            if !page.is_empty() { data["lyrics"] = genius(&web, &page).into(); }
            let times = times.filter(|t| t.ok() && t.json.is_object()).map_or(Value::Null, |t| t.json);
            let seconds = length.and_then(|l| l.json["seconds"].as_f64()).filter(|s| *s > 0.0).unwrap_or(if known > 0.0 { known } else { f64::from(track_seconds(&song.length)) });
            let timed_before = !times.is_null();
            let mut search = Search { web: web.clone(), data, times, seconds };
            search.settle();
            if gone() { return; }
            let first = search.found();
            let follows = !first.timed.rows.is_empty();
            tell(first);
            let Some((kind, id)) = file.filter(|_| !timed_before) else { return };
            // the first time anyone opens a song's lyrics the site listens to the song, which takes a few seconds
            let until = Instant::now() + Duration::from_secs(180);
            while Instant::now() < until && !gone() {
                let reply = web.get(&format!("/lyric-ears/{kind}/{id}"));
                let state = if reply.ok() { field(&reply.json, "state") } else if (1..500).contains(&reply.status) { "none".into() } else { "listening".into() };
                if state == "ready" { search.times = reply.json; search.settle(); return tell(search.found()); }
                if state != "listening" { break; }
                if !follows && reply.ok() { post(Box::new(move |app| if app.words.turn.load(Relaxed) == turn { app.words.note = "Listening to the song to time these lyrics. They start following in a moment.".into(); })); }
                std::thread::sleep(Duration::from_millis(1500));
            }
            if !follows { tell(search.found()); }
        });
    }
    fn show_lyrics(&mut self, song: &Song, found: Found) {
        let words = &mut self.words;
        words.version += 1;
        (words.plain, words.credit, words.note, words.link, words.can_retry) = (found.plain, found.credit, found.note, found.link, found.can_retry);
        if words.can_retry { words.shown_for.clear(); }
        words.timed = (!found.timed.rows.is_empty()).then(|| Arc::new(found.timed));
        self.words.shift = self.store.get(&self.shift_key(song)).and_then(|t| t.parse().ok()).unwrap_or(0.0);
    }
    fn shift_key(&self, song: &Song) -> String { format!("lyricsShift{}:{}", if self.words.timed.as_ref().is_some_and(|t| t.exact) { "Exact" } else { "" }, song.key) }
    pub fn nudge(&mut self, by: f64) {
        let Some(song) = self.current.clone() else { return };
        self.words.shift = ((self.words.shift + by) * 10.0).round() / 10.0;
        let (key, shift) = (self.shift_key(&song), self.words.shift);
        self.store.set(&key, (shift != 0.0).then(|| shift.to_string()));
    }
    /// The song's time as the lyrics see it.
    pub fn lyric_time(&self) -> f64 { self.in_file(self.sound.position()) + if self.words.timed.as_ref().is_some_and(|t| t.exact) { 0.04 } else { 0.12 } + self.words.shift }
}
