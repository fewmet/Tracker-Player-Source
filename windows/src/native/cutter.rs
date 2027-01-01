//! The song editor: cut the start, the end or anything in between, move the pieces and line them up on the beat, with fades. The file itself is never changed.
//! The same two layouts as on the site: one like LabBand on a phone (https://github.com/Blueturboguy07/labband), the other like the
//! Playlist of LYNX SHARE (https://github.com/Ka1-S/LYNX-SHARE). SPDX-License-Identifier: AGPL-3.0-or-later

use super::{app::App, cut::*, screens::Screen, ui::{Rect, Ui, id, rect}};
use crate::{cache::{Kind, ORIGIN, classify}, net::hexed, paint::{Ink, ty}, rules::{path::Step, song::Song}, sound::{Preview, Raw}, site::sha256, store::now_ms};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, fs, io::BufWriter, path::PathBuf, sync::{Arc, Mutex}, time::{Duration, Instant}};
use tao::{keyboard::{Key, KeyCode, ModifiersState}, window::CursorIcon};

const LOOK: &str = "trackerEditorLook";
const RULER: f32 = 30.0;
/// the top of a part
const STRIP: f32 = 24.0;
const TEXT: Ink = Ink(0xF3F4F5, 1.0);
const SOFT: Ink = Ink(0xB6BAC0, 1.0);
const DARK: Ink = Ink(0x101113, 1.0);
const fn white(part: f32) -> Ink { Ink(0xFFFFFF, part) }

/// A song someone edited. `changed` is when it was made here, in thousandths of a second; 0 once the account has it, and None for one from before edits followed an account.
pub struct Edit { key: String, link: String, pub parts: Vec<Kept>, pub length: f64, file: String, pub bytes: u64, changed: Option<u64> }
/// What the account holds for a song. Without parts the whole song plays again.
#[derive(Clone)]
struct Theirs { key: String, link: String, parts: Option<Vec<Kept>> }
/// Edited songs follow an account: only the parts, never the sound. Every device cuts its own. The same rules as the site's edits.js.
#[derive(Default)]
pub struct EditSync { wanted: Vec<Theirs>, failed: HashSet<String>, busy: bool, again: bool, making: bool, asked: Option<Instant> }
/// The edits that were taken away here and the account doesn't know of yet: the song's address and when.
type Gone = HashMap<String, (String, u64)>;

/// What was found out about the song when it was opened.
struct Opened { raw: Arc<Raw>, peaks: Vec<f32>, hits: Vec<f32>, beat: Option<Beat> }
#[derive(Clone, Copy, PartialEq)]
enum Mode { Select, Slice, Remove }
/// What the mouse does.
#[derive(Clone)]
enum Act {
    None,
    Line,
    Pan { x: f32, from: f64, head: f64, on: Option<usize>, moved: bool, again: bool, since: Instant },
    End { i: usize, start: bool, was: Vec<Part>, moved: bool },
    Move { i: usize, x: f32, y: f32, was: Vec<Part>, hold: f64, moved: bool, part: Option<Part> },
}
pub struct Cutter {
    song: Arc<Song>, title: String, lynx: bool, resume: bool,
    got: Arc<Mutex<Option<Result<Opened, String>>>>, open: Option<(Arc<Raw>, Vec<f32>)>, length: f64,
    saved: Vec<Kept>, first: Vec<Kept>, parts: Vec<Part>, chosen: usize, mode: Mode, grid: Grid,
    past: Vec<(Vec<Part>, usize)>, future: Vec<(Vec<Part>, usize)>,
    /// seconds, seconds at the left edge, pixels per second
    head: f64, from: f64, zoom: f64,
    wide: f32, high: f32, tools_at: f32,
    act: Act, down: bool, hint: String, wait: String, saving: bool, asking: bool, fades: bool, fading: Option<Vec<Part>>,
    playing: Option<(Preview, f64, f64)>, gone: bool,
}

fn said(seconds: f64) -> String { let s = (seconds.max(0.0) * 10.0).round() / 10.0; format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0) }
struct Colors { back: u32, ruler: u32, line: Ink, text: u32, part: u32, top: u32, wave: u32, gone: u32, gone_wave: u32, head: u32, edge: u32 }
const LAB: Colors = Colors { back: 0x101113, ruler: 0x17181B, line: white(0.07), text: 0xA4A7AD, part: 0x1F7A4D, top: 0x2A9A62, wave: 0xD5F5E3, gone: 0x1A1B1E, gone_wave: 0x46494F, head: 0xFFFFFF, edge: 0xFFFFFF };
const LYNX: Colors = Colors { back: 0x16191E, ruler: 0x1D2127, line: white(0.08), text: 0xC3C8CF, part: 0x2B4452, top: 0x54839C, wave: 0xCFE5F0, gone: 0x1A1D22, gone_wave: 0x3D444C, head: 0xE5484D, edge: 0xF0B440 };

