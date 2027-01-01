//! The sound of Tracker Player: the EQ, the mastering and the levelling between songs.
//! SPDX-License-Identifier: AGPL-3.0-or-later
//!
//! The filters, the mastering styles, the band compressor, the limiter, the exciter, the width, the measuring and the
//! matching are from LabBand (https://github.com/Blueturboguy07/labband, commit 860f60c, AGPL-3.0-or-later):
//! native/core/src/bits.rs, fx.rs and lab.rs, web/packs/edit/master-sound.ts and reference.tsx.
//! LabBand's effects come from openDAW (https://github.com/andremichelle/openDAW, AGPL-3.0-or-later).
//! Changed on 2026-12-30 for Tracker Player: any sample rate; the bars, their headroom and the levelling between songs are new.
//! Changed on 2026-12-31: this is sound/master.c of the site, written in Rust. Both give the same sound, sample for sample.

/// Whether the EQ is on, its ten bars in dB, whether mastering is on, the style 0..7 (8 = as another song sounds), the intensity 0..1,
/// low, middle and high 0..1 (.5 = none), whether songs are made equally loud, and what was measured of that other song.
pub type Numbers = [f32; 26];
/// What is measured: loudness, low, middle, high, punch (dB), width 0..1, highest peak (dB), seconds of sound.
pub type Look = [f32; 8];
const BARS: usize = 1;
const MASTER: usize = 11;
const STYLE: usize = 12;
const LEVEL: usize = 13;
const KNOBS: usize = 14;
const EVEN: usize = 17;
const OTHER: usize = 18;
const LOUD: usize = 0;
const PUNCH: usize = 4;
const WIDTH: usize = 5;
const HEARD: usize = 7;

const CHUNK: usize = 64;
/// 30 minutes of 0.2 s
const BLOCKS: usize = 9000;
/// half a dB a step, from -120 dB up
const STEPS: usize = 480;
const TARGET: f32 = -11.0;
/// how fast a setting glides, a part of the way every 64 samples
const QUICK: f32 = 0.06;
const GENTLY: f32 = 0.0008;
/// seconds of a new song before it is matched to another one
const SURE: usize = 15;

fn within(x: f32, a: f32, b: f32) -> f32 { if x < a { a } else if x > b { b } else { x } }
fn most(a: f32, b: f32) -> f32 { if a > b { a } else { b } }
fn least(a: f32, b: f32) -> f32 { if a < b { a } else { b } }
fn log10(x: f32) -> f32 { f64::from(x).log10() as f32 }

/// dB to factor and back, as fast as LabBand does it
fn db(v: f32) -> f32 {
    let x = within(v * 0.1660964, -100.0, 100.0);
    let i = x.floor();
    let f = x - i;
    f32::from_bits(((i as i32 + 127) as u32) << 23) * (1.0 + f * (0.69304 + f * (0.24129 + f * (0.05233 + f * 0.01334))))
}
fn to_db(v: f32) -> f32 {
    let bits = most(v, 1e-7).to_bits();
    let e = (bits >> 23) as i32 - 127;
    let m = f32::from_bits(bits & 0x7f_ffff | 0x3f80_0000) - 1.0;
    6.0206 * (e as f32 + m * (1.4253 + m * (-0.6046 + m * 0.1793)))
}
fn slow(s: f32, rate: f32) -> f32 { if s <= 0.0 { 1.0 } else { 1.0 - (-1.0 / f64::from(s * rate)).exp() as f32 } }

