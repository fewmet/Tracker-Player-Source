//! Covers and photos: fetched and made smaller away from the drawing, kept on disk, and handed over at the size they are shown in.

use crate::{net::{Web, address, hexed}, site::sha256, store::write_whole};
use std::{collections::HashMap, fs, path::PathBuf, sync::{Arc, Condvar, Mutex}, time::{Duration, SystemTime}};
use windows::{Win32::{Graphics::Imaging::*, System::Com::*}, core::Result};

/// Colours multiplied by their alpha, in the order Windows draws them.
#[derive(Clone)]
pub struct Pixels { pub w: u32, pub h: u32, pub bytes: Vec<u8> }
pub type Wanted = (String, u32);
type Then = Box<dyn FnOnce(Option<Pixels>) + Send>;

const KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const ROOM: u64 = 400 << 20;
const BIGGEST: u64 = 25 << 20;

pub struct Pictures {
    dir: PathBuf,
    web: Arc<Web>,
    jobs: Mutex<Vec<(Wanted, Then)>>,
    more: Condvar,
}
impl Pictures {
    pub fn new(dir: PathBuf, web: Arc<Web>) -> Arc<Pictures> {
        let _ = fs::create_dir_all(&dir);
        let all = Arc::new(Pictures { dir, web, jobs: Mutex::default(), more: Condvar::new() });
        for n in 0..6 {
            let own = all.clone();
            std::thread::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                if n == 0 { own.trim(); }
                loop {
                    let mut jobs = own.jobs.lock().unwrap();
                    // the one asked for last is the one on screen
                    let ((url, size), then) = loop { match jobs.pop() { Some(job) => break job, None => jobs = own.more.wait(jobs).unwrap() } };
                    drop(jobs);
                    then(own.load(&url, size));
                }
            });
        }
        all
    }
    pub fn ask(&self, wanted: Wanted, then: impl FnOnce(Option<Pixels>) + Send + 'static) {
        self.jobs.lock().unwrap().push((wanted, Box::new(then)));
        self.more.notify_one();
    }
    /// At least [size] on its shorter side, when the picture itself is that large.
    pub fn load(&self, url: &str, size: u32) -> Option<Pixels> {
        if let Some((_, data)) = url.strip_prefix("data:").and_then(|rest| rest.split_once(";base64,")) { return decode(&from_base64(data)?, size).ok(); }
        if let Some(path) = url.strip_prefix("file:") { return decode(&fs::read(path).ok()?, size).ok(); }
        let file = self.dir.join(&hexed(&sha256(url.as_bytes()))[..32]);
        let age = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|at| SystemTime::now().duration_since(at).ok());
        if age.is_some_and(|age| age < KEEP) && let Some(found) = fs::read(&file).ok().and_then(|bytes| decode(&bytes, size).ok()) { return Some(found); }
        match self.fetch(url) {
            Some(bytes) => { let made = decode(&bytes, size).ok(); if made.is_some() { let _ = write_whole(&file, &bytes); } made }
            None => decode(&fs::read(&file).ok()?, size).ok(), // an old one is better than none
        }
    }
    fn fetch(&self, url: &str) -> Option<Vec<u8>> {
        let mut reply = self.web.agent.get(address(url)).call().ok()?;
        if reply.status().as_u16() != 200 { return None; }
        reply.body_mut().with_config().limit(BIGGEST).read_to_vec().ok()
    }
    fn trim(&self) {
        let mut files: Vec<_> = fs::read_dir(&self.dir).into_iter().flatten().flatten().filter_map(|f| { let m = f.metadata().ok()?; Some((m.modified().ok()?, m.len(), f.path())) }).collect();
        let mut used: u64 = files.iter().map(|f| f.1).sum();
        files.sort();
        for (_, size, path) in files { if used <= ROOM { break; } if fs::remove_file(path).is_ok() { used -= size; } }
    }
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut have) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for c in text.bytes().filter(|c| *c != b'=') {
        let value = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        (bits, have) = (bits << 6 | u32::from(value), have + 6);
        if have >= 8 { have -= 8; out.push((bits >> have) as u8); }
    }
    Some(out)
}

