//! The sound. A song plays while it still arrives, the one after it is ready before it is needed,
//! and playing goes on when headphones or speakers are plugged in or out.

use crate::{cache::{Cache, Kind}, master::Master};
use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, OggPacket, OpusDecoder, OpusHead, packet};
use std::{
    collections::HashMap,
    io::{self, Read},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Media::{Audio::*, MediaFoundation::*, Multimedia::WAVE_FORMAT_IEEE_FLOAT},
        System::{Com::*, Threading::*},
        UI::Shell::SHCreateMemStream,
    },
    core::*,
};

/// Places in an Ogg song are always counted at this rate.
const GRANULE_RATE: u32 = 48_000;
/// Sound decoded ahead of a wanted place. RFC 7845 asks for 80 ms; steady tones were still a little off after that.
const LEAD_IN: u64 = GRANULE_RATE as u64 / 5;

// ---- a song's content ----

enum Content {
    /// compressed pieces, each with its place in the song
    Opus { head: OpusHead, packets: Vec<(u64, OggPacket)> },
    /// finished sound, for the few songs that are not Ogg
    Plain(Vec<f32>),
}
#[derive(Default)]
struct Loaded {
    content: Option<Content>,
    rate: u32,
    channels: u16,
    /// where the last piece so far ends
    end: u64,
    done: bool,
    failed: bool,
}
struct Track {
    key: String,
    state: Mutex<Loaded>,
    moved: Condvar,
    dropped: AtomicBool,
}

/// Reads a song from the cache, waiting for what is still on its way.
struct Song {
    cache: Arc<Cache>,
    key: String,
    at: u64,
    piece: io::Cursor<Vec<u8>>,
}
impl Read for Song {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let n = self.piece.read(into)?;
        if n > 0 || into.is_empty() {
            return Ok(n);
        }
        let reply = self.cache.answer(Kind::Audio, &self.key, Some(&format!("bytes={}-", self.at)));
        match reply {
            Some(reply) if reply.status == 416 => Ok(0),
            Some(reply) if reply.status < 400 => {
                self.at += reply.body.len() as u64;
                self.piece = io::Cursor::new(reply.body);
                self.piece.read(into)
            }
            _ => Err(io::ErrorKind::NotConnected.into()),
        }
    }
}

impl Track {
    fn load(key: &str, from: impl Read + Send + 'static) -> Arc<Track> {
        let track = Arc::new(Track { key: key.into(), state: Mutex::default(), moved: Condvar::new(), dropped: AtomicBool::new(false) });
        let own = track.clone();
        thread::spawn(move || {
            let ok = own.fill(from).is_some();
            own.change(|s| {
                s.failed = !ok;
                s.done = ok;
            });
        });
        track
    }

    fn change(&self, change: impl FnOnce(&mut Loaded)) {
        change(&mut self.state.lock().unwrap());
        self.moved.notify_all();
    }

    /// The first bytes say what a song is. The name and type the site gives are wrong for some.
    fn fill(&self, mut from: impl Read) -> Option<()> {
        let mut first = [0; 4];
        from.read_exact(&mut first).ok()?;
        let mut from = first.chain(from);
        if &first != b"OggS" {
            // shortcut: these play once they are here whole, about one song in ten; read them piece by piece if that is ever slow
            let mut all = Vec::new();
            from.read_to_end(&mut all).ok()?;
            let (rate, channels, sound) = decode_plain(&all).ok()?;
            self.change(|s| {
                (s.rate, s.channels, s.end) = (rate, channels, sound.len() as u64 / channels as u64);
                s.content = Some(Content::Plain(sound));
            });
            return Some(());
        }
        let mut reader = OggOpusReader::new(from).ok()?;
        let head = reader.head().clone();
        self.change(|s| {
            (s.rate, s.channels) = (GRANULE_RATE, u16::from(head.channel_count).min(2));
            s.content = Some(Content::Opus { head: head.clone(), packets: Vec::new() });
        });
        let mut at = 0;
        while let Some(packet) = reader.read_packet().ok()? {
            if self.dropped.load(Relaxed) {
                return None;
            }
            let long = packet::samples_48k(&packet.data).unwrap_or(0) as u64;
            // a page may promise less than its packets hold: that is how a song ends exactly where it should
            let end = if packet.page_granule >= 0 { (packet.page_granule as u64).min(at + long) } else { at + long };
            let start = at;
            at += long;
            self.change(|s| {
                s.end = if packet.end_of_stream { end } else { at }.saturating_sub(u64::from(head.pre_skip));
                if let Some(Content::Opus { packets, .. }) = &mut s.content {
                    packets.push((start, packet));
                }
            });
        }
        Some(())
    }
}