#[derive(Clone, Copy, PartialEq)]
enum Kind { Low, High, Peak, LowShelf, HighShelf }
#[derive(Clone, Copy, Default)]
struct Filter { b: [f64; 3], a: [f64; 2], z: [[f64; 2]; 2], flat: bool }
impl Filter {
    fn new(kind: Kind, hz: f32, width: f32, rate: f32) -> Filter { let mut q = Filter::default(); q.shape(kind, hz, width, 0.0, rate); q }
    fn shape(&mut self, kind: Kind, hz: f32, width: f32, gain: f32, rate: f32) {
        let w = std::f64::consts::TAU * f64::from(within(hz, 10.0, rate * 0.479)) / f64::from(rate);
        let (sn, cs) = (w.sin(), w.cos());
        let al = sn / (2.0 * f64::from(width));
        let g = 10f64.powf(f64::from(gain) / 40.0);
        let k = 2.0 * g.sqrt() * al;
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::Low => ((1.0 - cs) / 2.0, 1.0 - cs, (1.0 - cs) / 2.0, 1.0 + al, -2.0 * cs, 1.0 - al),
            Kind::High => ((1.0 + cs) / 2.0, -1.0 - cs, (1.0 + cs) / 2.0, 1.0 + al, -2.0 * cs, 1.0 - al),
            Kind::Peak => (1.0 + al * g, -2.0 * cs, 1.0 - al * g, 1.0 + al / g, -2.0 * cs, 1.0 - al / g),
            Kind::LowShelf | Kind::HighShelf => {
                let s = if kind == Kind::LowShelf { 1.0 } else { -1.0 };
                (
                    g * ((g + 1.0) - s * (g - 1.0) * cs + k), s * 2.0 * g * ((g - 1.0) - s * (g + 1.0) * cs), g * ((g + 1.0) - s * (g - 1.0) * cs - k),
                    (g + 1.0) + s * (g - 1.0) * cs + k, -s * 2.0 * ((g - 1.0) + s * (g + 1.0) * cs), (g + 1.0) + s * (g - 1.0) * cs - k,
                )
            }
        };
        self.b = [b0 / a0, b1 / a0, b2 / a0];
        self.a = [a1 / a0, a2 / a0];
        self.flat = gain == 0.0 && !matches!(kind, Kind::Low | Kind::High);
    }
    #[inline(always)]
    fn pass(&mut self, side: usize, x: f32) -> f32 {
        let (x, z) = (f64::from(x), &mut self.z[side]);
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y as f32
    }
    fn stereo(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.flat && self.z.iter().flatten().all(|z| z.abs() < 1e-9) { self.z = [[0.0; 2]; 2]; return; }
        for (l, r) in l.iter_mut().zip(r) { *l = self.pass(0, *l); *r = self.pass(1, *r); }
    }
    /// Silence must end at nothing: numbers too small for the processor's fast way make it many times slower.
    fn calm(&mut self) { for z in self.z.iter_mut().flatten() { if z.abs() < 1e-25 { *z = 0.0; } } }
}
fn calm(x: &mut f32) { if x.abs() < 1e-25 { *x = 0.0; } }

