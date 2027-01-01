//! Keeps the site's page, trackers, lyrics and songs on disk and answers the
//! page's requests from there. Anything not recognised here goes to the site
//! exactly as it would in a browser.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::site::Site;

#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;

/// Set TRACKER_PLAYER_SITE while building to test against a copy of the site.
pub const ORIGIN: &str = match option_env!("TRACKER_PLAYER_SITE") {
    Some(site) => site,
    None => "https://trackerplayer.duckdns.org",
};

const CHUNK: u64 = 1024 * 1024;
const FIRST_BYTES: u64 = 64 * 1024;
/// a seek further ahead than this goes straight to the site instead of waiting
const SEEK_AHEAD: u64 = 512 * 1024;
const RECHECK: Duration = Duration::from_secs(5 * 60);
const MAX_AUDIO: u64 = 1 << 30;
const MAX_DATA: u64 = 200 << 20;
const MINUTE: u64 = 60;
const DAY: u64 = 24 * 60 * MINUTE;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// the page and its scripts, always used as one set (see site.rs)
    Shell,
    /// JSON and covers: shown from disk, checked again once older than this many seconds
    Data(u64),
    Audio,
}

pub struct Reply {
    pub status: u16,
    pub headers: String,
    pub body: Vec<u8>,
}

/// The path and query a request is stored under, or None when it is not ours to keep.
pub fn classify(url: &str) -> Option<(Kind, String)> {
    let rest = url.strip_prefix(ORIGIN).filter(|rest| rest.starts_with('/'))?;
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let params: Vec<&str> = query.split('&').filter(|p| !p.is_empty() && !p.starts_with("cache=")).collect();
    let has = |name: &str| params.iter().any(|p| p.split('=').next() == Some(name));

    let first = path.split('/').nth(1).unwrap_or("");
    let top_level = path.matches('/').count() == 1;
    let kind = match first {
        "" | "index.html" if top_level => return Some((Kind::Shell, "/".into())),
        "stream" | "imgur" | "pixeldrain" | "drive" | "exoshare" | "convert" => Kind::Audio,
        "songs" | "covers" => Kind::Data(5 * MINUTE),
        "artists" => Kind::Data(0),
        "artist-pics" | "lyrics" if top_level => Kind::Data(DAY),
        "sheet-image" => Kind::Data(7 * DAY),
        "song-length" => Kind::Data(u64::MAX),
        "lyric-times" => Kind::Data(0),
        f if top_level && f.starts_with("cover-links") && f.ends_with(".json") => Kind::Data(0),
        f if top_level && (f.ends_with(".js") || f.ends_with(".css")) => Kind::Shell,
        _ => return None,
    };
    // downloads must be the untouched original, and fresh=1 asks to skip every cache
    if has("download") || has("fresh") {
        return None;
    }
    let query = params.join("&");
    let key = if query.is_empty() || kind == Kind::Shell { path.to_string() } else { format!("{path}?{query}") };
    Some((kind, key))
}

/// Answers the site gives while it is still busy or has nothing must not be kept.
fn worth_keeping(key: &str, body: &[u8]) -> bool {
    let has = |needle: &str| body.windows(needle.len()).any(|w| w == needle.as_bytes());
    if key.starts_with("/songs") {
        body.starts_with(b"[{")
    } else if key.starts_with("/covers") {
        !has("\"pending\":true") && !has("\"covers\":{}")
    } else if key.starts_with("/lyrics") {
        has("\"found\":true")
    } else if key.starts_with("/song-length") {
        !has("\"seconds\":0}")
    } else if key == "/artists" {
        has("\"artists\":[{")
    } else {
        !body.is_empty()
    }
}