/// MP3, MP4, WAV and FLAC, with what Windows has built in. The song keeps its own rate.
fn decode_plain(bytes: &[u8]) -> Result<(u32, u16, Vec<f32>)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(Error::from_thread)?;
        let reader = MFCreateSourceReaderFromByteStream(&MFCreateMFByteStreamOnStream(&stream)?, None)?;
        let sound = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(sound, true)?;
        let want = MFCreateMediaType()?;
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        reader.SetCurrentMediaType(sound, None, &want)?;
        let got = reader.GetCurrentMediaType(sound)?;
        let (rate, channels) = (got.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, got.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?);
        let mut out = Vec::new();
        loop {
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(sound, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut data, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut len))?;
                out.extend(std::slice::from_raw_parts(data, len as usize).as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
                buffer.Unlock()?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        if out.is_empty() || channels == 0 {
            return Err(MF_E_INVALID_STREAM_DATA.into());
        }
        // more than two channels: the front pair
        if channels > 2 {
            out = out.chunks_exact(channels as usize).flat_map(|c| [c[0], c[1]]).collect();
        }
        Ok((rate, channels.min(2) as u16, out))
    }
}

// ---- from content to sound ----

enum Got {
    Sound,
    /// not here yet
    Wait,
    End,
    Failed,
}
/// The place in one song, and the sound from there on.
struct Playing {
    track: Arc<Track>,
    /// the next sample to hand out
    at: u64,
    decoder: Option<OpusDecoder>,
    next: usize,
    /// decoded and not handed out yet, starting at sample `at`
    ready: Vec<f32>,
    used: usize,
}
impl Playing {
    fn new(track: Arc<Track>, at: u64) -> Playing {
        Playing { track, at, decoder: None, next: 0, ready: Vec::new(), used: 0 }
    }

    /// Goes to a place. Works before that part has arrived: the sound then waits for it.
    fn seek(&mut self, to: u64) {
        *self = Playing::new(self.track.clone(), to);
    }

    /// Adds sound to [out] until it holds [want] values.
    fn pull(&mut self, out: &mut Vec<f32>, want: usize) -> Got {
        let track = self.track.clone();
        loop {
            let state = track.state.lock().unwrap();
            let channels = state.channels.max(1) as usize;
            if self.used < self.ready.len() {
                let n = (want - out.len()).min(self.ready.len() - self.used);
                out.extend_from_slice(&self.ready[self.used..self.used + n]);
                self.used += n;
                self.at += (n / channels) as u64;
            }
            if out.len() >= want {
                return Got::Sound;
            }
            let end = |s: &Loaded| if s.done { Got::End } else if s.failed { Got::Failed } else { Got::Wait };
            match &state.content {
                None => return end(&state),
                Some(Content::Plain(sound)) => {
                    let from = (self.at as usize * channels).min(sound.len());
                    let n = (want - out.len()).min(sound.len() - from);
                    if n == 0 {
                        return end(&state);
                    }
                    out.extend_from_slice(&sound[from..from + n]);
                    self.at += (n / channels) as u64;
                }
                Some(Content::Opus { head, packets }) => {
                    let skip = u64::from(head.pre_skip);
                    // where the wanted sample lies, counted from the first packet
                    let place = self.at + skip;
                    if self.decoder.is_none() {
                        let from = place.saturating_sub(LEAD_IN);
                        self.next = packets.partition_point(|(at, _)| *at <= from).saturating_sub(1);
                        // the wanted place itself must be here, or the lead-in would run into nothing
                        let here = packets.last().is_some_and(|(at, _)| *at >= place) || state.done || state.failed;
                        if !here {
                            return Got::Wait;
                        }
                        let Ok(decoder) = head.decoder(GRANULE_RATE as i32) else { return Got::Failed };
                        self.decoder = Some(decoder);
                    }
                    let Some((start, packet)) = packets.get(self.next) else { return end(&state) };
                    let (start, last, data) = (*start, state.end + skip, packet.data.clone());
                    // decoding takes a moment, so the song can go on arriving meanwhile
                    drop(state);
                    self.next += 1;
                    self.ready.resize(MAX_PACKET_SAMPLES * channels, 0.0);
                    let decoded = self.decoder.as_mut().map_or(0, |d| d.decode(&data, MAX_PACKET_SAMPLES, &mut self.ready).unwrap_or(0)) as u64;
                    let from = place.saturating_sub(start).min(decoded);
                    let to = last.saturating_sub(start).min(decoded).max(from);
                    self.ready.truncate(to as usize * channels);
                    self.used = from as usize * channels;
                }
            }
        }
    }
}