impl App {
    pub fn open_edits(&mut self) {
        let dir = self.dir.join("edits");
        let saved: Vec<Value> = fs::read_to_string(dir.join("list.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let text = |raw: &Value, key: &str| raw[key].as_str().unwrap_or_default().to_string();
        self.edits = saved.iter().map(|raw| Edit { key: text(raw, "key"), link: text(raw, "link"), parts: raw["parts"].as_array().into_iter().flatten().map(Kept::read).collect(), length: raw["length"].as_f64().unwrap_or(0.0), file: text(raw, "file"), bytes: raw["bytes"].as_u64().unwrap_or(0), changed: raw["changed"].as_u64() })
            .filter(|e| !e.parts.is_empty() && !e.file.is_empty() && dir.join(&e.file).exists()).collect();
        self.show_edits();
        let songs = self.songs.clone();
        self.find_edits(&songs);
    }
    /// Edits from before 2.2 don't say which address they belong to. The song does.
    pub fn find_edits(&mut self, songs: &[Arc<Song>]) {
        let mut found = false;
        for edit in self.edits.iter_mut().filter(|e| e.link.is_empty()) {
            if let Some(link) = songs.iter().find(|s| s.key == edit.key).and_then(|s| App::file(s)) { (edit.link, found) = (link, true); }
        }
        if found { self.show_edits(); self.sync_edits(); }
    }
    fn show_edits(&self) { let dir = self.dir.join("edits"); self.sound.keep_edits(self.edits.iter().map(|e| (e.link.clone(), dir.join(&e.file))).collect()); }
    pub fn can_edit(&self, song: &Song) -> bool { self.rules.playable(song) && song.link.starts_with('/') && App::file(song).is_some() }
    pub fn is_edited(&self, song: &Song) -> bool { self.edits.iter().any(|e| e.key == song.key) }
    /// The edit that is being heard.
    fn heard(&self) -> Option<&Edit> { let link = App::file(self.current.as_ref()?)?; self.edits.iter().rfind(|e| e.link == link) }
    /// A moment of what plays, in the untouched file, and the other way round.
    pub fn in_file(&self, at: f64) -> f64 { self.heard().map_or(at, |e| to_file(&e.parts, at)) }
    pub fn from_file(&self, at: f64) -> f64 { self.heard().map_or(at, |e| to_edited(&e.parts, at)) }
    /// How long the untouched file is.
    pub fn file_seconds(&self) -> f64 { self.heard().map_or(self.seconds, |e| e.length) }
    /// Writes the list down. False, and nothing has changed, when that failed.
    fn write_edits(&mut self, edits: Vec<Edit>) -> Result<(), Vec<Edit>> {
        let dir = self.dir.join("edits");
        let list = json!(edits.iter().map(|e| json!({ "key": e.key, "link": e.link, "parts": e.parts.iter().map(Kept::raw).collect::<Vec<_>>(), "length": e.length, "file": e.file, "bytes": e.bytes, "changed": e.changed })).collect::<Vec<_>>()).to_string();
        let half = dir.join("list.part");
        if fs::create_dir_all(&dir).and_then(|()| fs::write(&half, list)).and_then(|()| fs::rename(&half, dir.join("list.json"))).is_err() { return Err(edits); }
        self.edits = edits;
        self.show_edits();
        Ok(())
    }
    /// Puts `made` in the place of the edits that `out` picks, and throws their sound away.
    fn swap_edits(&mut self, out: impl Fn(&Edit) -> bool, made: Option<Edit>) -> Option<Vec<Edit>> {
        let (old, mut rest): (Vec<Edit>, Vec<Edit>) = std::mem::take(&mut self.edits).into_iter().partition(out);
        let new = made.as_ref().map(|e| e.file.clone());
        rest.extend(made);
        if let Err(mut rest) = self.write_edits(rest) {
            rest.retain(|e| Some(&e.file) != new.as_ref());
            rest.extend(old);
            self.edits = rest;
            return None;
        }
        Some(old)
    }
    /// Takes in a finished edit, or forgets the one there was.
    fn keep_edit(&mut self, song: &Arc<Song>, made: Option<(Vec<Kept>, f64, String, u64)>, resume: bool) -> bool {
        let Some(link) = App::file(song) else { return false };
        let playing = self.current.as_ref().is_some_and(|s| App::file(s).as_ref() == Some(&link));
        let at = if playing { self.in_file(self.sound.position()) } else { 0.0 };
        let (edited, now) = (made.is_some(), now_ms());
        let made = made.map(|(parts, length, file, bytes)| Edit { key: song.key.clone(), link: link.clone(), parts, length, file, bytes, changed: Some(now) });
        // the same file can be in two lists, and only the whole file plays when it is edited in neither
        let Some(old) = self.swap_edits(|e| e.key == song.key || !edited && e.link == link, made) else { return false };
        // other devices have to hear that an edit is gone
        let mut gone = self.gone_edits();
        gone.remove(&song.key);
        if !edited && self.store.get("app.editsAccount").is_some() { gone.extend(old.iter().filter(|e| !e.link.is_empty()).map(|e| (e.key.clone(), (e.link.clone(), now)))); }
        self.keep_gone(&gone);
        if playing {
            let start = self.from_file(at);
            let start = if self.heard().is_some_and(|e| start >= length_of(&e.parts) - 1.0) { 0.0 } else { start };
            self.sound.play(&link, start);
            if !resume { self.sound.pause(); }
        }
        self.throw_away(&old);
        self.say(if !edited { "The whole song plays again" } else if self.username.is_some() { "Edited. It plays like this on all your devices" } else { "Edited. It plays like this on this PC" });
        self.sync_edits();
        true
    }

    // ---- the account ----

    fn gone_edits(&self) -> Gone {
        let saved: Value = self.store.get("app.editsGone").and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        saved.as_object().into_iter().flatten().filter_map(|(key, one)| Some((key.clone(), (one["link"].as_str()?.into(), one["changed"].as_u64()?)))).collect()
    }
    fn keep_gone(&mut self, gone: &Gone) {
        let text = json!(gone.iter().map(|(key, (link, changed))| (key.clone(), json!({ "link": link, "changed": changed }))).collect::<serde_json::Map<_, _>>()).to_string();
        self.store.set("app.editsGone", (!gone.is_empty()).then_some(text));
    }
    /// When the window comes to the front: another device may have been used in the meantime.
    pub fn look_for_edits(&mut self) { if self.edit_sync.asked.is_none_or(|at| at.elapsed() > Duration::from_secs(30)) { self.try_edits_again(); } }
    /// What failed without a connection is tried again.
    pub fn try_edits_again(&mut self) { self.edit_sync.failed.clear(); self.sync_edits(); }
    /// Tells the account what changed here and hears what changed elsewhere.
    pub fn sync_edits(&mut self) {
        let Some(who) = self.store.get("app.account").filter(|_| self.username.is_some()).map(String::from) else { self.edit_sync.wanted.clear(); return };
        if std::mem::replace(&mut self.edit_sync.busy, true) { self.edit_sync.again = true; return; }
        self.edit_sync.asked = Some(Instant::now());
        let first = self.store.get("app.editsAccount") != Some(&who); // all of this PC's edits are new to this account
        if first { self.keep_gone(&Gone::new()); }
        let (gone, now) = (self.gone_edits(), now_ms());
        let mine: Vec<&Edit> = self.edits.iter().filter(|e| !e.link.is_empty() && (first || e.changed != Some(0))).collect();
        let sent: HashMap<String, String> = mine.iter().map(|e| (e.key.clone(), e.file.clone())).collect();
        let edits: Vec<Value> = mine.iter().map(|e| json!({ "key": e.key, "link": e.link, "parts": e.parts.iter().map(Kept::raw).collect::<Vec<_>>(), "length": e.length, "age": e.changed.filter(|at| *at > 0).map(|at| now.saturating_sub(at)) }))
            .chain(gone.iter().map(|(key, (link, at))| json!({ "key": key, "link": link, "parts": null, "age": now.saturating_sub(*at) }))).collect();
        let web = self.web.clone();
        self.away(move || web.post("/api/me/edits", json!({ "edits": edits })), move |app, reply| {
            app.edit_sync.busy = false;
            // without the list nothing counts as sent
            if let (true, Some(all), true) = (reply.ok(), reply.json["edits"].as_array(), app.username.is_some() && app.store.get("app.account") == Some(&who)) {
                app.store.put("app.editsAccount", &who);
                let theirs: Vec<Theirs> = all.iter().filter_map(|raw| {
                    let parts: Option<Vec<Kept>> = raw["parts"].as_array().map(|all| all.iter().map(Kept::read).collect());
                    if parts.as_ref().is_some_and(|all| all.is_empty() || all.iter().any(|p| p.a < 0.0 || p.b <= p.a)) || parts.is_none() && !raw["parts"].is_null() { return None; }
                    let link = classify(&format!("{ORIGIN}{}", raw["link"].as_str()?)).filter(|f| f.0 == Kind::Audio)?.1;
                    Some(Theirs { key: raw["key"].as_str()?.into(), link, parts })
                }).collect();
                // what was changed here since then, or not taken by the site, is sent next time
                let taken: HashSet<&str> = theirs.iter().map(|t| t.key.as_str()).collect();
                let mut edits = std::mem::take(&mut app.edits);
                for e in &mut edits { if taken.contains(e.key.as_str()) && sent.get(&e.key) == Some(&e.file) { e.changed = Some(0); } }
                if let Err(edits) = app.write_edits(edits) { app.edits = edits; }
                let mut left = app.gone_edits();
                left.retain(|key, one| !taken.contains(key.as_str()) || gone.get(key) != Some(one));
                app.keep_gone(&left);
                app.edit_sync.wanted = theirs;
            }
            if std::mem::take(&mut app.edit_sync.again) { app.sync_edits(); } else { app.make_edits(); }
        });
    }
    /// Does what other devices changed, one at a time, and never the song that is on: it goes on as it started.
    pub fn make_edits(&mut self) {
        while !self.edit_sync.making {
            let gone = self.gone_edits();
            let Some(one) = self.edit_sync.wanted.iter().find(|one| !self.edit_sync.failed.contains(&one.key) && self.edit_is_new(one, &gone)).cloned() else { return };
            let Some(parts) = one.parts.clone() else {
                match self.swap_edits(|e| e.key == one.key, None) { Some(old) => self.throw_away(&old), None => { self.edit_sync.failed.insert(one.key); } }
                continue;
            };
            self.edit_sync.making = true;
            let name = format!("{}-{}.wav", &hexed(&sha256(one.key.as_bytes()))[..32], now_ms());
            let (whole, to) = (self.sound.whole(&one.link), self.dir.join("edits").join(&name));
            let kept = parts.clone();
            self.away(move || { let raw = whole()?; let length = raw.frames() as f64 / f64::from(raw.rate); save(&raw, &kept, length, &to).ok().map(|bytes| (length, bytes)) }, move |app, done| {
                app.edit_sync.making = false;
                let file = app.dir.join("edits").join(&name);
                // it may have started, or been changed here, in the meantime
                let wanted = app.edit_is_new(&one, &app.gone_edits());
                let old = done.filter(|_| wanted).and_then(|(length, bytes)| app.swap_edits(|e| e.key == one.key, Some(Edit { key: one.key.clone(), link: one.link.clone(), parts, length, file: name, bytes, changed: Some(0) })));
                match old { Some(old) => app.throw_away(&old), None => { let _ = fs::remove_file(file); if wanted { app.edit_sync.failed.insert(one.key); } } }
                app.make_edits();
            });
        }
    }
    fn edit_is_new(&self, one: &Theirs, gone: &Gone) -> bool {
        let on = self.current.as_ref().is_some_and(|s| s.key == one.key || App::file(s).as_ref() == Some(&one.link));
        !on && is_new(one.parts.as_deref(), self.edits.iter().find(|e| e.key == one.key).map(|e| (&e.parts[..], e.changed)), gone.contains_key(&one.key))
    }
    fn throw_away(&self, old: &[Edit]) { for e in old { let _ = fs::remove_file(self.dir.join("edits").join(&e.file)); } }
}

fn open(whole: impl FnOnce() -> Option<Raw>) -> Option<Opened> {
    let raw = whole()?;
    // the loudest moment of every 5 thousandths of a second
    let size = peak_size(raw.rate) * raw.channels;
    let peaks = raw.data.chunks(size).map(|c| c.iter().fold(0f32, |top, v| top.max(v.abs()))).collect();
    let hits = hits_of(&raw);
    let beat = beat_of(&hits);
    Some(Opened { raw: Arc::new(raw), peaks, hits, beat })
}
fn peak_size(rate: u32) -> usize { ((f64::from(rate) / 200.0).round() as usize).max(1) }
fn save(raw: &Raw, kept: &[Kept], length: f64, to: &PathBuf) -> Result<u64, bool> {
    let done = to.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::File::create(to)).and_then(|file| write_wav(raw, &spans(kept, raw.rate, length), BufWriter::new(file)));
    done.map_err(|why| { let _ = fs::remove_file(to); why.kind() == std::io::ErrorKind::StorageFull })
}

impl Cutter {
    fn part(&self) -> Part { self.parts[self.chosen] }
    fn others(&self) -> Vec<Part> { self.parts.iter().enumerate().filter(|(i, _)| *i != self.chosen).map(|(_, p)| *p).collect() }
    fn begin(&self) -> f64 { self.parts.iter().map(|p| p.at).fold(f64::MAX, f64::min) }
    fn last(&self) -> f64 { self.parts.iter().map(Part::end).fold(0.0, f64::max) }
    fn lanes(&self) -> usize { if self.parts.len() > 1 { 2 } else { 1 } }
    fn changed(&self) -> bool { flat(&self.parts) != self.first }
    fn at(&self, seconds: f64, track: Option<usize>) -> Option<usize> { self.parts.iter().position(|p| seconds >= p.at && seconds < p.end() && track.is_none_or(|t| t == p.track)) }
    fn span(&self) -> f64 { if self.parts.is_empty() { self.length } else { self.length.max(self.last()) } }
    fn fit(&self) -> f64 { f64::from(self.wide - 24.0) / self.span().max(1.0) }
    fn x(&self, seconds: f64) -> f32 { ((seconds - self.from) * self.zoom) as f32 }
    fn busy(&self) -> bool { self.open.is_none() || self.saving }
    fn stage(&self, (w, h): (f32, f32)) -> Rect {
        let fades = if self.fades { 60.0 } else { 0.0 };
        if self.lynx { rect(136.0, 118.0, w - 136.0, h - 170.0 - fades) } else { rect(0.0, 64.0, w, h - 364.0 - fades) }
    }
    fn top(&self) -> f32 { RULER + if self.lynx { 1.0 } else { 14.0 } }
    fn bottom(&self) -> f32 { self.high - if self.lynx { 8.0 } else { 14.0 } }
    fn lane(&self, y: f32) -> usize { usize::from(self.lanes() > 1 && y > (self.top() + self.bottom()) / 2.0) }
    fn track(&self, n: usize) -> (f32, f32) {
        let middle = (self.top() + self.bottom()) / 2.0;
        (if n > 0 { middle + 2.0 } else { self.top() }, if n > 0 || self.lanes() < 2 { self.bottom() } else { middle - 2.0 })
    }
    fn far_left(&self) -> f64 { -12.0 / self.zoom }
    fn far_right(&self) -> f64 { (self.span() - f64::from(self.wide - 12.0) / self.zoom).max(self.far_left()) }

