//! Brings over the offline downloads and edited songs of the browser version. Once.
//! The browser keeps them in a database of its own, IndexedDB, with the files next to it. That is only read, and the files are taken over by a second name for them, so this takes neither time nor room.

use super::moved::{log, number, table};
use crate::{cache::ORIGIN, rules::song::Song, store::write_whole};
use rusty_leveldb::{Compressor, compressor::SnappyCompressor};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

/// What stands under each key, with the number of the write that put it there. None was deleted.
type Rows = HashMap<Vec<u8>, (u64, Option<Vec<u8>>)>;

fn take<'a>(from: &mut &'a [u8], many: usize) -> Option<&'a [u8]> {
    let (all, rest) = (*from).split_at_checked(many)?;
    *from = rest;
    Some(all)
}
fn rows_of(dir: &Path) -> Option<Rows> {
    fn keep(rows: &mut Rows, key: &[u8], turn: u64, value: Option<&[u8]>) {
        if rows.get(key).is_none_or(|old| old.0 <= turn) { rows.insert(key.into(), (turn, value.map(Into::into))); }
    }
    let mut rows = Rows::new();
    for file in fs::read_dir(dir).ok()? {
        let path = file.ok()?.path();
        match path.extension().and_then(|e| e.to_str()) {
            Some("ldb" | "sst") => table(&fs::read(&path).ok()?, &mut |mut key, value| {
                let end = key.split_off(key.len().checked_sub(8)?);
                let end = u64::from_le_bytes(end.try_into().ok()?);
                keep(&mut rows, &key, end >> 8, (end & 255 == 1).then_some(value));
                Some(())
            })?,
            Some("log") => log(&fs::read(&path).ok()?, &mut |mut batch| {
                let first = u64::from_le_bytes(take(&mut batch, 8)?.try_into().ok()?);
                let many = u32::from_le_bytes(take(&mut batch, 4)?.try_into().ok()?);
                for n in 0..u64::from(many) {
                    let kind = take(&mut batch, 1)?[0];
                    let long = number(&mut batch)?;
                    let key = take(&mut batch, long)?;
                    let value = if kind == 1 { let long = number(&mut batch)?; Some(take(&mut batch, long)?) } else { None };
                    keep(&mut rows, key, first + n, value);
                }
                Some(())
            })?,
            _ => {}
        }
    }
    Some(rows)
}

/// Letters of two bytes, the high one first, after how many there are.
fn wide(from: &mut &[u8]) -> Option<String> {
    let long = number(from)?;
    Some(String::from_utf16_lossy(&take(from, long.checked_mul(2)?)?.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect::<Vec<_>>()))
}
/// A file of a record: its number and size.
struct Blob { number: usize, size: u64 }
struct Base<'a> { rows: &'a Rows, id: u8, files: PathBuf }
impl Base<'_> {
    fn open<'a>(rows: &'a Rows, files: &Path, wanted: &str) -> Option<Base<'a>> {
        rows.iter().find_map(|(key, (_, value))| {
            let mut name = key.strip_prefix(&[0, 0, 0, 0, 201])?;
            wide(&mut name)?;
            (wide(&mut name)? == wanted).then_some(())?;
            // shortcut: a number of one byte, which 127 databases fit in; the site has three
            let id = *value.as_ref()?.first()?;
            Some(Base { rows, id, files: files.join(format!("{id:x}")) })
        })
    }
    /// The records of a store, each with its files. None when one of them can't be read.
    fn all(&self, store: u8) -> Option<Vec<(Value, Vec<Blob>)>> {
        self.rows.iter().filter_map(|(key, (_, value))| Some((key.strip_prefix(&[0, self.id, store, 1])?, value.as_ref()?))).map(|(key, value)| {
            let mut files = vec![];
            if let Some((_, Some(list))) = self.rows.get(&[&[0, self.id, store, 3], key].concat()) {
                let mut list = &list[..];
                while !list.is_empty() {
                    if take(&mut list, 1)?[0] != 0 { return None; }
                    let number = number(&mut list)?;
                    let kind = number_of_letters(&mut list)?;
                    take(&mut list, kind)?;
                    files.push(Blob { number, size: self::number(&mut list)? as u64 });
                }
            }
            let mut value = &value[..];
            number(&mut value)?;
            // a long value is packed, or stands in a file of its own, or both
            let mut own = vec![];
            while let Some(kind) = value.strip_prefix(&[255, 17]).and_then(|v| v.first().copied()) {
                value = &value[3..];
                own = match kind {
                    1 => { let (_, at) = (number(&mut value)?, number(&mut value)?); fs::read(self.path(files.get(at)?)).ok()? }
                    2 => SnappyCompressor.decode(value.to_vec()).ok()?,
                    _ => return None,
                };
                value = &[];
                if let Some(rest) = own.strip_prefix(&[255, 17, 2]) { own = SnappyCompressor.decode(rest.to_vec()).ok()?; }
            }
            Some((read(if own.is_empty() { value } else { &own })?, files))
        }).collect()
    }
    fn path(&self, file: &Blob) -> PathBuf { self.files.join(format!("{:02x}", file.number >> 8 & 255)).join(format!("{:x}", file.number)) }
    /// False when the browser doesn't have the file any more.
    fn bring(&self, file: Option<&Blob>, to: &Path) -> Option<u64> {
        let file = file?;
        let from = self.path(file);
        if fs::metadata(&from).ok()?.len() != file.size { return None; }
        let _ = fs::remove_file(to);
        fs::hard_link(&from, to).or_else(|_| fs::copy(&from, to).map(drop)).ok()?;
        Some(file.size)
    }
}
fn number_of_letters(from: &mut &[u8]) -> Option<usize> { number(from)?.checked_mul(2) }