/// `bytes=start-end`, `bytes=start-` or `bytes=-last`. None when there is nothing usable.
fn parse_range(range: &str, total: u64) -> Option<(u64, u64)> {
    let (start, end) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let last = total.checked_sub(1)?;
    let (start, end) = match (start.parse::<u64>(), end.parse::<u64>()) {
        (Ok(s), Ok(e)) => (s, e.min(last)),
        (Ok(s), Err(_)) if end.is_empty() => (s, last),
        (Err(_), Ok(n)) if start.is_empty() => (total.saturating_sub(n), last),
        _ => return None,
    };
    (start <= end).then_some((start, end))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

struct Entry {
    ctype: String,
    etag: String,
    at: u64,
    /// where the content starts in the file
    base: u64,
    file: File,
}

impl Entry {
    fn header(key: &str, ctype: &str, etag: &str) -> String {
        format!("tp1\t{key}\t{ctype}\t{etag}\t{}\n", now())
    }

    fn open(path: &Path, key: &str) -> Option<Entry> {
        let file = OpenOptions::new().read(true).write(true).open(path).ok()?;
        let mut head = vec![0; 16 * 1024];
        let n = read_some(&file, &mut head, 0).ok()?;
        let line = std::str::from_utf8(&head[..head[..n].iter().position(|b| *b == b'\n')?]).ok()?;
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 5 || parts[0] != "tp1" || parts[1] != key {
            return None;
        }
        // the oldest files are the first to go when space runs out, so mark this one as used
        let _ = file.set_modified(SystemTime::now());
        Some(Entry {
            ctype: parts[2].into(),
            etag: parts[3].into(),
            at: parts[4].parse().ok()?,
            base: line.len() as u64 + 1,
            file,
        })
    }

    fn body(&mut self) -> Option<Vec<u8>> {
        let len = self.file.metadata().ok()?.len().checked_sub(self.base)?;
        read_at(&self.file, self.base, len)
    }
}

fn read_some(file: &File, into: &mut [u8], at: u64) -> std::io::Result<usize> {
    #[cfg(windows)]
    return file.seek_read(into, at);
    #[cfg(unix)]
    file.read_at(into, at)
}

fn read_at(file: &File, at: u64, len: u64) -> Option<Vec<u8>> {
    let mut out = vec![0; len as usize];
    let mut done = 0;
    while done < out.len() {
        match read_some(file, &mut out[done..], at + done as u64) {
            Ok(n) if n > 0 => done += n,
            _ => return None,
        }
    }
    Some(out)
}

#[derive(Default)]
struct Progress {
    /// HTTP status once the site has answered, 0 before that
    status: u16,
    ctype: String,
    base: u64,
    got: u64,
    total: Option<u64>,
    done: bool,
    failed: bool,
    file: Option<Arc<File>>,
}

/// One song on its way in. The player reads it while it is still arriving.
#[derive(Default)]
struct Download {
    state: Mutex<Progress>,
    moved: Condvar,
    cancel: AtomicBool,
}

impl Download {
    fn update(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut self.state.lock().unwrap());
        self.moved.notify_all();
    }

    fn fill(&self, file: &mut File, mut from: impl Read) -> Option<u64> {
        let mut buf = vec![0; 64 * 1024];
        let mut got = 0u64;
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            let n = from.read(&mut buf).ok()?;
            if n == 0 {
                return Some(got);
            }
            file.write_all(&buf[..n]).ok()?;
            got += n as u64;
            self.update(|s| s.got = got);
        }
    }
}

pub struct Cache {
    dir: PathBuf,
    agent: ureq::Agent,
    downloads: Mutex<HashMap<String, Arc<Download>>>,
    checked: Mutex<HashMap<String, Instant>>,
    /// the set the open page came from, so it never gets a script from another one
    site: Mutex<Option<Site>>,
    /// called with the key of an answer that turned out to be newer on the site
    changed: Box<dyn Fn(String) + Send + Sync>,
}

impl Cache {
    pub fn new(dir: PathBuf, changed: impl Fn(String) + Send + Sync + 'static) -> Cache {
        for sub in ["data", "audio"] {
            let _ = fs::create_dir_all(dir.join(sub));
        }
        // version 1.0.0 kept the page as loose files
        let _ = fs::remove_dir_all(dir.join("site"));
        // songs that were cut off when the app last closed
        for file in files_in(&dir.join("audio")) {
            if file.0.extension().is_some_and(|e| e == "part") {
                let _ = fs::remove_file(file.0);
            }
        }
        let agent = agent(ORIGIN.starts_with("https://"))
            // a song the server has to convert first can take a while to answer
            .timeout_recv_response(Some(Duration::from_secs(90)))
            .build()
            .into();
        Cache {
            dir,
            agent,
            downloads: Mutex::default(),
            checked: Mutex::default(),
            site: Mutex::default(),
            changed: Box::new(changed),
        }
    }

    fn path(&self, kind: Kind, key: &str) -> PathBuf {
        let mut hash = DefaultHasher::new();
        key.hash(&mut hash);
        let sub = if kind == Kind::Audio { "audio" } else { "data" };
        self.dir.join(sub).join(format!("{:016x}", hash.finish()))
    }

