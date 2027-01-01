//! Settings and playlists under the same names, and in the same form, as the site keeps them.
//! Names the app has no use for are kept too: an account's data is saved as one piece, so leaving one out would erase it everywhere.

use super::text::{field, re};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub type Kept = BTreeMap<String, String>;

pub fn synced(key: &str) -> bool {
    re!(r"^tracker(Playlists(:[a-z0-9_-]{1,64})?|HideSnippets|HidePartial|HideReleased|HideEmoji|TitleParts|ShowUnavailable|SeparateData|ArtistOrder|MixArtists|CustomArtists|HiddenArtists|DefaultArtist)$").is_match(key)
}

/// What this device and the account should both hold. The `first` login on a device keeps both sides' playlists.
pub fn combine(account: &Kept, device: &Kept, unsent: &HashSet<String>, first: bool, agreed: &Kept) -> Kept {
    let mut result = if first { device.clone() } else { Kept::new() };
    result.extend(account.clone());
    for (key, value) in device {
        let changed = unsent.contains(key);
        if key.starts_with("trackerPlaylists") && (first || changed) && let Some(theirs) = account.get(key) {
            result.insert(key.clone(), if first { merge_playlists(theirs, value) } else { both_changes(value, theirs, agreed.get(key).map_or("[]", |t| t)) });
        } else if !first && changed {
            result.insert(key.clone(), value.clone());
        }
    }
    if !first {
        for key in unsent.iter().filter(|key| !device.contains_key(*key)) {
            result.remove(key);
        }
    }
    result
}

fn list(text: &str) -> Vec<Value> { serde_json::from_str(text).unwrap_or_default() }
fn written(lists: Vec<Value>) -> String { Value::Array(lists).to_string() }

/// This device's changes and the account's since they last agreed. A playlist changed on one side and deleted on the other is kept.
pub fn both_changes(device: &str, account: &str, agreed: &str) -> String {
    let (mine, theirs, before) = (list(device), list(account), list(agreed));
    let find = |one: &Value, all: &[Value]| all.iter().find(|other| field(other, "id") == field(one, "id")).cloned();
    let unchanged = |one: &Value| find(one, &before).as_ref() == Some(one);
    // a list that is unchanged here is taken from the account: it may be changed or deleted there
    let mut kept: Vec<Value> = mine.iter().filter_map(|one| if unchanged(one) { find(one, &theirs) } else { Some(one.clone()) }).collect();
    kept.extend(theirs.iter().filter(|one| find(one, &mine).is_none() && !unchanged(one)).cloned());
    written(kept)
}

/// All of `main`, plus the playlists only `other` has.
pub fn merge_playlists(main: &str, other: &str) -> String {
    let mut mine = list(main);
    let ids: HashSet<String> = mine.iter().map(|l| field(l, "id")).collect();
    let names: HashSet<String> = mine.iter().map(|l| field(l, "name").to_lowercase()).collect();
    let added: Vec<Value> = list(other).into_iter().filter(|l| !field(l, "id").is_empty() && !ids.contains(&field(l, "id")) && !names.contains(&field(l, "name").to_lowercase())).collect();
    if added.is_empty() && !mine.is_empty() {
        return main.into();
    }
    mine.extend(added);
    written(mine)
}