/// LabBand's styles: low, middle, high (dB) and the place of the middle; more under 50 Hz; width (5 = as it is); how much the bands are squeezed;
/// dB into the limiter at light, normal and heavy; how much of the tones is left at light; and what the style does to a song, for the matching.
struct Style { eq: [f32; 4], sub: f32, wide: f32, squeeze: f32, push: [f32; 3], soft: f32, does: [f32; 5] }
impl Style {
    fn push_at(&self, level: f32) -> f32 {
        let p = &self.push;
        if level < 0.5 { p[0] + (p[1] - p[0]) * level * 2.0 } else { p[1] + (p[2] - p[1]) * (level - 0.5) * 2.0 }
    }
}
static STYLES: [Style; 8] = [
    // Universal, Fire, Clarity, Tape, Natural, Spatial, Cinematic, Punch
    Style { eq: [0.5, 0.4, 2.2, 1400.0], sub: 0.0, wide: 5.8, squeeze: 0.43, push: [-2.3, 0.6, 1.2], soft: 1.0, does: [0.1, 1.4, 1.0, 0.2, 0.0] },
    Style { eq: [2.6, -3.4, 3.1, 420.0], sub: 10.0, wide: 4.7, squeeze: 0.0, push: [-2.3, -1.5, 7.6], soft: 0.4, does: [3.3, 0.9, 0.3, 0.5, 0.0] },
    Style { eq: [-1.2, -2.4, 1.9, 1100.0], sub: 0.0, wide: 4.9, squeeze: 0.15, push: [-1.0, 0.8, 3.1], soft: 1.0, does: [-0.1, 2.7, 0.0, -0.3, 0.0] },
    Style { eq: [-0.5, 2.1, 3.4, 370.0], sub: 0.0, wide: 5.2, squeeze: 0.0, push: [-0.1, 2.0, 6.4], soft: 1.0, does: [-0.6, 3.5, 2.0, 0.4, 0.0] },
    Style { eq: [0.3, -1.8, -0.7, 2600.0], sub: 0.0, wide: 6.1, squeeze: 0.48, push: [1.0, 2.2, 10.5], soft: 1.0, does: [0.1, -0.9, 1.8, 1.0, 0.0] },
    Style { eq: [-1.7, 1.0, 2.8, 320.0], sub: 0.0, wide: 8.4, squeeze: 0.21, push: [-1.0, 0.8, 4.2], soft: 1.0, does: [-0.7, 3.2, 0.6, 0.0, 2.0] },
    Style { eq: [-1.7, -1.2, 1.1, 1100.0], sub: 0.0, wide: 5.4, squeeze: 0.17, push: [-2.0, -0.4, 1.3], soft: 1.0, does: [-0.3, 2.2, -1.3, -0.3, 0.0] },
    Style { eq: [0.3, -2.1, 7.9, 450.0], sub: 6.0, wide: 10.0, squeeze: 0.0, push: [4.8, 8.3, 20.0], soft: 1.0, does: [1.6, 6.7, 5.8, 1.8, 2.0] },
];

/// What the chain is set to. These glide, so moving a bar makes no clicks.
#[derive(Clone, Copy, Default)]
struct Goals { bars: [f32; 10], eq: [f32; 3], hz: f32, sub: f32, bite: f32, wide: f32, squeeze: f32, push: f32, air: f32, head: f32 }
impl Goals {
    fn all(&mut self) -> impl Iterator<Item = &mut f32> {
        self.bars.iter_mut().chain(&mut self.eq).chain([&mut self.hz, &mut self.sub, &mut self.bite, &mut self.wide, &mut self.squeeze, &mut self.push, &mut self.air, &mut self.head])
    }
}

#[derive(Clone, Copy, Default)]
struct Band { thr: f32, slope: f32, att: f32, rel: f32, g: f32, env: f32 }