fn to_base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes.chunks(3).flat_map(|c| {
        let all = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        std::array::from_fn::<char, 4, _>(|n| if n <= c.len() { LETTERS[(all >> (18 - 6 * n) & 63) as usize].into() } else { '=' })
    }).collect()
}
pub fn png(from: &Pixels) -> Option<Vec<u8>> { coded(from, true) }
/// A picture as text, for the design. As a PNG it may be seen through; as a JPEG it is smaller.
pub fn data_url(from: &Pixels, png: bool) -> Option<String> { Some(format!("data:image/{};base64,{}", if png { "png" } else { "jpeg" }, to_base64(&coded(from, png)?))) }
fn coded(from: &Pixels, png: bool) -> Option<Vec<u8>> {
    let step = if png { 4 } else { 3 };
    let mut bytes = Vec::with_capacity(from.bytes.len());
    for p in from.bytes.chunks(4) {
        if png { let a = u32::from(p[3]); bytes.extend([0, 1, 2].map(|n| if a == 0 { 0 } else { ((u32::from(p[n]) * 255 + a / 2) / a).min(255) as u8 })); bytes.push(p[3]); } else { bytes.extend(&p[..3]); }
    }
    unsafe { (|| -> Result<Vec<u8>> {
        let maker: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let out = StructuredStorage::CreateStreamOnHGlobal(Default::default(), true)?;
        let coder = maker.CreateEncoder(if png { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg }, std::ptr::null())?;
        coder.Initialize(&out, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        coder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(from.w, from.h)?;
        let mut kind = if png { GUID_WICPixelFormat32bppBGRA } else { GUID_WICPixelFormat24bppBGR };
        frame.SetPixelFormat(&mut kind)?;
        frame.WritePixels(from.h, from.w * step, &bytes)?;
        frame.Commit()?;
        coder.Commit()?;
        let mut size = 0;
        out.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        out.Seek(0, STREAM_SEEK_SET, None)?;
        let mut all = vec![0u8; size as usize];
        out.Read(all.as_mut_ptr().cast(), size as u32, None).ok()?;
        Ok(all)
    })() }.ok()
}
/// A saved drawing, [side] wide and tall.
pub fn square(url: &str, side: u32) -> Option<Vec<u8>> {
    let made = decode(&from_base64(url.split_once(";base64,")?.1)?, side).ok()?;
    if (made.w, made.h) == (side, side) { return Some(made.bytes); }
    Some((0..side * side).flat_map(|n| { let (x, y) = (n % side * made.w / side, n / side * made.h / side); let at = (y * made.w + x) as usize * 4; [made.bytes[at], made.bytes[at + 1], made.bytes[at + 2], made.bytes[at + 3]] }).collect())
}
/// Asks for a picture and makes it small. None when nothing was picked. Not for the thread that draws.
pub fn pick(owner: isize, longest: u32, png: bool) -> std::result::Result<Option<String>, String> {
    use windows::{Win32::{Foundation::HWND, UI::Controls::Dialogs::*}, core::{PWSTR, w}};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut name = [0u16; 2048];
    #[cfg(debug_assertions)]
    let given = std::env::var("TP_PICK").ok();
    #[cfg(not(debug_assertions))]
    let given: Option<String> = None;
    let path = match given {
        Some(path) => path,
        None => {
            let mut ask = OPENFILENAMEW { lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: HWND(owner as _), lpstrFilter: w!("Pictures\0*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp;*.heic;*.avif\0All files\0*.*\0"), lpstrFile: PWSTR(name.as_mut_ptr()), nMaxFile: 2048, Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR, ..Default::default() };
            if !unsafe { GetOpenFileNameW(&mut ask) }.as_bool() { return Ok(None); }
            String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(0)])
        }
    };
    if fs::metadata(&path).map_or(0, |m| m.len()) > 30 << 20 { return Err("That picture is over 30 MB. Pick a smaller one.".into()); }
    let bytes = fs::read(&path).unwrap_or_default();
    let made = decode_with(&bytes, |w, h| f64::from(longest) / f64::from(w.max(h))).map_err(|_| "That file couldn't be opened as a picture. Try a PNG or JPG.".to_string())?;
    if bytes.starts_with(b"GIF8") && bytes.len() <= 2 << 20 { return Ok(Some(format!("data:image/gif;base64,{}", to_base64(&bytes)))); }
    data_url(&made, png).map(Some).ok_or("That file couldn't be opened as a picture. Try a PNG or JPG.".into())
}

