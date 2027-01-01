//! Shows the current song on the person's Discord profile, through the pipe (on a Mac, the socket) Discord opens on their own computer.
//! Everything happens on one thread of its own, so a missing or stuck Discord never holds up the app.

use std::{
    io::{self, Read, Write},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::{Duration, Instant},
};

use crate::cache::ORIGIN;

#[cfg(windows)]
type Stream = std::fs::File;
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;

/// The Application ID from https://discord.com/developers/applications. It is public, not a secret.
/// Empty means there is no Discord part at all.
const APP_ID: &str = "1587412272823668839";

/// Set TRACKER_PLAYER_DISCORD_APP and TRACKER_PLAYER_DISCORD_PIPE while building to test against a fake Discord.
const ID: &str = match option_env!("TRACKER_PLAYER_DISCORD_APP") {
    Some(id) => id,
    None => APP_ID,
};
const PIPE: &str = match option_env!("TRACKER_PLAYER_DISCORD_PIPE") {
    Some(name) => name,
    None => "discord-ipc-",
};

const LIMITS: Limits = Limits {
    // Discord takes 5 updates in 20 seconds
    apart: Duration::from_secs(4),
    // a song change is several events in a row, only the last one counts
    settle: Duration::from_millis(500),
    retry: Duration::from_secs(15),
    check: Duration::from_secs(5),
    answer: Duration::from_secs(5),
};

/// The longest links Discord takes, tried on 2026-12-29. Its docs only give the one for buttons.
const BUTTON_URL: usize = 512;
const TEXT_URL: usize = 256;

struct Limits {
    apart: Duration,
    settle: Duration,
    /// how often to look for Discord while a song plays and it isn't there
    retry: Duration,
    /// how often to notice that Discord was closed
    check: Duration,
    answer: Duration,
}

/// Runs in the page. Sends the song when it starts or jumps, and an empty message when it stops.
pub const WATCH: &str = r#"
if (window === top) addEventListener("DOMContentLoaded", () => {
  const player = document.getElementById("player");
  if (!player) return;
  const tidy = text => String(text || "").replace(/\s+/g, " ").trim();
  let sent = "", sentStart = 0;
  const send = (song, start) => {
    if (song === sent && Math.abs(start - sentStart) < 2) return;
    sent = song; sentStart = start;
    window.ipc.postMessage(song && [song, start, start + length()].join("\n"));
  };
  const length = () => Number.isFinite(player.duration) ? player.duration / (player.playbackRate || 1) : 0;
  // [song on the site, song in the artist's tracker]
  const links = () => {
    try {
      const key = currentSong.artist;
      const artist = officialArtistCatalog.find(item => item.key === key);
      // trackers people add themselves are private: only the site's own ones get links
      if (!artist || artist.custom || key.startsWith("c_")) return ["", ""];
      const tracker = currentSong.trackerCellLink;
      // songShareLink uses the section being browsed, which may not be the one this song is from
      const section = (artist.sections || []).find(item => item.name === currentSong.section);
      if (currentSong.section && !section) return ["", tracker];
      const shared = new URL(songShareLink(currentSong)).searchParams;
      const url = new URL("https://trackerplayer.duckdns.org/");
      url.searchParams.set("artist", key);
      if (section && section.key !== "unreleased") url.searchParams.set("section", section.key);
      for (const name of ["id", "song"]) if (shared.get(name)) url.searchParams.set(name, shared.get(name));
      // Discord takes 256 characters on the title, and the id alone finds the song
      if (url.href.length > 256 && shared.get("id")) url.searchParams.delete("song");
      return [url.href, tracker];
    } catch {
      return ["", ""];
    }
  };
  const playing = () => {
    const now = navigator.mediaSession && navigator.mediaSession.metadata;
    // below 3 there is no sound yet, and a broken song never gets there
    if (!now || player.paused || player.readyState < 3) return;
    const art = (now.artwork[0] || {}).src || (document.getElementById("coverArt") || {}).src || "";
    const song = [now.title, now.artist, now.album, art, ...links()].map(tidy).join("\n") + "\n" + length().toFixed(0);
    send(song, Date.now() / 1000 - player.currentTime / (player.playbackRate || 1));
  };
  // the next song often starts right after one ends
  const stopped = () => setTimeout(() => { if (player.paused || player.ended) send("", 0); }, 1000);
  player.addEventListener("timeupdate", playing);
  for (const name of ["pause", "ended", "emptied"]) player.addEventListener(name, stopped);
  window.ipc.postMessage("");
});
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    title: String,
    artist: String,
    era: String,
    cover: String,
    /// the song on the site, may be empty
    page: String,
    /// the song's row in the artist's tracker, may be empty
    tracker: String,
    start: u64,
    end: u64,
}

