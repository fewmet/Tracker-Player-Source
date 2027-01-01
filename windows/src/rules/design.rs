//! Customize: the same rules and the same saved form as the site's customize.js.
//! design.json is written by the phone project's tools/design.mjs from that file.

use super::text::re;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashMap}, sync::LazyLock};

#[derive(Deserialize, Clone, Debug)]
pub struct Drawing {
    pub d: String,
    pub fill: bool,
    pub stroke: f64,
    pub round: bool,
    pub joined: bool,
    pub even: Option<bool>,
    pub m: Option<Vec<f64>>,
}
#[derive(Deserialize)]
pub struct Named { pub id: String, pub name: String }
#[derive(Deserialize)]
pub struct Figure { pub id: String, pub name: String, pub shapes: Vec<Drawing> }
#[derive(Deserialize)]
pub struct Skip { pub id: String, pub name: String, pub back: String, pub next: String }
#[derive(Deserialize)]
pub struct Slot {
    pub id: String,
    pub label: String,
    pub group: String,
    pub tone: String,
    pub pair: String,
    pub button: bool,
    pub off: bool,
    pub size: f64,
    pub shapes: Vec<Drawing>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Colors { pub accent: String, pub bg: String, pub text: String, pub panel: String }
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Look {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<Colors>,
    pub font: String,
    pub icons: String,
    pub shape: String,
    pub corners: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip: Option<String>,
}
impl Default for Look {
    fn default() -> Self {
        Look { id: "tracker".into(), name: "Match tracker".into(), colors: None, font: "default".into(), icons: "default".into(), shape: "circle".into(), corners: 12.0, pack: None, skip: None }
    }
}
/// What an icon is drawn from: one of the styles, a shape, a picture (a data: address), or nothing.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Base {
    pub t: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v: Option<String>,
}
impl Base {
    pub fn new(t: &str, v: &str) -> Base { Base { t: t.into(), v: Some(v.into()) } }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Own {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<Base>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Picture { pub src: String, pub dim: f64 }
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Set {
    pub look: Look,
    pub slots: BTreeMap<String, Own>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<Picture>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct State {
    pub v: u32,
    #[serde(flatten)]
    pub set: Set,
    pub mine: Vec<Set>,
}
impl Default for State {
    fn default() -> Self { State { v: 1, set: Set::default(), mine: Vec::new() } }
}

#[derive(Deserialize)]
pub struct Design {
    pub groups: Vec<Named>,
    pub slots: Vec<Slot>,
    pub styles: Vec<Named>,
    pub fonts: Vec<Named>,
    pub buttons: Vec<Named>,
    pub shapes: Vec<Figure>,
    pub rings: HashMap<String, String>,
    pub bell: String,
    pub packs: HashMap<String, HashMap<String, String>>,
    pub skips: Vec<Skip>,
    pub themes: Vec<Look>,
    pub metal: String,
}
pub static DESIGN: LazyLock<Design> = LazyLock::new(|| serde_json::from_str(include_str!("design.json")).unwrap());

impl Design {
    pub fn slot(&self, id: &str) -> Option<&Slot> { self.slots.iter().find(|s| s.id == id) }
    pub fn shape(&self, id: &str) -> Option<&Figure> { self.shapes.iter().find(|s| s.id == id) }

    /// What a button is drawn from: the listener's own choice, or the theme's.
    pub fn base(&self, slot: &str, own: Option<&Own>, look: &Look) -> Base {
        if let Some(base) = own.and_then(|own| own.base.clone()) { return base; }
        if let Some(pack) = &look.pack {
            let skip = self.skips.iter().find(|s| Some(&s.id) == look.skip.as_ref());
            let shape = match slot {
                "previous" => skip.map(|s| &s.back),
                "next" => skip.map(|s| &s.next),
                "knob" if look.skip.as_deref() == Some("tonka") => return Base::new("shape", "gem"),
                _ => self.packs.get(pack).and_then(|p| p.get(slot)),
            };
            if let Some(shape) = shape.filter(|s| !s.is_empty()) { return Base::new("shape", shape); }
        }
        // ring, disc and tile shrink the icon, so a theme only uses them where there is room to read it
        let roomy = ["previous", "next", "shuffle", "loop", "lyrics", "queue", "volume", "muted"].contains(&slot);
        let shrinks = ["ring", "disc", "tile"].contains(&look.icons.as_str());
        Base::new("style", if slot == "knob" || shrinks && !roomy { "default" } else { &look.icons })
    }

    /// Reads what was saved, dropping whatever is not known or not safe.
    pub fn clean(&self, raw: &Value) -> State {
        if raw["v"].as_f64() != Some(1.0) { return State::default(); }
        State { v: 1, set: self.clean_set(raw), mine: raw["mine"].as_array().into_iter().flatten().map(|set| self.clean_set(set)).collect() }
    }
    fn clean_set(&self, raw: &Value) -> Set {
        Set {
            look: self.clean_look(&raw["look"]),
            slots: self.slots.iter().map(|slot| (slot.id.clone(), self.clean_slot(&raw["slots"][&slot.id]))).filter(|(_, own)| *own != Own::default()).collect(),
            bg: picture(&raw["bg"]["src"]).map(|src| Picture { src, dim: number(&raw["bg"]["dim"], 0.0, 0.95, 0.6) }),
        }
    }
    fn clean_slot(&self, raw: &Value) -> Own {
        let base = raw["base"]["t"].as_str().and_then(|t| {
            let v = raw["base"]["v"].as_str().unwrap_or("");
            match t {
                "blank" => Some(Base { t: t.into(), v: None }),
                "img" => picture(&raw["base"]["v"]).map(|src| Base::new(t, &src)),
                "shape" if self.shape(v).is_some() => Some(Base::new(t, v)),
                "style" if self.styles.iter().any(|s| s.id == v) => Some(Base::new(t, v)),
                _ => None,
            }
        });
        let size = number(&raw["size"], 0.5, 1.8, 1.0);
        Own { base, ink: picture(&raw["ink"]), color: color(&raw["color"]), bg: color(&raw["bg"]), fill: (raw["fill"] == true).then_some(true), size: (size != 1.0).then_some(size) }
    }
    fn clean_look(&self, raw: &Value) -> Look {
        let known = |key: &str, list: &[Named], other: &str| list.iter().find(|n| raw[key] == n.id.as_str()).map_or(other.into(), |n| n.id.clone());
        let short = |key: &str, other: &str| raw[key].as_str().filter(|t| !t.is_empty()).unwrap_or(other).chars().take(60).collect();
        let set = &raw["colors"];
        let colors = (|| Some(Colors { accent: color(&set["accent"])?, bg: color(&set["bg"])?, text: color(&set["text"])?, panel: color(&set["panel"])? }))();
        let pack = raw["pack"].as_str().filter(|p| self.packs.contains_key(*p)).map(String::from);
        let skip = pack.is_some().then(|| self.skips.iter().find(|s| raw["skip"] == s.id.as_str()).map_or("tonka".into(), |s| s.id.clone()));
        Look { id: short("id", "tracker"), name: short("name", "Theme"), colors, font: known("font", &self.fonts, "default"), icons: known("icons", &self.styles, "default"),
            shape: known("shape", &self.buttons, "circle"), corners: number(&raw["corners"], 0.0, 50.0, 12.0), pack, skip }
    }
}
fn number(value: &Value, low: f64, high: f64, other: f64) -> f64 { value.as_f64().map_or(other, |n| n.clamp(low, high)) }
fn color(value: &Value) -> Option<String> { value.as_str().filter(|t| re!("^#[0-9a-fA-F]{6}$").is_match(t)).map(Into::into) }
fn picture(value: &Value) -> Option<String> {
    let (kind, data) = value.as_str()?.split_once(',')?;
    let ok = ["png", "jpeg", "webp", "gif"].iter().any(|k| kind == format!("data:image/{k};base64")) && !data.is_empty() && data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    ok.then(|| value.as_str().unwrap().into())
}

// ---- colours, as #rrggbb
pub fn rgb(hex: &str) -> [f64; 3] {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [16, 8, 0].map(|shift| (value >> shift & 255) as f64)
}
/// Rounds halves up, as the site does.
pub fn hex(parts: [f64; 3]) -> String {
    let [r, g, b] = parts.map(|p| (p + 0.5).floor() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
pub fn blend(from: &str, to: &str, amount: f64) -> String {
    let (a, b) = (rgb(from), rgb(to));
    hex(std::array::from_fn(|n| a[n] + (b[n] - a[n]) * amount))
}
fn brightness(hex: &str) -> f64 {
    let p = rgb(hex).map(|c| if c / 255.0 <= 0.03928 { c / 255.0 / 12.92 } else { ((c / 255.0 + 0.055) / 1.055).powf(2.4) });
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}
fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (brightness(a), brightness(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
pub fn ink_on(hex: &str) -> &'static str { if contrast(hex, "#0a0a0a") > contrast(hex, "#ffffff") { "#0a0a0a" } else { "#ffffff" } }
/// The pages are built dark, so colours that would make them unreadable are pulled back.
pub fn readable(picked: &Colors) -> Colors {
    let pull = |color: &str, to: &str, amount: f64, bad: &dyn Fn(&str) -> bool| {
        let mut color = color.to_string();
        for _ in 0..20 {
            if !bad(&color) { break; }
            color = blend(&color, to, amount);
        }
        color
    };
    let bg = pull(&picked.bg, "#000000", 0.15, &|c| brightness(c) > 0.06);
    let panel = pull(&picked.panel, "#000000", 0.15, &|c| brightness(c) > 0.08);
    let faint = |c: &str, least: f64| contrast(c, &panel).min(contrast(c, &bg)) < least;
    let text = pull(&picked.text, "#ffffff", 0.2, &|c| faint(c, 7.0));
    let accent = pull(&picked.accent, "#ffffff", 0.12, &|c| faint(c, 4.5));
    Colors { accent, bg, text, panel }
}
