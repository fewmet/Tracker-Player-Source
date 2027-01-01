//! The page and its scripts as one set. A copy is built into the app, so the first
//! start does not wait for the website. Newer sets are kept in one file on disk,
//! which is replaced in a single step: there is no moment with half of each.

use std::{fs, path::Path};

use crate::cache::{Fetched, Kind, ORIGIN, classify};

/// Refreshed by `Build installer.bat` before every build.
static BUILT_IN: &[u8] = include_bytes!("../assets/site.bin");

const FORMAT: &str = "tracker-player-site-1";

#[derive(Clone, PartialEq, Debug)]
pub struct Page {
    pub key: String,
    pub ctype: String,
    pub etag: String,
    pub body: Vec<u8>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Site {
    /// when the site handed this set out, by its own clock, as yyyymmddhhmmss
    at: u64,
    files: Vec<Page>,
}

impl Site {
    pub fn file(&self, key: &str) -> Option<&Page> {
        self.files.iter().find(|f| f.key == key)
    }

    /// The page with its scripts and styles written into it.
    #[cfg(any(target_os = "macos", test))]
    pub fn in_one(&self) -> Option<String> {
        let mut html = String::from_utf8(self.file("/")?.body.clone()).ok()?;
        for f in self.files.iter().filter(|f| f.key != "/") {
            let body = std::str::from_utf8(&f.body).ok()?;
            // these would end or change the tag around it, so such a file is left for the page to fetch
            if ["</script", "</style", "<!--"].iter().any(|end| body.to_ascii_lowercase().contains(end)) {
                continue;
            }
            html = if f.key.ends_with(".css") {
                html.replace(&format!("<link rel=\"stylesheet\" href=\"{}\">", f.key), &format!("<style>{body}</style>"))
            } else {
                html.replace(&format!("<script src=\"{}\"></script>", f.key), &format!("<script>{body}</script>"))
            };
        }
        Some(html)
    }

    /// The set on disk, unless the one built into the app is newer or the file is damaged.
    pub fn newest(saved: &Path) -> Option<Site> {
        let built_in = Site::unpack(BUILT_IN);
        let saved = fs::read(saved).ok().and_then(|bytes| Site::unpack(&bytes));
        [built_in, saved].into_iter().flatten().max_by_key(|site| site.at)
    }

    /// Gets the page and everything it links to. None when nothing changed or anything at all is off.
    pub fn download(have: Option<&Site>, fetch: impl Fn(&str, &str) -> Option<Fetched>) -> Option<Site> {
        let get = |key: &str| {
            let old = have.and_then(|site| site.file(key));
            let got = fetch(key, old.map_or("", |f| &f.etag))?;
            let page = match (got.status, old) {
                (304, Some(old)) => old.clone(),
                (200, _) => Page { key: key.into(), ctype: got.ctype, etag: got.etag, body: got.body },
                _ => return None,
            };
            looks_right(&page).then_some((page, got.date))
        };

        let (page, date) = get("/")?;
        let at = stamp(&date)?;
        let links = linked_files(&String::from_utf8_lossy(&page.body));
        let mut files = vec![page];
        for key in links {
            files.push(get(&key)?.0);
        }
        if have.is_some_and(|site| site.files == files) {
            return None;
        }
        // the site may have been changed halfway through: only a set that is still whole afterwards counts
        let same = |f: &Page| fetch(&f.key, &f.etag).is_some_and(|now| now.status == 304 || (now.status == 200 && now.body == f.body));
        files.iter().all(same).then_some(Site { at, files })
    }

    pub fn save(&self, to: &Path) -> std::io::Result<()> {
        let part = to.with_extension("new");
        fs::write(&part, self.pack())?;
        fs::rename(part, to)
    }

    fn pack(&self) -> Vec<u8> {
        let mut out = format!("{FORMAT}\t{}\n", self.at).into_bytes();
        for f in &self.files {
            out.extend(format!("{}\t{}\t{}\t{}\n", f.key, f.ctype, f.etag, f.body.len()).bytes());
            out.extend(&f.body);
        }
        let sum = sha256(&out);
        out.extend(sum);
        out
    }

