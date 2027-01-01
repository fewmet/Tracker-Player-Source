//! Writes an MP4 with the encoders that are part of Windows. Runs on a thread of its own; the pictures come in one by one.

use crate::sound::Raw;
use std::{path::Path, sync::{Arc, mpsc::Receiver}};
use windows::{Win32::{Media::MediaFoundation::*, System::Com::*}, core::{GUID, HSTRING, Result}};

pub const RATE: u32 = 30;

/// The song of a video: a piece of it that fades in and out.
pub struct Track { pub raw: Arc<Raw>, pub from: f64 }
impl Track {
    /// What Windows' encoder takes: 16 bits, left and right, 44,100 or 48,000 times a second.
    fn rate(&self) -> u32 { if self.raw.rate == 44_100 { 44_100 } else { 48_000 } }
    fn sound(&self, from: u64, to: u64, seconds: f64) -> Vec<u8> {
        let (rate, raw) = (f64::from(self.rate()), &*self.raw);
        let last = raw.channels - 1;
        (from..to).flat_map(|n| {
            let now = n as f64 / rate;
            let level = (now / 0.4).min((seconds - 0.1 - now) / 1.7).clamp(0.0, 1.0) as f32;
            let place = (self.from + now) * f64::from(raw.rate);
            let (at, part) = (place as usize, place.fract() as f32);
            let one = |side: usize| { let v = |i: usize| raw.data.get(i * raw.channels + side).copied().unwrap_or(0.0); v(at) + (v(at + 1) - v(at)) * part };
            [one(0), one(last)].into_iter().flat_map(move |v| ((v * level * 32767.0).clamp(-32768.0, 32767.0) as i16).to_le_bytes())
        }).collect()
    }
}

/// Bright and colour values the way a video holds them: 12 bits a pixel, the colours of high definition.
fn video_colors(pixels: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 3 / 2];
    let (light, color) = out.split_at_mut(w * h);
    for (to, p) in light.iter_mut().zip(pixels.chunks_exact(4)) {
        let (b, g, r) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
        *to = (16 + ((11_966 * r + 40_254 * g + 4_064 * b + 32_768) >> 16)) as u8;
    }
    for y in 0..h / 2 { for x in 0..w / 2 {
        let mut sum = [0i32; 3];
        for at in [(y * 2) * w + x * 2, (y * 2) * w + x * 2 + 1, (y * 2 + 1) * w + x * 2, (y * 2 + 1) * w + x * 2 + 1] { for (n, sum) in sum.iter_mut().enumerate() { *sum += i32::from(pixels[at * 4 + n]); } }
        let [b, g, r] = sum;
        let to = y * w + x * 2;
        color[to] = (128 + ((-6_596 * r - 22_189 * g + 28_784 * b + 131_072) >> 18)) as u8;
        color[to + 1] = (128 + ((28_784 * r - 26_145 * g - 2_639 * b + 131_072) >> 18)) as u8;
    } }
    out
}

struct Writer(IMFSinkWriter);
impl Writer {
    fn kind(major: &GUID, sub: &GUID, numbers: &[(&GUID, u32)], pairs: &[(&GUID, u64)]) -> Result<IMFMediaType> {
        unsafe {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
            kind.SetGUID(&MF_MT_SUBTYPE, sub)?;
            for (key, n) in numbers { kind.SetUINT32(*key, *n)?; }
            for (key, n) in pairs { kind.SetUINT64(*key, *n)?; }
            Ok(kind)
        }
    }
    /// [start] and [long] in seconds.
    fn put(&self, stream: u32, bytes: &[u8], start: f64, long: f64) -> Result<()> {
        unsafe {
            let room = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut to = std::ptr::null_mut();
            room.Lock(&mut to, None, None)?;
            to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            room.Unlock()?;
            room.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&room)?;
            sample.SetSampleTime((start * 1e7) as i64)?;
            sample.SetSampleDuration((long * 1e7) as i64)?;
            self.0.WriteSample(stream, &sample)
        }
    }
}

