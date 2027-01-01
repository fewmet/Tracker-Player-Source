//! Looks for a newer version of the app on GitHub, downloads its installer and runs it
//! the next time the app opens, before there is a window. Nothing here can stop a song.
//!
//! Files in the `update` folder: `setup.exe` is a download that passed every check, `ready`
//! says which version it is, `tried` is the version that was last started, and
//! `helper.exe` is a copy of the app that runs the installer while the app itself is closed.

use std::{
    env, fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::{Duration, Instant},
};

use windows::{
    Data::Json::JsonObject,
    Win32::{
        Foundation::CloseHandle,
        System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
        UI::WindowsAndMessaging::AllowSetForegroundWindow,
    },
    core::{HSTRING, h},
};

use crate::{cache::agent, site::sha256};

/// Set TRACKER_PLAYER_UPDATES while building to test against a pretend GitHub. A normal build has no way to change this.
const TEST: Option<&str> = option_env!("TRACKER_PLAYER_UPDATES");
const API: &str = "https://api.github.com/repos/fewmet/Tracker-Player-Desktop";
const DOWNLOADS: &str = "https://github.com/fewmet/Tracker-Player-Desktop/releases/download";
const INSTALLER: &str = "Tracker-Player-Setup.exe";
const MAX_SIZE: u64 = 200 << 20;

/// the first look waits until the app is up and running
const FIRST: Duration = Duration::from_secs(20);
const AGAIN: Duration = Duration::from_secs(6 * 60 * 60);

pub const APPLY: &str = "--apply-update";
pub const APPLIED: &str = "--after-update";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u32, u32, u32);

impl Version {
    pub fn current() -> Version {
        Version::read(env!("CARGO_PKG_VERSION")).expect("Cargo.toml has a version")
    }

    /// Only plain `1.2.3`, so nothing else can end up in an address or a file.
    fn read(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|n| n.parse().ok());
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        (version.to_string() == text).then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Downloading(Version),
    Ready(Version),
    NoAnswer,
    BadDownload(Version),
    DidNotInstall(Version),
    /// started from somewhere other than where the installer put it
    NotInstalled,
}