/// What is measured of a song.
struct Measured {
    ear: [Filter; 2], lo: [Filter; 2], hi: [Filter; 2],
    sum: f32, in_sum: usize, blocks: Vec<f32>,
    e: [f64; 5], frames: f64, top: f32, highest: f32, in_top: usize, tops: [i32; STEPS], top_count: i32,
    loud: f32,
}
impl Measured {
    fn new(rate: f32) -> Measured {
        let mut ear = [Filter::default(); 2];
        ear[0].shape(Kind::HighShelf, 1500.0, 0.7, 4.0, rate);
        ear[1].shape(Kind::High, 40.0, 0.5, 0.0, rate);
        Measured {
            ear, lo: [Filter::new(Kind::Low, 220.0, 0.6, rate); 2], hi: [Filter::new(Kind::High, 4200.0, 0.6, rate); 2],
            sum: 0.0, in_sum: 0, blocks: Vec::with_capacity(BLOCKS), e: [0.0; 5], frames: 0.0, top: 0.0, highest: 1e-6, in_top: 0, tops: [0; STEPS], top_count: 0, loud: -99.0,
        }
    }
    /// gated like an ear: quiet parts do not count
    fn loudness(&self) -> f32 {
        let mean = |over: f32| { let (sum, n) = self.blocks.iter().filter(|b| **b > over).fold((0f32, 0), |(sum, n), b| (sum + b, n + 1)); (n > 0).then(|| sum / n as f32) };
        mean(1e-7).and_then(|first| mean(first * 0.1)).map_or(-99.0, |last| 10.0 * log10(most(last, 1e-10)))
    }
    fn hear(&mut self, l: &[f32], r: &[f32], rate: f32) {
        let (long, short) = ((rate * 0.2) as usize, (rate * 0.05) as usize);
        for (&l, &r) in l.iter().zip(r) {
            let [first, second] = &mut self.ear;
            let (a, b) = (second.pass(0, first.pass(0, l)), second.pass(1, first.pass(1, r)));
            self.sum += a * a + b * b;
            let (mid, side) = ((l + r) * 0.5, (l - r) * 0.5);
            let (x, y) = (self.lo[0].pass(0, mid), self.hi[0].pass(0, mid));
            let (low, high) = (self.lo[1].pass(0, x), self.hi[1].pass(0, y));
            let rest = mid - low - high;
            for (sum, x) in self.e.iter_mut().zip([low, rest, high, side, mid]) { *sum += f64::from(x * x); }
            self.top = most(self.top, most(l.abs(), r.abs()));
            self.in_sum += 1;
            if self.in_sum == long {
                if self.blocks.len() < BLOCKS { self.blocks.push(self.sum / (2 * long) as f32); self.loud = self.loudness(); }
                (self.sum, self.in_sum) = (0.0, 0);
            }
            self.in_top += 1;
            if self.in_top == short {
                self.highest = most(self.highest, self.top);
                if self.top > 0.002 { self.tops[(((20.0 * log10(self.top) + 60.0) * 4.0) as usize).min(STEPS - 1)] += 1; self.top_count += 1; }
                (self.top, self.in_top) = (0.0, 0);
            }
        }
        self.frames += l.len() as f64;
    }
    fn look(&self) -> Look {
        let n = self.frames.max(1.0);
        let (mut left, mut at) = (self.top_count * 95 / 100, 0);
        while at < STEPS - 1 && left >= self.tops[at] { left -= self.tops[at]; at += 1; }
        let part = |i: usize| 10.0 * (self.e[i] / n).max(1e-10).log10() as f32;
        [
            self.loud, part(0), part(1), part(2), (if self.top_count > 0 { (at as f32 + 0.5) / 4.0 - 60.0 } else { -60.0 }) - self.loud,
            (self.e[3] / (self.e[3] + self.e[4]).max(1e-12)) as f32, 20.0 * log10(self.highest), self.blocks.len() as f32 * 0.2,
        ]
    }
}

/// The louder bits of the high tones, for the style Tape.
struct Air { cut: [Filter; 2], half: Filter, last: [f32; 2], dc: [f32; 2], xy: [f32; 2], drive: f32, post: f32 }
impl Air {
    fn run(&mut self, sound: &mut [f32], side: usize, part: f32) {
        let tube = |x: f32| if x > 0.0 { 1.0 - f64::from(-x).exp() as f32 } else { f64::from(x * 0.8).tanh() as f32 * 0.95 };
        for s in sound {
            // LabBand sends the sound through this filter twice
            let x = self.cut[0].pass(side, *s);
            let x = self.cut[1].pass(side, x) * self.drive;
            let mid = tube((x + self.last[side]) * 0.5);
            self.last[side] = x;
            self.half.pass(side, mid);
            let y = self.half.pass(side, tube(x));
            let hp = y - self.dc[side] + 0.9985 * self.xy[side];
            (self.dc[side], self.xy[side]) = (y, hp);
            *s += hp * self.post * part;
        }
    }
}

