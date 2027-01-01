//! Wrapped: a listener's year as a row of cards, as on the site. The server works out the year and leaves out what it can't know; a card without
//! its numbers doesn't show. Every card is drawn by one function, so what is on the screen, the picture people copy and the video are the same thing.

use super::{app::{App, count, grouped}, os, pictures::{Pixels, png}, screens::Screen, sheets::{Ask, Sheet}, ui::{Rect, Ui, hsl, id, rect}};
use crate::{net::encode, paint::{Ink, ty}, rules::song::{Song, Songs, large_cover, loose_era_name}, sound::{Preview, Raw, Span}, video};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicU8, Ordering::Relaxed}, mpsc::{SyncSender, TrySendError, sync_channel}}, time::{Duration, Instant}};
use tao::keyboard::Key;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

const W: f32 = 1080.0;
const H: f32 = 1440.0;
const EDGE: f32 = 84.0;
const WIDE: f32 = W - EDGE * 2.0;
const FOOT: f32 = H - 70.0;
const SITE: &str = "https://trackerplayer.duckdns.org";
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const INK: Ink = Ink(0xF7F5F0, 1.0);
const SOFT: Ink = Ink(0xF7F5F0, 0.74);
const LINE: Ink = Ink(0xF7F5F0, 0.2);
const BACK: Ink = Ink(0x0C0C0C, 1.0);
const MUSIC: &str = "wrappedMusic";

// ---- the year ----

/// An era, an artist or a song of the year.
#[derive(Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default, rename_all = "camelCase")]
struct One { artist: String, artist_name: String, era: String, name: String, n: u64, rank: u64, of: u64, at: i64 }
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Day { day: String, n: u64 }
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Made { year: i64, share: f64 }
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Way { name: String, why: String }
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Closest { username: String, eras: Vec<One>, of: u64 }
#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
struct Year {
    year: i64, over: bool, username: String, total: u64, enough: bool, needed: u64, today: i64, since: Option<i64>,
    artist_count: u64, era_count: u64, artists: Vec<One>, eras: Vec<One>, r#type: Way, closest: Option<Closest>,
    songs: Option<Vec<One>>, minutes: Option<u64>, finished: u64, months: Option<Vec<u64>>, hours: Option<Vec<u64>>, days: u64, streak: u64,
    busiest: Option<Day>, first: Option<One>, new_artists: Option<Vec<String>>, made: Option<Made>,
}

fn many(n: u64, one: &str) -> String { count(n as usize, one) }
fn number(n: u64) -> String { grouped(n as usize) }
fn hour_name(hour: usize) -> String { format!("{} {}", if hour.is_multiple_of(12) { 12 } else { hour % 12 }, if hour < 12 { "AM" } else { "PM" }) }
fn ranked(one: &One) -> String { if one.of > 1 { format!("Number {} of {} listeners", number(one.rank), number(one.of)) } else { String::new() } }
fn list(names: &[String]) -> String { match names { [] => String::new(), [one] => one.clone(), [some @ .., last] => format!("{} and {last}", some.join(", ")) } }
/// "December 31" for thousandths of a second since 1970.
fn date(at: i64) -> String {
    let days = at.div_euclid(86_400_000) + 719_468;
    let of = days.rem_euclid(146_097);
    let year = (of - of / 1460 + of / 36_524 - of / 146_096) / 365;
    let day = of - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    format!("{} {}", MONTHS[((month + 2) % 12) as usize], day - (153 * month + 2) / 5 + 1)
}
fn day_name(day: &str) -> String { let part = |n: usize| day.split('-').nth(n).and_then(|p| p.parse::<usize>().ok()).unwrap_or(1); format!("{} {}", MONTHS[(part(1) - 1).min(11)], part(2)) }
/// The same moment on this PC's clock.
fn local(at: i64) -> i64 {
    use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime}};
    const SINCE: i64 = 11_644_473_600_000; // Windows counts from 1601
    let of = |t: FILETIME| (i64::from(t.dwHighDateTime) << 32 | i64::from(t.dwLowDateTime)) / 10_000 - SINCE;
    let ticks = ((at + SINCE) * 10_000) as u64;
    unsafe {
        let (mut there, mut here, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        let done = FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut there).and_then(|()| SystemTimeToTzSpecificLocalTime(None, &there, &mut here)).and_then(|()| SystemTimeToFileTime(&here, &mut out));
        if done.is_ok() { of(out) } else { at }
    }
}
/// "Europe/Berlin", the way the site knows the time zone of this PC.
fn zone() -> String { windows::Globalization::Calendar::new().and_then(|c| c.GetTimeZone()).map(|z| z.to_string()).ok().filter(|z| !z.is_empty()).unwrap_or("UTC".into()) }
fn best(all: &[u64]) -> usize { let most = all.iter().max().copied().unwrap_or(0); all.iter().position(|n| *n == most).unwrap_or(0) }

// ---- covers and colours ----

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Tint { h: u32, s: f32 }
/// The colour a cover is remembered by: its most common strong hue.
fn tint_of(from: &Pixels) -> Tint {
    const SIZE: u32 = 32;
    let (mut hues, mut strong) = ([0f32; 24], 0f32);
    for y in 0..SIZE { for x in 0..SIZE {
        let range = |n: u32, of: u32| (n * of / SIZE)..((n + 1) * of / SIZE).max(n * of / SIZE + 1).min(of);
        let (mut sum, mut n) = ([0u32; 3], 0f32);
        for py in range(y, from.h) { for px in range(x, from.w) { let at = (py * from.w + px) as usize * 4; for (n, sum) in sum.iter_mut().enumerate() { *sum += u32::from(from.bytes[at + n]); } n += 255.0; } }
        let [b, g, r] = sum.map(|v| v as f32 / n.max(1.0));
        let most = r.max(g).max(b);
        let spread = most - r.min(g).min(b);
        if spread < 0.12 { continue; }
        let hue = (if most == r { (g - b) / spread + 6.0 } else if most == g { (b - r) / spread + 2.0 } else { (r - g) / spread + 4.0 }) % 6.0;
        hues[(hue * 4.0) as usize % 24] += spread;
        strong += spread;
    } }
    let top = hues.iter().copied().fold(0f32, f32::max);
    Tint { h: hues.iter().position(|h| *h == top).unwrap_or(0) as u32 * 15 + 7, s: (strong / (SIZE * SIZE) as f32 * 4.0).min(0.62) }
}
struct Shown { pixels: Option<Pixels>, tint: Tint, bitmap: Option<ID2D1Bitmap1> }
fn key_of(one: &One, photo: bool) -> String { format!("{}|{}", one.artist, if photo { "the artist" } else { &one.era }) }
/// "deep" is a dark ground, the other a strong one. Both are dark enough for white text.
fn ground(tint: Tint, full: bool) -> u32 {
    let strong = if full && tint.s > 0.08 { tint.s.max(0.42) } else { tint.s };
    let yellow = if tint.h > 40 && tint.h < 190 { 0.72 } else { 1.0 }; // these hues look lighter than they measure
    hsl(tint.h, (strong * 100.0).round() / 100.0, if full { (33.0f32 * yellow).round() / 100.0 } else { 0.13 })
}

// ---- drawing ----

fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
fn turn(t: f32, i: usize) -> f32 { ease((t - i as f32 * 0.08) / 0.55) }

#[derive(Clone, Copy)]
struct Words { size: f32, least: f32, weight: i32, width: f32, lines: usize, ink: Ink, lead: f32 }
const fn words(size: f32) -> Words { Words { size, least: 44.0, weight: 700, width: WIDE, lines: 1, ink: INK, lead: 1.08 } }
type Fits = HashMap<u64, (f32, Vec<String>)>;