    fn save(&self, kind: Kind, key: &str, ctype: &str, etag: &str, body: &[u8]) -> std::io::Result<()> {
        let path = self.path(kind, key);
        let part = path.with_extension("new");
        let mut file = File::create(&part)?;
        file.write_all(Entry::header(key, ctype, etag).as_bytes())?;
        file.write_all(body)?;
        drop(file);
        fs::rename(part, path)
    }

    /// None means "let the page ask the site itself".
    pub fn answer(self: &Arc<Self>, kind: Kind, key: &str, range: Option<&str>) -> Option<Reply> {
        match kind {
            Kind::Audio => self.answer_audio(key, range),
            Kind::Shell => self.answer_page(key),
            Kind::Data(max_age) => self.answer_file(kind, key, max_age),
        }
    }

    // ---- the page ----

    fn answer_page(&self, key: &str) -> Option<Reply> {
        let mut site = self.site.lock().unwrap();
        if key == "/" {
            *site = Site::newest(&self.site_file());
        }
        let file = site.as_ref()?.file(key)?;
        Some(plain(200, &file.ctype, file.body.clone()))
    }

    /// The saved page as one piece of text.
    #[cfg(target_os = "macos")]
    pub fn whole_page(&self) -> Option<String> {
        Site::newest(&self.site_file())?.in_one()
    }

    /// Part of a song straight from the site, for when `answer` has none: the Mac's player can't ask the site itself.
    #[cfg(target_os = "macos")]
    pub fn piece(&self, key: &str, range: &str) -> Option<Reply> {
        let (start, end) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
        let start: u64 = start.parse().ok()?;
        let last = start + CHUNK - 1;
        let end = end.parse().map_or(last, |end: u64| end.min(last));
        let mut got = self.agent.get(format!("{ORIGIN}{key}"))
            .header("Range", format!("bytes={start}-{end}")).header("Accept-Encoding", "identity").call().ok()?;
        let header = |name: &str| Some(got.headers().get(name)?.to_str().ok()?.to_string());
        let (ctype, place) = (header("content-type")?, header("content-range")?);
        let body = got.body_mut().with_config().limit(CHUNK).read_to_vec().ok()?;
        let headers = format!(
            "Content-Type: {ctype}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Range: {place}", body.len()
        );
        (got.status() == 206).then_some(Reply { status: 206, headers, body })
    }

    fn site_file(&self) -> PathBuf {
        self.dir.join("site.bin")
    }

    /// Saves the site's current page for the next time the page opens. True when it is a newer one.
    pub fn update_site(&self) -> bool {
        let have = Site::newest(&self.site_file());
        Site::download(have.as_ref(), |key, etag| self.fetch(key, etag)).is_some_and(|new| new.save(&self.site_file()).is_ok())
    }

    // ---- trackers, covers, lyrics ----

    fn answer_file(self: &Arc<Self>, kind: Kind, key: &str, max_age: u64) -> Option<Reply> {
        if let Some(mut entry) = Entry::open(&self.path(kind, key), key)
            && let Some(body) = entry.body()
        {
            let ctype = std::mem::take(&mut entry.ctype);
            if now().saturating_sub(entry.at) >= max_age && self.due(key) {
                let (cache, key) = (self.clone(), key.to_string());
                std::thread::spawn(move || cache.update_data(kind, &key, &entry.etag));
            }
            return Some(plain(200, &ctype, body));
        }

        let got = self.fetch(key, "")?;
        self.due(key);
        if got.status == 200 && worth_keeping(key, &got.body) {
            let _ = self.save(kind, key, &got.ctype, &got.etag, &got.body);
        }
        Some(plain(got.status, &got.ctype, got.body))
    }

    /// True once per few minutes for each address, so nothing is asked for in a loop.
    fn due(&self, key: &str) -> bool {
        let mut checked = self.checked.lock().unwrap();
        if checked.get(key).is_some_and(|at| at.elapsed() < RECHECK) {
            return false;
        }
        checked.insert(key.into(), Instant::now());
        true
    }