/// LabBand's limiter for the styles: `gain` in, never over -0.5 dB out
struct Limiter { held: f32, att: f32, rel: f32 }
impl Limiter {
    fn run(&mut self, l: &mut [f32], r: &mut [f32], gain: f32) {
        let (thr, knee, slope) = (-0.7f32, 5f32, 1.0 - 1.0 / 100f32);
        let (pre, top) = (db(gain), db(thr + 0.2));
        for (l, r) in l.iter_mut().zip(r) {
            let (x, y) = (*l * pre, *r * pre);
            let over = to_db(most(x.abs(), y.abs())) - thr;
            let want = if over <= -knee / 2.0 { 0.0 } else if over >= knee / 2.0 { -over * slope } else { let d = over + knee / 2.0; -slope * d * d / (2.0 * knee) };
            self.held += (want - self.held) * if want < self.held { self.att } else { self.rel };
            let g = db(self.held);
            (*l, *r) = (within(x * g, -top, top), within(y * g, -top, top));
        }
    }
}
/// Moves a part between nothing and all, and gives how much of it is heard.
fn ramp(mix: &mut f32, on: bool, step: f32) -> f32 {
    *mix = if on { least(*mix + step, 1.0) } else { most(*mix - step, 0.0) };
    *mix * *mix * (3.0 - 2.0 * *mix)
}

pub struct Master {
    rate: f32,
    given: Numbers, told: bool, known: Look,
    now: Goals, goal: Goals, settled: bool, fresh: bool, glide: f32,
    eq_on: bool, master_on: bool, even: bool,
    /// 0..1, how much is heard
    eq_mix: f32, master_mix: f32,
    bar: [Filter; 10], tone: [Filter; 3], sub: Filter, bite: Filter, split: [[Filter; 2]; 3], keep: [[Filter; 2]; 3], side: Filter,
    band: [Band; 4], post: f32,
    air: Air, limiter: Limiter, safe: Limiter,
    gain: f32, gain_ready: bool, matched: bool,
    heard: Measured,
}
impl Master {
    pub fn new(rate: f32) -> Master {
        let cross = [200.0, 1000.0, 5000.0];
        let drive = db(10.0) * (1.0 + 30.0 / 25.0);
        let limiter = || Limiter { held: 0.0, att: slow(0.0002, rate), rel: slow(0.25, rate) };
        let mut given = [0.0; 26];
        given[LEVEL..EVEN].fill(0.5);
        Master {
            rate, given, told: false, known: Look::default(), now: Goals::default(), goal: Goals::default(), settled: false, fresh: true, glide: QUICK,
            eq_on: false, master_on: false, even: false, eq_mix: 0.0, master_mix: 0.0,
            bar: Default::default(), tone: Default::default(), sub: Default::default(), bite: Default::default(),
            split: cross.map(|hz| [Filter::new(Kind::Low, hz, 0.707, rate); 2]), keep: cross.map(|hz| [Filter::new(Kind::High, hz, 0.707, rate); 2]), side: Filter::new(Kind::Low, 400.0, 0.707, rate),
            band: Default::default(), post: 1.0,
            air: Air { cut: [Filter::new(Kind::High, 4000.0, 0.7, rate), Filter::new(Kind::High, 4000.0, 0.7, rate)], half: Filter::new(Kind::Low, 9500.0, 0.6, rate), last: [0.0; 2], dc: [0.0; 2], xy: [0.0; 2], drive, post: db(-14.0) * (0.4 + 30.0 / 100.0) / f64::from(drive).sqrt() as f32 },
            limiter: limiter(), safe: limiter(), gain: 0.0, gain_ready: false, matched: false, heard: Measured::new(rate),
        }
    }
    pub fn set(&mut self, numbers: &Numbers) { (self.given, self.told) = (*numbers, true); }
    /// Another song begins. `look` is what an earlier play measured of it.
    pub fn song(&mut self, look: Option<Look>) {
        (self.known, self.heard, self.gain_ready, self.matched, self.told) = (look.unwrap_or_default(), Measured::new(self.rate), false, false, true);
    }
    pub fn look(&self) -> Look { self.heard.look() }