/// Draws in the card's own units, wherever and however large the card is.
struct Pen<'a> { ui: &'a mut Ui, fits: &'a mut Fits, pictures: &'a HashMap<String, Shown>, x: f32, y: f32, zoom: f32, alpha: f32, down: f32 }
impl Pen<'_> {
    fn wide(&mut self, text: &str, size: f32, weight: i32) -> f32 { self.ui.measure(text, ty(size, weight), 1e6).0 }
    fn fill(&self, at: Rect, corner: f32, ink: impl Into<Ink>) { self.ui.p.round(self.place(at).d(), corner * self.zoom, ink.into().a(self.alpha)); }
    fn place(&self, at: Rect) -> Rect { rect(self.x + at.x * self.zoom, self.y + (at.y + self.down) * self.zoom, at.w * self.zoom, at.h * self.zoom) }
    /// One line, standing on [y].
    fn line(&mut self, text: &str, x: f32, y: f32, size: f32, weight: i32, ink: Ink) {
        let layout = self.ui.layout(text, ty(size * self.zoom, weight), 1e6).0;
        let up = self.ui.p.baseline(&layout);
        self.ui.p.put(&layout, self.x + x * self.zoom, self.y + (y + self.down) * self.zoom - up, ink.a(self.alpha));
    }
    /// Moves and fades what is drawn inside in.
    fn enter(&mut self, amount: f32, from: f32, draw: impl FnOnce(&mut Self)) {
        let old = (self.alpha, self.down);
        (self.alpha, self.down) = (old.0 * amount, old.1 + (1.0 - amount) * from);
        if amount > 0.0 { draw(self); }
        (self.alpha, self.down) = old;
    }
    fn cut(&mut self, text: &str, size: f32, weight: i32, width: f32) -> String {
        if self.wide(text, size, weight) <= width { return text.into(); }
        let mut letters: Vec<char> = text.chars().collect();
        loop {
            let short = format!("{}\u{2026}", letters.iter().collect::<String>().trim_end());
            if letters.is_empty() || self.wide(&short, size, weight) <= width { return short; }
            letters.pop();
        }
    }
    fn wrap(&mut self, text: &str, size: f32, weight: i32, width: f32) -> Vec<String> {
        let mut lines: Vec<String> = vec![];
        for word in text.split_whitespace() {
            let longer = lines.last().map(|last| format!("{last} {word}"));
            match longer { Some(longer) if self.wide(&longer, size, weight) <= width => *lines.last_mut().unwrap() = longer, _ => lines.push(word.into()) }
        }
        if lines.is_empty() { lines.push(String::new()); }
        lines
    }
    /// Writes text from its top, as big as fits in the lines it may take. Returns where it ends.
    fn write(&mut self, text: &str, x: f32, y: f32, w: Words) -> f32 {
        let key = id((text, w.size.to_bits(), w.least.to_bits(), w.weight, w.width.to_bits(), w.lines));
        let (size, rows) = match self.fits.get(&key) {
            Some(known) => known.clone(),
            None => {
                let mut size = w.size;
                let mut rows = loop {
                    let rows = self.wrap(text, size, w.weight, w.width);
                    if size <= w.least || (rows.len() <= w.lines && rows.iter().all(|row| self.wide(row, size, w.weight) <= w.width)) { break rows; }
                    size -= 4.0;
                };
                if rows.len() > w.lines { let rest = rows.split_off(w.lines - 1).join(" "); rows.push(rest); }
                let rows: Vec<String> = rows.iter().map(|row| self.cut(row, size, w.weight, w.width)).collect();
                self.fits.insert(key, (size, rows.clone()));
                (size, rows)
            }
        };
        for (i, row) in rows.iter().enumerate() { self.line(row, x, y + size * 0.8 + i as f32 * size * w.lead, size, w.weight, w.ink); }
        y + size * 0.8 + (rows.len() - 1) as f32 * size * w.lead + size * 0.24
    }
    /// An artist without a photo keeps the cover of their top era.
    fn picture_of(&self, one: &One, photo: bool) -> (Option<ID2D1Bitmap1>, Tint) {
        let found = photo.then(|| self.pictures.get(&key_of(one, true))).flatten().or_else(|| self.pictures.get(&key_of(one, false)));
        found.map_or((None, Tint::default()), |f| (f.bitmap.clone(), f.tint))
    }
    fn cover(&mut self, year: &Year, one: &One, x: f32, y: f32, size: f32, photo: bool) {
        let (picture, tint) = self.picture_of(one, photo);
        let corner = if size > 400.0 { 20.0 } else { 10.0 };
        let at = rect(x, y, size, size);
        if let Some(picture) = picture { let to = self.place(at); return self.ui.p.image(&picture, to.d(), corner * self.zoom, self.alpha); }
        self.fill(at, corner, hsl(tint.h, 0.3, 0.26));
        if size <= 300.0 {
            let name = if one.era.is_empty() { year.artists.iter().find(|a| a.artist == one.artist).map_or("", |a| &a.name) } else { &one.era };
            let first: String = name.chars().take(1).collect();
            self.write(&first, x + size * 0.32, y + size * 0.24, Words { least: size * 0.56, width: size, ..words(size * 0.56) });
        } else { self.write(&one.era, x + size * 0.09, y + size * 0.09, Words { least: size * 0.07, width: size * 0.82, lines: 4, ..words(size * 0.16) }); }
    }
    fn heading(&mut self, t: f32, text: &str) { self.enter(turn(t, 0), 36.0, |p| { p.write(text, EDGE, 96.0, Words { lines: 2, ..words(88.0) }); }); }
    /// A big number or name with a line or two under it.
    fn figure(&mut self, t: f32, above: &str, big: &str, below: &str) {
        self.enter(turn(t, 0), 36.0, |p| { p.write(above, EDGE, 96.0, Words { weight: 500, lines: 3, lead: 1.2, ..words(56.0) }); });
        let old = self.alpha;
        self.alpha = 0.0; // only to know where it ends
        let large = Words { least: 96.0, weight: 800, lines: 2, lead: 0.98, ..words(300.0) };
        let end = self.write(big, EDGE, 430.0, large);
        self.alpha = old;
        self.enter(turn(t, 1), 36.0, |p| { p.write(big, EDGE, 430.0, large); });
        self.enter(turn(t, 3), 36.0, |p| { p.write(below, EDGE, end + 48.0, Words { weight: 500, lines: 6, lead: 1.25, ..words(56.0) }); });
    }
    /// The same with room for a chart.
    fn figure_top(&mut self, t: f32, above: &str, big: &str, below: &str) {
        self.enter(turn(t, 0), 36.0, |p| { p.write(above, EDGE, 96.0, Words { weight: 500, ..words(56.0) }); });
        self.enter(turn(t, 1), 36.0, |p| { p.write(big, EDGE, 190.0, Words { weight: 800, ..words(170.0) }); });
        self.enter(turn(t, 2), 36.0, |p| { p.write(below, EDGE, 400.0, Words { weight: 500, ink: SOFT, lines: 2, lead: 1.25, ..words(46.0) }); });
    }
    /// A large cover with a name and what there is to say about it.
    fn portrait(&mut self, year: &Year, t: f32, one: &One, above: &str, title: &str, below: &str) {
        self.enter(turn(t, 0), 36.0, |p| { p.write(above, EDGE, 80.0, Words { weight: 500, ..words(56.0) }); });
        self.enter(turn(t, 1), 36.0, |p| p.cover(year, one, EDGE, 172.0, WIDE, false));
        self.enter(turn(t, 3), 36.0, |p| {
            let end = p.write(title, EDGE, 1112.0, Words { least: 56.0, weight: 800, lines: 2, ..words(76.0) });
            p.write(below, EDGE, end + 8.0, Words { weight: 500, ink: SOFT, ..words(46.0) });
        });
    }
    /// Cover, title, a line below it and the number of plays.
    fn rows(&mut self, year: &Year, t: f32, items: &[(One, bool, String, String)]) {
        const SIZE: f32 = 156.0;
        for (i, (one, photo, title, sub)) in items.iter().enumerate() {
            self.enter(turn(t, i + 1), 36.0, |p| {
                let y = 268.0 + i as f32 * 196.0;
                p.cover(year, one, EDGE, y, SIZE, *photo);
                let plays = number(one.n);
                let wide = p.wide(&plays, 46.0, 600);
                p.line(&plays, W - EDGE - wide, y + 76.0, 46.0, 600, INK);
                let x = EDGE + SIZE + 36.0;
                let width = W - EDGE - x - wide - 32.0;
                p.write(title, x, y + if sub.is_empty() { 54.0 } else { 30.0 }, Words { width, ..words(52.0) });
                if !sub.is_empty() { p.write(sub, x, y + 92.0, Words { least: 40.0, weight: 400, width, ink: SOFT, ..words(40.0) }); }
            });
        }
    }
    /// One series, with the highest bar in full white.
    fn bars(&mut self, t: f32, values: &[u64], labels: &[String]) {
        let (top, bottom) = (620.0, 1220.0);
        let most = values.iter().max().copied().unwrap_or(1).max(1);
        let step = WIDE / values.len() as f32;
        let wide = step * 0.72;
        self.fill(rect(EDGE, bottom, WIDE, 3.0), 0.0, LINE);
        for (i, value) in values.iter().enumerate() {
            let high = *value == most;
            let tall = (bottom - top) * *value as f32 / most as f32 * ease(t * 1.5 - i as f32 / values.len() as f32 * 0.4);
            if tall > 1.0 {
                let at = rect(EDGE + i as f32 * step + (step - wide) / 2.0, bottom - tall, wide, tall);
                // only the upper corners are round
                self.ui.push(self.place(at));
                self.fill(rect(at.x, at.y, at.w, at.h + 16.0), 8.0, if high { INK } else { Ink(0xF7F5F0, 0.42) });
                self.ui.pop();
            }
            if !labels[i].is_empty() {
                let weight = if high { 700 } else { 400 };
                let width = self.wide(&labels[i], 40.0, weight);
                self.line(&labels[i], (EDGE + (i as f32 + 0.5) * step - width / 2.0).clamp(EDGE, W - EDGE - width), bottom + 58.0, 40.0, weight, if high { INK } else { SOFT });
            }
        }
    }
}

