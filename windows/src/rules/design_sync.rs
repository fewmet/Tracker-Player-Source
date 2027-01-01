//! How a design follows an account: the same rules as "follow the account" in the site's customize.js.

use super::design::{DESIGN, Set, State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

/// What this PC knows of the account's design. Saved together with the design itself.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Sync {
    /// Whose account this PC last matched, and which of its saved designs it has.
    pub user: String,
    pub rev: u64,
    /// When something was changed here that the account doesn't have yet (in milliseconds), or 0.
    pub changed: u64,
    /// The saved themes both had, to tell a deleted one from a new one.
    pub mine: Vec<String>,
}
/// The lyrics settings that travel with a design.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Lyrics { pub cover: bool, pub size: String, pub shimmer: bool, pub sparks: bool }
impl Default for Lyrics {
    fn default() -> Self { Lyrics { cover: true, size: "medium".into(), shimmer: true, sparks: true } }
}
impl Lyrics {
    /// What a saved text says. One setting that it doesn't say stays as it is here.
    pub fn take(&mut self, raw: &Value) {
        for (key, on) in [("cover", &mut self.cover), ("shimmer", &mut self.shimmer), ("sparks", &mut self.sparks)] { *on = raw[key].as_bool().unwrap_or(*on); }
        if let Some(size) = raw["size"].as_str() { self.size = if ["small", "medium", "large"].contains(&size) { size } else { "medium" }.into(); }
    }
}
/// What the account answered. `rev` 0 means that it has no design yet; `design` is None when this PC already has that one.
pub struct Reply { pub rev: u64, pub age: u64, pub design: Option<State>, pub lyrics: Option<Value> }
impl Reply {
    pub fn read(raw: &Value) -> Option<Reply> {
        let found = raw.get("design").filter(|d| d.is_object());
        Some(Reply { rev: raw["rev"].as_u64()?, age: raw["age"].as_f64().unwrap_or(0.0).max(0.0) as u64, design: found.map(|d| DESIGN.clean(d)), lyrics: found.and_then(|d| d.get("lyrics")).filter(|l| l.is_object()).cloned() })
    }
}
#[derive(Debug)]
pub struct Meeting { pub state: State, pub sync: Sync, pub lyrics: Option<Value>, pub send: bool }

/// The server's limit too.
pub const LIMIT: usize = 6 * 1024 * 1024;
/// What goes to the account, and how large the design in it is.
pub fn upload(state: &State, lyrics: &Lyrics, sync: &Sync, now: u64) -> (Value, usize) {
    let mut design = serde_json::to_value(state).unwrap_or_default();
    design["lyrics"] = json!(lyrics);
    let size = design.to_string().len();
    (json!({ "design": design, "rev": sync.rev, "age": now.saturating_sub(sync.changed) }), size)
}

/// The id and name of a theme don't change how it looks.
fn plain(set: &Set) -> Set {
    let mut set = set.clone();
    set.look.id.clear();
    set.look.name.clear();
    set
}
fn ids(state: &State) -> Vec<String> { state.mine.iter().map(|set| set.look.id.clone()).collect() }

fn together(win: &State, lose: &State, shared: &[String], now: u64) -> State {
    let (a, b): (HashSet<_>, HashSet<_>) = (ids(win).into_iter().collect(), ids(lose).into_iter().collect());
    let mut out = win.clone();
    out.mine.extend(lose.mine.iter().filter(|set| !a.contains(&set.look.id)).cloned());
    // a theme both had and one side lacks now was deleted there
    out.mine.retain(|set| !shared.contains(&set.look.id) || a.contains(&set.look.id) && b.contains(&set.look.id));
    let lost = plain(&lose.set);
    let themes = DESIGN.themes.iter().map(|look| Set { look: look.clone(), ..Set::default() });
    if !themes.chain([win.set.clone(), Set::default()]).chain(out.mine.iter().cloned()).any(|set| plain(&set) == lost) {
        let mut kept = lose.set.clone();
        kept.look.id = format!("mine-{now}");
        kept.look.name = "Before syncing".into();
        out.mine.push(kept);
    }
    out
}

/// The newest change wins, and a design that loses is added to the saved themes. On a PC's first login the account's wins,
/// unless that is still the normal look and this PC has a design.
pub fn meet(state: &State, sync: &Sync, user: &str, has_lyrics: bool, reply: Reply, now: u64) -> Meeting {
    let known = sync.user == user;
    let shared: &[String] = if known { &sync.mine } else { &[] };
    let Some(theirs) = reply.design else {
        let send = if known { sync.changed != 0 } else { reply.rev == 0 && (*state != State::default() || has_lyrics) };
        let changed = if known { sync.changed } else if send { now } else { 0 };
        return Meeting { state: state.clone(), sync: Sync { user: user.into(), rev: reply.rev, changed, mine: shared.to_vec() }, lyrics: None, send };
    };
    let empty = plain(&Set::default());
    let first = !known && plain(&theirs.set) == empty && plain(&state.set) != empty;
    let newer = first || known && sync.changed != 0 && now.saturating_sub(sync.changed) < reply.age;
    let mixed = if known && sync.changed == 0 { theirs.clone() } else if newer { together(state, &theirs, shared, now) } else { together(&theirs, state, shared, now) };
    let send = newer || mixed != theirs;
    let changed = if !send { 0 } else if !newer { now.saturating_sub(reply.age) } else if sync.changed != 0 { sync.changed } else { now };
    Meeting { state: mixed, sync: Sync { user: user.into(), rev: reply.rev, changed, mine: ids(&theirs) }, lyrics: reply.lyrics.filter(|_| !newer || first && !has_lyrics), send }
}