    // ---- changes ----

    fn show(&mut self) {
        let silent: f64 = quiet(&self.parts).iter().sum();
        self.hint = if silent > 0.0005 { format!("{} of silence. Move the next part over, or press Join parts", said(silent)) }
            else if self.parts.len() > 1 { if self.lynx { "Drag a clip to move it, also under another one. Where two overlap, both play" } else { "Hold a part to move it, also under another one. Where two overlap, both play" }.into() }
            else if self.lynx { "Slice the clip where a part should go, or pull its ends to cut it".into() } else { "Drag the song under the line. Slice it where a part should go".into() };
    }
    fn say(&mut self, text: &str) { self.hint = text.into(); }
    fn change(&mut self, next: Vec<Part>, pick: Option<Part>) {
        self.playing = None;
        self.past.push((std::mem::take(&mut self.parts), self.chosen));
        if self.past.len() > 200 { self.past.remove(0); }
        self.future.clear();
        self.parts = in_order(next);
        if let [one] = &mut self.parts[..] { one.track = 0; }
        self.chosen = match pick { Some(pick) => self.parts.iter().position(|p| *p == pick).unwrap_or(0), None => self.chosen.min(self.parts.len() - 1) };
        self.show();
    }
    fn swap(&mut self, back: bool) {
        self.playing = None;
        let (one, other) = if back { (&mut self.past, &mut self.future) } else { (&mut self.future, &mut self.past) };
        let Some(new) = one.pop() else { return };
        other.push((std::mem::replace(&mut self.parts, new.0), std::mem::replace(&mut self.chosen, new.1)));
        self.show();
    }
    fn slice(&mut self, seconds: f64, on: Option<usize>) {
        let part = on.map(|i| self.parts[i]).filter(|p| seconds - p.at >= LEAST && p.end() - seconds >= LEAST);
        let (Some(i), Some(part)) = (on, part) else { return self.say("Put the line inside a part to slice it") };
        let there = part.a + seconds - part.at;
        let after = Part { a: there, at: seconds, rise: 0.0, ..part };
        let mut next = self.parts.clone();
        next[i] = Part { b: there, fall: 0.0, ..part };
        next.push(after);
        self.change(next, Some(after));
    }
    fn slice_here(&mut self) { let on = self.at(self.head, Some(self.part().track)).filter(|i| *i == self.chosen).or_else(|| self.at(self.head, None)); self.slice(self.head, on); }
    fn remove(&mut self, i: usize) {
        if self.parts.len() == 1 { return self.say("This is the only part left. Slice it first, or pull its ends"); }
        let mut next = self.parts.clone();
        next.remove(i);
        self.change(next, None);
        self.chosen = i.min(self.parts.len() - 1); // the part after it is the one to move over
    }
    fn keep(&mut self, low: f64, high: f64) {
        let next = between(&self.parts, low, high);
        if next.is_empty() { return self.say("Nothing would be left of the song"); }
        if next == self.parts { return self.say(if low > 0.0 { "Move the line to where the song should start" } else { "Move the line to where the song should end" }); }
        self.change(next, None);
    }
    fn drop_part(&mut self, part: Part, others: &[Part]) { let (next, found) = self.grid.dropped(part, others); self.change(next, found); }
    /// One beat, or a hundredth of a second without snapping.
    fn nudge(&mut self, way: f64) {
        if self.parts.len() < 2 { return; }
        let (part, others) = (self.part(), self.others());
        let to = part.at + way * self.grid.on().map_or(0.01, |b| b.size);
        if to >= 0.0 { let part = self.grid.snapped(Part { at: to, ..part }, &others); self.drop_part(part, &others); }
    }
    /// To the other track, at the same moment.
    fn to_track(&mut self, track: usize) { if self.parts.len() > 1 && self.part().track != track { let others = self.others(); self.drop_part(Part { track, ..self.part() }, &others); } }
    fn join(&mut self) {
        let all = self.grid.joined(&self.parts);
        if all == self.parts { return self.say("There is no gap between the parts"); }
        let seam = quiet(&self.parts).iter().position(|gap| *gap > 0.0005).unwrap_or(0);
        self.change(all, None);
        self.chosen = seam.min(self.parts.len() - 1);
        self.head = (self.part().at - 3.0).max(self.begin()); // so that play lets the seam be heard
        self.say(if self.grid.on().is_some() { "Joined on the beat. Press play to hear it" } else { "Joined. Press play to hear it" });
    }

    // ---- sound and place ----