// ---- the speakers ----

struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    ready: HANDLE,
    room: u32,
    device: String,
    format: (u32, u16),
    running: bool,
}
impl Output {
    fn open(devices: &IMMDeviceEnumerator, (rate, channels): (u32, u16)) -> Result<Output> {
        unsafe {
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let frame = channels * 4;
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16, nChannels: channels, nSamplesPerSec: rate, nAvgBytesPerSec: rate * frame as u32, nBlockAlign: frame, wBitsPerSample: 32, cbSize: 0 };
            // Windows fits the song to the speakers, as it does for every program
            let how = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 1_000_000, 0, &format, None)?;
            let ready = CreateEventW(None, false, false, None)?;
            client.SetEventHandle(ready)?;
            Ok(Output { room: client.GetBufferSize()?, render: client.GetService()?, client, ready, device: name(&device), format: (rate, channels), running: false })
        }
    }
    fn run(&mut self, on: bool) {
        if self.running != on {
            let _ = unsafe { if on { self.client.Start() } else { self.client.Stop() } };
            self.running = on;
        }
    }
    /// Forgets the sound that was handed over but not heard yet.
    fn clear(&mut self) {
        self.run(false);
        let _ = unsafe { self.client.Reset() };
    }
    fn waiting(&self) -> Result<u32> {
        unsafe { self.client.GetCurrentPadding() }
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        self.run(false);
        let _ = unsafe { CloseHandle(self.ready) };
    }
}
fn name(device: &IMMDevice) -> String {
    unsafe {
        device.GetId().map_or(String::new(), |id| {
            let text = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as _));
            text
        })
    }
}

// ---- what the rest of the app uses ----

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// playing, pausing, waiting or the length changed
    Changed,
    /// The song ended. Names the one after it when that already plays.
    Ended(Option<String>),
    Failed,
}
// ---- for the song editor ----