    /// the settings of the chain, as LabBand's masterChain makes them
    fn aim(&mut self) {
        let s = self.given;
        let mut style = within(s[STYLE], 0.0, 8.0) as usize;
        let mut level = within(s[LEVEL], 0.0, 1.0);
        let mut knob = [s[KNOBS], s[KNOBS + 1], s[KNOBS + 2]];
        if style == 8 {
            style = 0;
            let mut own = if self.known[LOUD] != 0.0 { self.known } else { self.look() };
            self.matched = s[OTHER] != 0.0 && own[HEARD] >= SURE as f32;
            if self.matched {
                if s[EVEN] > 0.5 { own[LOUD] = s[OTHER]; } // the levelling sees to that
                let (found, more, knobs) = nearest(&own, s[OTHER..].try_into().unwrap());
                (style, level) = (found, within(more + level - 0.5, 0.0, 1.0));
                for (knob, found) in knob.iter_mut().zip(knobs) { *knob += found - 0.5; }
            }
        }
        let y = &STYLES[style];
        let k = if level < 0.5 { y.soft + (1.0 - y.soft) * level * 2.0 } else { 1.0 };
        (self.eq_on, self.master_on, self.even) = (s[0] > 0.5, s[MASTER] > 0.5, s[EVEN] > 0.5);
        let bars: [f32; 10] = std::array::from_fn(|i| within(s[BARS + i], -12.0, 12.0));
        self.goal = Goals {
            bars, head: -bars.iter().fold(0f32, |up, b| most(up, *b)) / 2.0, eq: std::array::from_fn(|i| y.eq[i] * k + (within(knob[i], 0.0, 1.0) - 0.5) * 12.0),
            hz: y.eq[3], sub: y.sub * k, bite: if style == 7 { 5.2 } else { 0.0 }, air: if style == 3 { 1.0 } else { 0.0 }, wide: y.wide, squeeze: y.squeeze, push: y.push_at(level),
        };
        self.settled = false;
    }
    fn make(&mut self) {
        const HZ: [f32; 10] = [45.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 11000.0];
        let (v, r) = (self.now, self.rate);
        for (i, bar) in self.bar.iter_mut().enumerate() {
            let (kind, width) = match i { 0 => (Kind::LowShelf, 0.707), 9 => (Kind::HighShelf, 0.707), _ => (Kind::Peak, 1.3) };
            bar.shape(kind, HZ[i], width, v.bars[i], r);
        }
        self.tone[0].shape(Kind::LowShelf, 180.0, 0.707, v.eq[0], r);
        self.tone[1].shape(Kind::Peak, v.hz, 0.7, v.eq[1], r);
        self.tone[2].shape(Kind::HighShelf, 5500.0, 0.707, v.eq[2], r);
        self.sub.shape(Kind::LowShelf, 50.0, 0.707, v.sub, r);
        self.bite.shape(Kind::Peak, 3500.0, 8.0 * 0.05f64.powf(0.75) as f32, v.bite, r);
        let q = v.squeeze;
        for (band, (thr, ratio, att)) in self.band.iter_mut().zip([(-18.0, 3.5, 25.0), (-20.0, 2.5, 25.0), (-22.0, 2.5, 8.0), (-24.0, 2.5, 8.0f32)]) {
            (band.thr, band.slope, band.att, band.rel) = (thr * q, 1.0 - 1.0 / (1.0 + (ratio - 1.0) * q), slow(att / 1000.0, r), slow(0.12, r));
        }
        self.post = db(1.5 * q);
    }
    /// Every song comes to the same loudness. Until a new song has been heard for a while, what is known of it counts only partly.
    fn level(&self) -> f32 {
        if !self.even { return 0.0; }
        if self.known[LOUD] != 0.0 { return within(TARGET - self.known[LOUD], -12.0, 12.0); }
        let s = self.heard.blocks.len() as f32 * 0.2;
        if self.heard.loud < -50.0 || s < 1.5 { return self.gain; }
        // a quiet beginning says little: hardly louder until the song is known
        within((TARGET - self.heard.loud) * (s / (s + 10.0)), -12.0, 2.0)
    }
    fn squeeze(&mut self, l: &mut [f32], r: &mut [f32]) {
        for (l, r) in l.iter_mut().zip(r) {
            let (mut rest, mut out) = ([*l, *r], [0f32; 2]);
            for (k, band) in self.band.iter_mut().enumerate() {
                let mut part = rest;
                if k < 3 { for c in 0..2 {
                    let (x, y) = (self.split[k][0].pass(c, rest[c]), self.keep[k][0].pass(c, rest[c]));
                    (part[c], rest[c]) = (self.split[k][1].pass(c, x), self.keep[k][1].pass(c, y));
                } }
                band.env = most(most(part[0].abs(), part[1].abs()), band.env * 0.9995);
                let want = -most(to_db(band.env) - band.thr, 0.0) * band.slope;
                band.g += (want - band.g) * if want < band.g { band.att } else { band.rel };
                let g = db(band.g);
                out = [out[0] + part[0] * g, out[1] + part[1] * g];
            }
            (*l, *r) = (out[0] * self.post, out[1] * self.post);
        }
    }
    fn widen(&mut self, l: &mut [f32], r: &mut [f32]) {
        let k = self.now.wide / 5.0;
        for (l, r) in l.iter_mut().zip(r) { let (mid, side) = ((*l + *r) * 0.5, (*l - *r) * 0.5 * k); (*l, *r) = (mid + side, mid - side); }
    }