    fn play(&mut self, volume: f32) {
        if self.playing.take().is_some() { return; }
        let Some((raw, _)) = &self.open else { return };
        let all = flat(&self.parts);
        let (zero, end) = (self.begin(), length_of(&all));
        let start = (self.head - zero).max(0.0);
        let start = if start >= end - 0.05 { 0.0 } else { start };
        self.playing = Some((Preview::start(raw.clone(), spans(&all, raw.rate, self.length), start, volume), zero, end));
    }
    fn go(&mut self, seconds: f64, volume: f32) {
        let again = self.playing.take().is_some();
        self.head = seconds.clamp(0.0, self.span());
        if again { self.play(volume); }
    }
    fn zoom_to(&mut self, next: f64, around: Option<f32>) {
        let middle = f64::from(around.unwrap_or_else(|| if self.lynx { self.x(self.head) } else { self.wide / 2.0 }));
        let there = self.from + middle / self.zoom;
        self.zoom = next.clamp(self.fit(), self.fit().max(2000.0));
        self.from = (there - middle / self.zoom).clamp(self.far_left(), self.far_right());
    }
    fn measure(&mut self, size: (f32, f32)) {
        let stage = self.stage(size);
        let all = self.zoom > 0.0 && (self.zoom - self.fit()).abs() < 0.001;
        (self.wide, self.high) = (stage.w, stage.h);
        if self.open.is_some() && (all || self.zoom == 0.0 || self.zoom < self.fit()) { self.zoom = self.fit(); self.from = self.far_left(); }
    }

    // ---- the mouse ----

    /// The end of a part at this place, if there is one.
    fn end_at(&self, x: f32, y: f32) -> Option<(usize, bool)> {
        let mut best: Option<(usize, bool, f32)> = None;
        for (i, part) in self.parts.iter().enumerate() {
            if part.track != self.lane(y) || (!self.lynx && i != self.chosen) { continue; }
            for start in [true, false] {
                let edge = self.x(if start { part.at } else { part.end() });
                let (off, inside) = ((edge - x).abs(), if start { x >= edge } else { x <= edge });
                if off <= 8.0 && best.is_none_or(|b| off < b.2 || (off == b.2 && inside)) { best = Some((i, start, off)); }
            }
        }
        best.map(|b| (b.0, b.1))
    }
    /// A part that is held goes where the mouse goes.
    fn lift(&mut self, i: usize, x: f32, y: f32) {
        self.playing = None;
        self.chosen = i;
        self.act = Act::Move { i, x, y, was: self.parts.clone(), hold: self.from + f64::from(x) / self.zoom - self.parts[i].at, moved: false, part: None };
    }
    fn moving(&mut self) {
        let Act::Move { i, x, y, was, hold, .. } = &self.act else { return };
        let (i, part) = (*i, was[*i]);
        let mut all = was.clone();
        let others: Vec<Part> = was.iter().enumerate().filter(|(n, _)| *n != i).map(|(_, p)| *p).collect();
        let to = (self.from + f64::from(*x) / self.zoom - hold).clamp(0.0, (self.span() - (part.b - part.a)).max(part.at));
        let part = self.grid.snapped(Part { track: self.lane(*y), at: to, ..part }, &others);
        all[i] = part;
        self.parts = all;
        if let Act::Move { part: now, .. } = &mut self.act { *now = Some(part); }
        if self.grid.on().is_some() { self.say("On the beat"); }
    }
    fn pressed(&mut self, x: f32, y: f32, right: bool, volume: f32) {
        let seconds = self.from + f64::from(x) / self.zoom;
        let on = self.at(seconds, Some(self.lane(y)));
        if self.lynx {
            if y < RULER { self.act = Act::Line; return self.go(seconds, volume); }
            if right || self.mode == Mode::Remove { if let Some(i) = on { self.remove(i); } return; }
            if self.mode == Mode::Slice { return self.slice(seconds, on); }
        }
        if right { return; }
        if y > RULER && let Some((i, start)) = self.end_at(x, y) {
            self.playing = None;
            self.chosen = i;
            self.act = Act::End { i, start, was: self.parts.clone(), moved: false };
            return;
        }
        if let Some(i) = on && self.parts.len() > 1 && (self.lynx || (y > RULER && y < self.track(self.lane(y)).0 + 34.0)) { return self.lift(i, x, y); }
        if self.lynx && let Some(i) = on { self.chosen = i; }
        self.act = Act::Pan { x, from: self.from, head: self.head, on, moved: false, again: self.playing.is_some(), since: Instant::now() };
    }
    fn dragged(&mut self, x: f32, y: f32, volume: f32) {
        let mut act = std::mem::replace(&mut self.act, Act::None);
        match &mut act {
            Act::None => {}
            Act::Line => self.go(self.from + f64::from(x) / self.zoom, volume),
            Act::Move { i, x: old, y: high, was, moved, part, .. } => {
                *moved |= (x - *old).abs() > 2.0 || self.lane(y) != was[*i].track;
                if *moved {
                    (*old, *high) = (x, y);
                    // held at the side, the song scrolls along until the part meets another one
                    let far = if x < 48.0 { x - 48.0 } else if x > self.wide - 48.0 { x - self.wide + 48.0 } else { 0.0 };
                    let meets = part.is_some_and(|part| was.iter().enumerate().any(|(n, one)| n != *i && one.track == part.track && one.at < part.end() && one.end() > part.at));
                    if far != 0.0 && !meets {
                        let by = f64::from(far) / 8.0 / self.zoom;
                        if self.lynx { self.from = (self.from + by).clamp(self.far_left(), self.far_right()); } else { self.head = (self.head + by).clamp(0.0, self.span()); self.from = self.head - f64::from(self.wide) / 2.0 / self.zoom; }
                    }
                    self.act = act;
                    return self.moving();
                }
            }
            Act::End { i, start, was, moved } => {
                let part = was[*i];
                let off = part.at - part.a;
                let to = self.from + f64::from(x) / self.zoom - off;
                let lane: Vec<Part> = was.iter().filter(|p| p.track == part.track).copied().collect();
                let place = lane.iter().position(|p| *p == part).unwrap_or(0);
                let low = if place > 0 { lane[place - 1].end() - off } else { -off }.max(0.0);
                let high = lane.get(place + 1).map_or(self.length, |next| next.at - off).min(self.length);
                let mut next = if *start { let a = to.clamp(low.min(part.b - LEAST), part.b - LEAST); Part { a, at: a + off, ..part } } else { Part { b: to.clamp(part.a + LEAST, high.max(part.a + LEAST)), ..part } };
                let most = (next.b - next.a) / 2.0;
                (next.rise, next.fall) = (next.rise.min(most), next.fall.min(most));
                if next != self.parts[*i] { *moved = true; self.parts = was.clone(); self.parts[*i] = next; self.show(); }
            }
            Act::Pan { x: old, from, head, on, moved, since, .. } => {
                *moved |= (x - *old).abs() > 5.0;
                let by = f64::from(x - *old) / self.zoom;
                if *moved { if self.lynx { self.from = (*from - by).clamp(self.far_left(), self.far_right()); } else { self.playing = None; self.head = (*head - by).clamp(0.0, self.span()); } }
                else if let Some(i) = *on && self.parts.len() > 1 && y > RULER && since.elapsed() > Duration::from_millis(280) { return self.lift(i, x, y); }
            }
        }
        self.act = act;
    }
    fn let_go(&mut self, volume: f32) {
        match std::mem::replace(&mut self.act, Act::None) {
            Act::Move { i, was, part, .. } => {
                let old = was[i];
                self.parts = was;
                match part { Some(part) if (part.at - old.at).abs() > 0.0005 || part.track != old.track => { self.chosen = i; let others = self.others(); self.drop_part(part, &others); } _ => self.show() }
            }
            Act::End { i, was, moved: true, .. } => { let next = std::mem::replace(&mut self.parts, was); let pick = next[i]; self.change(next, Some(pick)); }
            Act::Pan { moved: false, on: Some(i), .. } => self.chosen = i,
            Act::Pan { moved: true, again: true, .. } if !self.lynx => self.play(volume),
            _ => {}
        }
    }

    // ---- drawing ----