// ---- the cards ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Start, Plays, Minutes, Guess, TopEra, TopEras, TopSong, TopSongs, TopArtists, New, Months, Hours, Streak, First, Made, Way, Closest, Summary }
/// `film` is how many seconds it gets in the video; without any it is left out of it.
#[derive(Clone, Copy, Debug)]
struct Card { kind: Kind, ground: u32, film: f32 }
impl Card { fn bare(&self) -> bool { matches!(self.kind, Kind::Start | Kind::Guess | Kind::Summary) } }

fn make_cards(y: &Year, tint: impl Fn(&One) -> Tint) -> Vec<Card> {
    let mut all = vec![];
    let artist = |n: usize| One { artist: y.artists[n].artist.clone(), era: y.artists[n].era.clone(), ..Default::default() };
    let top = y.eras.first().cloned().unwrap_or_else(|| artist(0));
    let pick = |i: usize| if y.eras.is_empty() { artist(0) } else { y.eras[i % y.eras.len()].clone() };
    let mut add = |kind, full: bool, one: &One, film| all.push(Card { kind, ground: ground(tint(one), full), film });
    add(Kind::Start, false, &top, 2.0);
    add(Kind::Plays, true, &pick(1), 1.8);
    if y.minutes.is_some_and(|m| m > 0) { add(Kind::Minutes, false, &pick(2), 1.8); }
    if y.eras.len() >= 3 { add(Kind::Guess, false, &One::default(), 0.0); }
    if !y.eras.is_empty() { add(Kind::TopEra, true, &top, 2.0); }
    if y.eras.len() >= 3 { add(Kind::TopEras, false, &pick(1), 2.2); }
    if let Some(songs) = y.songs.as_ref().filter(|s| !s.is_empty()) {
        add(Kind::TopSong, true, &songs[0], 2.0);
        if songs.len() >= 3 { add(Kind::TopSongs, false, &songs[1], 2.2); }
    }
    if y.artists.len() >= 2 { add(Kind::TopArtists, true, &artist(1), 2.2); }
    if y.new_artists.as_ref().is_some_and(|n| !n.is_empty()) { add(Kind::New, false, &pick(3), 0.0); }
    if y.months.as_ref().is_some_and(|m| m.iter().filter(|n| **n > 0).count() >= 2) { add(Kind::Months, true, &pick(2), 1.8); }
    if y.hours.as_ref().is_some_and(|h| !h.is_empty()) { add(Kind::Hours, false, &pick(4), 0.0); }
    if y.streak >= 3 && y.busiest.is_some() { add(Kind::Streak, true, &pick(3), 0.0); }
    if let Some(first) = &y.first { add(Kind::First, false, first, 0.0); }
    if y.made.is_some() { add(Kind::Made, true, &pick(1), 0.0); }
    add(Kind::Way, false, &top, 1.8);
    if let Some(closest) = &y.closest { add(Kind::Closest, true, closest.eras.get(1).unwrap_or(&top), 0.0); }
    add(Kind::Summary, false, &top, 3.0);
    all
}
/// The three eras to pick the most played one from, by their names.
fn choices(y: &Year) -> Vec<One> { let mut some: Vec<One> = y.eras.iter().take(3).cloned().collect(); some.sort_by_key(|e| e.era.to_lowercase()); some }