impl Song {
    /// Reads a message from WATCH. Anything unexpected counts as no song.
    pub fn read(message: &str) -> Option<Song> {
        let lines: Vec<&str> = message.split('\n').collect();
        let [title, artist, era, cover, page, tracker, _, start, end] = lines[..] else { return None };
        let time = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).map(|n| n.round() as u64);
        if title.is_empty() {
            return None;
        }
        // Discord fetches the picture itself, so it has to be on the open internet
        let cover = if cover.starts_with("https://") && cover.len() <= 256 { cover } else { "" };
        Some(Song {
            title: fit(title),
            artist: fit(artist),
            era: fit(era),
            cover: cover.into(),
            page: if page.starts_with(&format!("{ORIGIN}/")) { link(page) } else { String::new() },
            tracker: link(tracker),
            start: time(start)?,
            end: time(end)?,
        })
    }
}

/// Discord refuses the whole status over one bad link, so a link it won't take becomes no link.
fn link(url: &str) -> String {
    let good = url.starts_with("https://") && url.len() <= BUTTON_URL && url.bytes().all(|b| b.is_ascii_graphic());
    if good { url.into() } else { String::new() }
}

/// Discord refuses texts shorter than 2 or longer than 128 characters.
fn fit(text: &str) -> String {
    let mut out = String::new();
    let mut size = 0;
    for c in text.chars() {
        size += c.len_utf16();
        if size > 127 {
            out.push('…');
            return out;
        }
        out.push(c);
    }
    if size == 1 {
        out.push('\u{200b}');
    }
    out
}

pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn activity(song: Option<&Song>, nonce: u64) -> String {
    let pid = std::process::id();
    let Some(song) = song else {
        return format!(r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":null}},"nonce":"{nonce}"}}"#);
    };
    let on_text = |name: &str, url: &str| {
        if url.is_empty() || url.len() > TEXT_URL { String::new() } else { format!(r#","{name}":{}"#, quote(url)) }
    };
    let mut parts = vec![format!(r#""type":2,"details":{}{}"#, quote(&song.title), on_text("details_url", &song.page))];
    if !song.artist.is_empty() {
        parts.push(format!(r#""state":{}{}"#, quote(&song.artist), on_text("state_url", &song.tracker)));
    }
    let end = if song.end > song.start { format!(r#","end":{}"#, song.end) } else { String::new() };
    parts.push(format!(r#""timestamps":{{"start":{}{end}}}"#, song.start));
    if !song.cover.is_empty() {
        let text = if song.era.is_empty() { String::new() } else { format!(r#","large_text":{}"#, quote(&song.era)) };
        let url = on_text("large_url", &song.page);
        parts.push(format!(r#""assets":{{"large_image":{}{text}{url}}}"#, quote(&song.cover)));
    }
    let mut buttons = vec![("Play this song", song.page.as_str()), ("Open the tracker", song.tracker.as_str())];
    buttons.retain(|(_, url)| !url.is_empty());
    if buttons.is_empty() {
        buttons.push(("Open Tracker Player", ORIGIN));
    }
    let buttons: Vec<String> =
        buttons.iter().map(|(label, url)| format!(r#"{{"label":"{label}","url":{}}}"#, quote(url))).collect();
    parts.push(format!(r#""buttons":[{}]"#, buttons.join(",")));
    format!(r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":{{{}}}}},"nonce":"{nonce}"}}"#, parts.join(","))
}

// ---- the pipe ----

const HELLO: u32 = 0;
const MESSAGE: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[cfg(windows)]
fn connect(name: &str) -> io::Result<Stream> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        // SECURITY_IDENTIFICATION: whoever owns the pipe may not act as this user
        .security_qos_flags(0x10000)
        .open(format!(r"\\.\pipe\{name}"))
}

#[cfg(unix)]
fn connect(name: &str) -> io::Result<Stream> {
    let stream = Stream::connect(std::env::temp_dir().join(name))?;
    // a Discord that stops reading must not hold this thread for good
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(stream)
}

struct Pipe {
    file: Stream,
    answer: Duration,
    nonce: u64,
}

impl Pipe {
    fn open(name: &str, id: &str, answer: Duration) -> Option<Pipe> {
        (0..10).find_map(|n| {
            let file = connect(&format!("{name}{n}")).ok()?;
            let mut pipe = Pipe { file, answer, nonce: 0 };
            pipe.write(HELLO, &format!(r#"{{"v":1,"client_id":"{id}"}}"#)).ok()?;
            pipe.read_answer().ok()?;
            Some(pipe)
        })
    }

    fn show(&mut self, song: Option<&Song>) -> io::Result<()> {
        // left over answers would be taken for the answer to this one
        self.drain()?;
        self.nonce += 1;
        self.write(MESSAGE, &activity(song, self.nonce))?;
        self.read_answer()
    }

    /// Head and text have to arrive in one piece.
    fn write(&mut self, op: u32, text: &str) -> io::Result<()> {
        let mut frame = Vec::with_capacity(8 + text.len());
        frame.extend(op.to_le_bytes());
        frame.extend((text.len() as u32).to_le_bytes());
        frame.extend(text.as_bytes());
        self.file.write_all(&frame)
    }

    /// Bytes ready to read, on a Mac never more than the 8 a frame starts with. An error means Discord is gone.
    #[cfg(windows)]
    fn ready(&self) -> io::Result<u32> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};
        let mut bytes = 0;
        unsafe { PeekNamedPipe(HANDLE(self.file.as_raw_handle()), None, 0, None, Some(&mut bytes), None)? };
        Ok(bytes)
    }

    #[cfg(unix)]
    fn ready(&self) -> io::Result<u32> {
        use std::os::fd::AsRawFd;
        let mut head = [0u8; 8];
        let flags = libc::MSG_PEEK | libc::MSG_DONTWAIT;
        match unsafe { libc::recv(self.file.as_raw_fd(), head.as_mut_ptr().cast(), head.len(), flags) } {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            n if n > 0 => Ok(n as u32),
            _ => match io::Error::last_os_error() {
                e if e.kind() == io::ErrorKind::WouldBlock => Ok(0),
                e => Err(e),
            },
        }
    }

    fn wait_for(&self, bytes: u32) -> io::Result<()> {
        let until = Instant::now() + self.answer;
        while self.ready()? < bytes {
            if Instant::now() > until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn read_frame(&mut self) -> io::Result<u32> {
        self.wait_for(8)?;
        let mut head = [0; 8];
        self.file.read_exact(&mut head)?;
        let [op, size] = [0, 4].map(|at| u32::from_le_bytes(head[at..at + 4].try_into().unwrap()));
        if size > 1 << 20 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; size as usize];
        let mut have = 0;
        while have < body.len() {
            self.wait_for(1)?;
            have += self.file.read(&mut body[have..])?;
        }
        match op {
            CLOSE => return Err(io::ErrorKind::ConnectionAborted.into()),
            PING => self.write(PONG, &String::from_utf8_lossy(&body))?,
            _ => {}
        }
        Ok(op)
    }

    fn read_answer(&mut self) -> io::Result<()> {
        while self.read_frame()? != MESSAGE {}
        Ok(())
    }

    fn drain(&mut self) -> io::Result<()> {
        while self.ready()? > 0 {
            self.read_frame()?;
        }
        Ok(())
    }
}

// ---- the thread ----

enum Job {
    Show(Option<Song>),
    Quit(Sender<()>),
}

pub struct Discord(Sender<Job>);

impl Discord {
    /// None when the app was built without an application ID.
    pub fn start() -> Option<Discord> {
        if ID.is_empty() {
            return None;
        }
        Some(Self::with(PIPE.into(), ID.into(), LIMITS))
    }

    fn with(name: String, id: String, limits: Limits) -> Discord {
        let (jobs, inbox) = channel();
        std::thread::spawn(move || work(&inbox, &name, &id, &limits));
        Discord(jobs)
    }

    pub fn show(&self, song: Option<Song>) {
        let _ = self.0.send(Job::Show(song));
    }

    /// Takes the song off the profile, but never holds up closing for long.
    pub fn quit(&self) {
        let (done, wait) = channel();
        if self.0.send(Job::Quit(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_millis(300));
        }
    }
}

fn work(inbox: &Receiver<Job>, name: &str, id: &str, limits: &Limits) {
    let mut pipe: Option<Pipe> = None;
    let mut wanted: Option<Song> = None;
    let mut shown: Option<Song> = None;
    // when to do something without being asked
    let mut next: Option<Instant> = None;
    let mut last_sent: Option<Instant> = None;

    loop {
        let job = match next {
            Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match job {
            Ok(Job::Show(song)) => {
                wanted = song;
                let soon = Instant::now() + limits.settle;
                next = Some(last_sent.map_or(soon, |at| soon.max(at + limits.apart)));
                continue;
            }
            Ok(Job::Quit(done)) => {
                if let Some(pipe) = &mut pipe
                    && shown.is_some()
                {
                    let _ = pipe.show(None);
                }
                drop(pipe);
                let _ = done.send(());
                return;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }

        if let Some(open) = &mut pipe
            && open.drain().is_err()
        {
            (pipe, shown) = (None, None);
        }
        // a song that ended on its own while Discord was away is not worth connecting for
        if pipe.is_none() && wanted.is_some() {
            pipe = Pipe::open(name, id, limits.answer);
        }
        if let Some(open) = &mut pipe
            && shown != wanted
        {
            last_sent = Some(Instant::now());
            if open.show(wanted.as_ref()).is_ok() {
                shown = wanted.clone();
            } else {
                (pipe, shown) = (None, None);
            }
        }
        next = match (&pipe, &wanted) {
            (Some(_), _) => Some(Instant::now() + limits.check),
            (None, Some(_)) => Some(Instant::now() + limits.retry),
            (None, None) => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const FAST: Limits = Limits {
        apart: Duration::from_millis(400),
        settle: Duration::from_millis(50),
        retry: Duration::from_millis(100),
        check: Duration::from_millis(100),
        answer: Duration::from_millis(300),
    };

    fn message(title: &str, start: u64) -> String {
        format!("{title}\nYeat\n2093\nhttps://example.org/a.jpg\n\n\n180\n{start}.4\n{}.4", start + 180)
    }
    fn song(title: &str) -> Option<Song> {
        Song::read(&message(title, 1000))
    }
    fn name(test: &str) -> String {
        format!("tracker-test-{}-{test}-", std::process::id())
    }

    /// Waits for the app the way Discord does.
    #[cfg(unix)]
    fn fake(name: &str) -> Stream {
        let path = std::env::temp_dir().join(format!("{name}0"));
        let _ = std::fs::remove_file(&path);
        let server = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let stream = server.accept().unwrap().0;
        let _ = std::fs::remove_file(path);
        stream
    }

    #[cfg(windows)]
    fn fake(name: &str) -> Stream {
        use std::os::windows::io::FromRawHandle;
        use windows::{
            Win32::{Storage::FileSystem::PIPE_ACCESS_DUPLEX, System::Pipes::*},
            core::HSTRING,
        };
        unsafe {
            let path = HSTRING::from(format!(r"\\.\pipe\{name}0"));
            let pipe = CreateNamedPipeW(&path, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE, 1, 65536, 65536, 0, None);
            assert!(!pipe.is_invalid());
            let _ = ConnectNamedPipe(pipe, None);
            Stream::from_raw_handle(pipe.0)
        }
    }
    fn frame(op: u32, text: &str) -> Vec<u8> {
        [&op.to_le_bytes()[..], &(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
    }
    fn take(pipe: &mut Stream) -> io::Result<(u32, String)> {
        let mut head = [0; 8];
        pipe.read_exact(&mut head)?;
        let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
        pipe.read_exact(&mut body)?;
        Ok((u32::from_le_bytes(head[..4].try_into().unwrap()), String::from_utf8(body).unwrap()))
    }
    fn hello(pipe: &mut Stream) {
        assert_eq!(take(pipe).unwrap(), (HELLO, r#"{"v":1,"client_id":"42"}"#.into()));
        pipe.write_all(&frame(MESSAGE, r#"{"evt":"READY"}"#)).unwrap();
    }
    fn next(pipe: &mut Stream) -> String {
        let (op, text) = take(pipe).unwrap();
        assert_eq!(op, MESSAGE);
        pipe.write_all(&frame(MESSAGE, "{}")).unwrap();
        text
    }

    #[test]
    fn messages_from_the_page() {
        let song = Song::read(&message("A \"quoted\" \\ title", 1000)).unwrap();
        assert_eq!((song.start, song.end), (1000, 1180));
        let text = activity(Some(&song), 7);
        assert!(text.contains(r#""type":2,"details":"A \"quoted\" \\ title","state":"Yeat""#), "{text}");
        assert!(text.contains(r#""timestamps":{"start":1000,"end":1180}"#), "{text}");
        assert!(text.contains(r#""assets":{"large_image":"https://example.org/a.jpg","large_text":"2093"}"#), "{text}");
        assert!(text.contains(&format!(r#""url":"{ORIGIN}""#)), "{text}");

        for bad in ["", "x", "\nYeat\n\n\n\n\n1\n1\n2", "T\nA\nE\n\n\n\n1\nNaN\n2", "T\nA\nE\n\n\n\n1\n-5\n2", "T\nA\nE\n\n\n\n1\n1\n2\nmore"] {
            assert_eq!(Song::read(bad), None, "{bad:?}");
        }
        // unknown length, no artist, a picture only this PC can see
        let bare = activity(Song::read("T1\n\n\nhttp://localhost/a.jpg\n\n\n0\n5\n5").as_ref(), 1);
        assert!(bare.contains(r#""timestamps":{"start":5}"#) && !bare.contains("state") && !bare.contains("assets"), "{bare}");
    }

    #[test]
    fn links_of_the_song() {
        let show = |page: &str, tracker: &str| {
            let song = Song::read(&format!("Title\nYeat\n2093\nhttps://example.org/a.jpg\n{page}\n{tracker}\n9\n1\n10"));
            activity(song.as_ref(), 1)
        };
        let long = |size: usize| format!("{:a<size$}", format!("{ORIGIN}/?song="));
        let page = format!("{ORIGIN}/?artist=yeat&song=Title");
        let sheet = "https://docs.google.com/spreadsheets/d/x/edit?gid=1&range=L30";
        let home = format!(r#""buttons":[{{"label":"Open Tracker Player","url":"{ORIGIN}"}}]"#);

        let both = show(&page, sheet);
        assert!(both.contains(&format!(r#""details":"Title","details_url":"{page}","state":"Yeat","state_url":"{sheet}""#)), "{both}");
        assert!(both.contains(&format!(r#""large_text":"2093","large_url":"{page}"}}"#)), "{both}");
        assert!(both.contains(&format!(
            r#""buttons":[{{"label":"Play this song","url":"{page}"}},{{"label":"Open the tracker","url":"{sheet}"}}]"#
        )), "{both}");

        let one = show(&page, "");
        assert!(one.contains("Play this song") && !one.contains("Open") && !one.contains("state_url"), "{one}");
        let one = show("", sheet);
        assert!(one.contains("Open the tracker") && !one.contains("Play this") && !one.contains("details_url"), "{one}");

        // too long for the text, still fine for the button
        assert!(show(&long(256), "").contains("details_url"));
        let button = show(&long(512), "");
        assert!(button.contains("Play this song") && !button.contains("details_url") && !button.contains("large_url"));

        // anything else is left out and the song still shows
        let bad = [long(513), "https://example.org/".into(), format!("{ORIGIN}.example.org/"), "http://127.0.0.1/".into()];
        for page in bad {
            let text = show(&page, "http://docs.google.com/x");
            assert!(text.contains(&home) && text.contains(r#""details":"Title","state""#) && !text.contains("_url"), "{text}");
        }
        assert!(show("", "https://docs.google.com/a b").contains(&home));
    }

    #[test]
    fn texts_fit_discord() {
        assert_eq!(fit("U"), "U\u{200b}");
        assert_eq!(fit(""), "");
        for long in ["x".repeat(300), "🔥".repeat(100), "ë".repeat(128)] {
            assert!((2..=128).contains(&fit(&long).encode_utf16().count()));
        }
    }

    #[test]
    fn follows_the_song_and_keeps_the_limit() {
        let name = name("follow");
        let discord = Discord::with(name.clone(), "42".into(), FAST);
        discord.show(song("First"));
        let mut pipe = fake(&name);
        hello(&mut pipe);
        assert!(next(&mut pipe).contains("First"));
        let first = Instant::now();

        // skipping around ends in one update, not before the limit allows it
        for title in ["Second", "Third", "Fourth"] {
            discord.show(song(title));
            thread::sleep(Duration::from_millis(20));
        }
        assert!(next(&mut pipe).contains("Fourth"));
        assert!(first.elapsed() > Duration::from_millis(300), "{:?}", first.elapsed());

        // Discord checks if the app is still there
        pipe.write_all(&frame(PING, "hi")).unwrap();
        assert_eq!(take(&mut pipe).unwrap(), (PONG, "hi".into()));

        discord.show(None);
        assert!(next(&mut pipe).contains(r#""activity":null"#));

        discord.show(song("Fifth"));
        assert!(next(&mut pipe).contains("Fifth"));
        let quitting = thread::spawn(move || discord.quit());
        assert!(next(&mut pipe).contains(r#""activity":null"#));
        assert!(take(&mut pipe).is_err(), "the pipe should be closed");
        quitting.join().unwrap();
    }

    #[test]
    fn discord_may_come_and_go() {
        let name = name("reopen");
        let discord = Discord::with(name.clone(), "42".into(), FAST);
        discord.show(song("Early"));
        thread::sleep(Duration::from_millis(300));
        for _ in 0..2 {
            let mut pipe = fake(&name);
            hello(&mut pipe);
            assert!(next(&mut pipe).contains("Early"));
            drop(pipe);
        }
    }

    #[test]
    fn a_stuck_discord_holds_nothing_up() {
        let name = name("stuck");
        let discord = Discord::with(name.clone(), "42".into(), FAST);
        discord.show(song("Waiting"));
        let mut pipe = fake(&name);
        take(&mut pipe).unwrap();
        let start = Instant::now();
        discord.show(song("Other"));
        assert!(start.elapsed() < Duration::from_millis(20));
        discord.quit();
        assert!(start.elapsed() < Duration::from_millis(400), "{:?}", start.elapsed());
        // it gives up on this one instead of waiting for ever
        assert!(take(&mut pipe).is_err());
    }
}