/// A whole song, left and right in turn.
pub struct Raw { pub rate: u32, pub channels: usize, pub data: Vec<f32> }
/// A piece of it: `size` samples from `start` on, heard from `at` on, with a fade at both ends.
#[derive(Clone, Copy, Debug)]
pub struct Span { pub start: u64, pub size: u64, pub at: u64, pub rise: u64, pub fall: u64 }
impl Raw {
    pub fn frames(&self) -> u64 { (self.data.len() / self.channels) as u64 }
    /// The edited sound from one place on. Where two pieces overlap both are heard.
    pub fn mix(&self, spans: &[Span], from: u64, out: &mut [f32]) {
        out.fill(0.0);
        let to = from + (out.len() / self.channels) as u64;
        for span in spans {
            let last = span.at + span.size.min(self.frames().saturating_sub(span.start));
            for at in from.max(span.at)..to.min(last) {
                let i = at - span.at;
                let mut level = if i < span.rise { i as f32 / span.rise as f32 } else { 1.0 };
                if span.size - i < span.fall { level = level.min((span.size - i) as f32 / span.fall as f32); }
                let (there, here) = ((span.start + i) as usize * self.channels, (at - from) as usize * self.channels);
                for (out, sound) in out[here..here + self.channels].iter_mut().zip(&self.data[there..]) { *out += sound * level; }
            }
        }
    }
}
/// Plays an edit before it is saved. Stops when it is dropped.
pub struct Preview { at: Arc<AtomicU64>, off: Arc<AtomicBool>, over: Arc<AtomicBool>, rate: u32 }
impl Preview {
    pub fn start(raw: Arc<Raw>, spans: Vec<Span>, from: f64, volume: f32) -> Preview {
        let rate = raw.rate;
        let preview = Preview { at: Arc::new(AtomicU64::new((from * f64::from(rate)) as u64)), off: Arc::default(), over: Arc::default(), rate };
        let (at, off, over) = (preview.at.clone(), preview.off.clone(), preview.over.clone());
        thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let _ = Preview::run(&raw, &spans, &at, &off, volume);
            over.store(true, Relaxed);
        });
        preview
    }
    fn run(raw: &Raw, spans: &[Span], heard: &AtomicU64, off: &AtomicBool, volume: f32) -> Result<()> {
        let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let mut out = Output::open(&devices, (raw.rate, raw.channels as u16))?;
        let end = spans.iter().map(|s| s.at + s.size).max().unwrap_or(0);
        let (mut at, mut block) = (heard.load(Relaxed), vec![]);
        while !off.load(Relaxed) {
            let held = out.waiting()?;
            let n = u64::from(out.room - held).min(end.saturating_sub(at));
            if n > 0 {
                block.resize(n as usize * raw.channels, 0.0);
                raw.mix(spans, at, &mut block);
                for v in &mut block { *v = (*v * volume).clamp(-1.0, 1.0); }
                unsafe { let to = out.render.GetBuffer(n as u32)?; std::ptr::copy_nonoverlapping(block.as_ptr().cast(), to, block.len() * 4); out.render.ReleaseBuffer(n as u32, 0)?; }
                at += n;
            }
            let held = u64::from(held) + n;
            heard.store(at.saturating_sub(held), Relaxed);
            if held == 0 { break; }
            out.run(true);
            unsafe { WaitForSingleObject(out.ready, 50) };
        }
        Ok(())
    }
    pub fn position(&self) -> f64 { self.at.load(Relaxed) as f64 / f64::from(self.rate) }
    pub fn is_over(&self) -> bool { self.over.load(Relaxed) }
}
impl Drop for Preview {
    fn drop(&mut self) { self.off.store(true, Relaxed); }
}

// ---- equalizer and mastering ----

pub use crate::master::{Look, Numbers};
/// Only the thread that plays touches it.
struct Engine { master: Master, rate: u32, turn: u32, song: String }
impl Engine {
    fn new() -> Engine { Engine { master: Master::new(48_000.0), rate: 48_000, turn: u32::MAX, song: String::new() } }
    fn run(&mut self, block: &mut [f32], channels: u16, rate: u32, key: &str, tone: &Tone) {
        if self.rate != rate { (self.master, self.rate, self.turn) = (Master::new(rate as f32), rate, u32::MAX); self.song.clear(); }
        let turn = tone.turn.load(Relaxed);
        if self.turn != turn { self.turn = turn; self.master.set(&tone.numbers.lock().unwrap()); }
        if self.song != key { self.song = key.into(); self.master.song(tone.known.lock().unwrap().get(key).copied()); }
        self.master.run(block, channels.max(1) as usize);
        let mut last = tone.look.lock().unwrap();
        if last.0 != key { last.0 = key.into(); }
        last.1 = self.master.look();
    }
}
struct Tone { numbers: Mutex<Numbers>, turn: AtomicU32, known: Mutex<HashMap<String, Look>>, look: Mutex<(String, Look)> }