    pub fn fetch(&self, key: &str, etag: &str) -> Option<Fetched> {
        let mut request = self.agent.get(format!("{ORIGIN}{key}"));
        if !etag.is_empty() {
            request = request.header("If-None-Match", etag);
        }
        let mut response = request.call().ok()?;
        let header = |name: &str| {
            let value = response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
            value.replace(['\t', '\n', '\r'], " ")
        };
        let (ctype, etag, date) = (header("content-type"), header("etag"), header("date"));
        let body = response.body_mut().with_config().limit(64 << 20).read_to_vec().ok()?;
        Some(Fetched { status: response.status().as_u16(), ctype, etag, date, body })
    }

    fn update_data(&self, kind: Kind, key: &str, etag: &str) {
        let Some(got) = self.fetch(key, etag) else { return };
        // a cover list or word timing that was taken down should not live on here
        if got.status == 404 {
            let _ = fs::remove_file(self.path(kind, key));
        }
        if got.status != 200 || !worth_keeping(key, &got.body) {
            return;
        }
        let before = Entry::open(&self.path(kind, key), key).and_then(|mut e| e.body());
        let saved = self.save(kind, key, &got.ctype, &got.etag, &got.body).is_ok();
        if saved && before.as_deref() != Some(&got.body[..]) {
            (self.changed)(key.into());
        }
    }

    // ---- songs ----

    fn answer_audio(self: &Arc<Self>, key: &str, range: Option<&str>) -> Option<Reply> {
        let running = self.downloads.lock().unwrap().get(key).cloned();
        if running.is_none()
            && let Some(entry) = Entry::open(&self.path(Kind::Audio, key), key)
        {
            let total = entry.file.metadata().ok()?.len() - entry.base;
            return audio_reply(&entry.file, entry.base, &entry.ctype, total, total, range);
        }
        let download = running.unwrap_or_else(|| self.download(key, true));

        let mut state = download.state.lock().unwrap();
        loop {
            if state.failed {
                // 0 means the site could not be reached: the browser gets to try it itself
                return (state.status >= 400).then(|| plain(state.status, "text/plain", Vec::new()));
            }
            if let (Some(total), Some(file)) = (state.total, &state.file) {
                let start = match range {
                    Some(r) => parse_range(r, total).map_or(0, |(s, _)| s),
                    None => total.saturating_sub(1),
                };
                if state.done || state.got >= (start + FIRST_BYTES).min(total) {
                    let (file, base, ctype, got) = (file.clone(), state.base, state.ctype.clone(), state.got);
                    drop(state);
                    return audio_reply(&file, base, &ctype, got, total, range);
                }
                if range.is_some() && start > state.got + SEEK_AHEAD {
                    return None;
                }
            }
            state = download.moved.wait(state).unwrap();
        }
    }

    /// Gets a song ready before it is needed.
    pub fn prefetch(self: &Arc<Self>, key: &str) {
        if !self.path(Kind::Audio, key).exists() {
            self.download(key, false);
        }
    }

    /// True when the song is fully on disk.
    pub fn has_audio(&self, key: &str) -> bool {
        self.path(Kind::Audio, key).exists()
    }

    fn download(self: &Arc<Self>, key: &str, playing: bool) -> Arc<Download> {
        let mut downloads = self.downloads.lock().unwrap();
        if playing {
            // skipping on: the rest of the skipped song is not worth the server's time
            for (other, download) in downloads.iter() {
                if other != key {
                    download.cancel.store(true, Ordering::Relaxed);
                }
            }
        }
        if let Some(running) = downloads.get(key) {
            return running.clone();
        }
        let download = Arc::new(Download::default());
        downloads.insert(key.into(), download.clone());

        let (cache, key, d) = (self.clone(), key.to_string(), download.clone());
        std::thread::spawn(move || {
            let part = cache.path(Kind::Audio, &key).with_extension("part");
            let ok = cache.receive(&key, &part, &d).unwrap_or(false);
            // moved into place before it leaves the list, so it is always findable
            let kept = ok && fs::rename(&part, cache.path(Kind::Audio, &key)).is_ok();
            {
                let mut downloads = cache.downloads.lock().unwrap();
                if downloads.get(&key).is_some_and(|now| Arc::ptr_eq(now, &d)) {
                    downloads.remove(&key);
                }
            }
            d.update(|s| if ok { s.done = true } else { s.failed = true });
            if kept { cache.trim() } else { let _ = fs::remove_file(part); }
        });
        download
    }

