//! Talks to the site, and keeps a copy of its lists so the app opens full even without a connection.

use crate::{cache::{ORIGIN, agent}, site::sha256, store::{locked, write_whole}};
use serde_json::Value;
use std::{fs, path::PathBuf, sync::{LazyLock, Mutex}, time::Duration};

/// Only a build for tests can be pointed at a pretend site.
pub static HOME: LazyLock<String> = LazyLock::new(|| {
    #[cfg(debug_assertions)]
    if let Ok(other) = std::env::var("TRACKER_PLAYER_SITE") { return other; }
    ORIGIN.into()
});
pub fn address(link: &str) -> String { if link.starts_with('/') { format!("{}{link}", *HOME) } else { link.into() } }
pub fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn hexed(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

#[derive(Default, Clone)]
pub struct Answer { pub status: u16, pub text: String, pub json: Value }
impl Answer {
    pub fn ok(&self) -> bool { (200..300).contains(&self.status) }
    pub fn error(&self) -> String {
        if self.status == 0 { return "Can't reach the server. Check your connection.".into(); }
        self.json["error"].as_str().filter(|t| !t.is_empty()).unwrap_or("Something went wrong. Try again.").into()
    }
}

pub struct Web {
    pub agent: ureq::Agent,
    saved: PathBuf,
    login: PathBuf,
    cookie: Mutex<String>,
}
impl Web {
    pub fn new(dir: &std::path::Path) -> Web {
        let (saved, login) = (dir.join("lists"), dir.join("login"));
        let _ = fs::create_dir_all(&saved);
        Web { agent: agent(HOME.starts_with("https")).timeout_global(Some(Duration::from_secs(30))).build().into(), cookie: Mutex::new(locked::read(&login)), saved, login }
    }
    pub fn has_session(&self) -> bool { !self.cookie.lock().unwrap().is_empty() }

    pub fn get(&self, path: &str) -> Answer { self.send("GET", path, None) }
    pub fn post(&self, path: &str, body: Value) -> Answer { self.send("POST", path, Some(body)) }
    pub fn send(&self, method: &str, path: &str, body: Option<Value>) -> Answer {
        let cookie = self.cookie.lock().unwrap().clone();
        let mut request = ureq::http::Request::builder().method(method).uri(address(path)).header("X-TP", "1");
        // the login goes to the account pages only
        if path.starts_with("/api/") && !cookie.is_empty() { request = request.header("Cookie", format!("tp_session={cookie}")); }
        if body.is_some() { request = request.header("Content-Type", "application/json"); }
        let Ok(request) = request.body(body.map_or(String::new(), |b| b.to_string())) else { return Answer::default() };
        let Ok(mut reply) = self.agent.run(request) else { return Answer::default() };
        for set in reply.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()) {
            if let Some(value) = set.strip_prefix("tp_session=").map(|rest| rest.split(';').next().unwrap_or("").to_string()) {
                locked::write(&self.login, &value);
                *self.cookie.lock().unwrap() = value;
            }
        }
        let status = reply.status().as_u16();
        let Ok(text) = reply.body_mut().with_config().limit(64 << 20).read_to_string() else { return Answer::default() };
        Answer { status, json: serde_json::from_str(&text).unwrap_or_default(), text }
    }

    fn file(&self, path: &str) -> PathBuf { self.saved.join(&hexed(&sha256(path.as_bytes()))[..40]) }
    pub fn saved(&self, path: &str) -> Option<String> { fs::read_to_string(self.file(path)).ok() }
    /// The newest answer, or None inside when it is the same as the saved one. An error when the site can't be reached.
    pub fn newer(&self, path: &str, keep: impl Fn(&str) -> bool) -> Result<Option<String>, ()> {
        let file = self.file(path);
        let tag = file.with_extension("tag");
        let mut request = self.agent.get(address(path));
        if let Some(known) = fs::read_to_string(&tag).ok().filter(|_| file.exists()) { request = request.header("If-None-Match", known); }
        let mut reply = request.call().map_err(drop)?;
        match reply.status().as_u16() { 304 => return Ok(None), 200 => {} _ => return Err(()) }
        let mark = reply.headers().get("etag").and_then(|v| v.to_str().ok()).map(String::from);
        let text = reply.body_mut().with_config().limit(64 << 20).read_to_string().map_err(drop)?;
        if keep(&text) {
            let _ = fs::remove_file(&tag); // a new list must never be taken for the one the old mark belongs to
            if write_whole(&file, text.as_bytes()).is_ok() && let Some(mark) = mark { let _ = fs::write(&tag, mark); }
        }
        Ok(Some(text))
    }
}