/// A value as a page saved it. A file in it becomes { "file": its place in the record's list }.
fn read(mut from: &[u8]) -> Option<Value> {
    // the browser's own header: version, and where a list of other things stands
    if from.first() == Some(&255) && from.get(1).is_some_and(|v| *v >= 16) {
        take(&mut from, 1)?;
        if number(&mut from)? >= 21 { take(&mut from, 13)?; }
    }
    if from.first() == Some(&255) { take(&mut from, 1)?; number(&mut from)?; }
    value(&mut from, 0)
}
fn value(from: &mut &[u8], deep: u32) -> Option<Value> {
    if deep > 50 { return None; }
    let float = |n: f64| if n.fract() == 0.0 && n.abs() < 9e15 { json!(n as i64) } else { json!(n) };
    let mut tag = take(from, 1)?[0];
    while tag == 0 { tag = take(from, 1)?[0]; }
    Some(match tag {
        b'_' | b'0' | b'-' => Value::Null,
        b'T' => true.into(),
        b'F' => false.into(),
        b'I' => { let n = number(from)? as i64; (n >> 1 ^ -(n & 1)).into() }
        b'U' => number(from)?.into(),
        b'N' | b'D' => float(f64::from_le_bytes(take(from, 8)?.try_into().ok()?)),
        b'"' => { let long = number(from)?; take(from, long)?.iter().map(|b| *b as char).collect::<String>().into() }
        b'c' => { let long = number(from)?; String::from_utf16_lossy(&take(from, long)?.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>()).into() }
        b'S' => { let long = number(from)?; String::from_utf8_lossy(take(from, long)?).into() }
        b'\\' if from.first() == Some(&b'i') => { take(from, 1)?; json!({ "file": number(from)? }) }
        b'o' => named(from, b'{', deep)?.into(),
        b'A' => {
            let long = number(from)?;
            let all = (0..long).map(|_| value(from, deep + 1)).collect::<Option<Vec<_>>>()?;
            named(from, b'$', deep)?;
            number(from)?;
            all.into()
        }
        _ => return None,
    })
}
fn named(from: &mut &[u8], end: u8, deep: u32) -> Option<Map<String, Value>> {
    let mut all = Map::new();
    while *from.first()? != end {
        let key = value(from, deep + 1)?;
        all.insert(key.as_str().map_or_else(|| key.to_string(), Into::into), value(from, deep + 1)?);
    }
    take(from, 1)?;
    number(from)?;
    Some(all)
}