    /// a and b are seconds of the edited song, off is how far those of the file are from them
    fn wave(&self, ui: &Ui, stage: Rect, (a, b, off): (f64, f64, f64), (top, end): (f32, f32), color: Ink) {
        let Some((raw, peaks)) = &self.open else { return };
        let rate = f64::from(raw.rate) / peak_size(raw.rate) as f64;
        let (middle, tall) = ((top + end) / 2.0, (end - top) / 2.0 - 3.0);
        // one line for every pixel of the screen
        let step = 1.0 / ui.p.scale;
        let mut x = (self.x(a).max(0.0) / step).floor() * step;
        let far = self.x(b).min(self.wide);
        while x < far {
            let place = |x: f32| (self.from + f64::from(x) / self.zoom - off) * rate;
            let one = place(x).floor() as i64;
            let two = (place(x + step).ceil() as i64).max(one + 1);
            let range = (one.max(0) as usize).min(peaks.len())..(two.max(0) as usize).min(peaks.len());
            let most = peaks[range].iter().fold(0f32, |a, b| a.max(*b));
            let h = (most * tall).max(0.5);
            ui.fill(rect(stage.x + x, stage.y + middle - h, step, h * 2.0), 0.0, color);
            x += step;
        }
    }
    fn shape(ui: &Ui, points: &[(f32, f32)], ink: Ink) {
        let mut steps: Vec<Step> = points.iter().enumerate().map(|(n, p)| { let (x, y) = (f64::from(p.0), f64::from(p.1)); if n == 0 { Step::Move(x, y) } else { Step::Line(x, y) } }).collect();
        steps.push(Step::Close);
        if let Ok(shape) = ui.p.shape(&steps, false) { ui.p.stroke(&shape, (0.0, 0.0, 24.0, 24.0), None, true, 0.0, None, ink); }
    }
    fn paint(&mut self, ui: &mut Ui, stage: Rect) {
        let c = if self.lynx { LYNX } else { LAB };
        ui.push(stage);
        ui.fill(stage, 0.0, c.back);
        ui.fill(rect(stage.x, stage.y, stage.w, RULER), 0.0, c.ruler);
        let (left, y) = (stage.x, stage.y);
        let small = ty(12.0, 400);
        if self.zoom > 0.0 {
            let step = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0].into_iter().find(|s| s * self.zoom >= 64.0).unwrap_or(1200.0);
            let mut i = (self.from / step).ceil().max(0.0);
            while i * step <= self.span() + 0.001 && self.x(i * step) < self.wide {
                let x = left + self.x(i * step).round();
                ui.fill(rect(x, y, 1.0, stage.h), 0.0, c.line);
                let text = said(i * step);
                ui.label(if step < 1.0 { &text } else { &text[..text.len() - 2] }, rect(x + 5.0, y, 80.0, RULER), small, c.text);
                i += 1.0;
            }
        }
        if self.open.is_none() { return ui.pop(); }
        let (low, high) = (self.x(0.0).max(0.0), self.x(self.span()).min(self.wide));
        for n in 0..self.lanes() { let (top, end) = self.track(n); ui.fill(rect(left + low, y + top, high - low, end - top), 0.0, c.gone); }
        // while an end is pulled, what the file has beyond it
        if let Act::End { i, .. } = &self.act { let part = self.parts[*i]; let off = part.at - part.a; let (top, end) = self.track(part.track); self.wave(ui, stage, (off, off + self.length, off), (top + 18.0, end), c.gone_wave.into()); }
        let lifted = if let Act::Move { i, .. } = &self.act { Some(*i) } else { None };
        let corner = if self.lynx { 3.0 } else { 8.0 };
        let mut all: Vec<usize> = (0..self.parts.len()).collect();
        all.sort_by_key(|i| Some(*i) == lifted);
        for i in all {
            let part = self.parts[i];
            let (l, r, off) = (self.x(part.at), self.x(part.end()), part.at - part.a);
            let (top, end) = self.track(part.track);
            if r < 0.0 || l > self.wide { continue; }
            // so that the drums underneath can be seen
            let see = if Some(i) == lifted { 0.72 } else { 1.0 };
            let at = rect(left + l + 0.5, y + top, (r - l - 1.0).max(2.0), end - top);
            ui.fill(at, corner, Ink(c.part, see));
            ui.push(rect(at.x, at.y, at.w, STRIP));
            ui.fill(at, corner, Ink(c.top, see));
            ui.pop();
            ui.push(at);
            if self.lynx { let from = l.max(0.0) + 8.0; ui.label(&self.title, rect(left + from, at.y, (r - from).max(1.0), STRIP), small, white(see)); }
            else if self.parts.len() > 1 { for k in -2..=2 { ui.fill(rect(left + (l.max(0.0) + r.min(self.wide)) / 2.0 + k as f32 * 6.0 - 1.0, at.y + 7.0, 2.0, STRIP - 14.0), 0.0, white(see)); } }
            if let Some(beat) = self.grid.beat.filter(|b| b.size * self.zoom >= 7.0) {
                let mut k = ((part.a.max(self.from - off) - beat.start) / beat.size).ceil();
                loop {
                    let x = self.x(beat.start + k * beat.size + off);
                    if x > r.min(self.wide) { break; }
                    ui.fill(rect(left + x.round(), at.y + STRIP, 1.0, end - top), 0.0, white(0.2 * see));
                    k += 1.0;
                }
            }
            self.wave(ui, stage, (part.at, part.end(), off), (top + STRIP, end), Ink(c.wave, see));
            for (size, near, way) in [(part.rise, l, 1.0), (part.fall, r, -1.0)] {
                if size > 0.0 { let far = near + way * (size * self.zoom) as f32; Cutter::shape(ui, &[(left + near, y + end), (left + near, y + top), (left + far, y + top)], Ink(0, 0.55 * see)); }
            }
            ui.pop();
            if i != self.chosen { continue; }
            ui.p.border(rect(left + l, y + top, (r - l).max(4.0), end - top).d(), corner + 1.0, 2.0, Ink(c.edge, 1.0));
            for x in [l, r - 6.0] { ui.fill(rect(left + x, y + (top + end) / 2.0 - 22.0, 6.0, 44.0), 3.0, c.edge); }
        }
        let head = left + self.x(self.head);
        ui.fill(rect(head.round() - 1.0, y, 2.0, stage.h), 0.0, c.head);
        Cutter::shape(ui, &[(head - 7.0, y), (head + 7.0, y), (head, y + 10.0)], c.head.into());
        ui.pop();
    }
}

/// How a button of the editor looks.
#[derive(Default, Clone, Copy)]
struct Face<'a> { icon: &'a str, text: &'a str, on: Option<Ink>, off: bool, ground: Option<Ink>, tip: &'a str }

