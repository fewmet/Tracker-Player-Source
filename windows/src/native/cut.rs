//! What the song editor works out: the parts of a song that stay, where they lie on the beat, and the finished sound.
//! From editor.js of the site. SPDX-License-Identifier: AGPL-3.0-or-later

use crate::sound::{Raw, Span};
use serde_json::{Value, json};
use std::{collections::HashMap, io::{self, Write}};

/// the shortest part, in seconds
pub const LEAST: f64 = 0.05;
/// so that a cut never clicks
const SEAM: f64 = 0.004;

/// A part while it is worked on: `a` and `b` are seconds of the file, `at` is the second of the edited song it starts at. Always kept in the order they start.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part { pub a: f64, pub b: f64, pub at: f64, pub rise: f64, pub fall: f64, pub track: usize }
impl Part {
    pub fn end(&self) -> f64 { self.at + self.b - self.a }
}
/// A part as it is kept: `gap` is the silence before it. Below zero it starts while the one before it still plays, on the other track.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Kept { pub a: f64, pub b: f64, pub rise: f64, pub fall: f64, pub gap: f64, pub track: usize }
impl Kept {
    pub fn read(raw: &Value) -> Kept { let n = |key: &str| raw[key].as_f64().unwrap_or(0.0); Kept { a: n("a"), b: n("b"), rise: n("in"), fall: n("out"), gap: n("gap"), track: usize::from(n("track") > 0.0) } }
    pub fn raw(&self) -> Value { json!({ "a": self.a, "b": self.b, "in": self.rise, "out": self.fall, "gap": self.gap, "track": self.track }) }
}

pub fn in_order(mut all: Vec<Part>) -> Vec<Part> { all.sort_by(|a, b| a.at.total_cmp(&b.at)); all }
/// What is kept: the song starts with its first part, and parts that go on where the last one ended are one.
pub fn flat(parts: &[Part]) -> Vec<Kept> {
    let mut all: Vec<Part> = vec![];
    for part in in_order(parts.to_vec()) {
        match all.iter_mut().rfind(|one| one.track == part.track) {
            Some(before) if (part.at - before.end()).abs() < 0.0005 && (part.a - before.b).abs() < 0.001 && before.fall == 0.0 && part.rise == 0.0 => (before.b, before.fall) = (part.b, part.fall),
            _ => all.push(part),
        }
    }
    (0..all.len()).map(|i| {
        let (part, gap) = (all[i], if i > 0 { all[i].at - all[i - 1].end() } else { 0.0 });
        Kept { a: part.a, b: part.b, rise: part.rise, fall: part.fall, gap: if gap.abs() > 0.0005 { gap } else { 0.0 }, track: part.track }
    }).collect()
}
/// The parts to work on again. The first one leaves room to pull a start that was cut out.
pub fn unfold(kept: &[Kept], length: f64) -> Vec<Part> {
    let mut all: Vec<Part> = vec![];
    for one in kept {
        let (a, b) = (one.a.clamp(0.0, length), one.b.clamp(0.0, length));
        if b - a < LEAST { continue; }
        let at = all.last().map_or(a, |last| last.end() + one.gap);
        all.push(Part { a, b, at, rise: one.rise, fall: one.fall, track: one.track });
    }
    if all.is_empty() { vec![Part { a: 0.0, b: length, at: 0.0, rise: 0.0, fall: 0.0, track: 0 }] } else { in_order(all) }
}
pub fn is_whole(kept: &[Kept], length: f64) -> bool { matches!(kept, [one] if one.a < 0.001 && one.b > length - 0.001 && one.rise == 0.0 && one.fall == 0.0) }
/// Whether two edits sound the same, whatever device they were made on.
pub fn same_sound(one: &[Kept], two: &[Kept]) -> bool {
    one.len() == two.len() && one.iter().zip(two).all(|(x, y)| x.track == y.track && [(x.a, y.a), (x.b, y.b), (x.rise, y.rise), (x.fall, y.fall), (x.gap, y.gap)].iter().all(|(x, y)| (x - y).abs() < 1e-6))
}
/// Whether what the account holds for a song, its parts or None for the whole song, still has to be done here. `mine` is the edit here and when it was
/// made: 0 once the account has it, None from before edits followed an account. What was changed here and not sent yet goes first.
pub fn is_new(theirs: Option<&[Kept]>, mine: Option<(&[Kept], Option<u64>)>, gone: bool) -> bool {
    if gone || mine.is_some_and(|m| m.1.unwrap_or(0) > 0) { return false; }
    match theirs { Some(theirs) => !mine.is_some_and(|m| same_sound(m.0, theirs)), None => mine.is_some() }
}
pub fn length_of(kept: &[Kept]) -> f64 { let mut at = 0.0; kept.iter().fold(0.0, |end, part| { at += part.gap + part.b - part.a; f64::max(end, at) }) }
/// Where a moment of the edited song is in the file.
pub fn to_file(kept: &[Kept], mut at: f64) -> f64 {
    for part in kept {
        at -= part.gap;
        if at < part.b - part.a { return part.a + at.max(0.0); }
        at -= part.b - part.a;
    }
    kept.last().map_or(0.0, |part| part.b)
}
/// Where a moment of the file is in the edited song. A moment that was cut is where the song goes on after it.
pub fn to_edited(kept: &[Kept], at: f64) -> f64 {
    let (mut before, mut next) = (0.0, None);
    for part in kept {
        before += part.gap;
        if at >= part.a && at < part.b { return before + at - part.a; }
        if at < part.a { next = next.or(Some(before)); }
        before += part.b - part.a;
    }
    next.unwrap_or(before)
}

