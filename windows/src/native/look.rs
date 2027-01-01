//! The site's colours: those of each tracker, or the listener's own.

use crate::{paint::Ink, rules::design::{Colors, blend, ink_on, readable, rgb}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub bg: u32,
    pub sheet: u32,
    pub accent: u32,
    pub bright: u32,
    pub text: u32,
    /// on top of the accent
    pub ink: u32,
    pub raised: u32,
    /// the bar along the bottom
    pub chrome: u32,
    /// small windows over the page
    pub dialog: u32,
    /// the listener's own colours are on
    pub own: bool,
}
pub const RED: Ink = Ink(0xFF6B6B, 1.0);
pub const PINK: Ink = Ink(0xFF5C7A, 1.0);

const KNOWN: [(&str, [u32; 9]); 12] = [
    ("green", [0x050906, 0x101610, 0x4CE364, 0x6BFF7C, 0xF4FFF6, 0x04140A, 0x1A211B, 0x0A100B, 0x262D27]),
    ("mono", [0x080808, 0x121212, 0xC9C9C9, 0xFFFFFF, 0xF2F2F2, 0x0A0A0A, 0x1A1A1A, 0x0B0B0B, 0x222222]),
    ("violet", [0x0A0710, 0x141021, 0xC08CFF, 0xE0C4FF, 0xF6F0FF, 0x12061F, 0x1E162C, 0x0E0A16, 0x2C223C]),
    ("crimson", [0x0C0505, 0x160A0A, 0xFF5A5F, 0xFF8A8E, 0xFFF2F2, 0x1A0304, 0x221010, 0x100808, 0x301A1A]),
    ("amber", [0x0D0A04, 0x171208, 0xFFB32E, 0xFFCD6B, 0xFFF8EC, 0x1C1200, 0x241C0E, 0x120E06, 0x322816]),
    ("ice", [0x04090D, 0x0C151B, 0x5CC8FF, 0x9ADCFF, 0xEEF8FF, 0x03151F, 0x16222C, 0x0A1218, 0x20303C]),
    ("sand", [0x0B0906, 0x161310, 0xD9C39A, 0xF0E2C4, 0xF8F3EA, 0x171208, 0x28231C, 0x14110D, 0x363028]),
    ("indigo", [0x06070F, 0x101324, 0x8E9BFF, 0xBCC4FF, 0xEEF0FF, 0x080B1C, 0x1C2036, 0x0E101E, 0x282C44]),
    ("aqua", [0x030B0B, 0x0B1717, 0x4FE0D0, 0x8EF0E5, 0xEEFFFC, 0x02201C, 0x142624, 0x081414, 0x1E3432]),
    ("magenta", [0x0C0610, 0x180C1E, 0xF45CE0, 0xFF9BEE, 0xFDEFFF, 0x2C0526, 0x2A1432, 0x150B1B, 0x3A1C44]),
    ("copper", [0x0D0705, 0x1A100B, 0xFF8A3D, 0xFFB07A, 0xFFF3EA, 0x2A1004, 0x2C180E, 0x160D09, 0x3C2214]),
    ("rose", [0x0D0509, 0x1A0D13, 0xFF6F9C, 0xFFA3BF, 0xFFF0F4, 0x2A0713, 0x2A141E, 0x160A10, 0x3A1C28]),
];

pub fn number(hex: &str) -> u32 { rgb(hex).iter().fold(0, |all, part| all << 8 | *part as u32) }

