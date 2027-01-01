//! Songs kept on this PC for playing without a connection, each with its cover and its lyrics, and the page for them.

use super::{app::{App, count}, look::RED, lyrics, os, parts::white, screens::{Did, End, Row, Screen, Tab}, sheets::Ask, ui::{Rect, id, rect}};
use crate::{cache::agent, net::{HOME, address, encode, hexed}, paint::ty, rules::song::{Song, Songs}, site::sha256, store::{now_ms, write_whole}};
use serde_json::{Value, json};
use std::{collections::HashSet, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}}, time::Duration};

const ORDER: &str = "trackerDownloadsOrder";

#[derive(Clone)]
pub struct Item { pub song: Arc<Song>, pub bytes: u64, at: u64, more: u64, cover: bool, words: bool }
#[derive(Default)]
pub struct Downloads {
    pub items: Vec<Item>,
    pub waiting: Songs,
    /// how much of the song that is coming in is there, in thousandths
    part: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    coming: bool,
    reading: bool,
    tried: HashSet<String>,
    dir: PathBuf,
    /// free space on the drive
    room: u64,
}
pub fn name(song: &Song) -> String { file_name(&song.key) }
pub fn file_name(key: &str) -> String { hexed(&sha256(key.as_bytes()))[..32].into() }
pub fn size(bytes: u64) -> String {
    let n = bytes as f64;
    if n < 1e6 { format!("{} kB", (n / 1e3).round().max(1.0)) } else if n < 1e9 { format!("{:.1} MB", n / 1e6) } else { format!("{:.2} GB", n / 1e9) }
}
/// What a file is, by how it begins. False for an error page and the like.
fn is_sound(b: &[u8]) -> bool {
    [&b"OggS"[..], b"RIFF", b"fLaC", b"FORM", b"ID3"].iter().any(|s| b.starts_with(s)) || b.get(4..8) == Some(b"ftyp") || b.starts_with(&[0x1A, 0x45]) || b.len() > 1 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0
}
enum Wrong { Stopped, Offline, Because(String) }

/// The song and its cover, written next to where they will stand and moved there once they are whole.
fn fetch(link: &str, cover: &str, to: &Path, part: &AtomicU32, stop: &AtomicBool) -> Result<(u64, u64, bool), Wrong> {
    let because = |text: &str| Wrong::Because(text.into());
    let dropped = || if os::online() { because("the connection dropped. Try again") } else { Wrong::Offline };
    let no_room = |err: std::io::Error| if err.kind() == std::io::ErrorKind::StorageFull { because("there is not enough room left") } else { because("it couldn't be saved") };
    let agent: ureq::Agent = agent(HOME.starts_with("https")).timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(60))).build().into();
    let mut reply = agent.get(address(link)).header("Accept-Encoding", "identity").call().map_err(|_| dropped())?;
    if reply.status().as_u16() != 200 { return Err(Wrong::Because(format!("the server answered {}, so it wasn't downloaded", reply.status().as_u16()))); }
    let whole = reply.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let half = to.with_extension("half");
    let mut file = fs::File::create(&half).map_err(no_room)?;
    let mut from = reply.body_mut().with_config().limit(u64::MAX).reader();
    let (mut piece, mut got, mut first) = (vec![0; 64 << 10], 0u64, vec![]);
    let done = loop {
        if stop.load(Relaxed) { break Err(Wrong::Stopped); }
        let n = match from.read(&mut piece) { Ok(0) => break Ok(()), Ok(n) => n, Err(_) => break Err(dropped()) };
        if first.len() < 12 { first.extend_from_slice(&piece[..n.min(12)]); }
        if let Err(err) = file.write_all(&piece[..n]) { break Err(no_room(err)); }
        got += n as u64;
        if whole > 0 { part.store((got * 1000 / whole) as u32, Relaxed); }
    };
    let done = done.and_then(|()| if got == 0 || whole > 0 && got != whole { Err(because("the file didn't arrive whole. Try again")) } else if !is_sound(&first) { Err(because("that link holds no song file")) } else { Ok(()) });
    drop(file);
    let mut more = 0;
    let done = done.and_then(|()| {
        if !cover.is_empty() && let Ok(mut reply) = agent.get(address(cover)).call() && reply.status().as_u16() == 200 && let Ok(bytes) = reply.body_mut().with_config().limit(25 << 20).read_to_vec() && write_whole(&to.with_extension("cover"), &bytes).is_ok() { more = bytes.len() as u64; }
        if stop.load(Relaxed) { return Err(Wrong::Stopped); }
        fs::rename(&half, to).map_err(no_room)
    });
    if done.is_err() { let _ = fs::remove_file(&half); let _ = fs::remove_file(to.with_extension("cover")); }
    done.map(|()| (got, more, more > 0))
}

