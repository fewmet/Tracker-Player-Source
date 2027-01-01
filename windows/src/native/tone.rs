//! How songs sound: the equalizer and the mastering, and the page for them. The settings are the same text as on the site.

use super::{app::App, os, parts::white, screens::Screen, sheets::{Ask, Sheet}, ui::{Rect, id, rect}};
use crate::{paint::{Ink, ty}, sound::Numbers};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const KEY: &str = "trackerSound";
const LOOKS: &str = "trackerSoundLooks";
const HERTZ: [&str; 10] = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
type Bars = [f32; 10];
type Look = [f32; 8];
const PRESETS: [(&str, Bars); 11] = [
    ("Flat", [0.0; 10]),
    ("Bass boost", [6.0, 5.5, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Deep 808s", [8.0, 6.0, 2.0, -1.0, -2.0, -1.0, 0.0, 0.0, 1.0, 1.0]),
    ("Less bass", [-7.0, -5.5, -3.5, -1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vocals", [-3.0, -2.5, -1.0, 0.0, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0]),
    ("Bright", [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.5]),
    ("Soft highs", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.5, -4.0, -5.5]),
    ("Hip-hop", [5.0, 4.5, 2.0, 0.5, -1.0, -0.5, 1.0, 1.5, 2.0, 2.5]),
    ("Rock", [4.0, 3.0, 1.5, 0.0, -1.0, -0.5, 1.0, 2.5, 3.0, 3.0]),
    ("Quiet listening", [6.0, 4.5, 2.0, 0.0, -1.0, -0.5, 0.5, 2.0, 4.0, 4.5]),
    ("Small speakers", [-8.0, -4.0, 3.0, 3.5, 1.5, 0.0, 1.0, 2.0, 2.0, 1.0]),
];
/// In the order of the engine. The last one follows an example.
const STYLES: [(&str, &str); 9] = [
    ("Universal", "Full and clear, right for almost any song"), ("Fire", "Heavy bass, loud and aggressive"),
    ("Clarity", "Lighter lows, so voices and details stand out"), ("Tape", "Warm middle and a little grit, like old tape"),
    ("Natural", "Close to the file, only evened out"), ("Spatial", "Wide, with more space left and right"),
    ("Cinematic", "Smooth and roomy, the least pushed"), ("Punch", "Hard drums, bright and wide"),
    ("Like a song", "Follows the sound of a song you picked"),
];
const EXAMPLE: usize = 8;

#[derive(Clone, PartialEq, Debug)]
pub struct Tone {
    eq: bool,
    bars: Bars,
    preset: String,
    own: Vec<(String, Bars)>,
    master: bool,
    style: usize,
    /// intensity, low, middle, high
    parts: [f32; 4],
    even: bool,
    other: Option<Look>,
    other_name: String,
}
fn row<const N: usize>(raw: &Value) -> Option<[f32; N]> {
    let all = raw.as_array()?.iter().map(|v| v.as_f64().map(|n| n as f32)).collect::<Option<Vec<_>>>()?;
    all.try_into().ok()
}
impl Tone {
    pub fn read(text: &str) -> Tone {
        let raw: Value = serde_json::from_str(text).unwrap_or_default();
        let on = |key: &str, or: bool| raw[key].as_bool().unwrap_or(or);
        let part = |key: &str| raw[key].as_f64().map_or(0.5, |n| n.clamp(0.0, 1.0) as f32);
        let tame = |bars: Bars| bars.map(|b| b.clamp(-12.0, 12.0));
        let other = row::<8>(&raw["other"]);
        let style = raw["style"].as_i64().unwrap_or(0).clamp(0, EXAMPLE as i64) as usize;
        Tone {
            eq: on("eq", false), bars: tame(row(&raw["bars"]).unwrap_or_default()), preset: raw["preset"].as_str().unwrap_or("Flat").into(),
            own: raw["own"].as_array().into_iter().flatten().filter_map(|one| Some((one["name"].as_str().unwrap_or("").to_string(), tame(row(&one["bars"])?)))).collect(),
            master: on("master", false), style: if style == EXAMPLE && other.is_none() { 0 } else { style },
            parts: ["level", "low", "mid", "high"].map(part), even: on("even", true), other, other_name: raw["otherName"].as_str().unwrap_or("").into(),
        }
    }
    fn text(&self) -> String {
        let [level, low, mid, high] = self.parts;
        json!({ "eq": self.eq, "bars": self.bars, "preset": self.preset, "own": self.own.iter().map(|o| json!({ "name": o.0, "bars": o.1 })).collect::<Vec<_>>(), "master": self.master, "style": self.style,
            "level": level, "low": low, "mid": mid, "high": high, "even": self.even, "other": self.other.map_or(vec![], |o| o.to_vec()), "otherName": self.other_name }).to_string()
    }
    /// In the order of `master::Numbers`.
    pub fn numbers(&self) -> Numbers {
        let yes = |on: bool| f32::from(u8::from(on));
        let all: Vec<f32> = std::iter::once(yes(self.eq)).chain(self.bars).chain([yes(self.master), self.style as f32]).chain(self.parts).chain([yes(self.even)]).chain(self.other.unwrap_or_default()).collect();
        all.try_into().unwrap()
    }
}

impl App {
    pub fn change_tone(&mut self, change: impl FnOnce(&mut Tone)) {
        change(&mut self.tone);
        self.store.put(KEY, self.tone.text());
        self.sound.tune(self.tone.numbers());
    }
    pub fn read_tone(&mut self) {
        self.tone = Tone::read(self.store.get(KEY).unwrap_or(""));
        self.sound.tune(self.tone.numbers());
        self.looks = self.store.get(LOOKS).and_then(|t| serde_json::from_str::<BTreeMap<String, Value>>(t).ok()).unwrap_or_default().into_iter().filter_map(|(k, v)| Some((k, row::<8>(&v)?))).collect();
        for (key, look) in &self.looks { self.sound.know(key, *look); }
    }
    /// What is known of how a song sounds, from this play or an earlier one.
    fn look_of(&self, song: &crate::rules::song::Song) -> Option<Look> {
        let key = App::file(song)?;
        self.looks.get(&key).copied().or_else(|| self.sound.look().filter(|l| l.0 == key).map(|l| l.1))
    }
    /// What this play measured, so that the song starts at the right loudness the next time.
    pub fn learn_look(&mut self) {
        let Some((key, look)) = self.sound.look() else { return };
        let enough = look[7] >= 90.0 || (self.seconds > 0.0 && f64::from(look[7]) >= self.seconds * 0.6 && look[7] >= 5.0);
        if !enough || look[0] <= -50.0 || !look.iter().all(|n| n.is_finite()) || look[7] <= self.looks.get(&key).map_or(0.0, |l| l[7]) + 5.0 { return; }
        let look = look.map(|n| (n * 100.0).round() / 100.0);
        if self.looks.len() >= 600 { self.looks.pop_first(); }
        self.sound.know(&key, look);
        self.looks.insert(key, look);
        self.store.put(LOOKS, json!(self.looks));
    }
}

fn said(value: f32) -> String { if value == 0.0 { "0".into() } else { format!("{}{}", if value > 0.0 { "+" } else { "-" }, value.abs()) } }

impl super::ui::Ui {
    /// A control to pull sideways. Gives the new place, 0 to 1.
    pub fn slider(&mut self, key: u64, at: Rect, part: f32) -> Option<f32> { let accent = self.look.accent(); self.slider_in(key, at, part, accent) }
    pub fn slider_in(&mut self, key: u64, at: Rect, part: f32, ink: Ink) -> Option<f32> {
        let touch = self.button(key, at);
        let way = rect(at.x, at.middle() - 4.0, at.w, 8.0);
        self.fill(way, 4.0, Ink(0x3B3B3B, 1.0));
        self.border(way, 4.0, Ink(0x858585, 1.0));
        let to = at.x + 8.0 + (at.w - 16.0) * part;
        self.fill(rect(way.x, way.y, to - way.x, 8.0), 4.0, ink);
        self.fill(rect(to - 8.0, at.middle() - 8.0, 16.0, 16.0), 8.0, ink);
        let new = ((self.mouse.0 - at.x - 8.0) / (at.w - 16.0)).clamp(0.0, 1.0);
        (touch.held && new != part).then_some(new)
    }
}

impl Screen {
    fn tone_row(&mut self, key: &str, x: f32, y: f32, w: f32, name: &str, note: &str) -> bool {
        let look = self.ui.look;
        let touch = self.ui.button(id(("tone", key)), rect(x, y, w, 64.8));
        self.ui.text(name, x + 14.0, y + 11.0, w - 80.0, ty(15.0, 500), look.text());
        self.ui.text(note, x + 14.0, y + 33.2, w - 80.0, ty(14.0, 400).rows(1.4), look.muted());
        touch.clicked
    }
    pub fn tone_sheet(&mut self, x: f32, mut y: f32, w: f32) -> f32 {
        let (look, start, tone) = (self.ui.look, y, self.app.tone.clone());
        let line = |s: &mut Screen, y: f32| s.ui.line(x + 14.0, y - 1.0, w - 28.0, white(0.06));
        y = self.group("Mastering", x, y, w, if tone.master { 514.1 } else { 63.8 });
        if self.tone_row("master", x, y, w, "Master every song", "Gives old leaks and finished songs the same full sound") { self.app.change_tone(|t| t.master = !t.master); }
        self.ui.switch(id("tone master"), x + w - 58.0, y + 31.9, tone.master);
        y += 64.8;
        if tone.master {
            line(self, y);
            self.ui.label("Style", rect(x + 14.0, y, 200.0, 51.0), ty(15.0, 500), look.text());
            let names: Vec<String> = STYLES[..if tone.other.is_some() { 9 } else { 8 }].iter().map(|s| s.0.into()).collect();
            if let Some(n) = self.ui.plain_select(id("tone style"), x + w - 14.0, rect(x, y, w, 51.0), &names, tone.style) { self.app.change_tone(|t| t.style = n); }
            let hint = if tone.style == EXAMPLE { format!("Follows {}", tone.other_name) } else { STYLES[tone.style].1.into() };
            self.ui.text(&hint, x + 14.0, y + 52.0, w - 28.0, ty(14.0, 400).rows(1.4), look.muted());
            y += 84.6;
            for (n, name) in ["Intensity", "Low", "Middle", "High"].into_iter().enumerate() {
                line(self, y);
                self.ui.label(name, rect(x + 14.0, y, 90.0, 58.0), ty(15.0, 500), look.text());
                if let Some(to) = self.ui.slider(id(("tone part", n)), rect(x + 106.0, y + 13.0, w - 196.0, 32.0), tone.parts[n]) { self.app.change_tone(|t| t.parts[n] = if (to - 0.5).abs() < 0.025 { 0.5 } else { (to * 100.0).round() / 100.0 }); }
                let now = tone.parts[n];
                let text = if n == 0 { ["Light", "Normal", "Heavy"][((now * 3.0) as usize).min(2)].to_string() } else { format!("{} dB", said(((now - 0.5) * 24.0).round() / 2.0)) };
                self.ui.ending(&text, rect(x + w - 90.0, y, 76.0, 58.0), ty(14.0, 400).even(), look.muted());
                y += 59.0;
            }
            line(self, y);
            if self.tone_row("even", x, y, w, "Same loudness", "No more reaching for the volume between songs") { self.app.change_tone(|t| t.even = !t.even); }
            self.ui.switch(id("tone even"), x + w - 58.0, y + 31.9, tone.even);
            y += 64.8;
            line(self, y);
            let note = if tone.other_name.is_empty() { "Every song then follows it as closely as it can".into() } else { format!("Now following {}", tone.other_name) };
            if self.tone_row("like", x, y, w, "Sound like the song that's on", &note) { self.sound_like(); }
            self.ui.slot_or("forward", rect(x + w - 29.0, y, 15.0, 64.0), 15.0, look.dim());
            y += 63.9;
        } else { y -= 1.0; }

        y = self.group("Equalizer", x, y + 20.0, w, 430.2);
        if self.tone_row("eq", x, y, w, "Equalizer", "Pull the bars, or start from a preset") { self.app.change_tone(|t| t.eq = !t.eq); }
        self.ui.switch(id("tone eq"), x + w - 58.0, y + 31.9, tone.eq);
        y += 64.8;
        line(self, y);
        self.ui.label("Preset", rect(x + 14.0, y, 200.0, 51.0), ty(15.0, 500), look.text());
        let mut all: Vec<(String, Option<Bars>)> = PRESETS.iter().map(|p| (p.0.to_string(), Some(p.1))).chain(tone.own.iter().map(|o| (o.0.clone(), Some(o.1)))).collect();
        if tone.preset.is_empty() { all.insert(0, ("Your own".into(), None)); }
        let on = if tone.preset.is_empty() { 0 } else { all.iter().position(|p| p.0 == tone.preset).unwrap_or(0) };
        let names: Vec<String> = all.iter().map(|p| p.0.clone()).collect();
        if let Some((name, Some(bars))) = self.ui.plain_select(id("tone preset"), x + w - 14.0, rect(x, y, w, 51.0), &names, on).map(|n| all[n].clone()) { self.app.change_tone(|t| (t.bars, t.preset, t.eq) = (bars, name, true)); }
        y += 52.0;
        line(self, y);
        let cell = (w - 28.0 - 18.0) / 10.0;
        for (n, hertz) in HERTZ.into_iter().enumerate() {
            let at = rect(x + 14.0 + n as f32 * (cell + 2.0), y + 36.2, cell, 176.0);
            let touch = self.ui.button(id(("tone bar", n)), at);
            let middle = at.x + cell / 2.0;
            if touch.held {
                let to = (((at.middle() - self.ui.mouse.1) / 166.0 * 24.0).clamp(-12.0, 12.0) * 2.0).round() / 2.0;
                if to != tone.bars[n] { self.app.change_tone(|t| { t.bars[n] = to; t.preset.clear(); t.eq = true; }); }
            }
            let value = self.app.tone.bars[n];
            let small = ty(12.0, 400).even().middle();
            self.ui.text(&said(value), at.x, y + 14.0, cell, small, look.muted());
            self.ui.text(hertz, at.x, y + 218.2, cell, small, look.muted());
            self.ui.fill(rect(middle - 2.5, at.y, 5.0, at.h), 3.0, white(0.1));
            self.ui.fill(rect(middle - 2.5, at.middle() - 0.5, 5.0, 1.0), 0.0, white(0.24));
            let long = value.abs() / 24.0 * 166.0;
            self.ui.fill(rect(middle - 2.5, at.middle() - if value > 0.0 { long } else { 0.0 }, 5.0, long), 3.0, if self.app.tone.eq { look.accent() } else { look.dim() });
            self.ui.fill(rect(middle - 12.0, at.middle() - 5.0 - value / 24.0 * 166.0, 24.0, 10.0), 4.0, if self.app.tone.eq { look.text() } else { look.dim() });
        }
        y += 249.4;
        line(self, y);
        let own = tone.own.iter().any(|o| o.0 == tone.preset);
        let mut from = x + 14.0;
        for (what, on) in [("Save as preset", true), ("Delete preset", own), ("Reset", true)] {
            if !on { continue; }
            let wide = self.ui.measure(what, ty(15.0, 500), 200.0).0 + 32.0;
            let at = rect(if what == "Reset" { x + w - 14.0 - wide } else { from }, y + 10.0, wide, 44.0);
            let touch = self.ui.button(id(("tone tool", what)), at);
            self.ui.fill(at, 12.0, white(if touch.over { 0.17 } else { 0.12 }));
            self.ui.label(what, at, ty(15.0, 500).middle(), look.text());
            from += wide + 10.0;
            if touch.clicked { match what {
                "Reset" => self.app.change_tone(|t| (t.bars, t.preset, t.eq) = (PRESETS[0].1, "Flat".into(), true)),
                "Delete preset" => self.app.change_tone(|t| { let gone = std::mem::take(&mut t.preset); t.own.retain(|o| o.0 != gone); }),
                _ => self.nav.ask = Some(Ask { hint: "Name".into(), ..Ask::name("Save Preset", "", "Save", |screen, name| {
                    let name: String = name.chars().take(24).collect::<String>().trim().into();
                    if PRESETS.iter().any(|p| p.0.to_lowercase() == name.to_lowercase()) { return screen.app.say("Pick another name for it"); }
                    screen.app.change_tone(|t| { t.own.retain(|o| o.0 != name); t.own.push((name.clone(), t.bars)); t.preset = name; });
                }) }),
            } }
        }
        y += 64.0 + 20.0;
        // what it is made with
        let t = ty(14.0, 400).rows(1.4);
        self.ui.text("The files stay as they are. Only what you hear changes.", x + 4.0, y, w - 8.0, t, look.muted());
        for (n, pieces) in [[("Mastering by ", ""), ("LabBand", "https://github.com/Blueturboguy07/labband"), (", free software under the ", ""), ("AGPL-3.0", "https://www.gnu.org/licenses/agpl-3.0.html"), (".", "")],
            [("Source code", "https://github.com/fewmet/Tracker-Player-Source"), (" of the site and the apps.", ""), ("", ""), ("", ""), ("", "")]].into_iter().enumerate() {
            let (mut at, top) = (x + 4.0, y + 19.6 * (n + 1) as f32);
            for (text, link) in pieces {
                if text.is_empty() { continue; }
                // the space at an end counts too
                let wide = self.ui.measure(&format!("{text}|"), t, 500.0).0 - self.ui.measure("|", t, 50.0).0;
                self.ui.text(text, at, top, 500.0, t, if link.is_empty() { look.muted() } else { look.accent() });
                if !link.is_empty() && self.ui.button(id(("made with", link)), rect(at, top, wide, 19.6)).clicked { os::open_in_browser(link); }
                at += wide;
            }
        }
        y + 58.8 + 16.0 - start
    }
    fn sound_like(&mut self) {
        let look = self.app.current.clone().and_then(|song| Some((self.app.look_of(&song)?, song))).filter(|(l, _)| l[0] > -50.0 && l[7] >= 20.0);
        let Some((look, song)) = look else { return self.app.say("Play the song you like for 20 seconds first") };
        let name = self.app.heading(&song);
        self.app.change_tone(|t| (t.other, t.other_name, t.style, t.master) = (Some(look), name, EXAMPLE, true));
    }
    pub fn open_tone(&mut self) { self.nav.sheet = Some(Sheet::Tone); self.ui.again = true; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_from_the_site() {
        let tone = Tone::read(r#"{"eq":true,"bars":[6,5.5,4,2,0,0,0,0,0,99],"preset":"Mine","own":[{"name":"Mine","bars":[1,1,1,1,1,1,1,1,1,1]},{"name":"bad","bars":[1]}],"master":true,"style":8,"level":2,"other":[]}"#);
        assert_eq!((tone.bars[1], tone.bars[9], tone.own.len(), tone.style, tone.parts), (5.5, 12.0, 1, 0, [1.0, 0.5, 0.5, 0.5]));
        assert_eq!(Tone::read(&tone.text()), tone);
        let numbers = tone.numbers();
        assert_eq!((numbers[0], numbers[1], numbers[11], numbers[13], numbers[17]), (1.0, 6.0, 1.0, 1.0, 1.0));
        assert!(!Tone::read("rubbish").eq);
    }
}