impl Look {
    fn set(c: [u32; 9]) -> Look { Look { bg: c[0], sheet: c[1], accent: c[2], bright: c[3], text: c[4], ink: c[5], raised: c[6], chrome: c[7], dialog: c[8], own: false } }
    pub fn green() -> Look { Look::set(KNOWN[0].1) }
    pub fn picked(colors: &Colors) -> Look {
        let c = readable(colors);
        let mixed = |a: &str, b: &str, part| number(&blend(a, b, part));
        Look { bg: number(&c.bg), sheet: number(&c.panel), accent: number(&c.accent), bright: mixed(&c.accent, "#ffffff", 0.35), text: number(&c.text), ink: number(ink_on(&c.accent)),
            raised: mixed(&c.panel, &c.text, 0.08), chrome: mixed(&c.bg, &c.panel, 0.6), dialog: mixed(&c.panel, &c.text, 0.12), own: true }
    }
    /// A tracker's own colour wins over its theme.
    pub fn of(theme: &str, accent: &str) -> Look {
        let hex = accent.trim_start_matches('#');
        let Some(value) = (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten() else {
            return KNOWN.iter().find(|k| k.0 == theme).map_or(Look::green(), |k| Look::set(k.1));
        };
        let [r, g, b] = [16, 8, 0].map(|shift| (value >> shift & 255) as f64 / 255.0);
        let (top, low) = (r.max(g).max(b), r.min(g).min(b));
        let (gap, light) = (top - low, (top + low) / 2.0);
        let hue = if gap == 0.0 { 0.0 } else if top == r { ((g - b) / gap + 6.0) % 6.0 / 6.0 } else if top == g { ((b - r) / gap + 2.0) / 6.0 } else { ((r - g) / gap + 4.0) / 6.0 };
        let sat = if gap == 0.0 { 0.0 } else { gap / (1.0 - (2.0 * light - 1.0).abs()) }.clamp(0.35, 0.9);
        let tone = |s: f64, l: f64| {
            let part = |n: f64| { let k = (n + hue * 12.0) % 12.0; ((l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u32 };
            part(0.0) << 16 | part(8.0) << 8 | part(4.0)
        };
        let tint = |part: f64, g: u32, b: u32| ((hue * 360.0 / part).round() as u32) << 16 | g << 8 | b;
        Look::set([tone(sat.min(0.45), 0.045), tone(sat.min(0.40), 0.09), value, tone(sat, 0.78), tone(0.6, 0.97), tone(sat, 0.09), tint(10.0, 22, 40), tint(16.0, 11, 20), tint(8.0, 30, 54)])
    }

    pub fn text(&self) -> Ink { self.text.into() }
    pub fn accent(&self) -> Ink { self.accent.into() }
    pub fn muted(&self) -> Ink { Ink(self.text, if self.own { 0.66 } else { 0.58 }) }
    pub fn dim(&self) -> Ink { Ink(self.text, if self.own { 0.5 } else { 0.36 }) }
    pub fn hair(&self) -> Ink { if self.own { Ink(self.text, 0.11) } else { Ink(0xFFFFFF, 0.1) } }
    pub fn soft(&self) -> Ink { Ink(self.accent, if self.own { 0.17 } else { 0.16 }) }
    pub fn surface(&self) -> Ink { if self.own { Ink(self.text, 0.07) } else { Ink(0xFFFFFF, 0.07) } }
    pub fn surface_high(&self) -> Ink { if self.own { Ink(self.text, 0.13) } else { Ink(0xFFFFFF, 0.12) } }
}
/// What is seen where [top] lies over [below].
pub fn over(below: u32, top: Ink) -> u32 {
    [16, 8, 0].iter().fold(0, |all, shift| { let part = |c: u32| (c >> shift & 255) as f32; all << 8 | (part(below) + (part(top.0) - part(below)) * top.1).round() as u32 })
}

pub fn tag(text: &str) -> Option<u32> {
    const TAGS: [(&str, u32); 9] = [("snippet", 0xFF6B6B), ("partial", 0xF2C14E), ("beat only", 0xB9A8F2), ("tagged", 0x8FD46F), ("full", 0x5FCBE0), ("og file", 0x4FE39A), ("confirmed", 0xD4D4D4), ("rumored", 0xA8A8A8), ("conflicting sources", 0x8A8A8A)];
    TAGS.iter().find(|t| t.0 == text.to_lowercase()).map(|t| t.1)
}