    fn receive(&self, key: &str, part: &Path, d: &Download) -> Option<bool> {
        let mut response = self.agent.get(format!("{ORIGIN}{key}"))
            .header("Accept-Encoding", "identity").call().ok()?;
        let status = response.status().as_u16();
        let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let (ctype, length) = (header("content-type"), header("content-length").parse::<u64>().ok());
        if status != 200 {
            d.update(|s| s.status = status);
            return None;
        }

        let mut file = File::create(part).ok()?;
        let head = Entry::header(key, &ctype, "");
        file.write_all(head.as_bytes()).ok()?;
        // a handle of its own: on Windows, reading at an offset moves the place the next write lands
        let reading = Arc::new(File::open(part).ok()?);
        d.update(|s| {
            s.status = status;
            s.ctype = ctype;
            s.base = head.len() as u64;
            s.total = length;
            s.file = Some(reading);
        });

        let got = d.fill(&mut file, response.body_mut().with_config().limit(u64::MAX).reader())?;
        // a host that hung up early leaves half a song, which must not be kept
        if got == 0 || length.is_some_and(|want| want != got) {
            return None;
        }
        d.update(|s| s.total = Some(got));
        Some(true)
    }

    // ---- disk space ----

    pub fn trim(&self) {
        let audio = self.dir.join("audio");
        let used: u64 = files_in(&audio).iter().map(|f| f.1).sum();
        // never more than a quarter of what this drive could spare
        let room = (free_space(&self.dir) + used) / 4;
        trim_dir(&audio, room.min(MAX_AUDIO));
        trim_dir(&self.dir.join("data"), room.min(MAX_DATA));
    }

    pub fn clear_songs(&self) {
        for (path, ..) in files_in(&self.dir.join("audio")) {
            if path.extension().is_none() {
                let _ = fs::remove_file(path);
            }
        }
    }
}

pub struct Fetched {
    pub status: u16,
    pub ctype: String,
    pub etag: String,
    pub date: String,
    pub body: Vec<u8>,
}

/// Every connection the app makes itself is set up here. Only a build for tests may do without https.
pub fn agent(https_only: bool) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .https_only(https_only)
        .user_agent(concat!("TrackerPlayerDesktop/", env!("CARGO_PKG_VERSION")))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .timeout_connect(Some(Duration::from_secs(10)))
}

fn plain(status: u16, ctype: &str, body: Vec<u8>) -> Reply {
    // no-store: this app is the cache, a second copy in the web view would only go stale
    let headers = format!("Content-Type: {ctype}\r\nCache-Control: no-store\r\nContent-Length: {}", body.len());
    Reply { status, headers, body }
}

fn audio_reply(file: &File, base: u64, ctype: &str, got: u64, total: u64, range: Option<&str>) -> Option<Reply> {
    let Some(range) = range else {
        let body = read_at(file, base, total)?;
        return Some(Reply {
            status: 200,
            headers: format!("Content-Type: {ctype}\r\nAccept-Ranges: bytes\r\nContent-Length: {total}"),
            body,
        });
    };
    let Some((start, end)) = parse_range(range, total) else {
        return Some(Reply { status: 416, headers: format!("Content-Range: bytes */{total}"), body: Vec::new() });
    };
    // the player asks for the rest by itself when a piece is shorter than it wanted
    let end = end.min(got.saturating_sub(1)).min(start + CHUNK - 1);
    let len = (end + 1).checked_sub(start).filter(|n| *n > 0)?;
    let body = read_at(file, base + start, len)?;
    Some(Reply {
        status: 206,
        headers: format!(
            "Content-Type: {ctype}\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nContent-Range: bytes {start}-{end}/{total}"
        ),
        body,
    })
}

fn files_in(dir: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let Ok(list) = fs::read_dir(dir) else { return Vec::new() };
    list.flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((e.path(), meta.len(), meta.modified().ok()?))
        })
        .collect()
}

fn trim_dir(dir: &Path, limit: u64) {
    let mut files = files_in(dir);
    files.retain(|f| f.0.extension().is_none());
    files.sort_by_key(|f| f.2);
    let mut used: u64 = files.iter().map(|f| f.1).sum();
    for (path, size, _) in files {
        if used <= limit {
            break;
        }
        if fs::remove_file(path).is_ok() {
            used -= size;
        }
    }
}

#[cfg(unix)]
fn free_space(dir: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return 0 };
    let mut disk: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut disk) } != 0 {
        return 0;
    }
    disk.f_bavail as u64 * disk.f_frsize as u64
}