/// Puts [count] pictures of [w] by [h] into the file. False when they stopped coming before that.
pub fn write(to: &Path, (w, h): (u32, u32), count: u32, bits: u32, pictures: &Receiver<Arc<Vec<u8>>>, song: Option<Track>) -> Result<bool> {
    // Wine can't write an MP4: there a test takes the pictures and the sound as they are
    #[cfg(debug_assertions)]
    if let Ok(dir) = std::env::var("TP_RAW_VIDEO") {
        use std::{fs::File, io::Write};
        let (mut film, mut sound) = (File::create(format!("{dir}/film.nv12"))?, File::create(format!("{dir}/film.pcm"))?);
        for n in 0..count {
            let Ok(pixels) = pictures.recv() else { return Ok(false) };
            film.write_all(&video_colors(&pixels, w as usize, h as usize))?;
            if let Some(song) = &song { let place = |n: u32| u64::from(n) * u64::from(song.rate()) / u64::from(RATE); sound.write_all(&song.sound(place(n), place(n + 1), f64::from(count) / f64::from(RATE)))?; }
        }
        std::fs::write(to, bits.to_string())?;
        return Ok(true);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let done = (|| {
            let out = Writer(MFCreateSinkWriterFromURL(&HSTRING::from(to), None, None)?);
            let size = u64::from(w) << 32 | u64::from(h);
            let pairs = [(&MF_MT_FRAME_SIZE, size), (&MF_MT_FRAME_RATE, u64::from(RATE) << 32 | 1), (&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)];
            // high definition's own colours, from 16 to 235
            let look = [(&MF_MT_INTERLACE_MODE, 2), (&MF_MT_VIDEO_PRIMARIES, 2), (&MF_MT_TRANSFER_FUNCTION, 5), (&MF_MT_YUV_MATRIX, 1), (&MF_MT_VIDEO_NOMINAL_RANGE, 2)];
            let coded: Vec<_> = look.iter().copied().chain([(&MF_MT_AVG_BITRATE, bits), (&MF_MT_MPEG2_PROFILE, 100)]).collect();
            let film = out.0.AddStream(&Writer::kind(&MFMediaType_Video, &MFVideoFormat_H264, &coded, &pairs)?)?;
            out.0.SetInputMediaType(film, &Writer::kind(&MFMediaType_Video, &MFVideoFormat_NV12, &look, &pairs)?, None)?;
            let song = song.map(|song| -> Result<_> {
                let rate = song.rate();
                let base = [(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16), (&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate), (&MF_MT_AUDIO_NUM_CHANNELS, 2)];
                let with = |more: &[(&'static GUID, u32)]| base.iter().chain(more).copied().collect::<Vec<_>>();
                let stream = out.0.AddStream(&Writer::kind(&MFMediaType_Audio, &MFAudioFormat_AAC, &with(&[(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000)]), &[])?)?;
                out.0.SetInputMediaType(stream, &Writer::kind(&MFMediaType_Audio, &MFAudioFormat_PCM, &with(&[(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4), (&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 4)]), &[])?, None)?;
                Ok((song, stream))
            }).transpose()?;
            out.0.BeginWriting()?;
            let long = 1.0 / f64::from(RATE);
            for n in 0..count {
                let Ok(pixels) = pictures.recv() else { return Ok(false) };
                out.put(film, &video_colors(&pixels, w as usize, h as usize), f64::from(n) * long, long)?;
                if let Some((song, stream)) = &song {
                    let place = |n: u32| u64::from(n) * u64::from(song.rate()) / u64::from(RATE);
                    out.put(*stream, &song.sound(place(n), place(n + 1), f64::from(count) * long), f64::from(n) * long, long)?;
                }
            }
            out.0.Finalize()?;
            Ok(true)
        })();
        let _ = MFShutdown();
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_of_a_video() {
        let of = |bgr: [u8; 3]| { let out = video_colors(&[bgr[0], bgr[1], bgr[2], 255].repeat(4), 2, 2); (out[0], out[4], out[5]) };
        assert_eq!((of([255; 3]), of([0; 3])), ((235, 128, 128), (16, 128, 128)));
        let (light, blue, red) = of([0, 0, 255]);
        assert!(light.abs_diff(63) < 2 && blue.abs_diff(102) < 2 && red.abs_diff(240) < 2, "{light} {blue} {red}");
    }
    #[test]
    fn the_song_fades() {
        let track = Track { raw: Arc::new(Raw { rate: 24_000, channels: 1, data: vec![0.5; 24_000 * 10] }), from: 1.0 };
        let at = |second: f64| { let n = (second * 48_000.0) as u64; let b = track.sound(n, n + 1, 6.0); assert_eq!(b[..2], b[2..]); i16::from_le_bytes([b[0], b[1]]) };
        assert_eq!((at(0.0), at(3.0), at(5.95)), (0, 16383, 0));
        assert!((at(0.2) - 8191).abs() < 5);
    }
}