enum Do {
    Play(Arc<Track>, f64),
    Follow(Option<Arc<Track>>),
    Run(bool),
    Seek(f64),
}
#[derive(Default)]
struct Now {
    /// in milliseconds
    at: AtomicU64,
    length: AtomicU64,
    loudness: AtomicU32,
    wanted: AtomicBool,
    waiting: AtomicBool,
}
pub struct Sound {
    cache: Arc<Cache>,
    tell: Sender<Do>,
    now: Arc<Now>,
    following: Mutex<Option<String>>,
    tone: Arc<Tone>,
    /// songs that are on this PC as a file
    own: Mutex<HashMap<String, PathBuf>>,
    /// and the ones that play the way someone edited them
    edits: Mutex<HashMap<String, PathBuf>>,
}
impl Sound {
    pub fn new(cache: Arc<Cache>, happened: impl Fn(Event) + Send + 'static) -> Sound {
        let (tell, inbox) = channel();
        let now = Arc::new(Now { loudness: AtomicU32::new(1f32.to_bits()), ..Default::default() });
        let own = now.clone();
        let tone = Arc::new(Tone { numbers: Mutex::new([0.0; 26]), turn: AtomicU32::new(0), known: Mutex::default(), look: Mutex::default() });
        let hears = tone.clone();
        thread::spawn(move || play(&inbox, &own, &happened, &hears));
        Sound { cache, tell, now, following: Mutex::default(), tone, own: Mutex::default(), edits: Mutex::default() }
    }
    pub fn tune(&self, numbers: Numbers) { *self.tone.numbers.lock().unwrap() = numbers; self.tone.turn.fetch_add(1, Relaxed); }
    /// What an earlier play measured of a song.
    pub fn know(&self, key: &str, look: Look) { self.tone.known.lock().unwrap().insert(key.into(), look); }
    pub fn look(&self) -> Option<(String, Look)> { Some(self.tone.look.lock().unwrap().clone()).filter(|l| !l.0.is_empty()) }
    pub fn keep_files(&self, files: HashMap<String, PathBuf>) { *self.own.lock().unwrap() = files; }
    /// The next song may have been made ready before it was edited.
    pub fn keep_edits(&self, files: HashMap<String, PathBuf>) { *self.edits.lock().unwrap() = files; self.follow(None); }
    /// Reads the untouched song whole. The work it gives back takes a while; None when the song can't be read.
    pub fn whole(&self, key: &str) -> impl FnOnce() -> Option<Raw> + Send + 'static {
        let track = self.original(key);
        move || {
            let (rate, channels) = {
                let mut state = track.state.lock().unwrap();
                while !state.done && !state.failed { state = track.moved.wait(state).unwrap(); }
                if state.failed { return None; }
                (state.rate, state.channels.max(1) as usize)
            };
            let mut data = Vec::new();
            loop { match Playing::pull(&mut Playing::new(track.clone(), (data.len() / channels) as u64), &mut data, usize::MAX) { Got::End => break, Got::Failed => return None, _ => {} } }
            (!data.is_empty()).then_some(Raw { rate, channels, data })
        }
    }
    /// Whether the song needs nothing from the site any more.
    pub fn is_here(&self, key: &str) -> bool { self.own.lock().unwrap().contains_key(key) || self.edits.lock().unwrap().contains_key(key) || self.cache.has_audio(key) }
    fn track(&self, key: &str) -> Arc<Track> {
        if let Some(file) = self.edits.lock().unwrap().get(key).and_then(|path| std::fs::File::open(path).ok()) { return Track::load(key, io::BufReader::new(file)); }
        self.original(key)
    }
    fn original(&self, key: &str) -> Arc<Track> {
        if let Some(file) = self.own.lock().unwrap().get(key).and_then(|path| std::fs::File::open(path).ok()) { return Track::load(key, io::BufReader::new(file)); }
        Track::load(key, Song { cache: self.cache.clone(), key: key.into(), at: 0, piece: Default::default() })
    }
    /// [key] is the song's address on the site, as `cache::classify` gives it.
    pub fn play(&self, key: &str, from: f64) {
        self.now.wanted.store(true, Relaxed);
        self.now.at.store((from * 1000.0) as u64, Relaxed);
        self.now.length.store(0, Relaxed);
        *self.following.lock().unwrap() = None;
        let _ = self.tell.send(Do::Play(self.track(key), from));
    }
    /// Gets the next song ready. Call it once the present one is here: asking for a song stops the others that are on their way.
    pub fn follow(&self, key: Option<&str>) {
        let mut now = self.following.lock().unwrap();
        if now.as_deref() != key {
            *now = key.map(Into::into);
            if let Some(key) = key {
                if !self.is_here(key) { self.cache.prefetch(key); }
            }
            let _ = self.tell.send(Do::Follow(key.map(|key| self.track(key))));
        }
    }
    pub fn pause(&self) { self.run(false) }
    pub fn resume(&self) { self.run(true) }
    fn run(&self, on: bool) {
        self.now.wanted.store(on, Relaxed);
        let _ = self.tell.send(Do::Run(on));
    }
    pub fn seek(&self, to: f64) {
        self.now.at.store((to.max(0.0) * 1000.0) as u64, Relaxed);
        let _ = self.tell.send(Do::Seek(to.max(0.0)));
    }
    pub fn set_volume(&self, to: f32) { self.now.loudness.store(to.clamp(0.0, 1.0).to_bits(), Relaxed) }
    pub fn wanted(&self) -> bool { self.now.wanted.load(Relaxed) }
    pub fn waiting(&self) -> bool { self.wanted() && self.now.waiting.load(Relaxed) }
    pub fn position(&self) -> f64 { self.now.at.load(Relaxed) as f64 / 1000.0 }
    /// 0 until the whole song is here.
    pub fn length(&self) -> f64 { self.now.length.load(Relaxed) as f64 / 1000.0 }
}