    fn unpack(bytes: &[u8]) -> Option<Site> {
        let (mut rest, sum) = bytes.split_at_checked(bytes.len().checked_sub(32)?)?;
        if sha256(rest) != sum {
            return None;
        }
        let line = |rest: &mut &[u8]| {
            let (line, after) = rest.split_at_checked(rest.iter().position(|b| *b == b'\n')?)?;
            *rest = &after[1..];
            Some(std::str::from_utf8(line).ok()?.split('\t').map(String::from).collect::<Vec<_>>())
        };
        let head = line(&mut rest)?;
        let at = head.get(1).filter(|_| head[0] == FORMAT)?.parse().ok()?;
        let mut files = Vec::new();
        while !rest.is_empty() {
            let [key, ctype, etag, len] = <[String; 4]>::try_from(line(&mut rest)?).ok()?;
            let (body, after) = rest.split_at_checked(len.parse().ok()?)?;
            files.push(Page { key, ctype, etag, body: body.into() });
            rest = after;
        }
        Some(Site { at, files })
    }
}

/// An error page or half an answer must not end up in a set.
fn looks_right(f: &Page) -> bool {
    let is = |ctype: &str| f.ctype.contains(ctype) && !f.body.is_empty();
    if f.key == "/" {
        is("text/html") && f.body.windows(7).any(|w| w == b"</html>")
    } else if f.key.ends_with(".css") {
        is("text/css")
    } else {
        is("javascript")
    }
}

/// The page's own scripts and styles, as in `src="/customize.js"`.
fn linked_files(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tag in ["<script src=\"", "<link rel=\"stylesheet\" href=\""] {
        for piece in html.split(tag).skip(1) {
            let link = piece.split('"').next().unwrap_or("");
            if let Some((Kind::Shell, key)) = classify(&format!("{ORIGIN}{link}"))
                && key != "/"
            {
                out.push(key);
            }
        }
    }
    out
}

/// `Tue, 29 Dec 2026 09:27:08 GMT` as 20261229092708, so later is always larger.
fn stamp(date: &str) -> Option<u64> {
    let parts: Vec<&str> = date.split([' ', ':']).collect();
    let [_, day, month, year, hour, minute, second, "GMT"] = parts[..] else { return None };
    let month = "JanFebMarAprMayJunJulAugSepOctNovDec".find(month)? / 3 + 1;
    format!("{year}{month:02}{day}{hour}{minute}{second}").parse().ok()
}

#[cfg(target_os = "macos")]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    // part of macOS itself
    unsafe extern "C" {
        fn CC_SHA256(data: *const u8, len: u32, out: *mut u8) -> *mut u8;
    }
    let mut out = [0; 32];
    let len = bytes.len().try_into().expect("nothing here is over 4 GB");
    unsafe { CC_SHA256(bytes.as_ptr(), len, out.as_mut_ptr()) };
    out
}