/// What the cards need besides the pen.
struct Scene<'a> { year: &'a Year, heading: &'a dyn Fn(&One) -> String, guess: Option<usize> }
impl Scene<'_> {
    fn paint(&self, pen: &mut Pen, card: Card, t: f32) {
        let whole = pen.place(rect(0.0, 0.0, W, H));
        pen.ui.p.round(whole.d(), if pen.zoom < 1.0 { 12.0 } else { 0.0 }, card.ground.into());
        self.draw(pen, card.kind, t);
        if card.bare() { return; }
        pen.line("Tracker Player", EDGE, FOOT, 40.0, 500, SOFT);
        let year = self.year.year.to_string();
        let wide = pen.wide(&year, 40.0, 500);
        pen.line(&year, W - EDGE - wide, FOOT, 40.0, 500, SOFT);
    }
    fn draw(&self, pen: &mut Pen, kind: Kind, t: f32) {
        let y = self.year;
        let growing = |n: u64| number((n as f32 * (0.6 + 0.4 * ease(t * 1.4))).round() as u64);
        let shown = |n: u64| if t >= 1.0 { number(n) } else { growing(n) };
        match kind {
            Kind::Start => {
                let until = if y.over { "January to December".into() } else { format!("So far, up to {}", date(y.today)) };
                let since = y.since.map_or(until, |at| format!("Counted from {}, when you made your account", date(local(at))));
                pen.enter(turn(t, 0), 36.0, |p| { p.write(&y.username, EDGE, 84.0, Words { weight: 500, ..words(72.0) }); });
                pen.enter(turn(t, 1), 36.0, |p| { p.write(&y.year.to_string(), EDGE, 160.0, Words { weight: 800, ..words(392.0) }); });
                pen.enter(turn(t, 2), 36.0, |p| { p.write(&since, EDGE, 552.0, Words { weight: 500, ink: SOFT, lines: 2, lead: 1.25, ..words(44.0) }); });
                let across = if y.eras.len() >= 6 { 3 } else if y.eras.len() >= 2 { 2 } else { 1 };
                let size = (WIDE - 24.0 * (across - 1) as f32) / across as f32;
                let some: &[One] = if y.eras.is_empty() { &y.artists[..1] } else { &y.eras[..if across == 3 { 6 } else { across }] };
                for (i, era) in some.iter().enumerate() { pen.enter(turn(t, i + 2), 90.0, |p| p.cover(y, era, EDGE + (i % across) as f32 * (size + 24.0), 716.0 + (i / across) as f32 * (size + 24.0), size, false)); }
            }
            Kind::Plays => pen.figure(t, &format!("Your plays in {}", y.year), &shown(y.total), &format!("from {}{}", many(y.artist_count, "artist"), if y.era_count > 0 { format!(" and {}", many(y.era_count, "era")) } else { String::new() })),
            Kind::Minutes => {
                let n = y.minutes.unwrap_or(0);
                let long = if n >= 2880 { many((n as f64 / 1440.0).round() as u64, "full day") } else { many((n as f64 / 60.0).round() as u64, "hour") };
                pen.figure(t, "Time spent listening", &shown(n), &format!("minutes, or {long}. You played {}% of songs to the end", y.finished));
            }
            Kind::Guess => {
                pen.heading(t, "Which era did you play most?");
                for (i, era) in choices(y).iter().enumerate() {
                    pen.enter(turn(t, i + 1), 36.0, |p| {
                        let place = 372.0 + i as f32 * 320.0;
                        let (done, right) = (self.guess.is_some(), self.guess.is_some() && *era == y.eras[0]);
                        if done && !right { p.alpha *= 0.4; }
                        let tint = p.picture_of(era, false).1;
                        p.fill(rect(EDGE, place, WIDE, 288.0), 24.0, if right { ground(tint, true).into() } else { Ink(0xF7F5F0, 0.09) });
                        p.cover(y, era, EDGE + 28.0, place + 28.0, 232.0, false);
                        p.write(&era.era, EDGE + 300.0, place + if done { 64.0 } else { 92.0 }, Words { width: WIDE - 340.0, lines: 2, ..words(60.0) });
                        if done { p.write(&format!("{}{}", many(era.n, "play"), if self.guess == Some(i) { ", your guess" } else { "" }), EDGE + 300.0, place + 204.0, Words { least: 40.0, weight: 500, width: WIDE - 340.0, ink: SOFT, ..words(42.0) }); }
                    });
                }
            }
            Kind::TopEra => { let top = &y.eras[0]; let rank = ranked(top); pen.portrait(y, t, top, "Your top era", &top.era, &format!("{}{}{rank}", many(top.n, "play"), if rank.is_empty() { "" } else { ". " })); }
            Kind::TopEras => { pen.heading(t, "Top eras"); let rows: Vec<_> = y.eras.iter().take(5).map(|e| (e.clone(), false, e.era.clone(), e.artist_name.clone())).collect(); pen.rows(y, t, &rows); }
            Kind::TopSong => if let Some(song) = y.songs.iter().flatten().next() { pen.portrait(y, t, song, "Your top song", &(self.heading)(song), &format!("{}. {}", song.artist_name, many(song.n, "play"))); },
            Kind::TopSongs => { pen.heading(t, "Top songs"); let rows: Vec<_> = y.songs.iter().flatten().map(|s| (s.clone(), false, (self.heading)(s), s.artist_name.clone())).collect(); pen.rows(y, t, &rows); }
            Kind::TopArtists => { pen.heading(t, "Top artists"); let rows: Vec<_> = y.artists.iter().enumerate().map(|(i, a)| (a.clone(), true, a.name.clone(), if i == 0 { ranked(a) } else { String::new() })).collect(); pen.rows(y, t, &rows); }
            Kind::New => {
                let names = y.new_artists.clone().unwrap_or_default();
                let text = if names.len() > 6 { format!("{} and {} more", names[..5].join(", "), names.len() - 5) } else { list(&names) };
                pen.figure(t, "Artists you hadn't played here before", &number(names.len() as u64), &text);
            }
            Kind::Months => {
                let all = y.months.clone().unwrap_or_default();
                let top = best(&all);
                pen.figure_top(t, "Your busiest month", MONTHS[top.min(11)], &many(all[top], "play"));
                pen.bars(t, &all, &MONTHS.map(|m| m[..1].to_string()));
            }
            Kind::Hours => {
                let all = y.hours.clone().unwrap_or_default();
                let top = best(&all);
                pen.figure_top(t, "You listen most around", &hour_name(top), &format!("{}% of your plays start in that hour", (all[top] as f64 / y.total.max(1) as f64 * 100.0).round()));
                pen.bars(t, &all, &(0..all.len()).map(|h| if h % 6 > 0 { String::new() } else { hour_name(h) }).collect::<Vec<_>>());
            }
            Kind::Streak => { let day = y.busiest.clone().unwrap_or_default(); pen.figure(t, "Your longest run", &format!("{} days", y.streak), &format!("in a row. You listened on {}, and played the most on {}, with {}", many(y.days, "day"), day_name(&day.day), many(day.n, "play"))); }
            Kind::First => if let Some(first) = &y.first { pen.portrait(y, t, first, &format!("Your first song of {}", y.year), &(self.heading)(first), &format!("{}. {}", first.artist_name, date(local(first.at)))); },
            Kind::Made => { let made = y.made.clone().unwrap_or_default(); pen.figure(t, "The year your music comes from", &made.year.to_string(), &format!("{}% of your plays are from eras of that year, more than any other", (made.share * 100.0).round())); }
            Kind::Way => pen.figure(t, "How you listen", &y.r#type.name, &y.r#type.why),
            Kind::Closest => if let Some(one) = &y.closest {
                pen.figure(t, "Closest taste to yours", &one.username, &format!("You are both on the leaderboards of {} of your top {} eras", one.eras.len(), one.of));
                let size = (WIDE - 72.0) / 4.0;
                for (i, era) in one.eras.iter().take(4).enumerate() { pen.enter(turn(t, i + 3), 36.0, |p| p.cover(y, era, EDGE + i as f32 * (size + 24.0), 1076.0, size, false)); }
            },
            Kind::Summary => self.summary(pen, t),
        }
    }
    /// Everything on one card, the one people post.
    fn summary(&self, pen: &mut Pen, t: f32) {
        let y = self.year;
        let (best, half) = (&y.artists[0], (WIDE - 48.0) / 2.0);
        let (top, right) = (y.eras.first().unwrap_or(best), EDGE + half + 48.0);
        let line = |size: f32, width: f32| Words { weight: 500, width, ink: SOFT, ..words(size) };
        pen.enter(turn(t, 0), 36.0, |p| {
            p.cover(y, top, EDGE, 84.0, 432.0, false);
            let x = EDGE + 432.0 + 44.0;
            let width = W - EDGE - x;
            p.write(&y.username, x, 92.0, Words { weight: 500, width, ..words(56.0) });
            p.write(&y.year.to_string(), x, 160.0, Words { weight: 800, width, ..words(172.0) });
            p.write(&y.minutes.filter(|m| *m > 0).map_or_else(|| many(y.total, "play"), |m| many(m, "minute")), x, 366.0, Words { width, ..words(60.0) });
            p.write(&format!("{}, {}", many(y.artist_count, "artist"), many(y.era_count, "era")), x, 446.0, Words { least: 40.0, ..line(42.0, width) });
        });
        let mut column = |title: &str, names: Vec<String>, x: f32, i: usize| pen.enter(turn(t, i), 36.0, |p| {
            p.write(title, x, 584.0, line(42.0, half));
            for (n, name) in names.iter().take(5).enumerate() { p.write(name, x, 656.0 + n as f32 * 78.0, Words { width: half, ..words(50.0) }); }
        });
        column("Top eras", y.eras.iter().map(|e| e.era.clone()).collect(), EDGE, 2);
        match y.songs.as_ref().filter(|s| s.len() >= 3) {
            Some(songs) => column("Top songs", songs.iter().map(|s| (self.heading)(s)).collect(), right, 3),
            None => column("Top artists", y.artists.iter().map(|a| a.name.clone()).collect(), right, 3),
        }
        pen.enter(turn(t, 4), 36.0, |p| {
            p.fill(rect(EDGE, 1080.0, WIDE, 3.0), 0.0, LINE);
            p.write("How I listen", EDGE, 1120.0, line(42.0, half));
            p.write(&y.r#type.name, EDGE, 1184.0, Words { width: half, ..words(58.0) });
            let has = best.of > 1;
            p.write(&format!("{} {}", best.name, if has { "rank" } else { "plays" }), right, 1120.0, Words { least: 40.0, ..line(42.0, half) });
            p.write(&if has { format!("{} of {}", number(best.rank), number(best.of)) } else { number(best.n) }, right, 1184.0, Words { width: half, ..words(58.0) });
            p.write(SITE.trim_start_matches("https://"), EDGE, FOOT - 32.0, Words { least: 40.0, ..line(40.0, WIDE) });
        });
    }
    fn as_text(&self) -> String {
        let y = self.year;
        let best = &y.artists[0];
        // names could hold Discord's formatting signs
        let plain = |text: &str| text.chars().flat_map(|c| r"\*_~`|>".contains(c).then_some('\\').into_iter().chain([c])).collect::<String>();
        let mut lines = vec![
            format!("**My {} on Tracker Player**", y.year),
            format!("{}{}, {}", many(y.total, "play"), y.minutes.filter(|m| *m > 0).map_or(String::new(), |m| format!(", {}", many(m, "minute"))), many(y.artist_count, "artist")),
            format!("Top artist: {}{}", plain(&best.name), if best.of > 1 { format!(" (number {} of {} listeners)", number(best.rank), number(best.of)) } else { String::new() }),
        ];
        if !y.eras.is_empty() { lines.push(format!("Top eras: {}", y.eras.iter().take(3).map(|e| plain(&e.era)).collect::<Vec<_>>().join(", "))); }
        if let Some(song) = y.songs.iter().flatten().next() { lines.push(format!("Top song: {}", plain(&(self.heading)(song)))); }
        lines.push(format!("<{SITE}>"));
        lines.join("\n")
    }
}

// ---- the window ----

/// Songs from the year play behind the cards, on a player of their own, so they never count as plays.
#[derive(Default)]
struct Music { songs: Songs, on: usize, off: bool, bad: usize, raw: Option<Arc<Raw>>, coming: bool, at: f64, playing: Option<Preview> }
struct Film { cards: Vec<Card>, pace: f32, count: u32, sent: u32, next: Option<Arc<Vec<u8>>>, still: Option<(Kind, Arc<Vec<u8>>)>, to: Option<SyncSender<Arc<Vec<u8>>>>, file: PathBuf, state: Arc<AtomicU8>, sound: bool }
impl Drop for Film { fn drop(&mut self) { self.to = None; let file = self.file.clone(); let state = self.state.clone(); std::thread::spawn(move || { while state.load(Relaxed) == MAKING { std::thread::sleep(Duration::from_millis(50)); } let _ = fs::remove_file(file); }); } }
const MAKING: u8 = 0;
const MADE: u8 = 1;
const FAILED: u8 = 2;

enum News { Year(Value), Failed, Pictures(Vec<(String, Option<Pixels>, Tint)>), Songs(Songs), Song(usize, Option<Raw>), Said(&'static str) }
type Post = Arc<Mutex<Vec<News>>>;
pub struct Wrapped {
    news: Post, wait: String, asked: Instant, wants: bool, year: Year, cards: Vec<Card>, at: usize, since: Instant, guess: Option<usize>, said: (String, Instant),
    pictures: HashMap<String, Shown>, fits: Fits, device: u32, music: Music, film: Option<Film>, resume: bool,
}
impl Wrapped {
    fn tell(&mut self, text: &str) { self.said = (text.into(), Instant::now()); }
    fn go(&mut self, to: usize) { if to < self.cards.len() { (self.at, self.since, self.said.0) = (to, Instant::now(), String::new()); } }
    fn picks(&self) -> bool { self.cards.get(self.at).is_some_and(|c| c.kind == Kind::Guess) && self.guess.is_none() }
}

impl App {
    /// In December and January the site has a year to show, once.
    pub fn ask_wrapped(&mut self) {
        let web = self.web.clone();
        self.away(move || web.get("/api/me/wrapped/status"), |app, reply| if reply.ok() && reply.json["show"] == true { app.wrapped = reply.json["year"].as_i64(); });
    }
}

impl Screen {
    /// Once nothing else is in the way.
    pub fn wrapped_news(&mut self) {
        if self.is_open() || self.nav.menu { return; }
        let Some(year) = self.app.wrapped.take().filter(|_| self.app.username.is_some()) else { return };
        self.nav.ask = Some(Ask { value: None, no: "Not now".into(), text: "Your top eras and artists, and where you rank. You can always find it in Settings.".into(), ..Ask::name(&format!("Your {year} Wrapped is here"), "", "See it", |screen, _| screen.open_wrapped()) });
        let web = self.app.web.clone();
        self.app.away(move || web.post("/api/me/wrapped/seen", json!({ "year": year })), |_, _| {});
    }
    pub fn open_wrapped(&mut self) {
        if self.app.username.is_none() { self.nav.sheet = Some(Sheet::Account); return self.app.say("Log in to see your Wrapped"); }
        let news = Post::default();
        let (web, to) = (self.app.web.clone(), news.clone());
        self.app.away(move || {
            let reply = web.get(&format!("/api/me/wrapped?zone={}", encode(&zone())));
            to.lock().unwrap().push(if reply.ok() { News::Year(reply.json) } else { News::Failed });
        }, |_, ()| {});
        self.wrapped = Some(Wrapped {
            news, wait: "Adding up your year".into(), asked: Instant::now(), wants: false, year: Year::default(), cards: vec![], at: 0, since: Instant::now(), guess: None, said: (String::new(), Instant::now()),
            pictures: HashMap::new(), fits: HashMap::new(), device: self.ui.device, music: Music { off: self.app.store.get(MUSIC) == Some("off"), ..Default::default() }, film: None, resume: false,
        });
        self.ui.again = true;
    }
    pub fn close_wrapped(&mut self) { if self.wrapped.take().is_some_and(|w| w.resume) { self.app.sound.resume(); } self.ui.again = true; }
    pub fn key_wrapped(&mut self, key: &Key) {
        let Some(w) = &mut self.wrapped else { return };
        match key { Key::ArrowRight => w.go(w.at + 1), Key::ArrowLeft if w.at > 0 => w.go(w.at - 1), _ => {} }
        self.ui.again = true;
    }

    fn wrapped_answers(&mut self, w: &mut Wrapped) {
        let all = std::mem::take(&mut *w.news.lock().unwrap());
        for news in all { match news {
            News::Failed => w.wait = "Couldn't load your Wrapped. Try again in a minute.".into(),
            News::Year(raw) => match serde_json::from_value::<Year>(raw) {
                Ok(year) if !year.enough => w.wait = format!("Your {} has {} so far. Wrapped needs at least {}. A play counts after 30 seconds while you are logged in.", year.year, many(year.total, "play"), year.needed),
                Ok(year) if !year.artists.is_empty() => {
                    (w.year, w.wants, w.asked) = (year, true, Instant::now());
                    for key in w.artists() { if let Some(artist) = self.app.artists.iter().find(|a| a.key == key).cloned() { self.app.load_covers(&artist); } }
                }
                _ => w.wait = "Couldn't load your Wrapped. Try again in a minute.".into(),
            },
            News::Pictures(all) => {
                w.pictures = all.into_iter().map(|(key, pixels, tint)| (key, Shown { pixels, tint, bitmap: None })).collect();
                let tint = |one: &One| w.pictures.get(&key_of(one, false)).map_or(Tint::default(), |p| p.tint);
                w.cards = make_cards(&w.year, tint);
                w.go(0);
                w.resume = self.app.playing();
                self.app.sound.pause();
                self.find_tunes(w);
            }
            News::Songs(songs) => { w.music.songs = songs; w.music.on = 0; }
            News::Song(n, raw) => if n == w.music.on {
                w.music.coming = false;
                match raw { Some(raw) => (w.music.raw, w.music.at, w.music.bad) = (Some(Arc::new(raw)), 0.0, 0), None => { w.music.bad += 1; w.music.on = (n + 1) % w.music.songs.len().max(1); } }
            },
            News::Said(text) => w.tell(text),
        } }
        // the covers of every artist first, for five seconds at most
        if w.wants && (w.asked.elapsed() > Duration::from_secs(5) || w.artists().iter().all(|key| self.app.covers_ready(key))) {
            w.wants = false;
            let mut wanted: Vec<(String, String, String, String)> = vec![];
            for one in w.year.eras.iter().chain(w.year.artists.iter().filter(|a| !a.era.is_empty())).chain(w.year.songs.iter().flatten()).chain(&w.year.first) {
                let key = key_of(one, false);
                if wanted.iter().any(|w| w.0 == key) { continue; }
                let url = self.app.cover_of(&one.era, Some(&Song::new(json!({ "artist": one.artist, "era": one.era }))));
                wanted.push((key, if wanted.is_empty() { large_cover(&url) } else { String::new() }, url, one.era.clone()));
            }
            for one in &w.year.artists { if let Some(url) = self.app.photos.get(&one.artist) { wanted.push((key_of(one, true), String::new(), url.clone(), String::new())); } }
            let (pictures, to) = (self.ui.pictures.clone(), w.news.clone());
            self.app.away(move || {
                let next = Mutex::new(wanted.into_iter().enumerate().rev().collect::<Vec<_>>());
                let found = Mutex::new(vec![]);
                std::thread::scope(|scope| for _ in 0..6 { scope.spawn(|| {
                    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
                    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                    loop {
                        let Some((n, (key, large, url, era))) = next.lock().unwrap().pop() else { break };
                        let load = |url: &str, size: u32| (!url.is_empty()).then(|| pictures.load(url, size)).flatten();
                        let made = if large.is_empty() { None } else { load(&large, WIDE as u32) }.or_else(|| load(&url, WIDE as u32));
                        if made.is_none() && era.is_empty() { continue; } // a photo that isn't there: the cover stands in for it
                        let hash = era.to_lowercase().encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c.into())).unsigned_abs();
                        let tint = made.as_ref().map_or(Tint { h: hash % 360, s: 0.4 }, tint_of);
                        found.lock().unwrap().push((n, (key, made, tint)));
                    }
                }); });
                to.lock().unwrap().push(News::Pictures(found.into_inner().unwrap().into_iter().map(|f| f.1).collect()));
            }, |_, ()| {});
        }
    }
    /// The most played songs when the year has them, or one of the best songs of each top era.
    fn find_tunes(&mut self, w: &Wrapped) {
        let wanted: Vec<One> = w.year.songs.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| w.year.eras.iter().take(5).cloned().collect());
        let mut lists: Vec<(String, String)> = vec![];
        for one in &wanted { if !lists.iter().any(|l| l.0 == one.artist) && let Some(artist) = self.app.artists.iter().find(|a| a.key == one.artist) { lists.push((one.artist.clone(), format!("/songs?{}", artist.query()))); } }
        let (web, to) = (self.app.web.clone(), w.news.clone());
        self.app.away(move || {
            let all: HashMap<String, Songs> = std::thread::scope(|scope| {
                let asked: Vec<_> = lists.iter().map(|(key, path)| { let web = &web; (key.clone(), scope.spawn(move || web.newer(path, |t| t.starts_with('[')).ok().flatten().or_else(|| web.saved(path)).map(|t| Song::list(&t)).unwrap_or_default())) }).collect();
                asked.into_iter().map(|(key, work)| (key, work.join().unwrap_or_default())).collect()
            });
            let none = vec![];
            let mut luck = crate::store::now_ms() as usize;
            let tunes = wanted.iter().filter_map(|one| {
                let is = |text: &str, all: &[&str]| all.contains(&text.to_lowercase().as_str());
                let good: Songs = all.get(&one.artist).unwrap_or(&none).iter().filter(|s| loose_era_name(&s.era) == loose_era_name(&one.era) && s.link.starts_with('/') && s.unavailable.is_empty()
                    && if one.name.is_empty() { is(&s.quality, &["cd quality", "lossless", "high quality"]) && is(&s.available_length, &["og file", "full"]) } else { s.name == one.name }).cloned().collect();
                let best = ["\u{1F3C6}", "\u{2B50}", ""].into_iter().map(|mark| good.iter().filter(|s| s.name.contains(mark)).cloned().collect::<Songs>()).find(|some| !some.is_empty())?;
                luck = luck.wrapping_mul(31).wrapping_add(7);
                Some(best[luck % best.len()].clone())
            }).collect();
            to.lock().unwrap().push(News::Songs(tunes));
        }, |_, ()| {});
    }
    fn wrapped_music(&mut self, w: &mut Wrapped) {
        if w.music.songs.is_empty() || w.music.bad >= w.music.songs.len() || w.cards.is_empty() { return; }
        let filming = w.film.as_ref().is_some_and(|f| f.state.load(Relaxed) == MAKING);
        if w.music.off || filming { if let Some(playing) = w.music.playing.take() { w.music.at = playing.position(); } if w.music.off { return; } }
        if w.music.playing.as_ref().is_some_and(Preview::is_over) { (w.music.playing, w.music.raw, w.music.on) = (None, None, (w.music.on + 1) % w.music.songs.len()); }
        if w.music.raw.is_none() && !w.music.coming {
            w.music.coming = true;
            let (n, to) = (w.music.on, w.news.clone());
            match App::file(&w.music.songs[n]) {
                Some(file) => { let whole = self.app.sound.whole(&file); self.app.away(move || { let raw = whole(); to.lock().unwrap().push(News::Song(n, raw)); }, |_, ()| {}); }
                None => to.lock().unwrap().push(News::Song(n, None)),
            }
        }
        if filming || w.music.playing.is_some() { return; }
        let Some(raw) = w.music.raw.clone() else { return };
        let all = Span { start: 0, size: raw.frames(), at: 0, rise: 0, fall: 0 };
        if w.music.at == 0.0 { let name = self.app.heading(&w.music.songs[w.music.on]); w.tell(&format!("Playing {name}")); }
        w.music.playing = Some(Preview::start(raw, vec![all], w.music.at, self.app.volume as f32));
    }

    /// The finished card, or one moment of it, as a picture.
    fn wrapped_picture(&mut self, w: &mut Wrapped, card: Card, t: f32) -> Option<Pixels> {
        let app = &self.app;
        let heading = |one: &One| app.heading(&Song::new(json!({ "name": one.name, "era": one.era, "artist": one.artist })));
        let scene = Scene { year: &w.year, heading: &heading, guess: w.guess };
        #[cfg(debug_assertions)]
        let tell = |why: &windows::core::Error| println!("picture: {why:?}");
        #[cfg(not(debug_assertions))]
        let tell = |_: &windows::core::Error| {};
        let before = self.ui.p.aside(W as u32, H as u32).inspect_err(tell).ok()?;
        // clipping is measured in the picture's own units here
        self.ui.with_room(rect(0.0, 0.0, W, H), |ui| scene.paint(&mut Pen { ui, fits: &mut w.fits, pictures: &w.pictures, x: 0.0, y: 0.0, zoom: 1.0, alpha: 1.0, down: 0.0 }, card, t));
        let bytes = self.ui.p.back(before).inspect_err(tell).ok()?;
        Some(Pixels { w: W as u32, h: H as u32, bytes })
    }
    /// Draws the main cards one moment after the other for the encoder, as fast as it takes them.
    fn wrapped_film(&mut self, w: &mut Wrapped) {
        let Some(mut film) = w.film.take() else { return };
        let begun = Instant::now();
        while film.to.is_some() && begun.elapsed() < Duration::from_millis(12) {
            if film.next.is_none() {
                if film.sent == film.count { film.to = None; break; }
                let mut seconds = film.sent as f32 / video::RATE as f32;
                let mut card = *film.cards.last().unwrap();
                for one in &film.cards { if seconds < one.film * film.pace { card = *one; break; } seconds -= one.film * film.pace; }
                let t = (seconds / 1.3).min(1.0);
                // a card that stands still is drawn once
                film.next = match &film.still {
                    Some((kind, same)) if t >= 1.0 && *kind == card.kind => Some(same.clone()),
                    _ => self.wrapped_picture(w, card, t).map(|p| Arc::new(p.bytes)),
                };
                if t >= 1.0 { film.still = film.next.clone().map(|p| (card.kind, p)); }
                if film.next.is_none() { film.to = None; break; }
            }
            match film.to.as_ref().unwrap().try_send(film.next.take().unwrap()) {
                Ok(()) => film.sent += 1,
                Err(TrySendError::Full(back)) => { film.next = Some(back); break; }
                Err(TrySendError::Disconnected(_)) => film.to = None,
            }
        }
        match film.state.load(Relaxed) {
            MAKING => { self.ui.again = true; w.film = Some(film); }
            MADE => {
                if film.to.is_none() && film.next.is_none() && !film.cards.is_empty() {
                    film.cards.clear();
                    self.save_film(w, &film);
                    if !film.sound && !w.music.songs.is_empty() { w.tell("The song didn't load, so this video has no sound"); }
                }
                w.film = Some(film);
            }
            _ => w.tell("Windows couldn't make the video on this PC"),
        }
    }
    fn save_film(&mut self, w: &mut Wrapped, film: &Film) {
        let (from, to, year) = (film.file.clone(), w.news.clone(), w.year.year);
        w.tell("Saved to your downloads");
        self.app.away(move || { if free_name(&format!("tracker-player-{year}"), "mp4").is_none_or(|file| fs::copy(&from, file).is_err()) { to.lock().unwrap().push(News::Said("Couldn't save the video")); } }, |_, ()| {});
    }
    fn start_film(&mut self, w: &mut Wrapped) {
        if let Some(film) = w.film.take() { if film.state.load(Relaxed) == MADE { self.save_film(w, &film); } w.film = Some(film); return; }
        let cards: Vec<Card> = w.cards.iter().filter(|c| c.film > 0.0).copied().collect();
        let sum: f32 = cards.iter().map(|c| c.film).sum();
        // about half a minute, and never too big for Discord's 10 MB
        let total = (sum * 2.0).min(40.0);
        let (count, bits) = ((total * video::RATE as f32).round() as u32, (66_000_000.0 / total - 160_000.0).min(3_500_000.0) as u32);
        // a song starts a fifth in, past the intro
        let song = w.music.raw.clone().map(|raw| { let long = raw.frames() as f64 / f64::from(raw.rate); video::Track { from: (long * 0.2).min(long - f64::from(total) - 1.0).max(0.0), raw } });
        let (to, pictures) = sync_channel(3);
        let (state, file) = (Arc::new(AtomicU8::new(MAKING)), self.app.dir.join(format!("wrapped-{}.mp4", crate::store::now_ms())));
        let film = Film { cards, pace: total / sum, count, sent: 0, next: None, still: None, to: Some(to), file: file.clone(), state: state.clone(), sound: song.is_some() };
        self.app.away(move || {
            let done = video::write(&file, (W as u32, H as u32), count, bits, &pictures, song);
            #[cfg(debug_assertions)]
            if let Err(why) = &done { println!("video: {why:?}"); }
            state.store(if matches!(done, Ok(true)) { MADE } else { FAILED }, Relaxed);
        }, |_, ()| {});
        w.film = Some(film);
    }

    pub fn draw_wrapped(&mut self) {
        let Some(mut w) = self.wrapped.take() else { return };
        if w.device != self.ui.device { w.device = self.ui.device; for shown in w.pictures.values_mut() { shown.bitmap = None; } }
        self.wrapped_answers(&mut w);
        for shown in w.pictures.values_mut() { if shown.bitmap.is_none() && let Some(p) = &shown.pixels { shown.bitmap = self.ui.p.picture(p.w, p.h, &p.bytes).ok(); } }
        self.ui.set_font("system");
        self.wrapped_music(&mut w);
        self.wrapped_film(&mut w);
        self.ui.cover_page(BACK, 0.0);
        let (page, tall) = self.ui.size;
        let wide = (page - 28.0).min(560.0);
        let x = (page - wide) / 2.0;
        let (ready, last) = (!w.cards.is_empty(), w.at + 1 == w.cards.len());
        let soft = Ink(0xF7F5F0, 0.1);
        let mut does = "";
        let round = |s: &mut Screen, name: &'static str, icon: &str, at: Rect, off: bool| {
            let see = if off { 0.3 } else { 1.0 };
            s.ui.fill(at, 12.0, soft.a(see));
            s.ui.icon(icon, at, 22.0, INK.a(see));
            !off && s.ui.button(id(("wrapped", name)), at).clicked
        };
        // the top
        if round(self, "close", "wr_close", rect(x + wide - 48.0, 10.0, 48.0, 48.0), false) { does = "close"; }
        let mut end = x + wide - 60.0;
        if ready && !w.music.songs.is_empty() {
            let at = rect(end - 48.0, 10.0, 48.0, 48.0);
            if round(self, "music", if w.music.off { "wr_mute" } else { "wr_music" }, at, false) { does = "music"; }
            end -= 60.0;
        }
        if ready {
            let step = (end - x + 4.0) / w.cards.len() as f32;
            for i in 0..w.cards.len() { self.ui.fill(rect(x + i as f32 * step, 32.5, step - 4.0, 3.0), 1.5, if i <= w.at { INK } else { Ink(0xF7F5F0, 0.24) }); }
        }
        // the bottom
        let foot = if ready && last { 104.0 } else { 48.0 };
        let y = tall - 12.0 - foot;
        if ready {
            let middle = y + (foot - 48.0) / 2.0;
            if round(self, "back", "wr_back", rect(x, middle, 48.0, 48.0), w.at == 0) { does = "back"; }
            if round(self, "next", "wr_next", rect(x + wide - 48.0, middle, 48.0, 48.0), last) { does = "next"; }
            let film = match &w.film { None => "Make video".into(), Some(f) if f.state.load(Relaxed) == MADE => "Save video".into(), Some(f) => format!("Making video {}%", f.sent * 100 / f.count.max(1)) };
            let half = (wide - 128.0) / 2.0;
            for (n, (name, text)) in [("copy", "Copy image"), ("save", "Save image"), ("film", &film), ("text", "Copy text")].into_iter().enumerate() {
                if w.cards[w.at].kind == Kind::Guess || (n > 1 && !last) { continue; }
                let at = rect(x + 60.0 + (n % 2) as f32 * (half + 8.0), y + (n / 2) as f32 * 56.0, half, 48.0);
                let touch = self.ui.button(id(("wrapped", name)), at);
                let see = if touch.held { 0.7 } else { 1.0 };
                self.ui.fill(at, 12.0, if n == 0 { INK.a(see) } else { soft.a(see) });
                self.ui.label(text, at, ty(15.0, 600).even().middle(), if n == 0 { BACK } else { INK.a(see) });
                if touch.clicked { does = name; }
            }
        }
        if w.said.1.elapsed() > Duration::from_secs(4) { w.said.0.clear(); } else if !w.said.0.is_empty() { self.ui.again = true; }
        self.ui.label(&w.said.0, rect(14.0, y - 30.0, page - 28.0, 20.0), ty(15.0, 400).middle(), INK);
        // the card
        let stage = rect(14.0, 68.0, page - 28.0, y - 40.0 - 68.0);
        if ready {
            let width = stage.w.min(stage.h * 0.75);
            let at = rect(stage.x + (stage.w - width) / 2.0, stage.y + (stage.h - width / 0.75) / 2.0, width, width / 0.75);
            let t = (w.since.elapsed().as_secs_f32() / 1.3).min(1.0);
            self.ui.again |= t < 1.0;
            let card = w.cards[w.at];
            let app = &self.app;
            let heading = |one: &One| app.heading(&Song::new(json!({ "name": one.name, "era": one.era, "artist": one.artist })));
            let scene = Scene { year: &w.year, heading: &heading, guess: w.guess };
            self.ui.push(at);
            scene.paint(&mut Pen { ui: &mut self.ui, fits: &mut w.fits, pictures: &w.pictures, x: at.x, y: at.y, zoom: width / W, alpha: 1.0, down: 0.0 }, card, t);
            self.ui.pop();
            if w.picks() {
                for (i, era) in choices(&w.year).iter().enumerate() {
                    let place = rect(at.x + width * 0.078, at.y + (372.0 + i as f32 * 320.0) / H * at.h, width * 0.844, 288.0 / H * at.h);
                    let touch = self.ui.button(id(("wrapped pick", i)), place);
                    if touch.over { self.ui.fill(place, 12.0, Ink(0xF7F5F0, 0.07)); }
                    if touch.clicked {
                        (w.guess, w.since) = (Some(i), Instant::now() - Duration::from_secs(2));
                        let top = &w.year.eras[0];
                        let text = if era == top { format!("Right, it was {}", era.era) } else { format!("It was {}", top.era) };
                        w.tell(&text);
                        self.ui.again = true;
                    }
                }
            // the left third of a card goes back, the rest goes on
            } else if { let touch = self.ui.touch(id("wrapped card"), at); self.ui.hand |= touch.over; touch.clicked } { does = if self.ui.mouse.0 - at.x < width / 3.0 { "back" } else { "next" }; }
        } else {
            let t = ty(16.0, 400).rows(1.5).wrap().middle();
            let high = self.ui.measure(&w.wait, t, 340.0).1;
            self.ui.text(&w.wait, (page - 340.0) / 2.0, stage.y + (stage.h - high) / 2.0, 340.0, t, INK);
            // the answer may come with nothing else that wakes the window
            self.ui.again |= w.wants;
        }
        if !does.is_empty() { self.ui.again = true; }
        match does {
            "back" if w.at > 0 => w.go(w.at - 1),
            "next" => w.go(w.at + 1),
            "music" => { w.music.off = !w.music.off; self.app.store.put(MUSIC, if w.music.off { "off" } else { "on" }); }
            "copy" | "save" => {
                let card = w.cards[w.at];
                let made = self.wrapped_picture(&mut w, card, 1.0);
                let (to, year, n) = (w.news.clone(), w.year.year, if last { String::new() } else { format!("-{}", w.at + 1) });
                let copy = does == "copy";
                self.app.away(move || {
                    let done = made.and_then(|p| Some((png(&p)?, p))).is_some_and(|(coded, p)| if copy { os::copy_picture(&coded, &p) } else { free_name(&format!("tracker-player-{year}{n}"), "png").is_some_and(|file| fs::write(file, coded).is_ok()) });
                    to.lock().unwrap().push(News::Said(match (copy, done) { (true, true) => "Image copied. Paste it in Discord", (true, false) => "Couldn't copy the image. Use Save image", (false, true) => "Saved to your downloads", (false, false) => "Couldn't save the image" }));
                }, |_, ()| {});
            }
            "text" => {
                let app = &self.app;
                let heading = |one: &One| app.heading(&Song::new(json!({ "name": one.name, "era": one.era, "artist": one.artist })));
                let done = os::copy(&Scene { year: &w.year, heading: &heading, guess: None }.as_text());
                w.tell(if done { "Text copied" } else { "Couldn't copy the text" });
            }
            "film" => self.start_film(&mut w),
            _ => {}
        }
        self.wrapped = Some(w);
        if does == "close" { self.close_wrapped(); }
        let font = self.app.designer.state.set.look.font.clone();
        self.ui.set_font(&font);
    }
}
impl Wrapped {
    fn artists(&self) -> Vec<String> {
        let mut all: Vec<String> = self.year.eras.iter().chain(&self.year.artists).chain(self.year.songs.iter().flatten()).chain(&self.year.first).map(|one| one.artist.clone()).collect();
        all.sort();
        all.dedup();
        all
    }
}
/// A name in the downloads folder that nothing has yet.
fn free_name(name: &str, end: &str) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    let dir = std::env::var("TP_DOWNLOADS").ok().map(PathBuf::from).or_else(os::downloads_folder)?;
    #[cfg(not(debug_assertions))]
    let dir = os::downloads_folder()?;
    (0..1000).map(|n| dir.join(if n == 0 { format!("{name}.{end}") } else { format!("{name} ({n}).{end}") })).find(|file| !file.exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_hours() {
        assert_eq!((date(0), date(1_798_675_200_000), date(1_709_164_800_000)), ("January 1".into(), "December 31".into(), "February 29".into()));
        assert_eq!((day_name("2027-03-09"), hour_name(0), hour_name(12), hour_name(23)), ("March 9".into(), "12 AM".into(), "12 PM".into(), "11 PM".into()));
        assert_eq!(list(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }
    #[test]
    fn a_cover_is_remembered_by_its_colour() {
        let of = |b, g, r| tint_of(&Pixels { w: 40, h: 40, bytes: [b, g, r, 255].repeat(1600) });
        assert_eq!((of(0, 0, 255).h, of(255, 0, 0).h, of(80, 80, 80).s), (7, 247, 0.0));
        assert_eq!(ground(Tint::default(), false), 0x212121);
    }
    #[test]
    fn a_card_without_numbers_does_not_show() {
        let year: Year = serde_json::from_value(json!({ "year": 2026, "enough": true, "total": 40, "artists": [{ "artist": "a", "name": "A", "n": 40, "era": "x" }], "eras": [{ "artist": "a", "artistName": "A", "era": "x", "n": 40 }],
            "type": { "name": "One artist", "why": "w" }, "closest": null, "since": null, "minutes": null })).unwrap();
        assert_eq!(make_cards(&year, |_| Tint::default()).iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Start, Kind::Plays, Kind::TopEra, Kind::Way, Kind::Summary]);
    }
}
