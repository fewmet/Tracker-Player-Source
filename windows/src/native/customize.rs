//! Customize: themes, colours, a background, song titles, and an own icon for every button. The same pages as on the site.

use super::{app::App, look::{Look, number}, parts::white, pictures, screens::Screen, sheets::Ask, ui::{Rect, Ui, id, rect}};
use crate::{paint::{Ink, ty}, rules::{design::*, song::Song, titles::*}, store::now_ms};
use std::{collections::HashMap, time::Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part { Main, Titles, All }

const PAPER: Ink = Ink(0xF3F5F5, 1.0);
const DARK: Ink = Ink(0x14171A, 1.0);
const BOX: u32 = 0x1C2022;
const RAISED: u32 = 0x34393C;
const SIDE: usize = 384;
const INKS: [u32; 7] = [0xFFFFFF, 0x111111, 0xFF4438, 0xFF9A4A, 0xFFD84A, 0x4CE364, 0x5CC8FF];
const SAMPLE: &str = "\u{2B50} Artist - Song [V2] [Demo]\n(feat. Feature) (with Friend) (ref. Writer) (prod. Producer)\n(Other name)";

pub struct Editor {
    slot: &'static Slot,
    drafts: HashMap<String, Own>,
    tab: usize,
    /// the drawing: blue, green, red, alpha, with the colours multiplied by the alpha
    sheet: Vec<u8>,
    shown: Option<ID2D1Bitmap1>,
    undo: Vec<Vec<u8>>,
    drawn: bool,
    pen: Option<(f32, f32)>,
    eraser: bool,
    color: u32,
    wide: f32,
    asked: bool,
    problem: String,
}
/// The window to pick a colour in.
pub struct Picking { id: u64, at: Rect, h: f32, s: f32, v: f32, was: u32 }

fn css(color: u32) -> String { format!("#{color:06x}") }
fn hsv(color: u32) -> (f32, f32, f32) {
    let [r, g, b] = [16, 8, 0].map(|n| (color >> n & 255) as f32 / 255.0);
    let (top, low) = (r.max(g).max(b), r.min(g).min(b));
    let gap = top - low;
    let h = if gap == 0.0 { 0.0 } else if top == r { ((g - b) / gap).rem_euclid(6.0) } else if top == g { (b - r) / gap + 2.0 } else { (r - g) / gap + 4.0 };
    (h / 6.0, if top == 0.0 { 0.0 } else { gap / top }, top)
}
fn from_hsv(h: f32, s: f32, v: f32) -> u32 {
    let part = |n: f32| { let k = (n + h * 6.0) % 6.0; ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32 };
    part(5.0) << 16 | part(3.0) << 8 | part(1.0)
}
/// Takes back only what was done to the saved themes between [before] and [made]: what the account changed since then stays.
fn undone(before: &[Set], made: &[Set], now: &[Set]) -> Vec<Set> {
    let of = |list: &[Set], id: &str| list.iter().find(|s| s.look.id == id).cloned();
    let old = before.iter().filter(|s| of(made, &s.look.id).is_none() || of(now, &s.look.id).is_some()).map(|s| if of(made, &s.look.id).as_ref() == Some(s) { of(now, &s.look.id).unwrap_or(s.clone()) } else { s.clone() });
    old.chain(now.iter().filter(|s| of(before, &s.look.id).is_none() && of(made, &s.look.id).is_none()).cloned()).collect()
}
/// One pull of the pencil or the eraser over the drawing.
fn stroke(sheet: &mut [u8], from: (f32, f32), to: (f32, f32), wide: f32, color: Option<u32>) {
    let half = wide / 2.0;
    let side = |a: f32, b: f32| ((a.min(b) - half - 1.0).max(0.0) as usize, ((a.max(b) + half + 2.0).max(0.0) as usize).min(SIDE));
    let ((x0, x1), (y0, y1)) = (side(from.0, to.0), side(from.1, to.1));
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let long = dx * dx + dy * dy;
    for y in y0..y1 { for x in x0..x1 {
        let (px, py) = (x as f32 + 0.5 - from.0, y as f32 + 0.5 - from.1);
        let t = if long == 0.0 { 0.0 } else { ((px * dx + py * dy) / long).clamp(0.0, 1.0) };
        let part = (half - (px - dx * t).hypot(py - dy * t) + 0.5).clamp(0.0, 1.0);
        if part == 0.0 { continue; }
        let new = color.map_or([0.0; 4], |c| [c & 255, c >> 8 & 255, c >> 16 & 255, 255].map(|n| n as f32 * part));
        for (old, new) in sheet[(y * SIDE + x) * 4..][..4].iter_mut().zip(new) { *old = (f32::from(*old) * (1.0 - part) + new).round() as u8; }
    } }
}

impl App {
    /// Changes the design, saves it, and offers to take it back.
    pub fn redesign(&mut self, message: &str, edit: impl FnOnce(&mut State)) {
        let before = self.designer.state.clone();
        edit(&mut self.designer.state);
        let made = self.designer.state.clone();
        self.design_changed();
        if message.is_empty() { return; }
        self.say_or(message, "Undo", move |app| {
            let now = &mut app.designer.state;
            // a newer look from the account stays
            if now.set == made.set { now.set = before.set; }
            now.mine = undone(&before.mine, &made.mine, &now.mine);
            app.design_changed();
        });
    }
    fn page_colors(&self) -> Colors {
        if let Some(own) = &self.designer.state.set.look.colors { return own.clone(); }
        let look = self.tracker_look();
        Colors { accent: css(look.accent), bg: css(look.bg), text: css(look.text), panel: css(look.sheet) }
    }
    pub fn tracker_look(&self) -> Look { self.artist.as_ref().map_or(Look::green(), |a| Look::of(&a.theme, &a.accent)) }
}

impl Ui {
    /// The icon of a button with somebody's own changes to it, in a theme.
    pub fn own_icon(&mut self, slot: &Slot, own: &Own, theme: &crate::rules::design::Look, at: Rect, ink: Ink) {
        let base = DESIGN.base(&slot.id, Some(own), theme);
        self.base(&base, slot.size as f32, &slot.shapes, at, own.color.as_ref().map_or(ink, |c| number(c).into()));
        if let Some(drawn) = &own.ink { self.image(drawn, at, 0.0, 1.0); }
    }
    /// The round button in the middle of the player, in the shape the theme gives it.
    pub fn play_face(&mut self, at: Rect, playing: bool, over: bool) {
        let (look, set) = (self.look, self.design.set.clone());
        let slot = if playing { "pause" } else { "play" };
        let own = set.slots.get(slot).cloned().unwrap_or_default();
        let grown = 1.0 + 0.06 * self.fade(id("play grows"), over);
        let shape = set.look.shape.as_str();
        let ground = own.bg.as_ref().map_or(look.text(), |c| number(c).into());
        let mut ink = own.bg.as_ref().map_or(Ink::from(look.bg), |c| number(ink_on(c)).into());
        let metal = set.look.pack.is_some().then(|| self.metal()).flatten();
        let mut icon = 20.0;
        let at = at.center(at.w * grown);
        if let Some(ring) = DESIGN.rings.get(shape) {
            let face = at.center(at.w * 1.3);
            // it turns while a song plays and holds its place on pause
            if playing { self.ring = (self.ring + self.took / 14.0) % 1.0; self.again = true; }
            let (sin, cos) = (self.ring * std::f32::consts::TAU).sin_cos();
            let turn = [cos, sin, -sin, cos, 12.0 - 12.0 * cos + 12.0 * sin, 12.0 - 12.0 * sin - 12.0 * cos];
            self.figure(ring, true, face, Some(turn), metal.as_ref(), ground);
            self.fill(face.center(face.w * 0.525), face.w, look.chrome);
            let disc = face.center(face.w * 0.45);
            match &metal { Some(m) => self.p.image(m, disc.d(), disc.w / 2.0, 1.0), None => self.fill(disc, disc.w / 2.0, ground) }
            icon *= 0.58 * 1.3;
        } else if shape == "bell" {
            let face = rect(at.x - at.w * 0.11, at.y - at.w * 0.011, at.w * 1.22, at.w * 1.22);
            if playing != self.rang.0 { self.rang = (playing, if playing { Some(Instant::now()) } else { None }); }
            let part = self.rang.1.map_or(1.0, |t| t.elapsed().as_secs_f32() / 0.9);
            let steps = [(0.0, 0.0), (0.15, 14.0), (0.35, -11.0), (0.55, 7.0), (0.75, -4.0), (1.0, 0.0f32)];
            let lean = steps.windows(2).find(|w| part < w[1].0).map_or(0.0, |w| { self.again = true; w[0].1 + (w[1].1 - w[0].1) * (part - w[0].0) / (w[1].0 - w[0].0) });
            let (sin, cos) = lean.to_radians().sin_cos();
            self.figure(&DESIGN.bell, false, face, Some([cos, sin, -sin, cos, 12.0 - 12.0 * cos + 1.2 * sin, 1.2 - 12.0 * sin - 1.2 * cos]), metal.as_ref(), ground);
            icon *= 0.8 * 1.22;
        } else if shape == "none" { if own.bg.is_none() { ink = look.text(); } }
        else if shape == "leaf" { self.figure("M12 0H21.12A2.88 2.88 0 0 1 24 2.88V12A12 12 0 0 1 12 24H2.88A2.88 2.88 0 0 1 0 21.12V12A12 12 0 0 1 12 0z", false, at, None, None, ground); }
        else { self.fill(at, match shape { "square" => 0.0, "rounded" => at.w * 0.3, _ => at.w / 2.0 }, ground); }
        let Some(known) = DESIGN.slot(slot) else { return };
        let theme = set.look.clone();
        self.mark(slot, at);
        let picture = own.base.as_ref().filter(|b| b.t == "img").and_then(|b| b.v.clone());
        if own.fill == Some(true) && (picture.is_some() || own.ink.is_some()) {
            let corner = if shape == "square" { 0.0 } else { at.w / 2.0 };
            if let Some(src) = picture { self.image(&src, at, corner, 1.0); }
            if let Some(src) = &own.ink { self.image(src, at, corner, 1.0); }
            return;
        }
        let size = icon * grown * own.size.unwrap_or(1.0) as f32;
        self.own_icon(known, &own, &theme, at.center(size).moved(if playing { 0.0 } else { 0.1 * icon * grown }, 0.0), ink);
    }
    pub fn metal(&mut self) -> Option<ID2D1Bitmap1> { self.look_up(&format!("data:image/jpeg;base64,{}", DESIGN.metal), 160.0) }

    /// A field that shows a colour and opens the window to pick another. Gives the new one.
    pub fn swatch(&mut self, key: u64, at: Rect, color: u32) -> Option<u32> {
        self.fill(at, 8.0, color);
        self.border(at, 8.0, white(0.3));
        if self.button(key, at).clicked { let (h, s, v) = hsv(color); self.write(id("hex"), &css(color)); self.picking = Some(Picking { id: key, at, h, s, v, was: color }); self.again = true; }
        self.recolored.filter(|c| c.0 == key).map(|c| c.1)
    }
    pub fn draw_picking(&mut self) {
        self.recolored = None;
        let Some(mut open) = self.picking.take() else { return };
        let gone = self.cover_page(Ink(0, 0.0), 0.0);
        let look = self.look;
        let mut at = rect(open.at.right() - 240.0, open.at.bottom() + 6.0, 240.0, 236.0);
        if at.bottom() > self.size.1 - 8.0 { at.y = (open.at.y - at.h - 6.0).max(8.0); }
        self.shadow(at, 26.0, 12.0, 0.7);
        self.fill(at, 12.0, look.dialog);
        self.border(at, 12.0, white(0.12));
        self.wall(at);
        let field = rect(at.x + 12.0, at.y + 12.0, 216.0, 130.0);
        let touch = self.button(id("color field"), field);
        if touch.held { (open.s, open.v) = (((self.mouse.0 - field.x) / field.w).clamp(0.0, 1.0), 1.0 - ((self.mouse.1 - field.y) / field.h).clamp(0.0, 1.0)); }
        self.p.sloped(field.d(), 6.0, (field.x, 0.0), (field.right(), 0.0), &[(0.0, white(1.0)), (1.0, from_hsv(open.h, 1.0, 1.0).into())]);
        self.p.sloped(field.d(), 6.0, (0.0, field.y), (0.0, field.bottom()), &[(0.0, Ink(0, 0.0)), (1.0, Ink(0, 1.0))]);
        let row = rect(at.x + 12.0, at.y + 154.0, 216.0, 24.0);
        let way = rect(row.x + 38.0, row.y + 6.0, 178.0, 12.0);
        let slide = self.button(id("color hue"), rect(way.x, row.y, way.w, row.h));
        if slide.held { open.h = ((self.mouse.0 - way.x) / way.w).clamp(0.0, 0.9999); }
        let colors: Vec<(f32, Ink)> = (0..=6).map(|n| (n as f32 / 6.0, Ink::from(from_hsv(n as f32 / 6.0 % 1.0, 1.0, 1.0)))).collect();
        self.p.sloped(way.d(), 6.0, (way.x, 0.0), (way.right(), 0.0), &colors);
        let mut now = from_hsv(open.h, open.s, open.v);
        if touch.held || slide.held { self.write(id("hex"), &css(now)); }
        else {
            now = open.was;
            let typed = self.typed(id("hex")).trim().trim_start_matches('#').to_string();
            if typed.len() == 6 && let Ok(value) = u32::from_str_radix(&typed, 16) && value != now && self.focused(id("hex")) { (open.h, open.s, open.v) = hsv(value); now = value; }
        }
        self.input_of(id("hex"), rect(at.x + 12.0, at.y + 190.0, 216.0, 34.0), "#ffffff", false, 7, look.dialog, 8.0, 14.0);
        self.fill(rect(row.x, row.y, 24.0, 24.0), 12.0, now);
        self.border(rect(row.x, row.y, 24.0, 24.0), 12.0, white(0.3));
        for (x, y) in [(field.x + field.w * open.s, field.y + field.h * (1.0 - open.v)), (way.x + way.w * open.h, way.middle())] {
            let dot = rect(x - 8.0, y - 8.0, 16.0, 16.0);
            self.p.border(dot.inset(-1.0, -1.0).d(), 9.0, 1.0, Ink(0, 0.4));
            self.p.border(dot.d(), 8.0, 2.0, white(1.0));
        }
        if now != open.was { open.was = now; self.recolored = Some((open.id, now)); self.again = true; }
        if gone.clicked { self.close_picking(); } else { self.picking = Some(open); }
    }
    pub fn close_picking(&mut self) { self.picking = None; self.drop_field(id("hex")); self.again = true; }
}

impl Screen {
    pub fn customize(&mut self, part: Part, page: Rect, x: f32, w: f32) {
        let look = self.ui.look;
        let key = id(("customize", part as u8));
        let moved = self.ui.roll(key, page);
        let top = page.y - moved;
        let back = if part == Part::Main { "Settings" } else { "Customize" };
        let wide = self.ui.label(back, rect(x + 18.0, top + 28.0, 200.0, 28.3), ty(15.0, 600), look.accent());
        self.ui.slot_or("back", rect(x, top + 28.0, 15.0, 28.3), 15.0, look.accent());
        if self.ui.button(id("back to settings"), rect(x - 4.0, top + 28.0, wide + 26.0, 28.3)).clicked { self.nav.custom = if part == Part::Main { None } else { Some(Part::Main) }; self.ui.again = true; }
        self.ui.text(match part { Part::Main => "Customize", Part::Titles => "Song titles", Part::All => "All buttons" }, x, top + 58.3, w, ty(30.0, 700).space(-0.8), look.text());
        let y = top + 104.8;
        let y = match part { Part::Main => self.themes(x, y, w), Part::Titles => self.title_parts(x, y, w), Part::All => self.all_buttons(x, y, w) };
        self.ui.unroll(key, y + moved - page.y + if part == Part::Main { 48.0 } else { 28.0 });
        // a slider or a colour shows its result right away; letting go saves it
        if self.unsaved && !self.ui.holding() { self.unsaved = false; self.app.design_changed(); }
    }
    fn title_parts(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let look = self.ui.look;
        let mut y = self.group("Preview", x, y, w, 46.9);
        let heading = self.app.heading(&Song::new(serde_json::json!({ "name": SAMPLE })));
        self.ui.text(&heading, x + 14.0, y + 14.0, w - 28.0, ty(14.0, 600), look.text());
        y = self.group("Show in the title", x, y + 66.9, w, 546.6);
        let row = |s: &mut Screen, n: usize, y: f32, first: bool| {
            let part = &TITLE_PARTS[n];
            let on = s.app.titles.on[n];
            if s.set_row(part.id, x, y, w, part.label, part.note, first) { s.app.set_title_part(n, !on); }
            s.ui.switch(id(("part", n)), x + w - 58.0, y + 29.9, on);
        };
        let last = TITLE_PARTS.len() - 1;
        for n in 0..last { row(self, n, y, n == 0); y += 60.85; }
        let on = !self.app.titles.hide_emoji;
        if self.set_row("title emoji", x, y, w, "Emoji", "Stars and other markers", false) { self.app.set_flag("trackerHideEmoji", on); }
        self.ui.switch(id("title emoji"), x + w - 58.0, y + 29.9, on);
        y += 79.8;
        self.ui.fill(rect(x, y, w, 59.8), 14.0, look.surface());
        row(self, last, y, true);
        y + 59.8 + self.ui.text("Song info always shows the full title and credits.", x + 4.0, y + 59.8, w - 8.0, ty(12.0, 400).rows(1.5), look.dim()).1
    }
    fn all_buttons(&mut self, x: f32, mut y: f32, w: f32) -> f32 {
        let look = self.ui.look;
        let count = ((w + 10.0) / 106.0).floor();
        let cell = (w - 10.0 * (count - 1.0)) / count;
        let theme = self.ui.design.set.look.clone();
        for group in &DESIGN.groups {
            y += self.ui.text(&group.name.to_uppercase(), x + 4.0, y, w, ty(12.0, 700).space(0.6), look.dim()).1 + 7.0;
            let slots: Vec<&Slot> = DESIGN.slots.iter().filter(|s| s.group == group.id).collect();
            for line in slots.chunks(count as usize) {
                let t = ty(14.0, 400).rows(1.25).wrap().middle();
                let tall = line.iter().map(|s| self.ui.measure(&s.label, t, cell - 12.0).1).fold(17.5, f32::max) + 61.0;
                for (n, slot) in line.iter().enumerate() {
                    let at = rect(x + n as f32 * (cell + 10.0), y, cell, tall);
                    if !self.ui.sees(at) { continue; }
                    let touch = self.ui.button(id(("cell", &slot.id)), at);
                    self.ui.fill(at, 10.0, if touch.over { look.surface_high() } else { look.surface() });
                    let own = self.ui.design.set.slots.get(&slot.id).cloned().unwrap_or_default();
                    self.ui.cut = Some(super::look::over(look.bg, look.surface()));
                    self.ui.own_icon(slot, &own, &theme, rect(at.x + cell / 2.0 - 12.0, y + 14.0, 24.0, 24.0), look.text());
                    self.ui.cut = None;
                    self.ui.text(&slot.label, at.x + 6.0, y + 47.0, cell - 12.0, t, look.text());
                    if touch.clicked { self.open_editor(&slot.id); }
                }
                y += tall + 10.0;
            }
            y += 10.0;
        }
        y - 20.0
    }
    fn tool(&mut self, key: &str, x: f32, y: f32, text: &str, ground: Ink, ink: Ink) -> (bool, f32) {
        let t = ty(14.0, 600);
        let wide = self.ui.measure(text, t, 400.0).0 + if key.ends_with(" ink") { 24.0 } else { 32.0 };
        let at = rect(x, y, wide, 44.0);
        let touch = self.ui.button(id(("custom tool", key)), at);
        self.ui.fill(at, 10.0, ground);
        if touch.over { self.ui.fill(at, 10.0, white(0.05)); }
        self.ui.label(text, at, t.middle(), ink);
        (touch.clicked, wide)
    }
    fn themes(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let look = self.ui.look;
        let mut y = self.group("Buttons", x, y, w, 242.4);
        for (n, (key, name, note)) in [("player", "Player", "Tap the pencil above any button to change it"), ("menu", "Menu", "Eras, Search, Mix and the rest"), ("options", "Song options", "The list behind the three dots"), ("all", "All buttons", "Every icon on the site in one list")].into_iter().enumerate() {
            let note = if key == "all" { "Every icon in the app in one list" } else { note };
            self.ui.slot_or("forward", rect(x + w - 29.0, y, 15.0, 59.8), 15.0, look.dim());
            if self.set_row(key, x, y, w, name, note, n == 0) {
                if key == "all" { self.nav.custom = Some(Part::All); self.ui.forget(id(("customize", Part::All as u8))); }
                else if key == "options" && self.app.current.is_none() { self.app.say("Play a song first, or use All buttons"); }
                else { self.nav.live = Some(key); self.nav.menu = key == "options"; }
                self.ui.again = true;
            }
            y += 60.85;
        }
        y = self.group("Text", x, y + 19.0, w, 59.8);
        self.ui.slot_or("forward", rect(x + w - 29.0, y, 15.0, 59.8), 15.0, look.dim());
        if self.set_row("song titles", x, y, w, "Song titles", "Features, producers, version numbers and other names", true) { self.nav.custom = Some(Part::Titles); self.ui.forget(id(("customize", Part::Titles as u8))); self.ui.again = true; }
        y += 79.8;

        // themes
        y += self.ui.text("THEMES", x + 4.0, y, w, ty(12.0, 700).space(0.6), look.dim()).1 + 7.0;
        let state = self.app.designer.state.clone();
        let now = state.set.look.clone();
        let count = ((w + 10.0) / 140.0).floor() as usize;
        let cell = (w - 10.0 * (count as f32 - 1.0)) / count as f32;
        let all: Vec<&crate::rules::design::Look> = DESIGN.themes.iter().chain(state.mine.iter().map(|s| &s.look)).collect();
        for (n, theme) in all.iter().enumerate() {
            let at = rect(x + (n % count) as f32 * (cell + 10.0), y + (n / count) as f32 * 96.9, cell, 86.9);
            if !self.ui.sees(at) { continue; }
            let touch = self.ui.button(id(("theme", &theme.id)), at);
            let own = theme.colors.as_ref().map_or_else(|| self.app.tracker_look(), Look::picked);
            self.ui.fill(at, 10.0, own.bg);
            self.ui.cut = Some(own.bg);
            for (n, slot) in ["previous", "play", "next"].into_iter().enumerate() { self.ui.own_icon(DESIGN.slot(slot).unwrap(), &Own::default(), theme, rect(at.x + 15.0 + n as f32 * 34.0, at.y + 15.0, 24.0, 24.0), own.accent()); }
            self.ui.cut = None;
            if theme.font != "default" { self.ui.set_font(&theme.font); }
            self.ui.text(&theme.name, at.x + 15.0, at.y + 53.0, at.w - 30.0, ty(14.0, 600), own.text());
            self.ui.set_font(&now.font);
            if theme.id == now.id { self.ui.p.border(at.d(), 10.0, 2.0, own.accent()); } else { self.ui.border(at, 10.0, if touch.over { white(0.24) } else { look.hair() }); }
            if touch.clicked {
                let message = format!("{} is on", theme.name);
                match state.mine.iter().find(|s| s.look.id == theme.id) { Some(set) => self.app.redesign(&message, |s| s.set = set.clone()), None => self.app.redesign(&message, |s| s.set.look = (*theme).clone()) }
            }
        }
        y += all.len().div_ceil(count) as f32 * 96.9 + 10.0;
        if now.pack.is_some() { y = self.pack_buttons(&now, x, y, w); }

        // the parts of the theme
        y = self.group("Edit this theme", x, y, w, 434.0);
        let colors = self.app.page_colors();
        for (n, (name, value)) in [("Accent", &colors.accent), ("Background color", &colors.bg), ("Panels", &colors.panel), ("Text", &colors.text)].into_iter().enumerate() {
            if n > 0 { self.ui.line(x + 14.0, y - 1.0, w - 28.0, look.hair()); }
            self.ui.label(name, rect(x + 14.0, y, 300.0, 54.0), ty(15.0, 500), look.text());
            if let Some(new) = self.ui.swatch(id(("theme color", n)), rect(x + w - 66.0, y + 11.0, 52.0, 32.0), number(value)) {
                let mut colors = colors.clone();
                *[&mut colors.accent, &mut colors.bg, &mut colors.panel, &mut colors.text][n] = css(new);
                self.adjusted = readable(&colors) != colors;
                self.app.designer.state.set.look.colors = Some(colors);
                self.unsaved = true;
            }
            y += 55.0;
        }
        for (n, (name, list, on)) in [("Font", &DESIGN.fonts, &now.font), ("Icon style", &DESIGN.styles, &now.icons), ("Play button", &DESIGN.buttons, &now.shape)].into_iter().enumerate() {
            self.ui.line(x + 14.0, y - 1.0, w - 28.0, look.hair());
            let at = rect(x, y, w, 51.0);
            self.ui.label(name, at.inset(14.0, 0.0), ty(15.0, 500), look.text());
            let names: Vec<String> = list.iter().map(|l| l.name.clone()).collect();
            let place = list.iter().position(|l| l.id == *on).unwrap_or(0);
            if let Some(new) = self.ui.plain_select(id(("theme part", n)), x + w - 14.0, at, &names, place) {
                let new = list[new].id.clone();
                self.app.redesign("", |s| *[&mut s.set.look.font, &mut s.set.look.icons, &mut s.set.look.shape][n] = new);
            }
            y += 52.0;
        }
        self.ui.line(x + 14.0, y - 1.0, w - 28.0, look.hair());
        self.ui.label("Artwork corners", rect(x + 14.0, y, 300.0, 58.0), ty(15.0, 500), look.text());
        if let Some(part) = self.ui.slider(id("corners"), rect(x + w - 236.0, y + 13.0, 220.0, 32.0), now.corners as f32 / 50.0) { self.app.designer.state.set.look.corners = f64::from((part * 50.0).round()); self.unsaved = true; }
        y += 58.0;
        if self.adjusted { y += self.ui.text("Adjusted a little so everything stays readable.", x + 4.0, y, w - 8.0, ty(12.0, 400).rows(1.5), look.dim()).1; }
        y += 10.0;
        let own = state.mine.iter().any(|s| s.look.id == now.id);
        let mut at = x;
        for (text, on) in [("Save changes", own), ("Save as a new theme", true), ("Delete theme", own)] {
            if !on { continue; }
            let (clicked, wide) = self.tool(text, at, y, text, look.surface_high(), look.text());
            at += wide + 8.0;
            if clicked { match text {
                "Save changes" => self.app.redesign("Theme updated", |s| { let set = s.set.clone(); if let Some(own) = s.mine.iter_mut().find(|m| m.look.id == set.look.id) { *own = set; } }),
                "Delete theme" => self.app.redesign("Theme deleted", |s| { let gone = s.set.look.id.clone(); s.mine.retain(|m| m.look.id != gone); (s.set.look.id, s.set.look.name) = ("custom".into(), "Custom".into()); }),
                _ => self.nav.ask = Some(Ask { hint: "Theme name".into(), text: "Keeps these colors, your icons and your background picture.".into(), ..Ask::name("Save theme", "", "Save", |screen, name| {
                    let name: String = name.chars().take(60).collect();
                    screen.app.redesign("Theme saved", |s| { (s.set.look.id, s.set.look.name) = (format!("mine-{}", now_ms()), name); let set = s.set.clone(); s.mine.push(set); });
                }) }),
            } }
        }
        y += 64.0;

        // the picture behind everything
        match &state.set.bg {
            Some(picture) => {
                y = self.group("Background picture", x, y, w, 58.0);
                self.ui.label("Darken", rect(x + 14.0, y, 300.0, 58.0), ty(15.0, 500), look.text());
                if let Some(part) = self.ui.slider(id("dim"), rect(x + w - 236.0, y + 13.0, 220.0, 32.0), picture.dim as f32 / 0.95) { if let Some(bg) = &mut self.app.designer.state.set.bg { bg.dim = f64::from((part * 95.0).round()) / 100.0; } self.unsaved = true; }
                y += 58.0;
            }
            None => y += self.ui.text("BACKGROUND PICTURE", x + 4.0, y, w, ty(12.0, 700).space(0.6), look.dim()).1 + 7.0,
        }
        y += 10.0;
        let (clicked, wide) = self.tool("picture", x, y, if state.set.bg.is_some() { "Change picture" } else { "Choose a picture" }, look.surface_high(), look.text());
        if clicked {
            let owner = self.ui.owner();
            self.app.away(move || pictures::pick(owner, 1600, false), |app, got| match got {
                Ok(None) => {}
                Ok(Some(src)) => app.redesign("Background set", |s| s.set.bg = Some(Picture { src, dim: s.set.bg.as_ref().map_or(0.6, |b| b.dim) })),
                Err(why) => app.say(why),
            });
        }
        if state.set.bg.is_some() && self.tool("no picture", x + wide + 8.0, y, "Remove", look.surface_high(), look.text()).0 { self.app.redesign("Background removed", |s| s.set.bg = None); }
        y += 64.0;
        if self.tool("reset", x, y, "Reset to the normal look", look.surface_high(), look.text()).0 { self.app.redesign("Back to the normal look. Your saved themes are still here.", |s| s.set = Set::default()); }
        y += 54.0;
        let foot = self.app.designer.problem.clone().unwrap_or_else(|| if self.app.username.is_some() { "Your design follows your account to every device you log in on. Pictures you upload or draw are stored encrypted with it." }
            else { "Your design is saved on this PC only. Nothing you upload or draw leaves it. Log in to use it on your other devices." }.into());
        y + self.ui.text(&foot, x + 4.0, y, w - 8.0, ty(12.0, 400).rows(1.5).wrap(), look.dim()).1
    }
    fn pack_buttons(&mut self, now: &crate::rules::design::Look, x: f32, mut y: f32, w: f32) -> f32 {
        let look = self.ui.look;
        let count = ((w + 10.0) / 106.0).floor();
        let cell = (w - 10.0 * (count - 1.0)) / count;
        let tile = |s: &mut Screen, key: &str, n: usize, y: f32, name: &str, on: bool| {
            let at = rect(x + (n % count as usize) as f32 * (cell + 10.0), y + (n / count as usize) as f32 * 114.9, cell, 104.9);
            let touch = s.ui.button(id(("pack", key)), at);
            s.ui.fill(at, 10.0, white(if touch.over { 0.09 } else { 0.06 }));
            if on { s.ui.p.border(at.d(), 10.0, 2.0, look.accent()); }
            s.ui.text(name, at.x, at.y + 74.0, cell, ty(14.0, 400).middle(), look.text());
            (at, touch.clicked)
        };
        let title = |s: &mut Screen, text: &str, y: f32| y + s.ui.text(text, x + 4.0, y, w, ty(12.0, 700).space(0.6), look.dim()).1 + 7.0;
        y = title(self, "YEAT PLAY BUTTON", y);
        for (n, (key, name)) in [("wheel", "Crop circle"), ("shutter", "2093 shutter"), ("chain", "Chain"), ("bell", "Bell"), ("circle", "Plain")].into_iter().enumerate() {
            let (at, clicked) = tile(self, key, n, y, name, now.shape == key);
            let art = rect(at.x + cell / 2.0 - 26.0, at.y + 14.0, 52.0, 52.0);
            let round = |r: f32| art.center(r * 2.0 / 24.0 * 52.0);
            match DESIGN.rings.get(key) {
                Some(ring) => { self.ui.figure(ring, true, art, None, None, look.text()); self.ui.fill(round(6.3), 30.0, look.sheet); self.ui.fill(round(5.4), 30.0, look.text()); }
                None if key == "bell" => self.ui.figure(&DESIGN.bell, false, art, None, None, look.text()),
                None => self.ui.fill(round(11.0), 30.0, look.text()),
            }
            self.ui.figure("M10.3 8.9v6.2l5-3.1z", false, art, None, None, look.sheet.into());
            if clicked { self.app.redesign("Play button changed", |s| s.set.look.shape = key.into()); }
        }
        y = title(self, "YEAT SKIP BUTTONS", y + (5.0f32 / count).ceil() * 114.9 + 10.0);
        for (n, skip) in DESIGN.skips.iter().enumerate() {
            let (at, clicked) = tile(self, &skip.id, n, y, &skip.name, now.skip.as_ref() == Some(&skip.id));
            for (n, (shape, plain)) in [(&skip.back, "M11.5 5v14L2 12zM21.5 5v14L12 12z"), (&skip.next, "M2.5 5v14l9.5-7zM12.5 5v14l9.5-7z")].into_iter().enumerate() {
                let spot = rect(at.x + cell / 2.0 - 36.0 + n as f32 * 42.0, at.y + 25.0, 30.0, 30.0);
                match DESIGN.shape(shape) { Some(figure) => self.ui.drawings(&figure.shapes, spot, 24.0, 1.0, look.text()), None => self.ui.figure(plain, false, spot, None, None, look.text()) }
            }
            if clicked { self.app.redesign("Skip buttons changed", |s| s.set.look.skip = Some(skip.id.clone())); }
        }
        y + (3.0f32 / count).ceil() * 114.9 + 10.0
    }

    // ---- pencils over the real page ----

    pub fn draw_live(&mut self) {
        let Some(group) = self.nav.live else { return };
        let spots = self.ui.spots.take().unwrap_or_default();
        self.ui.cover_page(Ink(0, 0.28), 0.0);
        let bar = rect(self.ui.size.0 / 2.0 - 210.0, 10.0, 420.0, 60.0);
        self.ui.shadow(bar, 28.0, 8.0, 0.5);
        self.ui.fill(bar, 12.0, BOX);
        self.ui.label("Tap a pencil to change that button", rect(bar.x + 16.0, bar.y, 300.0, 60.0), ty(15.0, 400), PAPER);
        let done = rect(bar.right() - 86.3, bar.y + 8.0, 78.3, 44.0);
        let touch = self.ui.button(id("live done"), done);
        self.ui.fill(done, 9.0, PAPER);
        self.ui.label("Done", done, ty(15.0, 700).middle(), DARK);
        if touch.clicked { self.end_live(); }
        let above = group == "player";
        for slot in DESIGN.slots.iter().filter(|s| s.group == group) {
            let Some((_, at, mark)) = spots.iter().find(|s| s.0 == slot.id) else { continue };
            let at = rect(at.x + (at.w - at.w.max(32.0)) / 2.0, at.y + (at.h - at.h.max(32.0)) / 2.0, at.w.max(32.0), at.h.max(32.0));
            let lift = if above { at.y.clamp(0.0, 18.0) } else { 0.0 };
            let touch = self.ui.button(id(("live", &slot.id)), rect(at.x, at.y - lift, at.w, at.h + lift));
            if touch.over { self.ui.p.border(at.d(), 10.0, 2.0, white(1.0)); } else { self.ui.p.dashed(at.d(), 10.0, 1.0, white(0.5)); }
            let pencil = if above { rect(mark - 10.0, at.y - lift, 20.0, 20.0) } else { rect(mark + 5.0, at.y - 5.0, 20.0, 20.0) };
            self.ui.fill(pencil, 6.0, PAPER);
            self.ui.icon("pencil", pencil, 12.0, DARK);
            if touch.clicked { self.open_editor(&slot.id); }
        }
    }
    pub fn end_live(&mut self) { (self.nav.live, self.nav.menu, self.nav.custom) = (None, false, Some(Part::Main)); self.ui.again = true; }

    // ---- the button editor ----

    pub fn open_editor(&mut self, slot: &str) {
        let Some(slot) = DESIGN.slot(slot) else { return };
        self.editor = Some(Editor { slot, drafts: HashMap::new(), tab: 0, sheet: vec![], shown: None, undo: vec![], drawn: false, pen: None, eraser: false, color: INKS[2], wide: 22.0, asked: false, problem: String::new() });
        self.show_slot(slot);
    }
    fn show_slot(&mut self, slot: &'static Slot) {
        let saved = self.app.designer.state.set.slots.get(&slot.id).cloned().unwrap_or_default();
        let Some(e) = &mut self.editor else { return };
        e.slot = slot;
        e.problem.clear();
        let own = e.drafts.entry(slot.id.clone()).or_insert(saved);
        e.sheet = own.ink.as_ref().and_then(|src| pictures::square(src, SIDE as u32)).unwrap_or_else(|| vec![0; SIDE * SIDE * 4]);
        (e.undo, e.drawn, e.shown) = (vec![], false, None);
        self.ui.again = true;
        self.ui.forget(id("editor"));
    }
    fn keep_drawing(&mut self) {
        let Some(e) = &mut self.editor else { return };
        if !std::mem::take(&mut e.drawn) { return; }
        let ink = if e.sheet.chunks(4).any(|p| p[3] > 0) { pictures::data_url(&pictures::Pixels { w: SIDE as u32, h: SIDE as u32, bytes: e.sheet.clone() }, true) } else { None };
        if let Some(own) = e.drafts.get_mut(&e.slot.id) { own.ink = ink; }
    }
    /// Closes the editor. Without saving it asks once whether that is meant.
    pub fn close_editor(&mut self, keep: bool) {
        self.keep_drawing();
        let slots = &self.app.designer.state.set.slots;
        let Some(e) = &mut self.editor else { return };
        self.ui.again = true;
        let changed = e.drafts.iter().any(|(id, own)| slots.get(id).cloned().unwrap_or_default() != *own);
        if !keep && changed && !std::mem::replace(&mut e.asked, true) { e.problem = "Not saved yet. Click Save to keep it, or close again to throw it away.".into(); return; }
        let drafts = self.editor.take().unwrap().drafts;
        if keep && changed { self.app.redesign("", |s| for (id, own) in drafts { if own == Own::default() { s.set.slots.remove(&id); } else { s.set.slots.insert(id, own); } }); }
    }
    /// Buttons side by side of which one is on.
    fn seg(&mut self, key: &str, at: Rect, names: &[&str], on: usize) -> Option<usize> {
        self.ui.fill(at, 10.0, 0x121517);
        let wide = (at.w - 6.0 - 3.0 * (names.len() as f32 - 1.0)) / names.len() as f32;
        let mut picked = None;
        for (n, name) in names.iter().enumerate() {
            let one = rect(at.x + 3.0 + n as f32 * (wide + 3.0), at.y + 3.0, wide, 40.0);
            if n == on { self.ui.fill(one, 8.0, 0x3A4043); }
            self.ui.label(name, one, ty(14.0, 600).middle(), if n == on { white(1.0) } else { PAPER });
            if self.ui.button(id((key, n)), one).clicked { picked = Some(n); }
        }
        picked
    }
    pub fn draw_editor(&mut self) {
        let Some(mut e) = self.editor.take() else { return };
        // the picture that was picked for it has come
        if let Some((slot, got)) = self.app.uploaded.take() { match got { Ok(src) => if let Some(own) = e.drafts.get_mut(&slot) { own.base = Some(Base::new("img", &src)); }, Err(why) => e.problem = why } }
        let (look, theme) = (self.ui.look, self.app.designer.state.set.look.clone());
        let (width, height) = self.ui.size;
        self.ui.cover_page(Ink(0, 0.6), 0.0);
        let tall = self.tall.get(&90).copied().unwrap_or(600.0);
        let at = rect((width / 2.0 - 220.0).round(), ((height - tall.min(height)) / 2.0).max(0.0), 440.0, tall.min(height));
        self.ui.fill(at, 16.0, BOX);
        self.ui.wall(at);
        let key = id("editor");
        let moved = self.ui.roll(key, at);
        let (x, top, w) = (at.x + 16.0, at.y - moved, 408.0);
        let slot = e.slot;
        let mut own = e.drafts.get(&slot.id).cloned().unwrap_or_default();
        let (mut close, mut pair, touched) = (None, None, self.ui.mouse_down());
        if touched && !e.problem.is_empty() && !e.asked { e.problem.clear(); }
        self.ui.label(&slot.label, rect(x, top + 14.0, 300.0, 44.0), ty(20.0, 700), PAPER);
        let cross = rect(at.right() - 50.0, top + 14.0, 44.0, 44.0);
        self.ui.icon("close", cross, 20.0, PAPER);
        if self.ui.button(id("close editor"), cross).clicked { close = Some(false); }
        let mut y = top + 58.0;
        if let Some(other) = DESIGN.slot(&slot.pair) {
            let both: Vec<&'static Slot> = DESIGN.slots.iter().filter(|s| s.id == slot.id || s.id == other.id).collect();
            pair = self.seg("pair", rect(x, y + 10.0, w, 46.0), &[&both[0].label, &both[1].label], usize::from(both[1].id == slot.id)).map(|n| both[n]).filter(|s| s.id != slot.id);
            y += 66.0;
        }

        // the button, large
        let side = 240.0f32.min(height * 0.34);
        let stage = rect(at.x + (440.0 - side) / 2.0, y, side, side);
        let play = slot.id == "play" || slot.id == "pause";
        let solid = play && theme.shape != "none";
        self.ui.fill(stage.inset(-1.0, -1.0), 15.0, 0x3A4043);
        let ground = own.bg.as_ref().map_or(if solid { look.text } else { look.bg }, |c| number(c));
        self.ui.fill(stage, 14.0, ground);
        let ink = match &own.bg { Some(bg) if own.fill != Some(true) => number(ink_on(bg)).into(), _ => match slot.tone.as_str() { _ if play && !solid => look.text(), "bg" => look.bg.into(), "green" => look.accent(), _ => look.text() } };
        self.ui.cut = Some(ground);
        self.ui.own_icon(slot, &Own { ink: None, ..own.clone() }, &theme, stage, ink);
        self.ui.cut = None;
        if e.tab == 2 {
            let touch = self.ui.button(id("draw"), stage);
            let spot = ((self.ui.mouse.0 - stage.x) / side * SIDE as f32, (self.ui.mouse.1 - stage.y) / side * SIDE as f32);
            if touch.held {
                if e.pen.is_none() { e.undo.push(e.sheet.clone()); if e.undo.len() > 20 { e.undo.remove(0); } e.drawn = true; e.asked = false; e.problem.clear(); }
                let from = e.pen.unwrap_or(spot);
                if e.pen != Some(spot) { stroke(&mut e.sheet, from, spot, e.wide, (!e.eraser).then_some(e.color)); e.shown = None; }
                e.pen = Some(spot);
            } else { e.pen = None; }
        }
        if e.shown.is_none() { e.shown = self.ui.p.picture(SIDE as u32, SIDE as u32, &e.sheet).ok(); }
        if let Some(shown) = &e.shown { self.ui.p.image(shown, stage.d(), 14.0, 1.0); }
        y += side + 10.0;
        if let Some(tab) = self.seg("tabs", rect(x, y, w, 46.0), &["Icons", "Upload", "Draw", "Style"], e.tab) { (e.tab, e.asked) = (tab, false); self.ui.again = true; }
        y += 56.0;

        let base = DESIGN.base(&slot.id, Some(&own), &theme);
        let line = |s: &mut Screen, y: f32, text: &str| s.ui.label(text, rect(x, y, 300.0, 46.0), ty(15.0, 400), PAPER);
        let fill = |s: &mut Screen, y: f32, own: &mut Own| {
            line(s, y, "Fill the whole button");
            let on = own.fill == Some(true);
            let tick = rect(x + w - 22.0, y + 12.0, 22.0, 22.0);
            if on { s.ui.fill(tick, 3.0, PAPER); s.ui.icon("check", tick, 16.0, DARK); } else { s.ui.fill(tick, 3.0, 0x3B3B3B); s.ui.border(tick, 3.0, Ink(0x858585, 1.0)); }
            if s.ui.button(id("fill all"), rect(x, y, w, 46.0)).clicked { own.fill = (!on).then_some(true); }
        };
        let raised: Ink = RAISED.into();
        match e.tab {
            0 => {
                let cell = (w - 36.0) / 7.0;
                let all = DESIGN.styles.iter().map(|s| Base::new("style", &s.id)).chain(DESIGN.shapes.iter().map(|s| Base::new("shape", &s.id)));
                let mut count = 0;
                for (n, one) in all.enumerate() {
                    count = n + 1;
                    let at = rect(x + (n % 7) as f32 * (cell + 6.0), y + (n / 7) as f32 * 54.0, cell, 48.0);
                    if !self.ui.sees(at) { continue; }
                    let touch = self.ui.button(id(("icon", n)), at);
                    let ground = if touch.over { RAISED } else { 0x272C2F };
                    self.ui.fill(at, 10.0, ground);
                    if one == base { self.ui.p.border(at.d(), 10.0, 2.0, white(1.0)); }
                    self.ui.cut = Some(ground);
                    self.ui.own_icon(slot, &Own { base: Some(one.clone()), ..Default::default() }, &theme, at.center(24.0), PAPER);
                    self.ui.cut = None;
                    // choosing what the theme already uses means "follow the theme" again
                    if touch.clicked { own.base = (one != DESIGN.base(&slot.id, None, &theme)).then_some(one); e.asked = false; }
                }
                y += (count as f32 / 7.0).ceil() * 54.0 - 6.0;
            }
            1 => {
                let has = base.t == "img";
                if self.tool("upload", x, y, if has { "Choose another picture" } else { "Choose a picture" }, raised, PAPER).0 {
                    let (owner, name) = (self.ui.owner(), slot.id.clone());
                    self.app.away(move || pictures::pick(owner, 256, true), move |app, got| app.uploaded = got.transpose().map(|got| (name, got)));
                }
                y += 54.0;
                if has { fill(self, y, &mut own); y += 50.0; }
                y += self.ui.text("PNGs with a see-through background look best. You can draw on top of it after.", x, y, w, ty(14.0, 400).wrap(), Ink(0xB9C0C2, 1.0)).1;
            }
            2 => {
                let wide = self.tool("undo ink", x + w - 126.1, y + 1.0, "Undo", raised, PAPER);
                let clear = self.tool("clear ink", x + w - 60.0, y + 1.0, "Clear", raised, PAPER);
                if let Some(n) = self.seg("pencil", rect(x, y, w - 132.1, 46.0), &["Pencil", "Eraser"], usize::from(e.eraser)) { e.eraser = n == 1; self.ui.again = true; }
                if wide.0 || self.undo_ink { if let Some(last) = e.undo.pop() { (e.sheet, e.shown, e.drawn) = (last, None, true); self.ui.again = true; } }
                if clear.0 { e.undo.push(std::mem::replace(&mut e.sheet, vec![0; SIDE * SIDE * 4])); (e.shown, e.drawn) = (None, true); self.ui.again = true; }
                y += 54.0;
                let step = 34.0 + (w - 290.0) / 7.0;
                for (n, color) in INKS.into_iter().enumerate() {
                    let at = rect(x + n as f32 * step, y, 34.0, 44.0);
                    let dot = at.center(26.0);
                    let on = e.color == color;
                    self.ui.fill(dot.inset(if on { -4.0 } else { -1.0 }, if on { -4.0 } else { -1.0 }), 17.0, if on { 0xFFFFFF } else { 0x6A7274 });
                    if on { self.ui.fill(dot.inset(-2.0, -2.0), 15.0, BOX); }
                    self.ui.fill(dot, 13.0, color);
                    if self.ui.button(id(("ink", n)), at).clicked { (e.color, e.eraser) = (color, false); self.ui.again = true; }
                }
                if let Some(color) = self.ui.swatch(id("any ink"), rect(x + w - 52.0, y + 6.0, 52.0, 32.0), e.color) { (e.color, e.eraser) = (color, false); }
                y += 44.0;
                line(self, y, "Pencil size");
                if let Some(part) = self.ui.slider_in(id("pencil size"), rect(x + w - 222.0, y + 7.0, 220.0, 32.0), (e.wide - 4.0) / 76.0, PAPER) { e.wide = 4.0 + (part * 76.0).round(); }
                y += 46.0;
                if slot.button { fill(self, y, &mut own); y += 46.0; }
                y += 10.0;
                let blank = base.t == "blank";
                if self.tool("blank", x, y, if blank { "Bring the icon back" } else { "Hide the icon and draw from scratch" }, raised, PAPER).0 { own.base = (!blank).then_some(Base { t: "blank".into(), v: None }); }
                y += 44.0;
            }
            _ => {
                let size = own.size.unwrap_or(1.0);
                line(self, y, "Icon color");
                if let Some(color) = self.ui.swatch(id("icon color"), rect(x + w - 52.0, y + 7.0, 52.0, 32.0), own.color.as_ref().map_or(0xFFFFFF, |c| number(c))) { own.color = Some(css(color)); e.asked = false; }
                y += 46.0;
                if slot.button {
                    line(self, y, "Button color");
                    if let Some(color) = self.ui.swatch(id("button color"), rect(x + w - 52.0, y + 7.0, 52.0, 32.0), own.bg.as_ref().map_or(0x222222, |c| number(c))) { own.bg = Some(css(color)); e.asked = false; }
                    y += 46.0;
                }
                line(self, y, "Size");
                if let Some(part) = self.ui.slider_in(id("icon size"), rect(x + w - 222.0, y + 7.0, 220.0, 32.0), (size as f32 - 0.5) / 1.3, PAPER) { let new = f64::from((50.0 + part * 130.0).round()) / 100.0; own.size = (new != 1.0).then_some(new); e.asked = false; }
                y += 56.0;
                if self.tool("theme colors", x, y, "Use the theme's color and size", raised, PAPER).0 { (own.color, own.bg, own.size) = (None, None, None); }
                y += 44.0;
            }
        }
        if !e.problem.is_empty() { y += 6.0 + self.ui.text(&e.problem.clone(), x, y + 6.0, w, ty(14.0, 400).wrap(), Ink(0xFFA79F, 1.0)).1; }
        y += 12.0;
        let reset = rect(x, y, 113.4, 44.0);
        self.ui.label("Reset button", reset, ty(14.0, 600).middle(), PAPER);
        let again = self.ui.button(id("reset button"), reset).clicked;
        let save = rect(x + w - 200.0, y, 200.0, 44.0);
        self.ui.fill(save, 9.0, PAPER);
        self.ui.label("Save", save, ty(14.0, 700).middle(), DARK);
        if self.ui.button(id("save button"), save).clicked { close = Some(true); }
        let tall = y + 58.0 - top;
        self.ui.unroll(key, tall);
        if self.tall.insert(90, tall).is_none_or(|old| (old - tall).abs() > 0.5) { self.ui.again = true; }
        if again { own = Own::default(); e.asked = false; }
        e.drafts.insert(slot.id.clone(), own);
        self.undo_ink = false;
        self.editor = Some(e);
        if again { self.show_slot(slot); }
        if let Some(other) = pair { self.keep_drawing(); self.show_slot(other); }
        if let Some(keep) = close { self.close_editor(keep); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_there_and_back() {
        for color in [0x000000, 0xFFFFFF, 0xFF4438, 0x4CE364, 0x5CC8FF, 0x123456, 0x808080] { let (h, s, v) = hsv(color); assert_eq!(from_hsv(h, s, v), color, "{color:06x}"); }
    }
    #[test]
    fn a_pencil_and_an_eraser() {
        let mut sheet = vec![0; SIDE * SIDE * 4];
        stroke(&mut sheet, (100.0, 100.0), (200.0, 100.0), 20.0, Some(0xFF4438));
        assert_eq!(sheet[(100 * SIDE + 150) * 4..][..4], [0x38, 0x44, 0xFF, 255]);
        assert_eq!(sheet[(120 * SIDE + 150) * 4 + 3], 0);
        stroke(&mut sheet, (150.0, 100.0), (150.0, 100.0), 10.0, None);
        assert_eq!(sheet[(100 * SIDE + 150) * 4 + 3], 0);
        assert_eq!(sheet[(100 * SIDE + 120) * 4 + 3], 255);
        stroke(&mut sheet, (-50.0, -50.0), (900.0, 900.0), 80.0, Some(0));
    }
    #[test]
    fn undoing_leaves_newer_themes_alone() {
        let set = |id: &str, corners: f64| Set { look: crate::rules::design::Look { id: id.into(), corners, ..Default::default() }, ..Default::default() };
        let (a, b, c) = (set("a", 1.0), set("b", 1.0), set("c", 1.0));
        // b was added here, c came from the account later
        assert_eq!(undone(&[a.clone()], &[a.clone(), b.clone()], &[a.clone(), b.clone(), c.clone()]), [a.clone(), c.clone()]);
        // a was deleted here
        assert_eq!(undone(&[a.clone(), b.clone()], &[b.clone()], &[b.clone(), c.clone()]), [a.clone(), b.clone(), c.clone()]);
        // a changed in the account since
        assert_eq!(undone(&[a.clone()], &[a.clone(), b], &[set("a", 9.0)]), [set("a", 9.0)]);
    }
}