fn decode(bytes: &[u8], size: u32) -> Result<Pixels> { decode_with(bytes, |w, h| f64::from(size) / f64::from(w.min(h))) }
fn decode_with(bytes: &[u8], part: impl Fn(u32, u32) -> f64) -> Result<Pixels> {
    unsafe {
        let maker: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = maker.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = maker.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 120_000_000 { return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG)); }
        let part = part(w, h).min(1.0);
        let small = |n: u32| ((f64::from(n) * part).round() as u32).max(1);
        let (sw, sh) = (small(w), small(h));
        let turned = maker.CreateFormatConverter()?;
        turned.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut out = vec![0; sw as usize * sh as usize * 4];
        if (sw, sh) == (w, h) { turned.CopyPixels(std::ptr::null(), sw * 4, &mut out)?; } else {
            let scaled = maker.CreateBitmapScaler()?;
            scaled.Initialize(&turned, sw, sh, WICBitmapInterpolationModeFant)?;
            scaled.CopyPixels(std::ptr::null(), sw * 4, &mut out)?;
        }
        Ok(Pixels { w: sw, h: sh, bytes: out })
    }
}

/// The cover of the song that is on, spread over the whole window: soft, and strong in colour. It is made once for each cover, so the drawing costs nothing.
pub fn blurred(cover: &Pixels) -> Pixels {
    const W: usize = 64;
    const H: usize = 40;
    let mut page: Vec<[f32; 3]> = Vec::with_capacity(W * H);
    // the middle of the cover, 1.7 times as large as the page
    let zoom = (W as f32 * 1.7 / cover.w as f32).max(H as f32 * 1.7 / cover.h as f32);
    for y in 0..H { for x in 0..W {
        let from = |at: usize, half: f32, of: u32| (((at as f32 + 0.5 - half) / zoom + of as f32 / 2.0).max(0.0) as u32).min(of - 1) as usize;
        let i = (from(y, H as f32 / 2.0, cover.h) * cover.w as usize + from(x, W as f32 / 2.0, cover.w)) * 4;
        let c = [0, 1, 2].map(|n| f32::from(cover.bytes[i + n]));
        let grey = c[0] * 0.072 + c[1] * 0.715 + c[2] * 0.213;
        page.push(c.map(|c| (grey + (c - grey) * 2.0).clamp(0.0, 255.0)));
    } }
    for _ in 0..3 {
        for (count, step, lines, next) in [(W, 1, H, W), (H, W, W, 1)] {
            for line in 0..lines {
                let row: Vec<[f32; 3]> = (0..count).map(|n| page[line * next + n * step]).collect();
                for n in 0..count {
                    let mut sum = [0f32; 3];
                    for d in -4i32..=4 { let c = row[(n as i32 + d).clamp(0, count as i32 - 1) as usize]; for k in 0..3 { sum[k] += c[k]; } }
                    page[line * next + n * step] = sum.map(|c| c / 9.0);
                }
            }
        }
    }
    Pixels { w: W as u32, h: H as u32, bytes: page.iter().flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255]).collect() }
}

/// A soft dark square, pulled to size under covers and small windows. Its edge is a quarter of its side.
pub fn shadow() -> Pixels {
    const N: usize = 64;
    let part = |at: usize| { let d = (at as f32 + 0.5).min(N as f32 - at as f32 - 0.5) / 32.0; let t = d.min(1.0); t * t * (3.0 - 2.0 * t) };
    Pixels { w: N as u32, h: N as u32, bytes: (0..N * N).flat_map(|i| [0, 0, 0, (part(i % N) * part(i / N) * 255.0) as u8]).collect() }
}

/// What is asked for and what has come, on the drawing side.
pub struct Album { pub have: HashMap<Wanted, Seen> }
pub enum Seen { Coming, Missing(std::time::Instant), Here { picture: windows::Win32::Graphics::Direct2D::ID2D1Bitmap1, since: std::time::Instant, used: u64 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn data_addresses() {
        assert_eq!(from_base64("SGVsbG8=").unwrap(), b"Hello");
        assert_eq!(from_base64("SGVsbG8h").unwrap(), b"Hello!");
        assert!(from_base64("a b").is_none());
        for text in ["", "H", "He", "Hel", "Hell"] { assert_eq!(from_base64(&to_base64(text.as_bytes())).unwrap(), text.as_bytes()); }
        assert_eq!(to_base64(b"Hello"), "SGVsbG8=");
    }
    #[test]
    fn blur_keeps_a_plain_cover_plain() {
        let page = blurred(&Pixels { w: 10, h: 10, bytes: [90, 90, 90, 255].repeat(100) });
        assert!(page.bytes.chunks(4).all(|p| p[0].abs_diff(90) < 3 && p[0] == p[2] && p[3] == 255));
        assert_eq!(page.bytes.len(), (page.w * page.h * 4) as usize);
    }
}
