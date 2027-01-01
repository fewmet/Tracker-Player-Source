//! Covers that move. The still picture is always there first; when the site has a moving one for an era, it fades in over the still.
//! Windows reads the video, on a thread for each cover that can be seen. A thread only goes on when its last picture was drawn,
//! so a cover nobody sees costs nothing.

use super::{app::App, pictures::Pixels, screens::Screen, ui::Rect};
use crate::{net::{Web, address, hexed}, rules::song::{Links, moving_cover}, site::sha256, store::write_whole};
use serde_json::Value;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex}, time::{Duration, Instant}};
use windows::{Win32::{Graphics::Direct2D::ID2D1Bitmap1, Media::MediaFoundation::*, System::Com::{COINIT_MULTITHREADED, CoInitializeEx, StructuredStorage::PROPVARIANT}, System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL}, UI::{Shell::SHCreateMemStream, WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW}}}, core::{BOOL, Error, GUID, Result}};

/// Covers kept on the disk, all together.
const ROOM: u64 = 200 << 20;
/// A cover that was not seen for so long starts over.
const FORGET: Duration = Duration::from_secs(20);

enum List { Asked, Here(Links), Failed(Instant) }
#[derive(Default)]
struct Shared { next: Mutex<Option<Pixels>>, taken: Condvar }
struct One { shared: Arc<Shared>, picture: Option<ID2D1Bitmap1>, began: Instant, used: Instant }
pub struct Moving { still: bool, dir: PathBuf, lists: HashMap<String, List>, all: HashMap<(String, u32), One>, device: u32 }

impl Moving {
    pub fn new(dir: &Path) -> Moving {
        // "Animation effects" in the settings of Windows
        let mut moves = BOOL(1);
        let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut moves).cast()), Default::default()) };
        let dir = dir.join("moving");
        let own = dir.clone();
        std::thread::spawn(move || trim(&own));
        Moving { still: !moves.as_bool(), dir, lists: HashMap::new(), all: HashMap::new(), device: 0 }
    }
}
fn trim(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let mut files: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| { let m = f.metadata().ok()?; Some((m.modified().ok()?, m.len(), f.path())) }).collect();
    files.sort();
    let mut used: u64 = files.iter().map(|f| f.1).sum();
    for (_, size, path) in files { if used <= ROOM { break; } if fs::remove_file(path).is_ok() { used -= size; } }
}

