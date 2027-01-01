//! What the listener made of the app's look: on this PC, and in the account when somebody is logged in.
//! The thread that draws owns it. The two calls to the site run elsewhere: `ask`, then `meet` here, then `send`, then `sent` here.

use crate::{net::{Answer, Web}, rules::{design::{DESIGN, State}, design_sync::*}, store::{now_ms, write_whole}};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

pub struct Designer {
    file: PathBuf,
    pub state: State,
    pub sync: Sync,
    /// off when the saved design could not be read, so that it is not written over
    keeps: bool,
    /// why the account does not have this design
    pub problem: Option<String>,
}
/// The account's answer. None when it could not be read: then nothing may be sent.
pub fn ask(web: &Web, user: &str, sync: &Sync) -> Option<Reply> {
    let known = if sync.user == user && sync.rev > 0 { format!("?rev={}", sync.rev) } else { String::new() };
    let answer = web.get(&format!("/api/me/design{known}"));
    if answer.ok() { Reply::read(&answer.json) } else { None }
}
/// None when it is too big to send.
pub fn send(web: &Web, state: &State, lyrics: &Lyrics, sync: &Sync) -> (Option<Answer>, usize) {
    let (body, size) = upload(state, lyrics, sync, now_ms());
    ((size <= LIMIT).then(|| web.send("PUT", "/api/me/design", Some(body))), size)
}