impl Screen {
    pub fn open_cutter(&mut self, song: &Arc<Song>) {
        let Some(link) = App::file(song).filter(|_| self.app.can_edit(song)) else { return self.app.say("There is no file to edit for this song") };
        let resume = self.app.playing();
        self.app.sound.pause();
        let got = Arc::new(Mutex::new(None));
        let (whole, to, online) = (self.app.sound.whole(&link), got.clone(), self.app.online);
        self.app.away(move || {
            let opened = open(whole).ok_or_else(|| if online { "This song couldn't be opened for editing" } else { "Connect to the internet to edit this song, or download it first" }.to_string());
            *to.lock().unwrap() = Some(opened);
        }, |_, ()| {});
        let saved = self.app.edits.iter().rfind(|e| e.link == link).map(|e| e.parts.clone()).unwrap_or_default();
        self.cutter = Some(Cutter {
            title: self.app.heading(song), song: song.clone(), lynx: self.app.store.get(LOOK) != Some("lab"), resume, got, open: None, length: 0.0, saved, first: vec![], parts: vec![], chosen: 0, mode: Mode::Select, grid: Grid::new(vec![], None, 0.0),
            past: vec![], future: vec![], head: 0.0, from: 0.0, zoom: 0.0, wide: 0.0, high: 0.0, tools_at: 0.0, act: Act::None, down: false, hint: String::new(), wait: "Opening the song".into(), saving: false, asking: false, fades: false, fading: None, playing: None, gone: false,
        });
        self.ui.again = true;
    }
    fn loud(&self) -> f32 { self.app.volume as f32 }
    /// Asks first when something would be lost.
    pub fn close_cutter(&mut self) {
        let Some(c) = &mut self.cutter else { return };
        self.ui.again = true;
        if c.saving { return; }
        if c.asking { c.asking = false; } else if c.open.is_some() && c.changed() { c.playing = None; c.asking = true; } else { self.leave_cutter(); }
    }
    fn leave_cutter(&mut self) { if let Some(c) = self.cutter.take() && c.resume { self.app.sound.resume(); } self.ui.again = true; }
    fn save_cutter(&mut self) {
        let Some(c) = &mut self.cutter else { return };
        let Some((raw, _)) = c.open.clone().filter(|_| !c.saving && c.changed()) else { return };
        (c.playing, c.saving, c.wait) = (None, true, "Saving".into());
        let (song, length, resume, turn) = (c.song.clone(), c.length, c.resume, c.got.clone());
        let all = flat(&c.parts);
        let none = is_whole(&all, length);
        // its own name every time, so that it never writes over a file that still plays
        let name = format!("{}-{}.wav", &hexed(&sha256(song.key.as_bytes()))[..32], now_ms());
        let to = self.app.dir.join("edits").join(&name);
        let kept = all.clone();
        self.app.away(move || if none { Ok(0) } else { save(&raw, &kept, length, &to) }, move |app, done| {
            let answer = match done {
                Err(full) => Err(if full { "There is not enough room left on this PC" } else { "Couldn't save it. Check the free space and try again" }.to_string()),
                Ok(bytes) => if app.keep_edit(&song, (!none).then_some((all, length, name, bytes)), resume) { Err(String::new()) } else { Err("Couldn't save it. Check the free space and try again".into()) },
            };
            *turn.lock().unwrap() = Some(answer);
        });
    }
    /// The wheel moves the song along, with Ctrl it zooms.
    pub fn wheel_cutter(&mut self, by: f32, zoom: bool) {
        let volume = self.loud();
        let (size, mouse) = (self.ui.size, self.ui.mouse);
        let Some(c) = &mut self.cutter else { return };
        if c.lynx && mouse.1 > 64.0 && mouse.1 < 118.0 { c.tools_at -= by; return; }
        let stage = c.stage(size);
        if c.busy() || c.asking || !stage.has(mouse) { return; }
        if zoom { let around = c.lynx.then_some(mouse.0 - stage.x); return c.zoom_to(c.zoom * f64::from(by / 300.0).exp(), around); }
        let by = f64::from(-by) / c.zoom;
        if c.lynx { c.from = (c.from + by).clamp(c.far_left(), c.far_right()); } else { c.go(c.head + by, volume); }
    }
    pub fn key_cutter(&mut self, key: &Key, code: KeyCode, held: ModifiersState) {
        let volume = self.loud();
        let Some(c) = &mut self.cutter else { return };
        if c.busy() || c.asking || !matches!(c.act, Act::None) { return; }
        let letter = if let Key::Character(text) = key { text.to_lowercase() } else { String::new() };
        if held.control_key() {
            match letter.as_str() { "z" => c.swap(!held.shift_key()), "y" => c.swap(false), "s" => self.save_cutter(), _ => {} }
            return;
        }
        let far = if held.shift_key() { 0.1 } else { 1.0 };
        match key {
            _ if code == KeyCode::Space => c.play(volume),
            Key::Delete | Key::Backspace => c.remove(c.chosen),
            Key::ArrowLeft if held.alt_key() => c.nudge(-1.0),
            Key::ArrowRight if held.alt_key() => c.nudge(1.0),
            Key::ArrowUp if held.alt_key() => c.to_track(0),
            Key::ArrowDown if held.alt_key() => c.to_track(1),
            Key::ArrowLeft => c.go(c.head - far, volume),
            Key::ArrowRight => c.go(c.head + far, volume),
            Key::Home => c.go(c.begin(), volume),
            Key::End => c.go(c.last(), volume),
            _ => match letter.as_str() { "s" => c.slice_here(), "e" if c.lynx => c.mode = Mode::Select, "c" if c.lynx => c.mode = Mode::Slice, "d" if c.lynx => c.mode = Mode::Remove, _ => {} },
        }
    }

    // ---- the window ----