#[cfg(windows)]
fn free_space(dir: &Path) -> u64 {
    let mut free = 0;
    let path = windows::core::HSTRING::from(dir);
    let _ = unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&path, Some(&mut free), None, None) };
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(path: &str) -> Option<(Kind, String)> {
        classify(&format!("{ORIGIN}{path}"))
    }

    #[test]
    fn private_requests_are_never_kept() {
        for path in [
            "/api/me", "/api/me/data", "/api/auth/login", "/lastfm/login", "/lastfm/status", "/ph/e/", "/ph/static/array.js",
            "/transfer/abc", "/download", "/stream/abc?download=1&title=x", "/songs?artist=yeat&fresh=1",
            "/analytics-config", "/donate-config", "/lyrics/diagnose",
        ] {
            assert_eq!(kind(path), None, "{path}");
        }
        assert_eq!(classify("https://example.com/songs"), None);
        assert_eq!(classify("https://trackerplayer.duckdns.org.evil.com/"), None);
    }

    #[test]
    fn keys() {
        assert_eq!(kind("/?artist=ken"), Some((Kind::Shell, "/".into())));
        assert_eq!(kind("/customize.js"), Some((Kind::Shell, "/customize.js".into())));
        assert_eq!(kind("/cover-links-ken.json?cache=17"), Some((Kind::Data(0), "/cover-links-ken.json".into())));
        assert_eq!(kind("/songs?artist=ken&section=all").unwrap().1, "/songs?artist=ken&section=all");
        assert_eq!(kind("/convert?u=https%3A%2F%2Fa").unwrap().0, Kind::Audio);
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=10-900", 100), Some((10, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        for bad in ["bytes=100-", "bytes=5-2", "bytes=-", "0-5", "bytes=0-", "bytes=x-1"] {
            assert_eq!(parse_range(bad, if bad == "bytes=0-" { 0 } else { 100 }), None, "{bad}");
        }
    }

    #[test]
    fn unfinished_answers_are_not_kept() {
        assert!(!worth_keeping("/songs?artist=x", b"[]"));
        assert!(worth_keeping("/songs?artist=x", b"[{\"a\":1}]"));
        assert!(!worth_keeping("/covers?artist=x", b"{\"covers\":{\"a\":\"b\"},\"pending\":true}"));
        assert!(!worth_keeping("/lyrics?title=x", b"{\"found\":false}"));
    }

    /// Hands out numbered blocks and reads the start of the file before each one, as the player does.
    struct ReadsWhileWriting(File, u8);

    impl Read for ReadsWhileWriting {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let _ = read_some(&self.0, &mut [0; 4], 0);
            self.1 += 1;
            let n = if self.1 > 20 { 0 } else { 1000 };
            buf[..n].fill(self.1);
            Ok(n)
        }
    }

    #[test]
    fn listening_while_downloading_leaves_the_song_whole() {
        let path = std::env::temp_dir().join(format!("tp-fill-{}", std::process::id()));
        let mut file = File::create(&path).unwrap();
        let got = Download::default().fill(&mut file, ReadsWhileWriting(File::open(&path).unwrap(), 0));
        let whole: Vec<u8> = (1..=20).flat_map(|i| [i; 1000]).collect();
        assert_eq!(got, Some(20_000));
        assert!(fs::read(&path).unwrap() == whole);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn songs_are_read_in_pieces_and_old_ones_make_room() {
        let dir = std::env::temp_dir().join(format!("tp-test-{}", std::process::id()));
        let cache = Arc::new(Cache::new(dir.clone(), |_| {}));
        let body: Vec<u8> = (0..3_000_000u32).map(|i| i as u8).collect();
        cache.save(Kind::Audio, "/stream/a", "audio/ogg", "", &body).unwrap();

        // the way the player walks through a file: ask for the rest until it ends
        let mut heard = Vec::new();
        while heard.len() < body.len() {
            let part = cache.answer(Kind::Audio, "/stream/a", Some(&format!("bytes={}-", heard.len()))).unwrap();
            assert_eq!(part.status, 206);
            heard.extend(part.body);
        }
        assert!(heard == body);

        cache.save(Kind::Audio, "/stream/b", "audio/ogg", "", &body).unwrap();
        cache.answer(Kind::Audio, "/stream/a", Some("bytes=0-1"));
        trim_dir(&dir.join("audio"), 4_000_000);
        assert!(cache.has_audio("/stream/a") && !cache.has_audio("/stream/b"));
        fs::remove_dir_all(dir).unwrap();
    }
}