impl Status {
    /// What the button says, and the line under it.
    pub fn text(&self) -> (&'static str, String) {
        let now = Version::current();
        let check = "Check for updates";
        match self {
            Status::Idle => (check, format!("Version {now}")),
            Status::Checking => (check, format!("Version {now}, checking")),
            Status::UpToDate => (check, format!("Version {now} is up to date")),
            Status::Downloading(new) => (check, format!("Downloading {new}")),
            Status::Ready(new) => ("Restart now to update", format!("Version {new} is ready")),
            Status::NoAnswer => (check, format!("Version {now}, could not check")),
            Status::BadDownload(new) => (check, format!("Could not download {new}")),
            Status::DidNotInstall(new) => (check, format!("Version {new} did not install")),
            Status::NotInstalled => (check, format!("Version {now}, not installed here")),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Release {
    version: Version,
    size: u64,
    sha: String,
}

impl Release {
    fn load(dir: &Path) -> Option<Release> {
        let text = fs::read_to_string(dir.join("ready")).ok()?;
        let [version, size, sha] = text.split(' ').collect::<Vec<_>>()[..] else { return None };
        Some(Release { version: Version::read(version)?, size: size.parse().ok()?, sha: read_sha(sha)? })
    }

    fn matches(&self, file: &mut File) -> bool {
        let mut body = Vec::new();
        file.take(self.size + 1).read_to_end(&mut body).is_ok()
            && body.len() as u64 == self.size
            && hex(&sha256(&body)) == self.sha
    }
}

fn read_sha(text: &str) -> Option<String> {
    (text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())).then(|| text.to_ascii_lowercase())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---- finding and downloading ----

struct Source {
    api: String,
    downloads: String,
    agent: ureq::Agent,
}

impl Source {
    fn new(test: Option<&str>) -> Source {
        Source {
            api: test.unwrap_or(API).into(),
            downloads: test.unwrap_or(DOWNLOADS).into(),
            agent: agent(test.is_none())
                .timeout_recv_response(Some(Duration::from_secs(20)))
                .timeout_recv_body(Some(Duration::from_secs(15 * 60)))
                .build()
                .into(),
        }
    }

    fn address(&self, version: Version) -> String {
        format!("{}/v{version}/{INSTALLER}", self.downloads)
    }

    /// Ok(None) means there is nothing newer than `than`, Err that GitHub gave no usable answer.
    fn newer(&self, than: Version) -> Result<Option<Release>, ()> {
        let mut answer = self.agent.get(format!("{}/releases/latest", self.api))
            .header("Accept", "application/vnd.github+json").call().map_err(drop)?;
        if answer.status() != 200 {
            return Err(());
        }
        let text = answer.body_mut().with_config().limit(1 << 20).read_to_string().map_err(drop)?;
        self.read(&text, than).ok_or(())
    }

    fn read(&self, text: &str, than: Version) -> Option<Option<Release>> {
        let release = JsonObject::Parse(&HSTRING::from(text)).ok()?;
        let tag = release.GetNamedString(h!("tag_name")).ok()?.to_string();
        let version = Version::read(tag.strip_prefix('v')?)?;
        if release.GetNamedBoolean(h!("draft")).ok()? || release.GetNamedBoolean(h!("prerelease")).ok()? {
            return None;
        }
        if version <= than {
            return Some(None);
        }
        let assets = release.GetNamedArray(h!("assets")).ok()?;
        for i in 0..assets.Size().ok()? {
            let asset = assets.GetObjectAt(i).ok()?;
            let text = |name: &HSTRING| asset.GetNamedString(name).map(|s| s.to_string()).ok();
            if text(h!("name")).as_deref() != Some(INSTALLER) {
                continue;
            }
            let size = asset.GetNamedNumber(h!("size")).ok()? as u64;
            let sha = read_sha(text(h!("digest"))?.strip_prefix("sha256:")?)?;
            let ours = text(h!("state"))? == "uploaded" && text(h!("browser_download_url"))? == self.address(version);
            return (ours && (1..=MAX_SIZE).contains(&size)).then_some(Some(Release { version, size, sha }));
        }
        None
    }

    /// `setup.exe` and `ready` only appear once the whole file is here and is the one GitHub lists.
    fn download(&self, release: &Release, dir: &Path) -> Option<()> {
        discard(dir);
        fs::create_dir_all(dir).ok()?;
        let part = dir.join("setup.part");
        let whole = (|| {
            let mut answer = self.agent.get(self.address(release.version)).header("Accept-Encoding", "identity").call().ok()?;
            if answer.status() != 200 {
                return None;
            }
            let body = answer.body_mut().with_config().limit(release.size + 1).reader();
            let mut file = File::create(&part).ok()?;
            std::io::copy(&mut { body }, &mut file).ok()?;
            file.sync_all().ok()?;
            drop(file);
            release.matches(&mut File::open(&part).ok()?).then_some(())
        })();
        if whole.is_none() {
            let _ = fs::remove_file(part);
            return None;
        }
        fs::rename(part, dir.join("setup.exe")).ok()?;
        let mut ready = File::create(dir.join("ready")).ok()?;
        ready.write_all(format!("{} {} {}", release.version, release.size, release.sha).as_bytes()).ok()
    }

    fn check(&self, dir: &Path, asked: bool, tell: &dyn Fn(Status)) {
        if asked {
            tell(Status::Checking);
        }
        let release = match self.newer(Version::current()) {
            // a release that was taken back is not installed either
            Ok(None) => {
                discard(dir);
                return tell(Status::UpToDate);
            }
            Ok(Some(release)) => release,
            Err(()) => {
                // a finished download stays good without internet
                return match Release::load(dir) {
                    Some(ready) => tell(Status::Ready(ready.version)),
                    None if asked => tell(Status::NoAnswer),
                    None => {}
                };
            }
        };
        if Release::load(dir).as_ref() != Some(&release) {
            if asked {
                let _ = fs::remove_file(dir.join("tried"));
            } else if tried(dir) == Some(release.version) {
                return tell(Status::DidNotInstall(release.version));
            }
            tell(Status::Downloading(release.version));
            if self.download(&release, dir).is_none() {
                return tell(Status::BadDownload(release.version));
            }
        }
        tell(Status::Ready(release.version));
    }
}

fn tried(dir: &Path) -> Option<Version> {
    Version::read(&fs::read_to_string(dir.join("tried")).ok()?)
}

/// Removes a download. `tried` stays, so a version that did not install is not started again by itself.
fn discard(dir: &Path) {
    for name in ["ready", "setup.exe", "setup.part", "helper.exe"] {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// Checks quietly now and then. A message on the returned channel means the person asked.
pub fn watch(dir: PathBuf, tell: impl Fn(Status) + Send + 'static) -> Sender<()> {
    let (ask, asked) = channel();
    std::thread::spawn(move || {
        let source = Source::new(TEST);
        let mut wait = FIRST;
        loop {
            let by_hand = match asked.recv_timeout(wait) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if installed().is_some() {
                source.check(&dir, by_hand, &tell);
            } else if by_hand {
                tell(Status::NotInstalled);
            }
            // clicks while it was busy have been answered by now
            while asked.try_recv().is_ok() {}
            wait = AGAIN;
        }
    });
    ask
}

// ---- installing ----

/// This app's own file, if the installer put it there.
fn installed() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    exe.with_file_name("unins000.exe").exists().then_some(exe)
}

fn lock_name() -> HSTRING {
    HSTRING::from(crate::os::own_name("TrackerPlayerUpdating"))
}

fn helper_runs() -> bool {
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &lock_name()) } {
        Ok(lock) => unsafe { CloseHandle(lock) }.is_ok(),
        Err(_) => false,
    }
}

/// Called before anything else is opened. Err means the app has to close now, because
/// the helper is installing an update and opens the app when it is done.
pub fn at_start(dir: &Path, after_update: bool) -> Result<Status, ()> {
    if !after_update && helper_runs() {
        return Err(());
    }
    match next_step(dir, Version::current()) {
        Step::Open(status) => Ok(status),
        Step::Install(_) if !after_update && install(dir) => Err(()),
        Step::Install(new) => Ok(Status::Ready(new)),
    }
}

#[derive(PartialEq, Debug)]
enum Step {
    Open(Status),
    Install(Version),
}

fn next_step(dir: &Path, now: Version) -> Step {
    let Some(ready) = Release::load(dir) else { return Step::Open(Status::Idle) };
    if ready.version <= now {
        discard(dir);
        let _ = fs::remove_file(dir.join("tried"));
        return Step::Open(Status::Idle);
    }
    if tried(dir) == Some(ready.version) {
        discard(dir);
        return Step::Open(Status::DidNotInstall(ready.version));
    }
    Step::Install(ready.version)
}

/// Starts the helper. After true the app has to close, and the helper opens it again.
pub fn install(dir: &Path) -> bool {
    let start = || {
        let exe = installed()?;
        let ready = Release::load(dir)?;
        // written first: if this fails there would be nothing to stop a loop
        fs::write(dir.join("tried"), ready.version.to_string()).ok()?;
        let helper = dir.join("helper.exe");
        fs::copy(&exe, &helper).ok()?;
        let _ = unsafe { AllowSetForegroundWindow(u32::MAX) };
        let mut child = Command::new(helper).arg(APPLY).arg(exe).spawn().ok()?;
        // until the helper holds its lock, a second start of the app would not know about it
        let began = Instant::now();
        while !helper_runs() {
            if child.try_wait().ok()?.is_some() || began.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(())
    };
    start().is_some()
}

/// The helper: waits for the app to close, installs, and opens the app again whatever happened.
pub fn apply(app: &Path) {
    let lock = unsafe { CreateMutexW(None, false, &lock_name()) };
    if let Some(dir) = env::current_exe().ok().as_deref().and_then(Path::parent) {
        run_setup(dir, app);
    }
    let _ = unsafe { AllowSetForegroundWindow(u32::MAX) };
    let _ = Command::new(app).arg(APPLIED).spawn();
    drop(lock);
}

fn run_setup(dir: &Path, app: &Path) -> Option<()> {
    // a program that is still running can't be opened for writing
    let began = Instant::now();
    while OpenOptions::new().write(true).open(app).is_err() {
        if began.elapsed() > Duration::from_secs(15) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let setup = dir.join("setup.exe");
    // others may read it but not change it (1 = FILE_SHARE_READ) from this check until it has run
    let mut held = OpenOptions::new().read(true).share_mode(1).open(&setup).ok()?;
    if !Release::load(dir)?.matches(&mut held) {
        return None;
    }
    let option = |name: &str, path: &Path| {
        let mut option = std::ffi::OsString::from(name);
        option.push(path);
        option
    };
    let mut child = Command::new(setup)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .arg(option("/DIR=", app.parent()?))
        .arg(option("/LOG=", &dir.join("setup.log")))
        .spawn().ok()?;
    let began = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if began.elapsed() > Duration::from_secs(3 * 60) {
            let _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, net::TcpListener};

    const NOW: Version = Version(1, 1, 0);

    fn v(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    fn folder(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("tp-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A release as GitHub lists it, with `{url}` standing for where it is served.
    fn listing(tag: &str, body: &[u8]) -> String {
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[
                {{"name":"notes.txt","state":"uploaded","size":1,"digest":null,"browser_download_url":"x"}},
                {{"name":"{INSTALLER}","state":"uploaded","size":{},"digest":"sha256:{}",
                "browser_download_url":"{{url}}/{tag}/{INSTALLER}"}}]}}"#,
            body.len(), hex(&sha256(body))
        )
    }

    /// A pretend GitHub: answers with `list`, and with `file` cut off after `sent` bytes.
    fn github(status: u16, list: String, file: &'static [u8], sent: usize) -> Source {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let source = Source::new(Some(&url));
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4096];
                let n = stream.read(&mut request).unwrap_or(0);
                let is_list = request[..n].starts_with(b"GET /releases/latest ");
                let list = list.replace("{url}", &url);
                let (body, sent) = if is_list { (list.as_bytes(), list.len()) } else { (file, sent) };
                let _ = write!(stream, "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body[..sent]);
            }
        });
        source
    }

    fn check(source: &Source, dir: &Path, asked: bool) -> Vec<Status> {
        let said = RefCell::new(Vec::new());
        source.check(dir, asked, &|status| said.borrow_mut().push(status));
        said.into_inner()
    }

    const SETUP: &[u8] = b"a new installer";

    #[test]
    fn versions() {
        assert!(v("1.10.0") > v("1.9.9") && v("2.0.0") > v("1.99.99"));
        for bad in ["", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-beta", "01.2.3", "+1.2.3", "1.2.x", "1.2.3/../..", " 1.2.3"] {
            assert_eq!(Version::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_our_own_newer_release_counts() {
        let source = Source::new(None);
        let good = listing("v1.2.0", SETUP).replace("{url}", DOWNLOADS);
        let read = |text: &str| source.read(text, NOW);
        assert_eq!(read(&good).unwrap().unwrap().version, v("1.2.0"));
        for tag in ["v1.1.0", "v1.0.9", "v0.9.0"] {
            assert_eq!(read(&listing(tag, SETUP)), Some(None), "{tag}");
        }
        let changes = [
            (DOWNLOADS, "https://github.com/someone/else/releases/download"),
            ("https://github.com", "http://github.com"),
            ("sha256:", "sha512:"),
            ("\"size\":15", "\"size\":0"),
            ("\"size\":15", "\"size\":999999999999"),
            ("\"prerelease\":false", "\"prerelease\":true"),
            ("\"draft\":false", "\"draft\":true"),
            (INSTALLER, "other.exe"),
            ("v1.2.0", "v1.2.0-beta"),
            ("\"digest\":\"sha256", "\"other\":\"sha256"),
        ];
        for (from, to) in changes {
            assert!(good.contains(from), "{from}");
            assert_eq!(read(&good.replace(from, to)), None, "{to}");
        }
        assert_eq!(read("<html>sign in to this wifi</html>"), None);
        assert_eq!(read(&good[..good.len() / 2]), None);
    }

    #[test]
    fn a_good_release_is_downloaded_once() {
        let dir = folder("good");
        let source = github(200, listing("v99.0.0", SETUP), SETUP, SETUP.len());
        let new = v("99.0.0");
        assert_eq!(check(&source, &dir, false), [Status::Downloading(new), Status::Ready(new)]);
        assert_eq!(fs::read(dir.join("setup.exe")).unwrap(), SETUP);
        assert_eq!(check(&source, &dir, true), [Status::Checking, Status::Ready(new)]);
        // no internet: the finished download is still good
        assert_eq!(check(&Source::new(Some("http://127.0.0.1:9")), &dir, false), [Status::Ready(new)]);
        // the release was taken back
        let back = github(200, listing("v1.0.0", SETUP), SETUP, SETUP.len());
        assert_eq!(check(&back, &dir, false), [Status::UpToDate]);
        assert!(!dir.join("setup.exe").exists() && !dir.join("ready").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_is_kept_when_a_download_is_wrong() {
        let new = v("99.0.0");
        let list = || listing("v99.0.0", SETUP);
        let cases: [(&str, Source); 4] = [
            ("other contents", github(200, list(), b"a bad installer", 15)),
            ("cut off", github(200, list(), SETUP, 8)),
            ("too long", github(200, list(), b"a new installer and more", 24)),
            ("too short", github(200, list(), b"a new", 5)),
        ];
        for (name, source) in cases {
            let dir = folder(&name.replace(' ', "-"));
            assert_eq!(check(&source, &dir, false), [Status::Downloading(new), Status::BadDownload(new)], "{name}");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "{name}");
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn no_answer_is_only_mentioned_when_asked() {
        let dir = folder("none");
        for source in [Source::new(Some("http://127.0.0.1:9")), github(403, listing("v99.0.0", SETUP), SETUP, 15)] {
            assert_eq!(check(&source, &dir, false), []);
            assert_eq!(check(&source, &dir, true), [Status::Checking, Status::NoAnswer]);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_version_that_did_not_install_is_left_alone() {
        let dir = folder("tried");
        let new = v("99.0.0");
        let source = github(200, listing("v99.0.0", SETUP), SETUP, SETUP.len());
        check(&source, &dir, false);
        assert_eq!(next_step(&dir, NOW), Step::Install(new));
        // the installer was started, and the app opens again as the old version
        fs::write(dir.join("tried"), "99.0.0").unwrap();
        assert_eq!(next_step(&dir, NOW), Step::Open(Status::DidNotInstall(new)));
        assert_eq!(next_step(&dir, NOW), Step::Open(Status::Idle));
        assert_eq!(check(&source, &dir, false), [Status::DidNotInstall(new)]);
        assert!(!dir.join("setup.exe").exists());
        // asking for it tries again
        assert_eq!(check(&source, &dir, true).last(), Some(&Status::Ready(new)));
        assert_eq!(next_step(&dir, NOW), Step::Install(new));
        // and once it is installed everything is cleared
        assert_eq!(next_step(&dir, new), Step::Open(Status::Idle));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_download_changed_on_disk_is_not_run() {
        let dir = folder("changed");
        let release = Release { version: v("99.0.0"), size: SETUP.len() as u64, sha: hex(&sha256(SETUP)) };
        for (body, good) in [(SETUP, true), (b"a bad installer".as_slice(), false), (b"a new".as_slice(), false)] {
            fs::write(dir.join("setup.exe"), body).unwrap();
            assert_eq!(release.matches(&mut File::open(dir.join("setup.exe")).unwrap()), good);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