fn play(inbox: &Receiver<Do>, now: &Now, tell: &dyn Fn(Event), tone: &Tone) {
    let mut engine = Engine::new();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let Ok(devices): Result<IMMDeviceEnumerator> = (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else { return };
    let (mut song, mut after, mut output): (Option<Playing>, Option<Arc<Track>>, Option<Output>) = (None, None, None);
    let (mut looked, mut loud, mut ended, mut failed) = (Instant::now(), 0f32, false, false);
    // where a song starts, in seconds, until its rate is known
    let mut start: Option<f64> = None;
    let mut block = Vec::new();
    loop {
        // everything asked for since the last round; when nothing plays, this waits
        let idle = !now.wanted.load(Relaxed) || song.is_none() || ended || failed;
        let mut next = if idle { inbox.recv_timeout(Duration::from_millis(500)) } else { inbox.try_recv().map_err(|e| if e == TryRecvError::Empty { RecvTimeoutError::Timeout } else { RecvTimeoutError::Disconnected }) };
        loop {
            match next {
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => break,
                Ok(Do::Play(track, from)) => {
                    for old in song.take().map(|p| p.track).into_iter().chain(after.take()) { old.dropped.store(true, Relaxed); }
                    if let Some(out) = &mut output { out.clear(); }
                    (song, start, ended, failed) = (Some(Playing::new(track, 0)), Some(from), false, false);
                }
                Ok(Do::Follow(track)) => if let Some(old) = std::mem::replace(&mut after, track) { old.dropped.store(true, Relaxed); },
                Ok(Do::Seek(to)) => {
                    if let Some(out) = &mut output { out.clear(); }
                    (start, ended) = (Some(to), false);
                }
                Ok(Do::Run(on)) => {
                    if on && ended { (start, ended) = (Some(0.0), false); }
                    if !on && let Some(out) = &mut output { out.run(false); }
                    tell(Event::Changed);
                }
            }
            next = inbox.try_recv().map_err(|_| RecvTimeoutError::Timeout);
        }
        let Some(playing) = &mut song else { continue };
        let (rate, channels, length, broken) = {
            let mut state = playing.track.state.lock().unwrap();
            if state.content.is_none() && !state.failed && now.wanted.load(Relaxed) {
                state = playing.track.moved.wait_timeout(state, Duration::from_millis(50)).unwrap().0;
            }
            (state.rate, state.channels, if state.done { state.end } else { 0 }, state.failed)
        };
        if rate == 0 {
            if broken && !failed { failed = true; tell(Event::Failed); }
            if !now.waiting.swap(true, Relaxed) { tell(Event::Changed); }
            continue;
        }
        if let Some(to) = start.take() { playing.seek((to * rate as f64) as u64); }
        let length = length * 1000 / rate as u64;
        if now.length.swap(length, Relaxed) != length { tell(Event::Changed); }
        if !now.wanted.load(Relaxed) || ended || failed { continue; }

        // other headphones or speakers: Windows has a new default device, or the old one is gone
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            let default = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }.map_or(String::new(), |d| name(&d));
            if output.as_ref().is_some_and(|out| out.device != default) { output = None; }
        }
        if output.as_ref().is_none_or(|out| out.format != (rate, channels)) {
            // the end of the song before must be heard before the speakers are set up anew
            if let Some(old) = &output { while old.running && old.waiting().is_ok_and(|n| n > 0) { thread::sleep(Duration::from_millis(5)); } }
            output = None;
            // no speakers at all: the song waits for some
            match Output::open(&devices, (rate, channels)) { Ok(out) => output = Some(out), Err(_) => { thread::sleep(Duration::from_millis(200)); continue } }
        }
        let Some(out) = &mut output else { continue };
        let Ok(held) = out.waiting() else { output = None; continue };
        let room = out.room - held;
        block.clear();
        let got = playing.pull(&mut block, room as usize * channels as usize);
        let frames = block.len() as u32 / channels as u32;
        if frames > 0 {
            // the volume comes after the engine, or a quiet setting would count as a quiet song
            engine.run(&mut block, channels, rate, &playing.track.key, tone);
            // the volume moves over the length of the block, so a change makes no click
            let (goal, step) = (f32::from_bits(now.loudness.load(Relaxed)), 1.0 / block.len() as f32);
            for (n, value) in block.iter_mut().enumerate() { *value *= loud + (goal - loud) * n as f32 * step; }
            loud = goal;
            let sent = unsafe { out.render.GetBuffer(frames).and_then(|to| { std::ptr::copy_nonoverlapping(block.as_ptr().cast(), to, block.len() * 4); out.render.ReleaseBuffer(frames, 0) }) };
            if sent.is_err() {
                // the device went away with this block: play it again on the next one
                let back = playing.at.saturating_sub((held + frames) as u64);
                playing.seek(back);
                output = None;
                continue;
            }
        }
        let held = held + frames;
        now.at.store(playing.at.saturating_sub(held as u64) * 1000 / rate as u64, Relaxed);
        out.run(held > 0);
        let waits = matches!(got, Got::Wait) && held == 0;
        if now.waiting.swap(waits, Relaxed) != waits { tell(Event::Changed); }
        match got {
            Got::Sound => { unsafe { WaitForSingleObject(out.ready, 100) }; },
            Got::Wait => thread::sleep(Duration::from_millis(10)),
            Got::Failed if held == 0 => { failed = true; tell(Event::Failed); }
            Got::End if after.as_ref().is_some_and(|t| t.state.lock().unwrap().rate > 0) => {
                // the next song's sound follows in the same stream, so there is no gap between them
                playing.track.dropped.store(true, Relaxed);
                song = after.take().map(|track| Playing::new(track, 0));
                let key = song.as_ref().map(|p| p.track.key.clone());
                now.at.store(0, Relaxed);
                now.length.store(0, Relaxed);
                tell(Event::Ended(key));
            }
            Got::End if held == 0 => { ended = true; out.clear(); tell(Event::Ended(None)); }
            _ => thread::sleep(Duration::from_millis(5)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opus_pure::{Application, OggOpusWriter, OpusEncoder};

    /// Two seconds of a tone that rises, so every place in it sounds different.
    fn song() -> (Vec<u8>, usize) {
        let mut encoder = OpusEncoder::new(48_000, 2, Application::Audio).unwrap();
        let mut writer = OggOpusWriter::new(Vec::new(), OpusHead::for_encoder(&encoder, 48_000)).unwrap();
        let (mut turn, mut packet) = (0f32, vec![0; 4000]);
        for block in 0..100 {
            let sound: Vec<f32> = (0..960).flat_map(|n| { turn += (300.0 + (block * 960 + n) as f32 / 40.0) / 48_000.0 * std::f32::consts::TAU; [turn.sin() * 0.5; 2] }).collect();
            let n = encoder.encode(&sound, 960, &mut packet).unwrap();
            writer.write_packet(&packet[..n]).unwrap();
        }
        (writer.finish().unwrap(), 96_000)
    }
    fn all(playing: &mut Playing) -> Vec<f32> {
        let mut out = Vec::new();
        loop {
            match playing.pull(&mut out, usize::MAX) { Got::End => return out, Got::Failed => panic!("failed"), _ => thread::sleep(Duration::from_millis(2)) }
        }
    }

    #[test]
    fn a_seek_lands_on_the_exact_sound() {
        let (bytes, long) = song();
        let track = Track::load("a", io::Cursor::new(bytes));
        let whole = all(&mut Playing::new(track.clone(), 0));
        assert!(whole.len() / 2 <= long && whole.len() / 2 > long - 960, "{}", whole.len() / 2);
        assert_eq!(track.state.lock().unwrap().end as usize, whole.len() / 2);
        for to in [0, 1, 5000, 48_000, 90_001] {
            let mut playing = Playing::new(track.clone(), 0);
            playing.seek(to);
            let rest = all(&mut playing);
            assert_eq!(rest.len(), whole.len() - to as usize * 2);
            let off = rest.iter().zip(&whole[to as usize * 2..]).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            assert!(off < 0.02, "{to}: {off}");
        }
        assert!(all(&mut Playing::new(track, 1 << 40)).is_empty());
    }

    #[test]
    fn the_engine_leaves_sound_alone_until_it_is_on() {
        let tone = Tone { numbers: Mutex::new([0.0; 26]), turn: AtomicU32::new(0), known: Mutex::default(), look: Mutex::default() };
        let low: Vec<f32> = (0..48_000).flat_map(|n| [(n as f32 / 48_000.0 * 64.0 * std::f32::consts::TAU).sin() * 0.1; 2]).collect();
        let (mut engine, mut block) = (Engine::new(), low.clone());
        engine.run(&mut block, 2, 48_000, "a", &tone);
        assert_eq!(block, low);
        let mut numbers = [0.0; 26];
        (numbers[0], numbers[2]) = (1.0, 12.0);
        *tone.numbers.lock().unwrap() = numbers;
        tone.turn.fetch_add(1, Relaxed);
        for _ in 0..3 { block = low.clone(); engine.run(&mut block, 2, 48_000, "a", &tone); }
        let loud = |s: &[f32]| s[48_000..].iter().fold(0f32, |a, b| a.max(b.abs()));
        assert!(loud(&block) > 0.0 && (loud(&block) - loud(&low)).abs() > 0.005, "{} {}", loud(&block), loud(&low));
        assert!(tone.look.lock().unwrap().1[7] > 1.0);
    }

    #[test]
    fn what_has_not_arrived_is_waited_for() {
        let (bytes, _) = song();
        let (send, arrive) = channel::<Vec<u8>>();
        struct Slow(Receiver<Vec<u8>>, Vec<u8>);
        impl Read for Slow {
            fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
                if self.1.is_empty() { self.1 = self.0.recv().unwrap_or_default(); }
                let n = self.1.len().min(into.len());
                into[..n].copy_from_slice(&self.1[..n]);
                self.1.drain(..n);
                Ok(n)
            }
        }
        let track = Track::load("a", Slow(arrive, Vec::new()));
        send.send(bytes[..bytes.len() / 2].to_vec()).unwrap();
        thread::sleep(Duration::from_millis(100));
        let mut late = Playing::new(track.clone(), 90_000);
        assert!(matches!(late.pull(&mut Vec::new(), 100), Got::Wait));
        send.send(bytes[bytes.len() / 2..].to_vec()).unwrap();
        drop(send);
        assert!(!all(&mut late).is_empty());
    }

    #[test]
    fn other_formats_and_rubbish() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data".to_vec();
        wav.extend(88_200u32.to_le_bytes());
        wav.extend((0..44_100).flat_map(|n| ((n % 100 * 200) as i16).to_le_bytes()));
        let long = wav.len() as u32 - 8;
        wav[4..8].copy_from_slice(&long.to_le_bytes());
        let track = Track::load("w", io::Cursor::new(wav));
        let sound = all(&mut Playing::new(track.clone(), 0));
        assert_eq!((sound.len(), track.state.lock().unwrap().rate), (44_100, 44_100));
        assert!((sound[150] - 50.0 * 200.0 / 32768.0).abs() < 1e-3);
        let bad = Track::load("x", io::Cursor::new(b"<html>not a song</html>".to_vec()));
        while !bad.state.lock().unwrap().failed { thread::sleep(Duration::from_millis(5)); }
    }
}
