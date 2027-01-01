//! Brings over what the app kept while it still showed the site in a browser: playlists, settings, trackers and history. Once.

use super::store::Store;
use crate::cache::ORIGIN;
use rusty_leveldb::{Compressor, DB, LdbIterator, Options, compressor::SnappyCompressor};
use std::{fs, path::Path};

/// Everything the site had saved. The browser's own folder is only copied from.
fn saved(from: &Path, copy: &Path) -> Result<Vec<(String, String)>, String> {
    let wrong = |err: std::io::Error| err.to_string();
    let _ = fs::remove_dir_all(copy);
    fs::create_dir_all(copy).map_err(wrong)?;
    for file in fs::read_dir(from).map_err(wrong)?.flatten() {
        if !file.file_type().is_ok_and(|t| t.is_file()) || file.file_name() == "LOCK" { continue; }
        let (name, bytes) = (file.file_name(), fs::read(file.path()).map_err(wrong)?);
        if !whole(&name.to_string_lossy(), &bytes) { return Err(format!("{} is damaged", name.to_string_lossy())); }
        fs::write(copy.join(name), bytes).map_err(wrong)?;
    }
    let mut db = DB::open(copy, Options { create_if_missing: false, ..Default::default() }).map_err(|e| e.to_string())?;
    let start = format!("_{ORIGIN}\0");
    let mut all = vec![];
    let mut rows = db.new_iter().map_err(|e| e.to_string())?;
    while let Some((key, value)) = rows.next() {
        if let Some((key, value)) = key.strip_prefix(start.as_bytes()).and_then(|k| Some((text(k)?, text(&value)?))) { all.push((key, value)); }
    }
    Ok(all)
}
/// The reader passes over damaged parts without a word, and the playlists in them would count as never made. So every checksum is looked at first.
fn whole(name: &str, file: &[u8]) -> bool {
    if name.ends_with(".ldb") || name.ends_with(".sst") { table(file, &mut |_, _| Some(())).is_some() } else if name.ends_with(".log") || name.starts_with("MANIFEST-") { log(file, &mut |_| Some(())).is_some() } else { true }
}
fn sum_fits(parts: [&[u8]; 2], sum: &[u8]) -> bool {
    let crc = !parts.iter().copied().flatten().fold(!0u32, |crc, byte| (0..8).fold(crc ^ *byte as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0x82F6_3B78 } else { c >> 1 }));
    sum == (crc.rotate_right(15).wrapping_add(0xA282_EAD8)).to_le_bytes()
}
/// Blocks of 32 KB with records of sum, length, kind and bytes. A last record that is cut off was still being written, which is normal. [each] gets every whole entry.
pub fn log(file: &[u8], each: &mut dyn FnMut(&[u8]) -> Option<()>) -> Option<()> {
    let mut entry = vec![];
    for mut block in file.chunks(32768) {
        while block.len() >= 7 {
            let end = 7 + u16::from_le_bytes([block[4], block[5]]) as usize;
            if block[..7] == [0; 7] { break; }
            if end > block.len() { return std::ptr::eq(block.as_ptr_range().end, file.as_ptr_range().end).then_some(()); }
            if !sum_fits([&block[6..7], &block[7..end]], &block[..4]) { return None; }
            // 1 is whole, 2 the first piece of an entry, 3 one in the middle, 4 the last
            if block[6] < 3 { entry.clear(); }
            entry.extend_from_slice(&block[7..end]);
            if matches!(block[6], 1 | 4) { each(&entry)?; }
            block = &block[end..];
        }
    }
    Some(())
}
pub fn number(bytes: &mut &[u8]) -> Option<usize> {
    let mut all = 0;
    for shift in (0..63).step_by(7) {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        all |= ((byte & 127) as usize) << shift;
        if byte & 128 == 0 { return Some(all); }
    }
    None
}
/// The end of the file says where the index is, and the index where every block is. [each] gets every key and value.
pub fn table(file: &[u8], each: &mut dyn FnMut(Vec<u8>, &[u8]) -> Option<()>) -> Option<()> {
    let block = |at: &mut &[u8]| {
        let (from, size) = (number(at)?, number(at)?);
        let bytes = file.get(from..from.checked_add(size)?.checked_add(5)?)?;
        let (data, end) = bytes.split_at(size);
        if !sum_fits([data, &end[..1]], &end[1..]) { return None; }
        match end[0] { 0 => Some(data.to_vec()), 1 => SnappyCompressor.decode(data.to_vec()).ok(), _ => None }
    };
    /// A key only says what differs from the one before it.
    fn rows(block: &[u8], each: &mut dyn FnMut(Vec<u8>, &[u8]) -> Option<()>) -> Option<()> {
        let marks = u32::from_le_bytes(block.get(block.len().checked_sub(4)?..)?.try_into().ok()?) as usize;
        let mut rows = block.get(..block.len().checked_sub(marks.checked_mul(4)?.checked_add(4)?)?)?;
        let mut last = vec![];
        while !rows.is_empty() {
            let (same, key, value) = (number(&mut rows)?, number(&mut rows)?, number(&mut rows)?);
            last.truncate(same);
            last.extend_from_slice(rows.get(..key)?);
            each(last.clone(), rows.get(key..key.checked_add(value)?)?)?;
            rows = &rows[key + value..];
        }
        Some(())
    }
    let mut foot = file.get(file.len().checked_sub(48)?..)?;
    (number(&mut foot)?, number(&mut foot)?);
    rows(&block(&mut foot)?, &mut |_, mut place| rows(&block(&mut place)?, each))
}
/// The first byte says how the browser wrote the letters: 0 for two bytes each, 1 for one.
fn text(bytes: &[u8]) -> Option<String> {
    match bytes.split_first()? {
        (0, rest) => Some(String::from_utf16_lossy(&rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>())),
        (1, rest) => Some(rest.iter().map(|b| *b as char).collect()),
        _ => None,
    }
}