/// Where each part lies in the finished sound, counted in samples.
pub fn spans(kept: &[Kept], rate: u32, length: f64) -> Vec<Span> {
    let count = |seconds: f64| (seconds * f64::from(rate)).round() as i64;
    let mut at = 0;
    kept.iter().map(|part| {
        // the fade at one end of a part, or the short one that keeps a cut from clicking
        let edge = |fade: f64, cut: bool| count((if fade > 0.0 { fade } else if cut { SEAM } else { 0.0 }).min(part.b - part.a)) as u64;
        let (start, end) = (count(part.a), count(part.b));
        let from = (at + count(part.gap)).max(0);
        at = from + end - start;
        Span { start: start as u64, size: (end - start) as u64, at: from as u64, rise: edge(part.rise, part.a > 0.001), fall: edge(part.fall, part.b < length - 0.001) }
    }).collect()
}
/// 16-bit sound without any compression. Gives how many bytes it took.
pub fn write_wav(raw: &Raw, spans: &[Span], mut to: impl Write) -> io::Result<u64> {
    let (ways, frames) = (raw.channels as u32, spans.iter().map(|s| s.at + s.size).max().unwrap_or(0));
    let bytes = frames as u32 * ways * 2;
    let mut head = Vec::from(*b"RIFF");
    head.extend((36 + bytes).to_le_bytes());
    head.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    head.extend((ways as u16).to_le_bytes());
    for n in [raw.rate, raw.rate * ways * 2] { head.extend(n.to_le_bytes()); }
    for n in [ways as u16 * 2, 16] { head.extend(n.to_le_bytes()); }
    head.extend(b"data");
    head.extend(bytes.to_le_bytes());
    to.write_all(&head)?;
    let (mut at, mut block) = (0, vec![0f32; 4096 * raw.channels]);
    while at < frames {
        let n = (frames - at).min(4096);
        let block = &mut block[..n as usize * raw.channels];
        raw.mix(spans, at, block);
        let out: Vec<u8> = block.iter().flat_map(|v| ((v * 32768.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
        to.write_all(&out)?;
        at += n;
    }
    to.flush()?;
    Ok(u64::from(bytes) + 44)
}

// ---- the beat ----

/// How much louder every thousandth of a second is than the ones before it: the hits of the drums stand out.
pub fn hits_of(raw: &Raw) -> Vec<f32> {
    let size = f64::from(raw.rate) / 1000.0;
    let mut loud = vec![0f32; (raw.frames() as f64 / size).ceil() as usize];
    for (i, both) in raw.data.chunks_exact(raw.channels).enumerate() { loud[(i as f64 / size) as usize] += both.iter().map(|v| v.abs()).sum::<f32>(); }
    let mut hits = vec![0f32; loud.len()];
    let (mut now, mut was) = (0f64, 0f64);
    for i in 20..loud.len() {
        now += f64::from(loud[i] - loud[i - 10]);
        was += f64::from(loud[i - 10] - loud[i - 20]);
        hits[i] = (now.max(0.0).ln_1p() - was.max(0.0).ln_1p()).max(0.0) as f32;
    }
    hits
}
/// How alike the hits around two moments of the file are, from 0 to 1. Everything in thousandths of a second.
fn alike(hits: &[f32], one: i64, two: i64) -> f64 {
    let long = hits.len() as i64;
    let (low, high) = ((-4000).max(-one).max(-two), 4000.min(long - one).min(long - two));
    if low >= high { return 0.0; }
    let piece = |at: i64| &hits[(at + low) as usize..(at + high) as usize];
    let (mut both, mut first, mut second) = (0f32, 0f32, 0f32);
    for (a, b) in piece(one).iter().zip(piece(two)) { both += a * b; first += a * a; second += b * b; }
    if first > 0.0 && second > 0.0 { f64::from(both) / f64::from(first * second).sqrt() } else { 0.0 }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Beat { pub size: f64, pub start: f64 }
/// The length of a beat and the moment of one, in seconds, or None for a song without a steady beat.
pub fn beat_of(hits: &[f32]) -> Option<Beat> {
    const STEP: usize = 10;
    let mut small: Vec<f32> = hits.chunks_exact(STEP).map(|c| c.iter().sum()).collect();
    if small.len() < 800 { return None; }
    let mean = small.iter().sum::<f32>() / small.len() as f32;
    for v in &mut small { *v -= mean; }
    let echo = |lag: usize| small[lag..].iter().zip(&small).map(|(a, b)| a * b).sum::<f32>() / (small.len() - lag) as f32;
    let all = echo(0);
    if all <= 0.0 { return None; }
    let echoes: Vec<f32> = (0..402).map(|lag| if lag < 32 { 0.0 } else { echo(lag) / all }).collect();
    let near = |lag: usize| echoes[lag - 1].max(echoes[lag]).max(echoes[lag + 1]);
    let (mut best, mut most) = (0, 0.0);
    for lag in 33..=100 { let score = near(lag) + near(lag * 2) + near(lag * 4); if score > most { (most, best) = (score, lag); } }
    if most / 3.0 < 0.08 { return None; }
    // the further apart two beats are, the more exact the length between them
    let mut size = (best * STEP) as f64;
    let mut far = 1.0;
    while far <= 128.0 && far * size < hits.len() as f64 / 2.0 {
        let middle = (far * size).round() as usize;
        let reach = ((size / 8.0).round().min(24.0) as usize).max(6);
        let (mut top, mut found) = (0f32, middle);
        for lag in middle - reach..=middle + reach {
            let old = |i: usize| hits[i - lag] + 0.5 * (if i > lag { hits[i - lag - 1] } else { 0.0 } + hits[i - lag + 1]);
            let sum: f32 = (lag..hits.len()).map(|i| hits[i] * old(i)).sum();
            if sum > top { (top, found) = (sum, lag); }
        }
        size = found as f64 / far;
        far *= 2.0;
    }
    let (mut start, mut top, mut first) = (0.0, 0f32, 0.0);
    while first < size {
        let (mut sum, mut at) = (0f32, first);
        while at < hits.len() as f64 - 2.0 { let i = at.round() as usize; sum += hits[i] + hits[i + 1]; at += size; }
        if sum > top { (top, start) = (sum, first); }
        first += 2.0;
    }
    Some(Beat { size: size / 1000.0, start: start / 1000.0 })
}

/// Moves parts so that they stay on the beat.
pub struct Grid { pub hits: Vec<f32>, pub beat: Option<Beat>, pub snap: bool, pub length: f64, exact: HashMap<(i64, i64), (f64, f64)> }
impl Grid {
    pub fn new(hits: Vec<f32>, beat: Option<Beat>, length: f64) -> Grid { Grid { hits, beat, snap: true, length, exact: HashMap::new() } }
    /// The beat that parts are moved to, when they are.
    pub fn on(&self) -> Option<Beat> { self.beat.filter(|_| self.snap) }
    /// Two parts are on one beat when the time between them in the song differs from that in the file by whole beats. The tempo says
    /// where that is, and where a song isn't steady, the drums around both moments of the file do. Gives the time between them and how sure that is.
    fn on_beat(&mut self, beat: Beat, there: f64, shift: f64) -> (f64, f64) {
        let count = (shift / beat.size).round();
        if count == 0.0 { return (0.0, 1.0); }
        let one = (there * 1000.0).round() as i64;
        let hits = &self.hits;
        *self.exact.entry((one, count as i64)).or_insert_with(|| {
            let (about, reach) = ((count * beat.size * 1000.0).round() as i64, ((beat.size * 125.0).round() as i64).min(40));
            let (mut score, mut best, mut grid) = (0.0, about, 0.0f64);
            for off in -reach..=reach {
                let two = one + about + off;
                let now = if two < 0 || two > hits.len() as i64 { 0.0 } else { alike(hits, one, two) };
                if now > score { (score, best) = (now, about + off); }
                if off.abs() < 3 { grid = grid.max(now); }
            }
            // in a quiet place the drums say little: then the tempo of the whole song is right
            if score > 0.5 && score > grid + 0.1 { (best as f64 / 1000.0, score) } else { (count * beat.size, grid) }
        })
    }
    pub fn snapped(&mut self, part: Part, others: &[Part]) -> Part {
        let (Some(beat), Some((after, next))) = (self.on(), beside(&part, others)) else { return part };
        let (shift, _) = self.on_beat(beat, if after { part.b } else { part.a }, part.at - part.a - (next.at - next.a));
        Part { at: (part.a + next.at - next.a + shift).max(0.0), ..part }
    }
    /// Less than [most] of silence before a part on the beat is filled with what the file has there.
    fn fill(&self, all: &mut [Part], i: usize, most: f64) {
        let Some(before) = (0..i.min(all.len())).reduce(|a, b| if all[a].end() >= all[b].end() { a } else { b }) else { return };
        let Some(gap) = all.get(i).map(|part| part.at - all[before].end()).filter(|gap| *gap > 0.0 && *gap <= most) else { return };
        if all[i].a >= gap { all[i].a -= gap; all[i].at -= gap; } else { all[before].b = (all[before].b + gap).min(self.length); }
    }
    /// Puts a part down on the others. Gives them all, and which one it became.
    pub fn dropped(&self, part: Part, others: &[Part]) -> (Vec<Part>, Option<Part>) {
        let mut next = lay(part, others, false);
        if let Some(beat) = self.on() && let Some(i) = next.iter().position(|one| *one == part) { let i = i + usize::from(beside(&part, others).is_some_and(|b| b.0)); self.fill(&mut next, i, beat.size * 1.01); }
        let found = next.iter().find(|one| one.track == part.track && (one.end() - part.end()).abs() < 0.001).copied();
        (next, found)
    }
    /// Closes the gaps between the parts.
    pub fn joined(&mut self, parts: &[Part]) -> Vec<Part> {
        let (mut all, mut by) = (vec![parts[0]], 0.0);
        for old in &parts[1..] {
            let part = Part { at: old.at + by, ..*old };
            let before = *all.iter().reduce(|a, b| if a.end() >= b.end() { a } else { b }).unwrap();
            let end = before.end();
            if part.at - end < 0.0005 { all.push(part); continue; }
            let mut best = Part { at: end, ..part };
            let beat = self.on();
            if let Some(beat) = beat {
                // the beat of the bar where the drums are most alike, no further than two beats from where the parts would touch
                let mut most = -1.0;
                for count in -2..=2 {
                    let count = f64::from(count);
                    let (shift, score) = self.on_beat(beat, part.a, end - part.a - (before.at - before.a) + count * beat.size);
                    let (start, score) = (part.a + before.at - before.a + shift, score - count.abs() * 0.02);
                    if (start - end).abs() > beat.size * 2.1 || start < before.at + LEAST || score <= most { continue; }
                    (most, best) = (score, Part { at: start, ..part });
                }
            }
            by += best.at - part.at;
            all = lay(best, &all, true);
            if let Some(i) = all.iter().position(|one| *one == best) { self.fill(&mut all, i, self.beat.map_or(0.0, |b| b.size * 2.2)); }
        }
        all
    }
}
/// The part it will sit next to: the one before it, or for the first one the one after it. The first value says whether it comes after.
fn beside(part: &Part, others: &[Part]) -> Option<(bool, Part)> {
    let (before, after) = (others.iter().rfind(|one| one.at < part.at), others.iter().find(|one| one.at >= part.at));
    match (before, after) {
        (Some(before), Some(after)) if after.at - part.end() < (part.at - before.end()).abs().min(1.0) && after.at >= part.end() => Some((true, *after)),
        (Some(before), _) => Some((false, *before)),
        (None, after) => after.map(|after| (true, *after)),
    }
}
/// Put down on the others, a part covers what is under it on its own track.
fn lay(part: Part, others: &[Part], both: bool) -> Vec<Part> {
    let (from, to) = (part.at, part.end());
    let mut out = vec![part];
    for one in others {
        if one.end() <= from || one.at >= to || (!both && one.track != part.track) { out.push(*one); continue; }
        if from - one.at >= LEAST { out.push(Part { b: one.a + from - one.at, fall: 0.0, ..*one }); }
        if one.end() - to >= LEAST { out.push(Part { a: one.a + to - one.at, at: to, rise: 0.0, ..*one }); }
    }
    in_order(out)
}
/// Leaves what lies between two moments.
pub fn between(parts: &[Part], low: f64, high: f64) -> Vec<Part> {
    parts.iter().filter(|p| p.end() > low + LEAST && p.at < high - LEAST).map(|p| { let (early, late) = ((low - p.at).max(0.0), (p.end() - high).max(0.0)); Part { a: p.a + early, at: p.at + early, b: p.b - late, ..*p } }).collect()
}
/// The silence before every part, where nothing on either track plays.
pub fn quiet(parts: &[Part]) -> Vec<f64> {
    let mut end = parts.first().map_or(0.0, |p| p.at);
    parts.iter().map(|part| { let gap = part.at - end; end = end.max(part.end()); gap.max(0.0) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn part(a: f64, b: f64, at: f64, track: usize) -> Part { Part { a, b, at, rise: 0.0, fall: 0.0, track } }
    /// 30 seconds with a drum every half second, starting at 0.1.
    fn drums() -> Raw {
        let rate = 8000;
        let data = (0..rate * 30).map(|i| { let t = (i as f32 / rate as f32 - 0.1).rem_euclid(0.5); (-t * 40.0).exp() * (t * 900.0).sin() * 0.8 }).collect();
        Raw { rate: rate as u32, channels: 1, data }
    }

    #[test]
    fn times_go_both_ways() {
        let kept = flat(&[part(10.0, 20.0, 10.0, 0), part(30.0, 40.0, 22.0, 0)]);
        assert_eq!((kept.len(), kept[1].gap, length_of(&kept)), (2, 2.0, 22.0));
        for at in [0.0, 5.0, 9.9, 12.5, 21.0] { assert!((to_edited(&kept, to_file(&kept, at)) - at).abs() < 1e-9, "{at}"); }
        assert_eq!((to_file(&kept, 99.0), to_edited(&kept, 25.0), to_edited(&kept, 50.0)), (40.0, 12.0, 22.0));
        assert_eq!(unfold(&kept, 60.0), [part(10.0, 20.0, 10.0, 0), part(30.0, 40.0, 22.0, 0)]);
        assert_eq!(Kept::read(&kept[1].raw()), kept[1]);
        // a slice alone changes nothing
        let cut = flat(&[part(0.0, 5.0, 0.0, 0), part(5.0, 60.0, 5.0, 0)]);
        assert!(is_whole(&cut, 60.0) && !is_whole(&kept, 60.0));
    }
    #[test]
    fn edits_from_other_devices() {
        let kept = flat(&[part(10.0, 20.0, 10.0, 0), part(30.0, 40.0, 22.0, 0)]);
        let faded = vec![kept[0], Kept { rise: 2.0, ..kept[1] }];
        assert!(is_new(Some(&kept), None, false) && !is_new(Some(&kept), Some((&kept, Some(0))), false) && !is_new(Some(&kept), None, true));
        assert!(is_new(Some(&faded), Some((&kept, Some(0))), false) && !is_new(Some(&faded), Some((&kept, Some(5))), false) && is_new(Some(&faded), Some((&kept, None)), false));
        assert!(is_new(None, Some((&kept, Some(0))), false) && !is_new(None, None, false) && !is_new(None, Some((&kept, Some(5))), false));
        // another device can read the file as a little longer than this one does, and a fade can be longer than its part
        let long = [Kept { a: 28.0, b: 30.2, rise: 9.0, fall: 0.0, gap: 0.0, track: 0 }];
        let (raw, mut out) = (drums(), vec![]);
        let bytes = write_wav(&raw, &spans(&long, raw.rate, 30.0), &mut out).unwrap();
        assert_eq!((bytes, out.len()), (44 + 2 * 17600, 44 + 2 * 17600));
    }
    #[test]
    fn a_part_covers_what_is_under_it() {
        let song = [part(0.0, 10.0, 0.0, 0)];
        assert_eq!(lay(part(20.0, 22.0, 4.0, 0), &song, false), [part(0.0, 4.0, 0.0, 0), part(20.0, 22.0, 4.0, 0), part(6.0, 10.0, 6.0, 0)]);
        assert_eq!(lay(part(20.0, 22.0, 4.0, 1), &song, false).len(), 2);
        assert_eq!(between(&song, 2.0, 7.0), [part(2.0, 7.0, 2.0, 0)]);
    }
    #[test]
    fn the_beat_is_found_and_kept() {
        let raw = drums();
        let hits = hits_of(&raw);
        let beat = beat_of(&hits).unwrap();
        assert!((beat.size - 0.5).abs() < 0.002, "{beat:?}");
        assert!(((beat.start - 0.1 + 0.25).rem_euclid(0.5) - 0.25).abs() < 0.02, "{beat:?}");
        assert_eq!(beat_of(&vec![0.0; 30_000]), None);
        let mut grid = Grid::new(hits, Some(beat), 30.0);
        // moved by a little over three beats, it lands on three
        let moved = grid.snapped(part(10.0, 20.0, 8.6, 0), &[part(0.0, 5.0, 0.0, 0)]);
        assert!((moved.at - 8.5).abs() < 0.01, "{moved:?}");
        let joined = grid.joined(&[part(0.0, 5.0, 0.0, 0), part(10.2, 20.0, 9.0, 0)]);
        assert!(quiet(&joined).iter().all(|gap| *gap < 0.001), "{joined:?}");
        let off = (joined[1].at - joined[1].a).rem_euclid(0.5);
        assert!(!(0.01..=0.49).contains(&off), "{joined:?}");
    }
    #[test]
    fn the_finished_sound() {
        let raw = Raw { rate: 1000, channels: 2, data: (0..4000).flat_map(|_| [0.5, -0.25]).collect() };
        let kept = flat(&[Part { fall: 1.0, ..part(0.0, 2.0, 0.0, 0) }, part(2.5, 4.0, 1.0, 1)]);
        let spans = spans(&kept, 1000, 4.0);
        let mut wav = vec![];
        assert_eq!(write_wav(&raw, &spans, &mut wav).unwrap() as usize, wav.len());
        assert_eq!((&wav[..4], wav.len()), (&b"RIFF"[..], 44 + 2500 * 4));
        let left = |frame: usize| i16::from_le_bytes([wav[44 + frame * 4], wav[45 + frame * 4]]);
        assert_eq!((left(500), left(2400)), (16384, 16384));
        assert!((i32::from(left(1500)) - 24576).abs() < 40, "{}", left(1500));
    }
}