#[cfg(windows)]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0; 32];
    let result = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) };
    assert!(result.is_ok(), "Windows could not work out a SHA-256");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn page(key: &str, etag: &str, body: &str) -> Page {
        let ctype = if key == "/" { "text/html" } else if key.ends_with("css") { "text/css" } else { "text/javascript" };
        Page { key: key.into(), ctype: ctype.into(), etag: etag.into(), body: body.into() }
    }

    fn version(n: u32) -> Site {
        let html = format!("<script src=\"/a.js\"></script><link rel=\"stylesheet\" href=\"/b.css\">{n}</html>");
        let e = n.to_string();
        Site { at: 20261229092700 + n as u64, files: vec![page("/", &e, &html), page("/a.js", &e, &e), page("/b.css", "same", "x")] }
    }

    /// Answers like the site does while `now` is what it is serving.
    fn serve(now: &Site, key: &str, etag: &str) -> Option<Fetched> {
        let date = format!("Tue, 29 Dec 2026 09:27:{:02} GMT", now.at % 100);
        let f = now.file(key)?;
        let status = if f.etag == etag { 304 } else { 200 };
        let body = if status == 304 { Vec::new() } else { f.body.clone() };
        Some(Fetched { status, ctype: f.ctype.clone(), etag: f.etag.clone(), date, body })
    }

    #[test]
    fn a_new_set_arrives_whole() {
        let (old, new) = (version(1), version(2));
        assert_eq!(Site::download(None, |k, e| serve(&new, k, e)), Some(new.clone()));
        assert_eq!(Site::download(Some(&old), |k, e| serve(&new, k, e)), Some(new.clone()));
        assert_eq!(Site::download(Some(&new), |k, e| serve(&new, k, e)), None, "nothing changed");
    }

    #[test]
    fn a_set_with_anything_wrong_is_dropped() {
        let (old, new, before) = (version(1), version(2), version(3));
        // the site changes after any number of answers: never a set made of both
        for switch in 1..6 {
            let count = RefCell::new(0);
            let got = Site::download(Some(&old), |k, e| {
                *count.borrow_mut() += 1;
                serve(if *count.borrow() > switch { &new } else { &before }, k, e)
            });
            assert!(got.is_none_or(|got| got.files == new.files || got.files == before.files), "switch {switch}");
        }
        let broken = |change: fn(&mut Fetched)| {
            Site::download(Some(&old), |k, e| {
                let mut got = serve(&new, k, e)?;
                if k == "/a.js" { change(&mut got) }
                Some(got)
            })
        };
        assert_eq!(broken(|f| f.status = 500), None);
        assert_eq!(broken(|f| f.body.clear()), None);
        assert_eq!(broken(|f| f.ctype = "text/html".into()), None);
        assert_eq!(Site::download(Some(&old), |k, e| if k == "/b.css" { None } else { serve(&new, k, e) }), None);
        assert_eq!(Site::download(None, |k, e| {
            let mut got = serve(&new, k, e)?;
            got.body.truncate(20);
            Some(got)
        }), None, "half a page");
    }

    #[test]
    fn a_damaged_file_is_not_used() {
        let whole = version(1).pack();
        assert_eq!(Site::unpack(&whole), Some(version(1)));
        for cut in [0, 10, 31, 32, 60, whole.len() - 1] {
            assert_eq!(Site::unpack(&whole[..cut]), None, "{cut}");
        }
        let mut changed = whole;
        changed[60] ^= 1;
        assert_eq!(Site::unpack(&changed), None);
    }

    #[test]
    fn the_newer_of_disk_and_app_wins() {
        let built_in = Site::unpack(BUILT_IN).expect("run `Build installer.bat` once to fetch the page");
        for key in linked_files(&String::from_utf8_lossy(&built_in.file("/").unwrap().body)) {
            assert!(built_in.file(&key).is_some(), "{key} is missing");
        }
        let path = std::env::temp_dir().join(format!("tp-site-{}.bin", std::process::id()));
        assert!(Site::newest(&path).unwrap() == built_in, "nothing on disk");
        for (at, wins) in [(1, false), (99991231000000, true)] {
            let saved = Site { at, ..version(1) };
            saved.save(&path).unwrap();
            assert_eq!(Site::newest(&path).unwrap() == saved, wins);
        }
        fs::write(&path, "half a fi").unwrap();
        assert!(Site::newest(&path).unwrap() == built_in, "damaged");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn one_page_with_everything_in_it() {
        let one = Site::unpack(BUILT_IN).unwrap().in_one().unwrap();
        assert_eq!(linked_files(&one), Vec::<String>::new(), "still fetched one by one");
        let mut set = version(1);
        assert_eq!(set.in_one().unwrap(), "<script>1</script><style>x</style>1</html>");
        set.files[1].body = b"'</SCRIPT>'".into();
        assert_eq!(linked_files(&set.in_one().unwrap()), ["/a.js"]);
    }

    #[test]
    fn checksums() {
        let hex: String = sha256(b"abc").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn dates() {
        assert_eq!(stamp("Tue, 29 Dec 2026 09:27:08 GMT"), Some(20261229092708));
        assert!(stamp("Fri, 01 Jan 2027 00:00:00 GMT") > stamp("Thu, 31 Dec 2026 23:59:59 GMT"));
        assert_eq!(stamp(""), None);
    }

    /// Not a check: `Build installer.bat` runs this to put the site's current page into the app.
    #[test]
    #[ignore]
    fn fetch_the_page_for_the_app() {
        let dir = std::env::temp_dir().join(format!("tp-fetch-{}", std::process::id()));
        let cache = crate::cache::Cache::new(dir.clone(), |_| {});
        let site = Site::download(None, |key, etag| cache.fetch(key, etag)).expect("the site did not give a whole page");
        site.save(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/site.bin"))).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