impl App {
    pub fn open_downloads(&mut self) {
        let dir = self.dir.join("downloads");
        let _ = fs::create_dir_all(&dir);
        let saved: Value = fs::read_to_string(dir.join("list.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let all = &mut self.downloads;
        all.items = saved["items"].as_array().into_iter().flatten().map(|raw| {
            let n = |key: &str| raw[key].as_u64().unwrap_or(0);
            Item { song: Song::new(raw["song"].clone()), bytes: n("bytes"), at: n("at"), more: n("more"), cover: raw["cover"] == true, words: raw["words"] == true }
        }).filter(|i| dir.join(name(&i.song)).exists()).collect();
        all.waiting = Song::list(&saved["waiting"].to_string());
        all.dir = dir;
        self.show_files();
        self.run_downloads();
    }
    fn save_downloads(&mut self) {
        let all = &self.downloads;
        let items: Vec<Value> = all.items.iter().map(|i| json!({ "song": i.song.raw, "bytes": i.bytes, "at": i.at, "more": i.more, "cover": i.cover, "words": i.words })).collect();
        let waiting: Vec<&Value> = all.waiting.iter().map(|s| &s.raw).collect();
        let _ = write_whole(&all.dir.join("list.json"), json!({ "items": items, "waiting": waiting }).to_string().as_bytes());
        self.show_files();
    }
    /// Tells the player which songs it can take from this PC.
    pub fn show_files(&mut self) {
        let files = self.downloads.items.iter().filter_map(|i| Some((App::file(&i.song)?, self.downloads.dir.join(name(&i.song))))).collect();
        self.sound.keep_files(files);
        self.downloads.room = os::room(&self.downloads.dir);
    }
    pub fn can_download(&self, song: &Song) -> bool { song.unavailable.is_empty() && song.link.starts_with('/') }
    pub fn is_downloaded(&self, song: &Song) -> bool { self.downloads.items.iter().any(|i| *i.song == *song) }
    pub fn is_waiting(&self, song: &Song) -> bool { self.downloads.waiting.iter().any(|s| **s == *song) }

    pub fn download(&mut self, songs: &[Arc<Song>]) {
        let mut seen = HashSet::new();
        // the artist's name and the cover's address go along: later its tracker may not be open
        let fresh: Songs = songs.iter().filter(|s| self.can_download(s) && !self.is_downloaded(s) && !self.is_waiting(s) && seen.insert(s.key.clone())).map(|s| { let mut raw = s.raw.clone(); raw["artistName"] = self.artist_of(s).into(); raw["keptCover"] = self.cover_of(&s.era, Some(s)).into(); Song::new(raw) }).collect();
        if fresh.is_empty() { return self.say(if songs.len() == 1 { "There is no file to download for this song" } else { "Every song here that has a file is downloaded" }); }
        self.say(if let [one] = &fresh[..] { format!("Downloading {}", self.heading(one)) } else { format!("Downloading {}", count(fresh.len(), "song")) });
        self.downloads.waiting.extend(fresh);
        self.save_downloads();
        self.run_downloads();
    }
    pub fn run_downloads(&mut self) {
        if self.downloads.coming || !self.online { return; }
        let Some(song) = self.downloads.waiting.first().cloned() else { return self.read_words() };
        let cover = Some(crate::rules::text::field(&song.raw, "keptCover")).filter(|c| !c.is_empty()).unwrap_or_else(|| self.cover_of(&song.era, Some(&song)));
        let all = &mut self.downloads;
        all.coming = true;
        all.part.store(0, Relaxed);
        all.stop = Arc::default();
        let (part, stop, to, link) = (all.part.clone(), all.stop.clone(), all.dir.join(name(&song)), song.link.clone());
        self.away(move || fetch(&link, &cover, &to, &part, &stop), move |app, got| {
            app.downloads.coming = false;
            match got {
                Err(Wrong::Offline) => return,
                Err(Wrong::Stopped) => {}
                Err(Wrong::Because(why)) => { let text = format!("{}: {why}", app.heading(&song)); app.say(text); }
                Ok((bytes, more, cover)) => app.downloads.items.insert(0, Item { song: song.clone(), bytes, at: now_ms(), more, cover, words: false }),
            }
            app.downloads.waiting.retain(|s| *s != song);
            app.save_downloads();
            app.run_downloads();
        });
    }
    /// The lyrics come after the song, since the site may have to listen to it first.
    fn read_words(&mut self) {
        if self.downloads.reading || !self.online { return; }
        let Some(item) = self.downloads.items.iter().find(|i| !i.words && !self.downloads.tried.contains(&i.song.key)).cloned() else { return };
        self.downloads.reading = true;
        self.downloads.tried.insert(item.song.key.clone());
        let (web, artist, to) = (self.web.clone(), self.artist_of(&item.song), self.downloads.dir.join(name(&item.song)).with_extension("words"));
        let song = item.song;
        let asked = song.clone();
        self.away(move || lyrics::for_keeping(&web, &asked, &artist).filter(|words| write_whole(&to, words.to_string().as_bytes()).is_ok()).map(|w| w.to_string().len() as u64), move |app, long| {
            app.downloads.reading = false;
            if let Some(long) = long {
                match app.downloads.items.iter_mut().find(|i| i.song == song) {
                    Some(item) => { (item.words, item.more) = (true, item.more + long); app.save_downloads(); }
                    // removed in the meantime
                    None => { let _ = fs::remove_file(app.downloads.dir.join(name(&song)).with_extension("words")); }
                }
            }
            app.read_words();
        });
    }
    /// The lyrics that came with the download.
    pub fn kept_words(&self, song: &Song) -> Option<Value> {
        let item = self.downloads.items.iter().find(|i| *i.song == *song && i.words)?;
        serde_json::from_str(&fs::read_to_string(self.downloads.dir.join(name(&item.song)).with_extension("words")).ok()?).ok()
    }
    /// The address of the cover that came with the download.
    pub fn kept_cover(&self, song: &Song) -> Option<String> {
        let item = self.downloads.items.iter().find(|i| *i.song == *song && i.cover)?;
        Some(format!("file:{}", self.downloads.dir.join(name(&item.song)).with_extension("cover").display()))
    }
    pub fn remove_download(&mut self, song: &Song) {
        if self.downloads.waiting.first().is_some_and(|s| **s == *song) { self.downloads.stop.store(true, Relaxed); }
        self.downloads.waiting.retain(|s| **s != *song);
        if self.is_downloaded(song) {
            self.downloads.items.retain(|i| *i.song != *song);
            self.downloads.tried.remove(&song.key);
            self.forget_files(song);
        }
        self.save_downloads();
    }
    fn forget_files(&self, song: &Song) { let file = self.downloads.dir.join(name(song)); for path in [file.with_extension("cover"), file.with_extension("words"), file] { let _ = fs::remove_file(path); } }
    fn remove_downloads(&mut self) {
        self.downloads.stop.store(true, Relaxed);
        self.downloads.waiting.clear();
        for item in std::mem::take(&mut self.downloads.items) { self.forget_files(&item.song); }
        self.downloads.tried.clear();
        self.save_downloads();
        self.say("Downloads removed");
    }
    fn downloads_sorted(&self) -> Vec<Item> {
        let mut all = self.downloads.items.clone();
        match self.store.get(ORDER) { Some("big") => all.sort_by_key(|i| std::cmp::Reverse(i.bytes)), Some("name") => all.sort_by_key(|i| self.heading(&i.song).to_lowercase()), _ => {} }
        all
    }
    fn play_downloads(&mut self, from: Option<&Arc<Song>>, shuffle: Option<bool>) {
        let songs: Songs = self.downloads_sorted().into_iter().map(|i| i.song).collect();
        let song = self.queue.play_playlist("downloads", "Downloads", &songs, from, shuffle);
        self.start(song, false);
    }
    /// Without a connection only what is on this PC plays; what else was queued waits for it. True when that started something.
    pub fn next_offline(&mut self) -> bool {
        if self.online || self.downloads.items.is_empty() { return false; }
        let here = |app: &App, song: &Song| App::file(song).is_some_and(|key| app.sound.is_here(&key));
        if let Some(at) = self.queue.items.iter().position(|i| here(self, &i.song)) {
            if at > 0 { self.queue.move_item(at, 0); }
            let song = self.queue.next();
            return self.start(song, false);
        }
        let songs: Songs = self.downloads_sorted().into_iter().map(|i| i.song).filter(|s| self.rules.playable(s)).collect();
        if songs.is_empty() { return false; }
        let at = self.current.as_ref().and_then(|c| songs.iter().position(|s| s == c));
        let to = match at { Some(at) if self.queue.shuffle && songs.len() > 1 => (at + 1 + now_ms() as usize % (songs.len() - 1)) % songs.len(), Some(at) => (at + 1) % songs.len(), None => 0 };
        let song = songs[to].clone();
        self.play(&song);
        true
    }

    /// Saves the song that is on in the folder Downloads, with its title, artist and cover written into the file.
    pub fn save_tagged(&mut self) {
        let Some(song) = self.current.clone() else { return };
        if self.saving { return self.say("Already saving a song, one at a time"); }
        let title = Some(self.heading(&song)).filter(|t| !t.is_empty()).unwrap_or("song".into());
        let credit = crate::rules::text::re!(r"(?i)\((prod\.[^)]*)\)\s*$").captures(song.name.trim()).map_or(String::new(), |c| c[1].trim().to_string());
        let cover = self.cover_of(&song.era, Some(&song));
        let tags = [("t", "title", title.clone()), ("ar", "artist", self.artist_of(&song)), ("al", "album", song.era.clone()), ("y", "year", crate::rules::text::field(&song.raw, "eraYear")), ("c", "comment", credit), ("g", "genre", "Hip-Hop/Rap".into()), ("cov", "cover", if cover.is_empty() { cover } else { address(&cover) })];
        let link = if song.link.is_empty() { song.original_link.clone() } else { song.link.clone() };
        if link.is_empty() { return self.say("There is no file to download for this song"); }
        let Some(folder) = os::downloads_folder() else { return self.say("Windows didn't say where your Downloads folder is.") };
        self.saving = true;
        self.say(format!("Saving {title}…"));
        self.away(move || {
            let agent: ureq::Agent = agent(HOME.starts_with("https")).timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(120))).build().into();
            let reply = if link.starts_with('/') {
                let more: String = tags.iter().filter(|t| !t.2.is_empty()).map(|t| format!("&{}={}", t.0, encode(&t.2))).collect();
                agent.get(format!("{}{}download=1{more}", address(&link), if link.contains('?') { "&" } else { "?" })).call()
            } else {
                let mut body = json!({ "link": link });
                for tag in &tags { body[tag.1] = tag.2.clone().into(); }
                agent.post(address("/download")).header("Content-Type", "application/json").send(body.to_string())
            };
            let mut reply = reply.map_err(|_| "the connection dropped".to_string())?;
            let status = reply.status().as_u16();
            let header = |key: &str| reply.headers().get(key).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let (named, kind) = (header("content-disposition"), header("x-audio-kind"));
            if status != 200 {
                let why = reply.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["error"].as_str().map(String::from));
                return Err(why.unwrap_or(format!("the server answered {status}")));
            }
            let own = saved_name(&named).unwrap_or_else(|| format!("{}{}", tags[0].2, match kind.as_str() { "ogg" => ".ogg", "mp3" => ".mp3", _ => "" }));
            let file = free_name(&folder, &own);
            let bytes = reply.body_mut().with_config().limit(1 << 30).read_to_vec().map_err(|_| "the connection dropped".to_string())?;
            write_whole(&file, &bytes).map_err(|_| "it couldn't be written to your Downloads folder".to_string())?;
            Ok(file)
        }, move |app, saved: Result<PathBuf, String>| {
            app.saving = false;
            match saved { Ok(file) => app.say_or(format!("Saved {title}"), "Show", move |_| os::show_in_folder(&file)), Err(why) => app.say(format!("Couldn't save that song: {why}")) }
        });
    }
}
/// The file's name out of the header Content-Disposition.
fn saved_name(header: &str) -> Option<String> {
    use crate::rules::text::re;
    let coded = re!(r"(?i)filename\*=UTF-8''([^;]+)").captures(header).and_then(|c| decoded(&c[1]));
    coded.or_else(|| re!(r#"(?i)filename="?([^";]+)"#).captures(header).map(|c| c[1].to_string())).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}
fn decoded(text: &str) -> Option<String> {
    let (mut out, mut from) = (vec![], text.bytes());
    while let Some(b) = from.next() { out.push(if b == b'%' { u8::from_str_radix(std::str::from_utf8(&[from.next()?, from.next()?]).ok()?, 16).ok()? } else { b }); }
    String::from_utf8(out).ok()
}
/// A name Windows takes that no file in the folder has yet.
fn free_name(folder: &Path, wanted: &str) -> PathBuf {
    let clean: String = wanted.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_matches('.').to_string();
    let (stem, ending) = clean.rsplit_once('.').filter(|(s, e)| !s.is_empty() && e.len() <= 5).map_or((clean.clone(), String::new()), |(s, e)| (s.to_string(), format!(".{e}")));
    let stem: String = stem.chars().take(150).collect();
    let stem = if stem.is_empty() { "song".into() } else { stem };
    (0..).map(|n| folder.join(if n == 0 { format!("{stem}{ending}") } else { format!("{stem} ({n}){ending}") })).find(|p| !p.exists()).unwrap()
}

impl Screen {
    pub fn downloads(&mut self, page: Rect) {
        let look = self.ui.look;
        let side = Screen::side(page);
        let (x, width) = (page.x + side, page.w - side * 2.0);
        let key = id(("page", Tab::Downloads));
        let moved = self.ui.roll(key, page);
        let items = self.app.downloads_sorted();
        let waiting = self.app.downloads.waiting.clone();
        let total: u64 = items.iter().map(|i| i.bytes + i.more).sum();
        let sub = if items.is_empty() { "Plays without a connection".into() } else { format!("{} · {}", count(items.len(), "song"), size(total)) };
        let mut y = page.y - moved;
        y += self.top(x, y, width, "Downloads", &sub, None).0;
        if !items.is_empty() {
            if let Some(shuffle) = self.play_pills(x, y, "downloads") { self.app.play_downloads(None, Some(shuffle)); }
            y += 56.0;
        }
        let mut rows = vec![("Downloaded songs", if items.is_empty() { "0 MB".into() } else { size(total) })];
        if !self.app.edits.is_empty() { rows.push(("Edited songs", format!("{} · {}", self.app.edits.len(), size(self.app.edits.iter().map(|e| e.bytes).sum())))); }
        if self.app.downloads.room > 0 { rows.push(("Room left for more", size(self.app.downloads.room))); }
        if items.len() > 1 { rows.push(("Order", String::new())); }
        if !items.is_empty() { rows.push(("Remove all downloads", String::new())); }
        let w = width.min(620.0);
        y = self.group("Storage", x, y, w, rows.len() as f32 * 52.0);
        for (n, (name, fact)) in rows.iter().enumerate() {
            let at = rect(x, y, w, 51.0);
            if n > 0 { self.ui.line(x + 14.0, y - 1.0, w - 28.0, white(0.06)); }
            let last = *name == "Remove all downloads";
            let touch = if last { self.ui.button(id("clear downloads"), at) } else { Default::default() };
            self.ui.label(name, at.inset(14.0, 0.0), ty(15.0, 500), if last { RED } else { look.text() });
            self.ui.ending(fact, at.inset(14.0, 0.0), ty(15.0, 500).even(), look.muted());
            if touch.clicked { self.nav.ask = Some(Ask { value: None, danger: true, text: format!("{} and their lyrics will be removed from this PC. Your playlists stay.", count(items.len(), "song")), ..Ask::name("Remove All Downloads?", "", "Remove", |screen, _| screen.app.remove_downloads()) }); }
            if *name == "Order" {
                let on = ["new", "big", "name"].iter().position(|k| Some(*k) == self.app.store.get(ORDER)).unwrap_or(0);
                if let Some(n) = self.ui.plain_select(id("downloads order"), x + w - 14.0, at, &["Newest first".into(), "Largest first".into(), "By title".into()], on) { self.app.store.put(ORDER, ["new", "big", "name"][n]); }
            }
            y += 52.0;
        }
        y += 20.0;
        if items.is_empty() && waiting.is_empty() { y += self.ui.empty("Nothing downloaded yet. Open the three dots next to a song, then Download for offline.", rect(x, y, width, 0.0)); }
        for (n, song) in waiting.iter().enumerate() {
            let at = rect(x - 10.0, y, width + 20.0, 60.0);
            y += 60.0;
            if !self.ui.sees(at) { continue; }
            let text = if n > 0 || !self.app.downloads.coming { "Waiting".into() } else { format!("{}%", self.app.downloads.part.load(Relaxed) / 10) };
            self.ui.ending(&text, rect(at.x, at.y, at.w - 56.0, 60.0), ty(14.0, 400).even(), look.muted());
            if self.song_row(at, id(("waiting", n)), Row { song, number: None, cover: true, era: true, end: End::Stop, playlist: None, drag: false }) == Did::Remove { self.app.remove_download(song); }
        }
        for (n, item) in items.iter().enumerate() {
            let at = rect(x - 10.0, y, width + 20.0, 60.0);
            y += 60.0;
            if !self.ui.sees(at) { continue; }
            self.ui.ending(&size(item.bytes), rect(at.x, at.y, at.w - 56.0, 60.0), ty(14.0, 400).even(), look.muted());
            if self.song_row(at, id(("downloaded", n)), Row { song: &item.song, number: None, cover: true, era: true, end: End::Sized, playlist: None, drag: false }) == Did::Play { self.app.play_downloads(Some(&item.song), None); }
        }
        self.ui.unroll(key, y + moved - page.y + 48.0);
        // the part that is there moves on
        if self.app.downloads.coming { self.ui.again = true; }
    }
    /// Play and shuffle over a list. Gives whether to shuffle.
    pub fn play_pills(&mut self, x: f32, y: f32, key: &str) -> Option<bool> {
        let (first, wide) = self.ui.pill(id((key, "play")), x, y, "Play", "play", true, true);
        let (second, _) = self.ui.pill(id((key, "shuffle")), x + wide + 10.0, y, "Shuffle", "shuffle", false, true);
        if first.clicked { Some(false) } else { second.clicked.then_some(true) }
    }
    pub fn download_action(&self, song: &Song) -> Option<(&'static str, &'static str)> {
        if self.app.is_downloaded(song) { Some(("Remove download", "gone")) } else if self.app.is_waiting(song) { Some(("Stop downloading", "gone")) } else { self.app.can_download(song).then_some(("Download for offline", "offline")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_sizes() {
        assert_eq!((size(300), size(2_600_000), size(10_740_000_000)), ("1 kB".into(), "2.6 MB".into(), "10.74 GB".into()));
        assert_eq!(saved_name("attachment; filename=\"a.ogg\"; filename*=UTF-8''Caf%C3%A9%20%28x%29.ogg").as_deref(), Some("Café (x).ogg"));
        assert_eq!(saved_name("attachment; filename=\"a.ogg\"").as_deref(), Some("a.ogg"));
        let dir = std::env::temp_dir().join("tp-names");
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_name(&dir, "a/b: c?.ogg").file_name().unwrap(), "a_b_ c_.ogg");
        assert!(is_sound(b"OggS....") && is_sound(b"....ftypM4A ") && !is_sound(b"<!DOCTYPE html>"));
    }
}