    /// A button of the editor: the icon beside its text, or over it. Gives whether it was clicked.
    fn tool_button(&mut self, name: &str, at: Rect, face: Face, corner: f32, over: bool) -> bool {
        let see = if face.off { 0.38 } else { 1.0 };
        let touch = if face.off { Default::default() } else { self.ui.button(id(("cutter", name)), at) };
        if let Some(ground) = face.ground { self.ui.fill(at, corner, ground.a(see)); }
        if let Some(on) = face.on { self.ui.fill(at, corner, on.a(see)); }
        // what is dark on a light button stays dark when both fade
        let ink = if name == "save" || name == "play" && face.ground.is_some() { DARK } else { TEXT.a(see) };
        let t = if name == "save" { ty(15.0, 600) } else { ty(14.0, 400) };
        if over {
            self.ui.icon(face.icon, rect(at.x, at.y + 6.5, at.w, 22.0), 22.0, ink);
            self.ui.label(face.text, rect(at.x, at.y + 30.5, at.w, 18.9), t.middle(), ink);
        } else if face.text.is_empty() { self.ui.icon(face.icon, at, if face.ground.is_some() { 28.0 } else { 22.0 }, ink); }
        else if face.icon.is_empty() { self.ui.label(face.text, at, t.middle(), ink); }
        else {
            let wide = self.ui.measure(face.text, t, 300.0).0 + 30.0;
            let x = at.x + (at.w - wide) / 2.0;
            self.ui.icon(face.icon, rect(x, at.y, 22.0, at.h), 22.0, ink);
            self.ui.label(face.text, rect(x + 30.0, at.y, wide, at.h), t, ink);
        }
        if !face.tip.is_empty() { self.ui.hint(touch, id(("cutter", name)), face.tip, at); }
        touch.clicked
    }
    fn word(&mut self, text: &str) -> f32 { self.ui.measure(text, ty(14.0, 400), 400.0).0 }
    fn clock_wide(&mut self, text: &str) -> f32 { self.ui.measure(text, ty(14.0, 400).even(), 400.0).0 + 16.0 }
    pub fn draw_cutter(&mut self) {
        let Some(mut c) = self.cutter.take() else { return };
        self.ui.set_font("system");
        self.ui.cover_page(Ink(0, 0.0), 0.0);
        let size @ (w, h) = self.ui.size;
        let volume = self.loud();
        self.take_answer(&mut c);
        let stage = c.stage(size);
        if (stage.w, stage.h) != (c.wide, c.high) { c.measure(size); }
        let full = rect(0.0, 0.0, w, h);
        self.ui.fill(full, 0.0, if c.lynx { 0x1D2127 } else { 0x101113 });
        self.mouse_on(&mut c, stage, volume);
        self.follow_sound(&mut c);
        c.paint(&mut self.ui, stage);

        let mut does = "";
        let corner = if c.lynx { 4.0 } else { 8.0 };
        // the top
        if self.tool_button("close", rect(8.0, 10.0, 44.0, 44.0), Face { icon: "cut_close", tip: "Close", ..Default::default() }, corner, false) { does = "close"; }
        let wide = self.ui.measure("Save", ty(15.0, 600), 200.0).0 + 36.0;
        let mut x = w - 8.0 - wide;
        if self.tool_button("save", rect(x, 10.0, wide, 44.0), Face { text: "Save", ground: Some(TEXT), off: c.busy() || !c.changed(), ..Default::default() }, corner, false) { does = "save"; }
        let (lab, lynx) = (self.word("LabBand") + 20.0, self.word("LYNX SHARE") + 20.0);
        x -= 12.0 + lab + lynx;
        self.ui.fill(rect(x, 8.0, lab + lynx + 4.0, 48.0), 10.0, white(0.08));
        for (name, x, wide, on) in [("LabBand", x + 2.0, lab, !c.lynx), ("LYNX SHARE", x + 2.0 + lab, lynx, c.lynx)] {
            let at = rect(x, 10.0, wide, 44.0);
            if on { self.ui.fill(at, corner, white(0.16)); }
            self.ui.label(name, at, ty(14.0, 400).middle(), if on { white(1.0) } else { SOFT });
            if self.ui.button(id(("cutter look", name)), at).clicked && !on { does = if name == "LabBand" { "lab" } else { "lynx" }; }
        }
        self.ui.label(&c.title, rect(60.0, 10.0, x - 68.0, 44.0), ty(16.0, 600), TEXT);

        let new = if c.lynx { self.lynx_tools(&mut c, w) } else { self.lab_tools(&mut c, w, h) };
        if !new.is_empty() { does = new; }
        if c.fades { self.fades(&mut c, rect(0.0, stage.bottom(), w, 60.0)); }

        // the bottom
        self.ui.label(&c.hint, rect(16.0, h - 48.0, w - 180.0, 44.0), ty(14.0, 400), SOFT);
        let wide = self.word("Whole song again") + 20.0;
        if self.tool_button("reset", rect(w - 8.0 - wide, h - 48.0, wide, 44.0), Face { text: "Whole song again", off: c.busy() || is_whole(&flat(&c.parts), c.length), ..Default::default() }, corner, false) { does = "reset"; }
        if c.busy() {
            let over = if c.lynx { rect(0.0, 118.0, w, stage.bottom() - 118.0) } else { stage };
            self.ui.wall(over);
            self.ui.fill(over, 0.0, Ink(0x101113, 0.86));
            self.ui.label(&c.wait, over, ty(16.0, 400).middle(), TEXT);
        }
        if c.asking {
            self.ui.cover_page(Ink(0x0A0A0C, 0.92), 0.0);
            let y = (h - 81.6) / 2.0;
            self.ui.label("Close without saving your changes?", rect(0.0, y, w, 21.6), ty(16.0, 400).middle(), TEXT);
            let t = ty(15.0, 400);
            let wides = ["Keep editing", "Don't save"].map(|name| (name, self.ui.measure(name, t, 300.0).0 + 36.0));
            let mut x = (w - wides[0].1 - wides[1].1 - 8.0) / 2.0;
            for (name, wide) in wides {
                let at = rect(x, y + 37.6, wide, 44.0);
                x += wide + 8.0;
                let touch = self.ui.button(id(("cutter ask", name)), at);
                self.ui.fill(at, corner, white(0.12));
                self.ui.label(name, at, t.middle(), TEXT);
                if touch.clicked { does = if name == "Don't save" { "leave" } else { "stay" }; }
            }
        }

        if !does.is_empty() { self.ui.again = true; }
        match does {
            "lab" | "lynx" => {
                (c.lynx, c.mode) = (does == "lynx", Mode::Select);
                self.app.store.put(LOOK, does);
                c.measure(size);
                if !c.busy() { let to = if c.lynx { 0.0 } else { c.fit().max(12.0) }; c.zoom_to(to, None); c.show(); }
            }
            "play" => c.play(volume),
            "begin" => c.go(c.begin(), volume),
            "select" => c.mode = Mode::Select,
            "mode slice" => c.mode = Mode::Slice,
            "mode remove" => c.mode = Mode::Remove,
            "first" => c.keep(c.head, f64::INFINITY),
            "last" => c.keep(0.0, c.head),
            "slice" => c.slice_here(),
            "remove" => c.remove(c.chosen),
            "fade" => c.fades = !c.fades,
            "snap" => { c.grid.snap = !c.grid.snap; c.say(if c.grid.snap { "Moved parts land on the beat" } else { "Parts go exactly where you put them" }); }
            "join" => c.join(),
            "undo" => c.swap(true),
            "redo" => c.swap(false),
            "out" => c.zoom_to(c.zoom / 1.6, None),
            "into" => c.zoom_to(c.zoom * 1.6, None),
            "fit" => c.zoom_to(0.0, None),
            "reset" => { let all = unfold(&[], c.length); c.change(all, None); }
            "stay" => c.asking = false,
            _ => {}
        }
        if c.playing.is_some() || !matches!(c.act, Act::None) { self.ui.again = true; }
        let gone = c.gone;
        self.cutter = Some(c);
        match does { "close" => self.close_cutter(), "save" => self.save_cutter(), "leave" => self.leave_cutter(), _ => {} }
        // after a save the song goes on by itself
        if gone { self.cutter = None; self.ui.again = true; }
        let font = self.app.designer.state.set.look.font.clone();
        self.ui.set_font(&font);
    }
    fn take_answer(&mut self, c: &mut Cutter) {
        let Some(answer) = c.got.lock().unwrap().take() else { return };
        match answer {
            Ok(opened) => {
                c.length = opened.raw.frames() as f64 / f64::from(opened.raw.rate);
                c.parts = unfold(&c.saved, c.length);
                c.first = flat(&c.parts);
                c.grid = Grid::new(opened.hits, opened.beat, c.length);
                c.head = c.parts[0].at;
                c.open = Some((opened.raw, opened.peaks));
                c.measure(self.ui.size);
                if !c.lynx { c.zoom_to(c.fit().max(12.0), None); }
                c.show();
            }
            Err(why) if why.is_empty() => c.gone = true,
            Err(why) => if std::mem::take(&mut c.saving) { c.hint = why; } else { c.wait = why; },
        }
    }
    fn mouse_on(&mut self, c: &mut Cutter, stage: Rect, volume: f32) {
        if c.busy() || c.asking { return; }
        let touch = self.ui.touch(id("cutter stage"), stage);
        let place = |at: (f32, f32)| (at.0 - stage.x, at.1 - stage.y);
        let (now, press) = (place(self.ui.mouse), place(self.ui.press));
        if touch.second { c.pressed(now.0, now.1, true, volume); c.act = Act::None; }
        if (touch.held || touch.clicked) && !c.down { c.down = true; c.pressed(press.0, press.1, false, volume); }
        if c.down {
            c.dragged(now.0, now.1, volume);
            if !touch.held { c.down = false; c.let_go(volume); }
        }
        if touch.over || touch.held {
            self.ui.point = Some(if matches!(c.act, Act::End { .. }) || (matches!(c.act, Act::None) && now.1 > RULER && c.mode == Mode::Select && c.end_at(now.0, now.1).is_some()) { CursorIcon::EwResize } else if c.lynx && c.mode != Mode::Select { CursorIcon::Crosshair } else { CursorIcon::Default });
        }
    }
    fn follow_sound(&mut self, c: &mut Cutter) {
        if let Some((preview, zero, end)) = &c.playing {
            let now = preview.position();
            if preview.is_over() || now >= *end { c.playing = None; c.head = c.begin(); } else { c.head = zero + now; }
            if c.lynx && c.zoom > 0.0 && matches!(c.act, Act::None) { let x = c.x(c.head); if x > c.wide - 30.0 || x < 0.0 { c.from = (c.head - 30.0 / c.zoom).clamp(0.0, c.span()); } }
        }
        if !c.lynx && c.zoom > 0.0 { c.from = c.head - f64::from(c.wide) / 2.0 / c.zoom; }
    }
    fn clock_of(c: &Cutter) -> String { if c.open.is_none() { String::new() } else { format!("{} / {}", said(c.head.clamp(c.begin(), c.last()) - c.begin()), said(c.last() - c.begin())) } }
    fn lynx_tools(&mut self, c: &mut Cutter, w: f32) -> &'static str {
        let bar = rect(0.0, 64.0, w, 54.0);
        self.ui.fill(bar, 0.0, 0x262B32);
        self.ui.fill(rect(0.0, 64.0, w, 1.0), 0.0, 0x111111);
        self.ui.fill(rect(0.0, 117.0, w, 1.0), 0.0, 0x111111);
        let (busy, red, one) = (c.busy(), Ink(0x7C2A30, 1.0), c.parts.len() < 2);
        let on = |yes: bool| yes.then_some(red);
        let mode = |m: Mode| on(c.mode == m);
        let clock = Screen::clock_of(c);
        let plain = Face { off: busy, ..Default::default() };
        let groups: [Vec<(&'static str, Face)>; 5] = [
            vec![("begin", Face { icon: "cut_begin", tip: "Back to the start", ..plain }), ("play", if c.playing.is_some() { Face { icon: "cut_pause", tip: "Pause", ..plain } } else { Face { icon: "cut_play", tip: "Play", ..plain } }), ("clock", Face { text: &clock, ..plain })],
            vec![("select", Face { icon: "cut_select", tip: "Select (E)", on: mode(Mode::Select), ..plain }), ("mode slice", Face { icon: "cut_slice", tip: "Slice (C)", on: mode(Mode::Slice), ..plain }), ("mode remove", Face { icon: "cut_remove", tip: "Delete (D)", on: mode(Mode::Remove), ..plain })],
            vec![("first", Face { icon: "cut_first", text: "Cut start", tip: "Cut everything before the line", ..plain }), ("last", Face { icon: "cut_last", text: "Cut end", tip: "Cut everything after the line", ..plain }), ("fade", Face { icon: "cut_fade", text: "Fade", tip: "Fade the selected part", on: on(c.fades), ..plain })],
            vec![("snap", Face { icon: "cut_snap", text: "Snap to beat", tip: "Moved parts land on the beat", on: on(c.grid.on().is_some()), off: busy || c.grid.beat.is_none(), ..plain }), ("join", Face { icon: "cut_join", text: "Join parts", tip: "Close the gaps between the parts, on the beat", off: busy || one, ..plain })],
            Screen::more_tools(c),
        ];
        let wides: Vec<Vec<f32>> = groups.iter().map(|g| g.iter().map(|(name, face)| if *name == "clock" { self.clock_wide(face.text) } else if face.text.is_empty() { 44.0 } else { self.word(face.text) + 50.0 }).collect()).collect();
        let long: f32 = wides.iter().map(|g| g.iter().sum::<f32>() + 2.0 * (g.len() as f32 - 1.0) + 17.0).sum::<f32>() - 1.0;
        c.tools_at = c.tools_at.clamp(0.0, (long - w).max(0.0));
        let (mut x, mut does) = (8.0 - c.tools_at, "");
        self.ui.push(bar);
        for (n, (group, wides)) in groups.iter().zip(&wides).enumerate() {
            if n > 0 { self.ui.fill(rect(x, 69.0, 1.0, 44.0), 0.0, white(0.12)); x += 9.0; }
            for ((name, face), wide) in group.iter().zip(wides) {
                let at = rect(x, 69.0, *wide, 44.0);
                if *name == "clock" { self.ui.label(face.text, at.inset(8.0, 0.0), ty(14.0, 400).even(), TEXT); } else if self.tool_button(name, at, *face, 4.0, false) { does = name; }
                x += wide + 2.0;
            }
            x += 6.0;
        }
        self.ui.pop();
        // the names of the tracks
        let high = c.stage(self.ui.size).bottom() - 148.0;
        let lanes = c.lanes() as f32;
        self.ui.fill(rect(0.0, 148.0, 136.0, high), 0.0, 0x111111);
        for n in 0..c.lanes() {
            let tall = (high - lanes + 1.0) / lanes;
            let at = rect(0.0, 148.0 + n as f32 * (tall + 1.0), 135.0, tall);
            self.ui.push(at);
            self.ui.fill(at, 0.0, 0x47525A);
            self.ui.text(if n == 0 { &c.title } else { "Track 2" }, 12.0, at.y + 12.0, 111.0, ty(14.0, 600).wrap(), TEXT);
            self.ui.fill(rect(113.0, at.bottom() - 22.0, 10.0, 10.0), 5.0, 0x3DDC84);
            self.ui.pop();
        }
        does
    }
    fn more_tools(c: &Cutter) -> Vec<(&'static str, Face<'static>)> {
        let plain = Face { off: c.busy(), ..Default::default() };
        vec![("undo", Face { icon: "cut_undo", tip: "Undo", off: plain.off || c.past.is_empty(), ..plain }), ("redo", Face { icon: "cut_redo", tip: "Redo", off: plain.off || c.future.is_empty(), ..plain }), ("out", Face { icon: "cut_out", tip: "Zoom out", ..plain }), ("into", Face { icon: "cut_into", tip: "Zoom in", ..plain }), ("fit", Face { icon: "cut_fit", tip: "Show the whole song", ..plain })]
    }
    fn lab_tools(&mut self, c: &mut Cutter, w: f32, h: f32) -> &'static str {
        let wide = w.min(720.0) - 16.0;
        let (x, y) = ((w - wide) / 2.0, h - 292.0);
        let (busy, one, card) = (c.busy(), c.parts.len() < 2, Ink(0x1C1D21, 1.0));
        let plain = Face { off: busy, ..Default::default() };
        let mut does = "";
        self.ui.fill(rect(x, y, wide, 64.0), 12.0, card);
        let cell = (wide - 16.0) / 5.0;
        let acts = [("first", "cut_first", "Cut start", "Cut everything before the line"), ("last", "cut_last", "Cut end", "Cut everything after the line"), ("slice", "cut_slice", "Slice", "Slice at the line (S)"), ("remove", "cut_remove", "Delete", "Delete the selected part"), ("fade", "cut_fade", "Fade", "Fade the selected part")];
        for (n, (name, icon, text, tip)) in acts.into_iter().enumerate() {
            let face = Face { icon, text, tip, on: (name == "fade" && c.fades).then_some(white(0.14)), off: busy || (name == "remove" && one), ..plain };
            if self.tool_button(name, rect(x + 4.0 + n as f32 * (cell + 2.0), y + 4.0, cell, 56.0), face, 8.0, true) { does = name; }
        }
        let half = (wide - 8.0) / 2.0;
        let snap = Face { icon: "cut_snap", text: "Snap to beat", tip: "Moved parts land on the beat", ground: Some(if c.grid.on().is_some() { white(0.18) } else { card }), off: busy || c.grid.beat.is_none(), ..plain };
        if self.tool_button("snap", rect(x, y + 72.0, half, 44.0), snap, 8.0, false) { does = "snap"; }
        if self.tool_button("join", rect(x + half + 8.0, y + 72.0, half, 44.0), Face { icon: "cut_join", text: "Join parts", tip: "Close the gaps between the parts, on the beat", ground: Some(card), off: busy || one, ..plain }, 8.0, false) { does = "join"; }
        let clock = Screen::clock_of(c);
        let time = self.clock_wide(&clock).max(118.0);
        let left = (w - 112.0 - time) / 2.0;
        if self.tool_button("begin", rect(left, y + 130.0, 44.0, 44.0), Face { icon: "cut_begin", tip: "Back to the start", ..plain }, 8.0, false) { does = "begin"; }
        let (icon, tip) = if c.playing.is_some() { ("cut_pause", "Pause") } else { ("cut_play", "Play") };
        if self.tool_button("play", rect(left + 46.0, y + 124.0, 64.0, 56.0), Face { icon, tip, ground: Some(TEXT), ..plain }, 12.0, false) { does = "play"; }
        self.ui.label(&clock, rect(left + 120.0, y + 124.0, time, 56.0), ty(14.0, 400).even(), TEXT);
        for (n, (name, face)) in Screen::more_tools(c).into_iter().enumerate() { if self.tool_button(name, rect((w - 228.0) / 2.0 + n as f32 * 46.0, y + 188.0, 44.0, 44.0), face, 8.0, false) { does = name; } }
        does
    }
    fn fades(&mut self, c: &mut Cutter, at: Rect) {
        self.ui.fill(at, 0.0, white(0.05));
        if c.busy() || c.parts.is_empty() { return; }
        let half = (at.w - 56.0) / 2.0;
        let t = ty(15.0, 400);
        for (n, name) in ["Fade in", "Fade out"].into_iter().enumerate() {
            let x = 16.0 + n as f32 * (half + 24.0);
            let part = c.part();
            let most = (((part.b - part.a) * 5.0).floor() / 10.0).clamp(0.1, 10.0);
            let now = if n == 0 { part.rise } else { part.fall };
            self.ui.label(name, rect(x, at.y, 80.0, at.h), t, TEXT);
            if let Some(new) = self.ui.slider_in(id(("cutter fade", n)), rect(x + 80.0, at.y + 14.0, half - 142.0, 32.0), (now / most).min(1.0) as f32, TEXT) {
                if c.fading.is_none() { c.playing = None; c.fading = Some(c.parts.clone()); }
                let new = (f64::from(new) * most * 10.0).round() / 10.0;
                let part = &mut c.parts[c.chosen];
                *if n == 0 { &mut part.rise } else { &mut part.fall } = new;
            }
            self.ui.ending(&format!("{now:.1} s"), rect(x + half - 60.0, at.y, 60.0, at.h), t.even(), TEXT);
        }
        if !self.ui.holding() && let Some(old) = c.fading.take() { let next = std::mem::replace(&mut c.parts, old); c.change(next, None); }
    }
}