impl App {
    /// Where the moving cover of an era is. Empty when it has none, or the site hasn't said yet.
    fn moving_address(&mut self, owner: &str, era: &str) -> String {
        match self.moving.lists.get(owner) {
            Some(List::Here(links)) => return moving_cover(links, era),
            Some(List::Asked) => return String::new(),
            Some(List::Failed(at)) if at.elapsed() < Duration::from_secs(30) => return String::new(),
            _ => {}
        }
        let Some(artist) = self.artists.iter().find(|a| a.key == owner) else { return String::new() };
        let (web, path, key) = (self.web.clone(), format!("/animated-covers?{}", artist.query()), owner.to_string());
        self.moving.lists.insert(key.clone(), List::Asked);
        self.away(move || web.newer(&path, |t| t.starts_with('{')).ok().flatten().or_else(|| web.saved(&path)), move |app, text| {
            let all: Option<Value> = text.and_then(|t| serde_json::from_str(&t).ok());
            app.moving.lists.insert(key, all.map_or_else(|| List::Failed(Instant::now()), |all| List::Here(Links::new(&all["covers"]))));
        });
        String::new()
    }
}
impl Screen {
    /// Over the still cover that was just drawn there.
    pub fn move_cover(&mut self, owner: &str, era: &str, at: Rect, corner: f32) {
        if self.app.moving.still || !self.ui.sees(at) { return; }
        let address = self.app.moving_address(owner, era);
        if address.is_empty() { return; }
        let (web, post, now) = (self.app.web.clone(), self.app.post.clone(), Instant::now());
        let moving = &mut self.app.moving;
        if moving.device != self.ui.device { moving.device = self.ui.device; for one in moving.all.values_mut() { one.picture = None; } }
        // they are 640 wide: a small one is made smaller before it goes to the graphics card
        let less = (640.0 / (at.w * self.ui.p.scale)).clamp(1.0, 8.0) as u32;
        let one = moving.all.entry((address.clone(), less)).or_insert_with(|| {
            let shared = Arc::<Shared>::default();
            let (own, file) = (shared.clone(), moving.dir.join(format!("{}.mp4", &hexed(&sha256(address.as_bytes()))[..32])));
            std::thread::spawn(move || {
                // the page itself comes first
                let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
                let Some(bytes) = bring(&web, &address, &file, &own) else { return };
                let _done = play(&bytes, less, &own, &|| post(Box::new(|_| {})));
                #[cfg(debug_assertions)]
                if let Err(why) = _done { println!("moving cover: {why:?}"); }
            });
            One { shared, picture: None, began: now, used: now }
        });
        one.used = now;
        if let Some(next) = one.shared.next.lock().unwrap().take() {
            one.shared.taken.notify_one();
            let first = one.picture.is_none();
            if first { one.began = now; }
            let same = one.picture.as_ref().is_some_and(|p| self.ui.p.refresh(p, next.w, next.h, &next.bytes));
            if !same { one.picture = self.ui.p.picture(next.w, next.h, &next.bytes).ok(); }
        }
        if let Some(picture) = &one.picture {
            let shown = (now - one.began).as_secs_f32() / 0.4;
            self.ui.p.image(picture, at.d(), corner, shown.min(1.0));
            self.ui.again |= shown < 1.0;
        }
    }
    pub fn tidy_moving(&mut self) { self.app.moving.all.retain(|_, one| one.used.elapsed() < FORGET); }
}