    /// Works on the sound in place. With two channels, left and right take turns.
    pub fn run(&mut self, sound: &mut [f32], channels: usize) {
        if std::mem::take(&mut self.told) { self.glide = QUICK; self.aim(); }
        else if !self.matched && self.given[STYLE] > 7.5 && self.given[OTHER] != 0.0 && self.heard.blocks.len() >= SURE * 5 { self.glide = GENTLY; self.aim(); }
        let (eq, master) = (self.eq_on || self.eq_mix > 0.0, self.master_on || self.master_mix > 0.0);
        if !eq && !master { self.fresh = true; return; } // off: the file as it is
        let step = 1.0 / (self.rate * 0.03);
        for chunk in sound.chunks_mut(CHUNK * channels) {
            let n = chunk.len() / channels;
            let (mut a, mut b) = ([0f32; CHUNK], [0f32; CHUNK]);
            // a broken sample must not stay in the filters
            let whole = |x: f32| if x.is_finite() { x } else { 0.0 };
            for (i, both) in chunk.chunks_exact(channels).enumerate() { (a[i], b[i]) = (whole(both[0]), whole(both[channels - 1])); }
            let (a, b) = (&mut a[..n], &mut b[..n]);
            if !self.settled {
                self.settled = true;
                for (now, goal) in self.now.all().zip(self.goal.all()) {
                    let d = *goal - *now;
                    if self.fresh || d.abs() < 0.002 { *now = *goal; } else { *now += d * self.glide; self.settled = false; }
                }
                self.make();
            }
            self.heard.hear(a, b, self.rate);
            let (mut x, mut y) = ([0f32; CHUNK], [0f32; CHUNK]);
            let (x, y) = (&mut x[..n], &mut y[..n]);
            if eq {
                x.copy_from_slice(a); y.copy_from_slice(b);
                for bar in &mut self.bar { bar.stereo(x, y); }
                let head = db(self.now.head);
                for i in 0..n { let w = ramp(&mut self.eq_mix, self.eq_on, step); a[i] += (x[i] * head - a[i]) * w; b[i] += (y[i] * head - b[i]) * w; }
            }
            if master {
                let want = self.level();
                let known = self.known[LOUD] != 0.0;
                let far = if known { 24.0 } else { 1.5 } * n as f32 / self.rate;
                if self.fresh || (!self.gain_ready && known) { self.gain = want; } else { self.gain += within(want - self.gain, -far, far); }
                self.gain_ready = true;
                x.copy_from_slice(a); y.copy_from_slice(b);
                for tone in &mut self.tone { tone.stereo(x, y); }
                self.sub.stereo(x, y);
                self.bite.stereo(x, y);
                if self.now.air > 0.0 { self.air.run(x, 0, self.now.air); self.air.run(y, 1, self.now.air); }
                self.widen(x, y);
                self.squeeze(x, y);
                self.limiter.run(x, y, self.now.push + self.gain);
                for i in 0..n { let w = ramp(&mut self.master_mix, self.master_on, step); a[i] += (x[i] - a[i]) * w; b[i] += (y[i] - b[i]) * w; }
            }
            if eq && self.master_mix < 1.0 && self.now.head < 0.0 { // bars pulled far up must not crackle
                let w = least(-self.now.head * 2.0, 1.0);
                x.copy_from_slice(a); y.copy_from_slice(b);
                self.safe.run(x, y, 0.0);
                for i in 0..n { a[i] += (x[i] - a[i]) * w; b[i] += (y[i] - b[i]) * w; }
            }
            self.fresh = false;
            self.calm();
            for (i, both) in chunk.chunks_exact_mut(channels).enumerate() { both[0] = a[i]; both[channels - 1] = b[i]; }
        }
    }
    fn calm(&mut self) {
        let heard = &mut self.heard;
        for q in self.bar.iter_mut().chain(&mut self.tone).chain(self.split.iter_mut().flatten()).chain(self.keep.iter_mut().flatten()).chain(&mut self.air.cut)
            .chain(&mut heard.ear).chain(&mut heard.lo).chain(&mut heard.hi).chain([&mut self.sub, &mut self.bite, &mut self.side, &mut self.air.half]) { q.calm(); }
        for band in &mut self.band { calm(&mut band.env); calm(&mut band.g); }
        for x in self.air.last.iter_mut().chain(&mut self.air.dc).chain(&mut self.air.xy).chain([&mut self.limiter.held, &mut self.safe.held]) { calm(x); }
    }
}

