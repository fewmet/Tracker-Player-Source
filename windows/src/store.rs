//! Settings and playlists under the site's own names, in one file. What an account needs to know about them is in rules/saved.rs.

use crate::rules::saved::{Kept, synced};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

pub fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Data {
    values: Kept,
    /// Changes the account has not got yet, each with a number that is different for every change.
    unsent: BTreeMap<String, u64>,
    /// The playlists as this PC and the account last agreed on, to tell a deleted one from a new one.
    agreed: Kept,
    changes: u64,
}
pub struct Store {
    file: PathBuf,
    data: Data,
    changed: bool,
    /// something an account keeps was changed since this was last looked at
    pub to_sync: bool,
}
pub type Unsent = BTreeMap<String, u64>;

/// Writes a file in one step: a full disk or a power cut leaves the old one.
pub fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = file.with_extension("part");
    let mut out = fs::File::create(&part)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    fs::rename(part, file)
}

impl Store {
    pub fn open(file: PathBuf) -> Store {
        let text = fs::read(&file);
        let data = text.as_ref().ok().and_then(|text| serde_json::from_slice(text).ok());
        if text.is_ok() && data.is_none() {
            // a file that can't be read is put aside and never written over
            let _ = fs::rename(&file, file.with_extension(format!("damaged-{}", now_ms())));
        }
        Store { file, data: data.unwrap_or_default(), changed: false, to_sync: false }
    }
    pub fn get(&self, key: &str) -> Option<&str> { self.data.values.get(key).map(|v| v.as_str()) }
    pub fn flag(&self, key: &str) -> bool { self.get(key) == Some("1") }
    pub fn number(&self, key: &str) -> i64 { self.get(key).and_then(|v| v.parse().ok()).unwrap_or(0) }
    pub fn set(&mut self, key: &str, value: Option<String>) {
        if self.data.values.get(key) == value.as_ref() { return; }
        match value {
            Some(value) => { self.data.values.insert(key.into(), value); }
            None => { self.data.values.remove(key); }
        }
        self.changed = true;
        if synced(key) {
            self.data.changes += 1;
            self.data.unsent.insert(key.into(), self.data.changes);
            self.to_sync = true;
        }
    }
    pub fn put(&mut self, key: &str, value: impl ToString) { self.set(key, Some(value.to_string())); }

    pub fn unsent(&self) -> Unsent { self.data.unsent.clone() }
    pub fn agreed(&self) -> &Kept { &self.data.agreed }
    pub fn synced(&self) -> Kept { self.data.values.iter().filter(|(key, _)| synced(key)).map(|(k, v)| (k.clone(), v.clone())).collect() }
    /// Takes over what this PC and the account now both hold. [seen] is what `unsent` was when [result] was worked out: anything changed since then stays as it is here.
    pub fn agree(&mut self, result: Kept, seen: &Unsent) {
        self.data.unsent.retain(|key, change| seen.get(key) != Some(change));
        let (meanwhile, values) = (&self.data.unsent, &mut self.data.values);
        values.retain(|key, _| !synced(key) || result.contains_key(key) || meanwhile.contains_key(key));
        values.extend(result.iter().filter(|(key, _)| !meanwhile.contains_key(*key)).map(|(k, v)| (k.clone(), v.clone())));
        self.data.agreed = result.into_iter().filter(|(key, _)| key.starts_with("trackerPlaylists")).collect();
        self.changed = true;
    }
    /// Called after everything that may have changed something. False when it could not be written; it is tried again the next time.
    pub fn save(&mut self) -> bool {
        if self.changed {
            self.changed = serde_json::to_vec(&self.data).map_err(Into::into).and_then(|bytes| write_whole(&self.file, &bytes)).is_err();
        }
        !self.changed
    }
}

/// A login is as good as a password: Windows locks it to this person's account on this PC.
pub mod locked {
    use std::{fs, path::Path};
    use windows::Win32::{Foundation::{HLOCAL, LocalFree}, Security::Cryptography::*};

    fn turn(bytes: &[u8], lock: bool) -> Option<Vec<u8>> {
        let (input, mut out) = (CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as _ }, CRYPT_INTEGER_BLOB::default());
        unsafe {
            if lock { CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) } else { CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
            let copy = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData as _)));
            Some(copy)
        }
    }
    pub fn read(file: &Path) -> String { fs::read(file).ok().and_then(|b| turn(&b, false)).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default() }
    /// An empty text removes the file.
    pub fn write(file: &Path, text: &str) -> bool {
        if text.is_empty() { return fs::remove_file(file).is_ok() || !file.exists(); }
        turn(text.as_bytes(), true).is_some_and(|b| super::write_whole(file, &b).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tp-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn kept_and_never_written_over() {
        let dir = folder("a");
        let file = dir.join("settings.json");
        let mut store = Store::open(file.clone());
        store.put("trackerPlaylists", "[1]");
        store.put("trackerVolume", 0.5);
        assert!(store.to_sync && store.save());
        let store = Store::open(file.clone());
        assert_eq!((store.get("trackerPlaylists"), store.unsent().len()), (Some("[1]"), 1));
        fs::write(&file, "{broken").unwrap();
        assert!(Store::open(file).get("trackerPlaylists").is_none());
        assert!(fs::read_dir(&dir).unwrap().flatten().any(|f| fs::read(f.path()).unwrap() == b"{broken"));
    }
    #[test]
    fn a_change_made_while_syncing_stays() {
        let mut store = Store::open(folder("b").join("s.json"));
        store.put("trackerHideEmoji", 1);
        let seen = store.unsent();
        store.put("trackerHideEmoji", 0);
        store.put("app.artist", "ken");
        store.agree([("trackerHideEmoji".to_string(), "1".to_string()), ("trackerPlaylists".into(), "[]".into())].into(), &seen);
        assert_eq!((store.get("trackerHideEmoji"), store.get("app.artist"), store.unsent().len()), (Some("0"), Some("ken"), 1));
        let seen = store.unsent();
        store.agree([("trackerPlaylists".to_string(), "[]".to_string())].into(), &seen);
        assert_eq!((store.get("trackerHideEmoji"), store.get("app.artist"), store.unsent().len()), (None, Some("ken"), 0));
        assert_eq!(store.agreed()["trackerPlaylists"], "[]");
    }
    #[test]
    fn logins_are_locked() {
        let file = folder("c").join("login");
        assert!(locked::write(&file, "abc") && locked::read(&file) == "abc");
        assert!(!fs::read(&file).unwrap().windows(3).any(|w| w == b"abc"));
        assert!(locked::write(&file, "") && locked::read(&file).is_empty());
    }
}
