//! Looks for a newer version of the app on GitHub now and then. The button then opens its download.
//! shortcut: does not install by itself, that needs the app to be signed with a paid Apple developer account.

use std::{
    path::PathBuf,
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::Duration,
};

use crate::cache::agent;

const RELEASES: &str = "https://github.com/fewmet/Tracker-Player-Desktop/releases";
const FIRST: Duration = Duration::from_secs(20);
const AGAIN: Duration = Duration::from_secs(6 * 60 * 60);

pub type Version = [u32; 3];

/// Only plain `1.2.3`, so nothing else can end up in an address.
fn read(text: &str) -> Option<Version> {
    let parts: Vec<u32> = text.split('.').filter_map(|n| n.parse().ok()).collect();
    let version = parts.try_into().ok()?;
    (show(version) == text).then_some(version)
}

fn show([a, b, c]: Version) -> String {
    format!("{a}.{b}.{c}")
}

pub fn address(new: Version) -> String {
    format!("{RELEASES}/download/v{}/Tracker-Player.dmg", show(new))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Ready(Version),
    NoAnswer,
}

impl Status {
    /// What the button says, and the line under it.
    pub fn text(&self) -> (&'static str, String) {
        let now = env!("CARGO_PKG_VERSION");
        let check = "Check for updates";
        match self {
            Status::Idle => (check, format!("Version {now}")),
            Status::Checking => (check, format!("Version {now}, checking")),
            Status::UpToDate => (check, format!("Version {now} is up to date")),
            Status::Ready(new) => ("Download the update", format!("Version {} is out", show(*new))),
            Status::NoAnswer => (check, format!("Version {now}, could not check")),
        }
    }
}

/// GitHub sends `releases/latest` on to the newest release's own page, which has the version in its address.
fn check() -> Option<Status> {
    let agent: ureq::Agent = agent(true).max_redirects(0).max_redirects_will_error(false)
        .timeout_recv_response(Some(Duration::from_secs(20))).build().into();
    let sent_to = |url: &str| {
        let answer = agent.head(url).call().ok()?;
        Some(answer.headers().get("location").and_then(|to| to.to_str().ok()).map(String::from))
    };
    let new = read(sent_to(&format!("{RELEASES}/latest"))??.rsplit_once("/tag/v")?.1)?;
    // a release may be for Windows only
    let for_mac = new > read(env!("CARGO_PKG_VERSION"))? && sent_to(&address(new))?.is_some();
    Some(if for_mac { Status::Ready(new) } else { Status::UpToDate })
}

/// Checks quietly now and then. A message on the returned channel means the person asked.
pub fn watch(_dir: PathBuf, tell: impl Fn(Status) + Send + 'static) -> Sender<()> {
    let (ask, asked) = channel();
    std::thread::spawn(move || {
        let mut wait = FIRST;
        loop {
            let by_hand = match asked.recv_timeout(wait) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if by_hand {
                tell(Status::Checking);
            }
            match check() {
                Some(status) => tell(status),
                None if by_hand => tell(Status::NoAnswer),
                None => {}
            }
            // clicks while it was busy have been answered by now
            while asked.try_recv().is_ok() {}
            wait = AGAIN;
        }
    });
    ask
}

#[test]
fn versions() {
    assert_eq!(read("1.10.2"), Some([1, 10, 2]));
    assert!(read("1.10.0") > read("1.9.9"));
    for bad in ["", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-beta", "01.2.3", "1.x.2.3"] {
        assert_eq!(read(bad), None, "{bad}");
    }
}