fn gone(shared: &Arc<Shared>) -> bool { Arc::strong_count(shared) == 1 }
/// The file, from the disk or the site. The site makes each one the first time it is asked for.
fn bring(web: &Web, link: &str, file: &Path, shared: &Arc<Shared>) -> Option<Vec<u8>> {
    if let Ok(bytes) = fs::read(file) && !bytes.is_empty() { return Some(bytes); }
    for _ in 0..160 {
        if gone(shared) { return None; }
        if let Ok(mut reply) = web.agent.get(address(link)).call() {
            match reply.status().as_u16() {
                200 => if let Ok(bytes) = reply.body_mut().with_config().limit(60 << 20).read_to_vec() { let _ = write_whole(file, &bytes); return Some(bytes); },
                404 => return None,
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    None
}

/// What the numbers of a picture mean.
#[derive(Clone, Copy)]
struct Colors { high: bool, full: bool }
/// A picture as Windows' decoder gives it, one pixel for every [less] by [less] of it.
fn screen_colors(from: &[u8], w: usize, h: usize, rows: usize, less: usize, colors: Colors) -> Pixels {
    let (light, color) = from.split_at(w * rows);
    let (to_w, to_h) = (w / less, h / less);
    let (rv, gu, gv, bu) = if colors.high { (1.5748, 0.1873, 0.4681, 1.8556) } else { (1.402, 0.3441, 0.7141, 1.772) };
    let (stretch, spread, low) = if colors.full { (1.0f32, 1.0f32, 0.0f32) } else { (255.0 / 219.0, 255.0 / 224.0, 16.0) };
    // whole numbers, with 16 bits behind the point
    let whole = |v: f32| (v * 65536.0) as i32;
    let (up, rv, gu, gv, bu, low) = (whole(stretch), whole(rv * spread), whole(gu * spread), whole(gv * spread), whole(bu * spread), low as i32);
    let mut bytes = Vec::with_capacity(to_w * to_h * 4);
    let n = (less * less) as i32;
    for y in 0..to_h { for x in 0..to_w {
        let mut sum = 0;
        for row in y * less..(y + 1) * less { for v in &light[row * w + x * less..][..less] { sum += i32::from(*v); } }
        let base = ((sum * 16 / n) - low * 16) * (up / 16) + 32768;
        let at = ((y * less + less / 2) / 2) * w + (x * less + less / 2) / 2 * 2;
        let (u, v) = (i32::from(color[at]) - 128, i32::from(color[at + 1]) - 128);
        let byte = |v: i32| (v >> 16).clamp(0, 255) as u8;
        bytes.extend([byte(base + bu * u), byte(base - gu * u - gv * v), byte(base + rv * v), 255]);
    } }
    Pixels { w: to_w as u32, h: to_h as u32, bytes }
}

/// Goes on until nobody wants the pictures any more.
fn play(bytes: &[u8], less: u32, shared: &Arc<Shared>, wake: &dyn Fn()) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(Error::from_thread)?;
        let reader = MFCreateSourceReaderFromByteStream(&MFCreateMFByteStreamOnStream(&stream)?, None)?;
        let film = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(film, true)?;
        let want = MFCreateMediaType()?;
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        reader.SetCurrentMediaType(film, None, &want)?;
        let shape = || -> Result<_> {
            let kind = reader.GetCurrentMediaType(film)?;
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as usize, size as u32 as usize);
            // without a word about it, small videos have the colours of old television
            let high = kind.GetUINT32(&MF_MT_YUV_MATRIX).map_or(h >= 720, |m| m == 1);
            Ok((w, h, Colors { high, full: kind.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).is_ok_and(|r| r == 1) }))
        };
        let (mut w, mut h, mut colors) = shape()?;
        let (mut start, mut any) = (Instant::now(), false);
        loop {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            reader.ReadSample(film, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 { (w, h, colors) = shape()?; }
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut data, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut len))?;
                // the rows may be filled up to a multiple of 16
                let rows = if w == 0 { 0 } else { (len as usize * 2 / 3 / w) & !1 };
                let made = (rows >= h && h > 1).then(|| screen_colors(std::slice::from_raw_parts(data, w * rows * 3 / 2), w, h, rows, less as usize, colors));
                buffer.Unlock()?;
                let made = made.ok_or(MF_E_INVALID_STREAM_DATA)?;
                any = true;
                let last = Duration::from_nanos(time.max(0) as u64 * 100);
                std::thread::sleep((start + last).saturating_duration_since(Instant::now()));
                let mut next = shared.next.lock().unwrap();
                while next.is_some() { if gone(shared) { return Ok(()); } next = shared.taken.wait_timeout(next, Duration::from_secs(1)).unwrap().0; }
                if gone(shared) { return Ok(()); }
                *next = Some(made);
                drop(next);
                // after a time out of sight it goes on where it was
                if start.elapsed() > last + Duration::from_millis(100) { start = Instant::now() - last; }
                wake();
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                if !any { return Err(MF_E_INVALID_STREAM_DATA.into()); }
                reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64))?;
                (start, any) = (Instant::now() + Duration::from_millis(33), false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_of_a_moving_cover() {
        let of = |y: u8, u: u8, v: u8, less: usize| { let from: Vec<u8> = [vec![y; 64], [u, v].repeat(16)].concat(); let p = screen_colors(&from, 8, 8, 8, less, Colors { high: true, full: false }); assert_eq!((p.w, p.bytes.len()), (8 / less as u32, 256 / less / less)); [p.bytes[0], p.bytes[1], p.bytes[2]] };
        assert_eq!((of(235, 128, 128, 1), of(16, 128, 128, 2), of(126, 128, 128, 4)), ([255; 3], [0; 3], [128; 3]));
        let [b, g, r] = of(63, 102, 240, 2);
        assert!(b < 3 && g < 3 && r > 252, "{b} {g} {r}");
    }
}