/// False when there is something that could not be read; it is tried again at the next start.
pub fn bring(dir: &Path) -> bool {
    let mark = dir.join("moved-in-files");
    let old = dir.join("browser/EBWebView/Default/IndexedDB");
    let name = format!("{}_0.indexeddb", ORIGIN.replace("://", "_"));
    let from = old.join(format!("{name}.leveldb"));
    if mark.exists() || !from.is_dir() { return true; }
    if from_folder(dir, &from, &old.join(format!("{name}.blob"))).is_none() { return false; }
    let _ = fs::write(mark, "");
    true
}
fn from_folder(dir: &Path, from: &Path, files: &Path) -> Option<()> {
    let rows = rows_of(from)?;
    // everything is read before anything is brought over
    let (downloads, edits) = (Base::open(&rows, files, "trackerDownloads"), Base::open(&rows, files, "trackerEdits"));
    let (songs, state) = match &downloads { Some(base) => (base.all(1)?, base.all(2)?), None => Default::default() };
    let cuts = match &edits { Some(base) => base.all(1)?, None => vec![] };
    let list = |file: &Path, empty: Value| match fs::read_to_string(file) { Ok(text) => serde_json::from_str(&text).ok(), Err(_) => Some(empty) };
    let blob = |raw: &Value| raw["file"].as_u64().map(|n| n as usize);

    if let Some(base) = downloads.filter(|_| !songs.is_empty() || !state.is_empty()) {
        let to = dir.join("downloads");
        fs::create_dir_all(&to).ok()?;
        let mut kept = list(&to.join("list.json"), json!({ "items": [], "waiting": [] }))?;
        let have: Vec<String> = ["items", "waiting"].iter().flat_map(|part| kept[part].as_array().into_iter().flatten().map(|raw| Song::new(if raw["song"].is_object() { raw["song"].clone() } else { raw.clone() }).key.clone())).collect();
        let (mut items, mut waiting) = (vec![], vec![]);
        for (raw, files) in &songs {
            let song = Song::new(raw["song"].clone());
            if have.contains(&song.key) { continue; }
            let at = to.join(super::downloads::name(&song));
            // a file that is gone is downloaded again
            let Some(bytes) = blob(&raw["file"]).and_then(|n| base.bring(files.get(n), &at)) else { waiting.push(song.raw.clone()); continue };
            let cover = blob(&raw["cover"]).and_then(|n| base.bring(files.get(n), &at.with_extension("cover")));
            let words = raw["lyrics"].as_object().map(|words| {
                let mut words = words.clone();
                if let Some(long) = words.remove("length") { words.insert("seconds".into(), long); }
                Value::from(words).to_string()
            });
            if let Some(words) = &words { write_whole(&at.with_extension("words"), words.as_bytes()).ok()?; }
            items.push(json!({ "song": song.raw, "bytes": bytes, "at": raw["at"], "more": cover.unwrap_or(0) + words.as_ref().map_or(0, |w| w.len() as u64), "cover": cover.is_some(), "words": words.is_some() }));
        }
        items.sort_by_key(|i| -i["at"].as_i64().unwrap_or(0));
        waiting.extend(state.iter().flat_map(|(all, _)| all.as_array().into_iter().flatten()).filter(|raw| !have.contains(&Song::new((*raw).clone()).key)).cloned());
        kept["items"].as_array_mut()?.extend(items);
        kept["waiting"].as_array_mut()?.extend(waiting);
        write_whole(&to.join("list.json"), kept.to_string().as_bytes()).ok()?;
    }
    if let Some(base) = edits.filter(|_| !cuts.is_empty()) {
        let to = dir.join("edits");
        fs::create_dir_all(&to).ok()?;
        let mut kept = list(&to.join("list.json"), json!([]))?;
        for (raw, files) in &cuts {
            if kept.as_array()?.iter().any(|e| e["key"] == raw["key"]) { continue; }
            let name = format!("{}-old.wav", super::downloads::file_name(raw["key"].as_str()?));
            let Some(bytes) = blob(&raw["file"]).and_then(|n| base.bring(files.get(n), &to.join(&name))) else { continue };
            // the address of the song is filled in once its tracker is open: the old version didn't keep it
            kept.as_array_mut()?.push(json!({ "key": raw["key"], "link": "", "parts": raw["parts"], "length": raw["length"], "file": name, "bytes": bytes }));
        }
        write_whole(&to.join("list.json"), kept.to_string().as_bytes()).ok()?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What 1.1.3 had really saved after four downloads, one of them removed, and three edits, one made again and one removed. 1 is from while it ran, 4 from after two restarts.
    fn old(name: &str, stage: u32) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("tp-files-{name}-{stage}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let base = dir.join("browser/EBWebView/Default/IndexedDB");
        let (data, files) = (base.join("https_trackerplayer.duckdns.org_0.indexeddb.leveldb"), base.join("https_trackerplayer.duckdns.org_0.indexeddb.blob"));
        for folder in [data.clone(), files.join("2/00"), files.join("3/00")] { fs::create_dir_all(folder).unwrap(); }
        for file in fs::read_dir(format!("fixtures/old-files-{stage}")).unwrap().flatten() { fs::copy(file.path(), data.join(file.file_name().to_str().unwrap().trim_end_matches(".bin"))).unwrap(); }
        for (at, long) in [("2/00/8", 1733628), ("2/00/9", 267944), ("2/00/e", 833545), ("2/00/f", 685760), ("2/00/10", 98414), ("2/00/11", 826233), ("3/00/3", 400051), ("3/00/5", 500044)] { fs::write(files.join(at), vec![7; long]).unwrap(); }
        (dir, data, files)
    }
    fn list(dir: &Path, part: &str) -> Value { serde_json::from_str(&fs::read_to_string(dir.join(part).join("list.json")).unwrap()).unwrap() }

    #[test]
    fn downloads_and_edits_come_along() {
        for stage in [1, 4] {
            let (dir, _, files) = old("whole", stage);
            assert!(bring(&dir) && dir.join("moved-in-files").exists());
            let got = list(&dir, "downloads");
            let items = got["items"].as_array().unwrap();
            assert_eq!(items.iter().map(|i| (i["bytes"].as_u64().unwrap(), i["cover"] == true)).collect::<Vec<_>>().iter().map(|i| i.0).sum::<u64>(), 98414 + 833545 + 1733628);
            assert_eq!(got["waiting"], json!([]));
            for item in items {
                let song = Song::new(item["song"].clone());
                assert!(song.link.starts_with('/') && item["at"].as_u64().unwrap() > 1798765000000, "{item}");
                assert_eq!(fs::metadata(dir.join("downloads").join(super::super::downloads::name(&song))).unwrap().len(), item["bytes"].as_u64().unwrap());
            }
            assert!(items.iter().any(|i| i["song"]["era"] == "Hold \u{d6}n"));
            let mut edits = list(&dir, "edits").as_array().unwrap().clone();
            edits.sort_by_key(|e| e["bytes"].as_u64());
            assert_eq!(edits.len(), 2);
            assert_eq!(edits[0]["parts"], json!([{ "a": 0, "b": 20, "in": 0, "out": 0 }, { "a": 30.123, "b": 50, "in": 0.5, "out": 0, "gap": -2.5, "track": 1 }]));
            assert_eq!((&edits[1]["bytes"], &edits[1]["length"]), (&json!(500044), &json!(150.5)));
            assert!(items.iter().any(|i| *Song::new(i["song"].clone()).key == *edits[0]["key"].as_str().unwrap()));
            assert!(files.join("3/00/5").exists());
            // a second time changes nothing
            fs::remove_file(dir.join("moved-in-files")).unwrap();
            assert!(bring(&dir));
            assert_eq!(list(&dir, "downloads"), got);
            fs::remove_dir_all(dir).unwrap();
        }
    }
    #[test]
    fn a_song_whose_file_is_gone_is_downloaded_again() {
        let (dir, _, files) = old("gone", 4);
        fs::remove_file(files.join("2/00/10")).unwrap();
        assert!(bring(&dir));
        let got = list(&dir, "downloads");
        assert_eq!((got["items"].as_array().unwrap().len(), &got["waiting"][0]["link"]), (2, &json!("/imgur/QmNUtRT")));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn damage_is_not_the_same_as_nothing() {
        for (stage, ending) in [(1, "log"), (4, "ldb")] {
            let (dir, data, _) = old("damaged", stage);
            let file = fs::read_dir(&data).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == ending)).max_by_key(|f| f.metadata().unwrap().len()).unwrap();
            let mut bytes = fs::read(&file).unwrap();
            let middle = bytes.len() / 2;
            bytes[middle] ^= 255;
            fs::write(&file, bytes).unwrap();
            assert!(!bring(&dir) && !dir.join("moved-in-files").exists() && !dir.join("downloads").exists() && !dir.join("edits").exists());
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