/// False when there is something that could not be read; it is tried again at the next start.
pub fn bring(dir: &Path, store: &mut Store, scrobbler: impl FnOnce(&str)) -> bool {
    let mark = dir.join("moved-in");
    let from = dir.join("browser/EBWebView/Default/Local Storage/leveldb");
    if mark.exists() || !from.is_dir() { return true; }
    let copy = dir.join("moving");
    let found = saved(&from, &copy);
    let _ = fs::remove_dir_all(&copy);
    let Ok(found) = found else { return false };
    let mut key = None;
    for (name, value) in found {
        if name == "lastfmSessionKey" { key = Some(value); } else if store.get(&name).is_none() { store.set(&name, Some(value)); }
    }
    if let Some(key) = key.filter(|k| !k.is_empty()) { scrobbler(&key); }
    // marked only once it is all safely in the app's own file
    if !store.save() { return false; }
    let _ = fs::write(mark, "");
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// An app folder of the browser version with playlists in it. [table] moves them out of the log.
    fn old(name: &str, table: bool) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("tp-moved-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let data = dir.join("browser/EBWebView/Default/Local Storage/leveldb");
        fs::create_dir_all(&data).unwrap();
        let mut db = DB::open(&data, Options::default()).unwrap();
        for n in 0..300 { db.put(format!("_{ORIGIN}\0\u{1}key{n:03}").as_bytes(), format!("\u{1}{n}{}", "value ".repeat(60)).as_bytes()).unwrap(); }
        db.put(format!("_{ORIGIN}\0\u{1}trackerPlaylists").as_bytes(), b"\x01[1]").unwrap();
        db.flush().unwrap();
        if table { db.compact_range(b"\0", b"\xff").unwrap(); }
        db.close().unwrap();
        (dir, data)
    }
    fn bring_to(dir: &Path) -> (bool, Option<String>, bool) {
        let mut store = Store::open(dir.join("settings.json"));
        let good = bring(dir, &mut store, |_| {});
        (good, store.get("trackerPlaylists").map(String::from), dir.join("moved-in").exists())
    }
    #[test]
    fn playlists_come_along() {
        for table in [false, true] {
            let (dir, _) = old(if table { "table" } else { "log" }, table);
            assert_eq!(bring_to(&dir), (true, Some("[1]".into()), true));
        }
    }
    #[test]
    fn damage_is_not_the_same_as_empty() {
        for (ending, table) in [("log", false), ("ldb", true)] {
            let (dir, data) = old(&format!("damaged-{ending}"), table);
            let file = fs::read_dir(&data).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == ending)).max_by_key(|f| f.metadata().unwrap().len()).unwrap();
            let good = fs::read(&file).unwrap();
            assert!(good.len() > 9000, "{ending} {}", good.len());
            let mut bad = good.clone();
            bad[good.len() / 2] ^= 255;
            fs::write(&file, &bad).unwrap();
            assert_eq!(bring_to(&dir), (false, None, false));
            assert!(fs::read(&file).unwrap() == bad);
            fs::write(&file, good).unwrap();
            assert_eq!(bring_to(&dir), (true, Some("[1]".into()), true));
        }
    }
}