/// The style, the intensity, and the low, middle and high that bring a song nearest to another one.
fn nearest(own: &Look, other: &Look) -> (usize, f32, [f32; 3]) {
    let (low, high) = ((other[1] - other[2]) - (own[1] - own[2]), (other[3] - other[2]) - (own[3] - own[2]));
    let (loud, flat) = (other[LOUD] - own[LOUD], own[PUNCH] - other[PUNCH]);
    let wide = within(other[WIDTH] - own[WIDTH], 0.0, 0.3) * 10.0;
    let (mut best, mut found) = (1e30, (0, 0.0, [0.5; 3]));
    for (s, y) in STYLES.iter().enumerate() { for i in 0..=10 {
        let (d, level) = (&y.does, i as f32 / 10.0);
        let more = y.push_at(level) - y.push_at(0.5);
        let mid = within(-(low - d[0] + high - d[1]) / 4.0, -3.0, 3.0);
        let need = [low + mid - d[0], mid, high + mid - d[1]];
        let mut cost = 0f32;
        for x in need { let knob = within(x, -6.0, 6.0); cost += knob * knob * 0.15 + (x - knob) * (x - knob); }
        let x = loud - d[2] - more * 0.9; cost += x * x * 0.4;
        let x = flat - d[3] - more * 0.5; cost += x * x * 0.15;
        let x = wide - d[4]; cost += x * x * 0.4;
        if cost < best { (best, found) = (cost, (s, level, need.map(|x| 0.5 + within(x, -6.0, 6.0) / 12.0))); }
    } }
    found
}