impl Designer {
    pub fn open(file: PathBuf) -> Designer {
        let mut new = Designer { file, state: State::default(), sync: Sync::default(), keeps: true, problem: None };
        match fs::read(&new.file) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(raw) => {
                    new.state = DESIGN.clean(&raw);
                    new.sync = serde_json::from_value(raw["sync"].clone()).unwrap_or_default();
                }
                // a damaged design is put aside and never written over
                Err(_) => new.keeps = fs::rename(&new.file, new.file.with_extension(format!("damaged-{}", now_ms()))).is_ok(),
            },
            Err(err) => new.keeps = err.kind() == std::io::ErrorKind::NotFound,
        }
        new
    }
    /// The design and what is known of the account's are saved together, or not at all.
    fn write(&self, state: &State, sync: &Sync) -> bool {
        let mut all = serde_json::to_value(state).unwrap_or_default();
        all["sync"] = json!(sync);
        self.keeps && write_whole(&self.file, all.to_string().as_bytes()).is_ok()
    }
    /// Called after every change the listener made, also to the lyrics settings.
    pub fn changed(&mut self) -> bool {
        let now = now_ms();
        self.sync.changed = if now == self.sync.changed { now + 1 } else { now };
        self.write(&self.state, &self.sync)
    }
    /// Never while something is being edited. The caller takes over the lyrics settings, and calls `send` when the answer says so.
    pub fn meet(&mut self, user: &str, has_lyrics: bool, reply: Reply) -> Option<Meeting> {
        let meeting = meet(&self.state, &self.sync, user, has_lyrics, reply, now_ms());
        // saved first: if that fails, this PC goes on with what it had
        if (meeting.state != self.state || meeting.sync != self.sync) && !self.write(&meeting.state, &meeting.sync) { return None; }
        (self.state, self.sync) = (meeting.state.clone(), meeting.sync.clone());
        Some(meeting)
    }
    /// `at` and `state` are what was sent. True when it has to be done again, from `ask` on: somebody was faster, or something was changed meanwhile.
    pub fn sent(&mut self, (answer, size): (Option<Answer>, usize), state: &State, at: &Sync) -> bool {
        let status = answer.as_ref().map_or(413, |a| a.status);
        self.problem = (status == 413).then(|| format!("Your design is {:.1} MB, and an account holds {} MB. It stays on this device only until you remove a picture or a saved theme.", size as f64 / 1048576.0, LIMIT / 1048576));
        let Some(answer) = answer.filter(|a| a.ok()) else { return status == 409 };
        self.sync.rev = answer.json["rev"].as_u64().unwrap_or(at.rev + 1);
        self.sync.mine = state.mine.iter().map(|set| set.look.id.clone()).collect();
        if self.sync.changed == at.changed { self.sync.changed = 0; }
        self.write(&self.state, &self.sync);
        self.sync.changed != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tp-design-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn theme(id: &str) -> State {
        let mut state = State::default();
        state.set.look = DESIGN.themes.iter().find(|t| t.id == id).unwrap().clone();
        state
    }
    #[test]
    fn kept_and_never_written_over() {
        let file = folder("a").join("design.json");
        let mut one = Designer::open(file.clone());
        one.state = theme("vinyl");
        assert!(one.changed());
        let two = Designer::open(file.clone());
        assert_eq!((&two.state, &two.sync), (&one.state, &one.sync));
        fs::write(&file, "{broken").unwrap();
        assert_eq!(Designer::open(file.clone()).state, State::default());
        assert!(fs::read_dir(file.parent().unwrap()).unwrap().flatten().any(|f| fs::read(f.path()).unwrap() == b"{broken"));
    }
    /// Two PCs and one account, against a copy of the site: TRACKER_PLAYER_SITE=http://localhost:3979 cargo test --bin rules -- --ignored two_pcs
    #[test]
    #[ignore]
    fn two_pcs() {
        assert!(crate::net::HOME.starts_with("http://localhost"), "only against a copy of the site");
        struct Pc { web: Web, design: Designer, lyrics: Lyrics, own: bool }
        let user = format!("pc{}", now_ms() % 1_000_000_000);
        let pass = format!("only-a-test-{}", std::process::id());
        let pc = |name: &str, how: &str| {
            let dir = folder(name);
            let web = Web::new(&dir);
            assert!(web.post(how, json!({ "username": user, "password": pass })).ok());
            Pc { web, design: Designer::open(dir.join("design.json")), lyrics: Lyrics::default(), own: false }
        };
        let sync = |pc: &mut Pc| {
            for _ in 0..4 {
                let Some(met) = pc.design.meet(&user, pc.own, ask(&pc.web, &user, &pc.design.sync).expect("an answer")) else { panic!("not saved") };
                if let Some(lyrics) = &met.lyrics { pc.lyrics.take(lyrics); pc.own = true; }
                if !met.send { return; }
                let (state, at) = (pc.design.state.clone(), pc.design.sync.clone());
                let answer = send(&pc.web, &state, &pc.lyrics, &at);
                if !pc.design.sent(answer, &state, &at) { return; }
            }
            panic!("never done");
        };
        let mut a = pc("one", "/api/auth/register");
        a.design.state = theme("midnight");
        a.lyrics.size = "large".into();
        a.own = true;
        a.design.changed();
        sync(&mut a);
        assert_eq!((a.design.sync.rev, a.design.sync.changed), (1, 0));

        let mut b = pc("two", "/api/auth/login");
        b.design.state = theme("reef");
        b.design.state.set.look.corners = 3.0;
        b.design.changed();
        sync(&mut b);
        assert_eq!((b.design.state.set.look.id.as_str(), b.lyrics.size.as_str(), b.design.state.mine[0].look.name.as_str()), ("midnight", "large", "Before syncing"));
        sync(&mut a);
        assert_eq!(a.design.state, b.design.state);

        // both change while apart: the newest wins
        a.design.state.set = theme("ink").set;
        a.design.changed();
        std::thread::sleep(std::time::Duration::from_millis(50));
        b.design.state.set = theme("vinyl").set;
        b.design.changed();
        sync(&mut b);
        sync(&mut a);
        assert_eq!((a.design.state.set.look.id.as_str(), &a.design.state), ("vinyl", &b.design.state));

        // too big stays here and says so
        let before = a.design.sync.rev;
        a.design.state.set.bg = Some(crate::rules::design::Picture { src: format!("data:image/png;base64,{}", "A".repeat(LIMIT)), dim: 0.5 });
        a.design.changed();
        sync(&mut a);
        assert!(a.design.problem.is_some() && a.design.sync.rev == before && a.design.sync.changed != 0);
        a.design.state.set.bg = None;
        a.design.changed();
        sync(&mut a);
        assert!(a.design.problem.is_none() && a.design.sync.rev == before + 1);
        assert!(ask(&Web::new(&folder("nobody")), &user, &Sync::default()).is_none());
    }
}
