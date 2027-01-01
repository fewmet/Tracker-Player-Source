//! What every screen is made of. A screen is a function that draws itself anew each time and says on the way what can be clicked;
//! what was clicked is told to it the next time it draws.

use super::{look::Look, pictures::{Album, Pictures, Seen, Wanted, blurred, shadow}};
use crate::{paint::{Ink, Paint, Type, area, ty}, rules::{design::{Base, DESIGN, Drawing, State, ink_on}, path::svg_path}};
use std::{cell::RefCell, collections::HashMap, hash::{DefaultHasher, Hash, Hasher}, sync::{Arc, LazyLock}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::*, Graphics::{Direct2D::*, DirectWrite::IDWriteTextLayout, Gdi::*}, UI::{Controls::*, Input::KeyboardAndMouse::{GetFocus, SetFocus}, Shell::{DefSubclassProc, SetWindowSubclass}, WindowsAndMessaging::*}}, core::*};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }
impl Rect {
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn middle(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn has(&self, (x, y): (f32, f32)) -> bool { x >= self.x && x < self.right() && y >= self.y && y < self.bottom() }
    pub fn inset(&self, x: f32, y: f32) -> Rect { rect(self.x + x, self.y + y, self.w - x * 2.0, self.h - y * 2.0) }
    pub fn moved(&self, x: f32, y: f32) -> Rect { rect(self.x + x, self.y + y, self.w, self.h) }
    /// A square of [size] in the middle.
    pub fn center(&self, size: f32) -> Rect { rect(self.x + (self.w - size) / 2.0, self.y + (self.h - size) / 2.0, size, size) }
    pub fn cut(&self, other: Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        rect(x, y, (self.right().min(other.right()) - x).max(0.0), (self.bottom().min(other.bottom()) - y).max(0.0))
    }
    pub fn d(&self) -> Common::D2D_RECT_F { area(self.x, self.y, self.w, self.h) }
}
use windows::Win32::Graphics::Direct2D::Common;

pub fn id(what: impl Hash) -> u64 { let mut h = DefaultHasher::new(); what.hash(&mut h); h.finish() }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Touch, Plain, Scroll }
#[derive(Clone, Copy, Debug)]
struct Hit { id: u64, at: Rect, kind: Kind, /// the Tab key stops here
    stop: bool }

#[derive(Clone, Copy, Default, Debug)]
pub struct Touch {
    pub over: bool,
    pub held: bool,
    pub clicked: bool,
    /// with the right button
    pub second: bool,
    /// held a moment ago, and let go anywhere
    pub dropped: bool,
}
#[derive(Default, Clone, Copy)]
struct Scroll { at: f32, to: f32, speed: f32, tall: f32, area: Rect, grip: Option<f32>, slow: bool }

/// One picture further on the way to [to]: it starts and stops softly, and a new turn of the wheel goes on from the speed it has.
fn glide(at: f32, speed: f32, to: f32, pull: f32, took: f32) -> (f32, f32) {
    let (off, left) = (at - to, (-pull * took).exp());
    let push = speed + pull * off;
    (to + (off + push * took) * left, (speed - pull * push * took) * left)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key { Enter, Escape, Tab, Up, Down }
struct Field { window: HWND, text: String, at: Rect, shown: bool, clear: bool, used: u64, layer: usize, size: f32, changed: bool, limit: usize, ground: u32, ink: u32, family: String }

/// A list of choices that is open: whose it is, where, what is in it and which one is on.
pub struct Choices { pub id: u64, pub at: Rect, pub names: Vec<String>, pub on: usize }

struct Drawn { shape: ID2D1PathGeometry, pen: Option<ID2D1StrokeStyle> }

#[derive(Default)]
struct Shared { inks: HashMap<isize, (u32, u32, HBRUSH)>, changed: Vec<isize>, keys: Vec<(isize, Key)> }
thread_local!(static FIELDS: RefCell<Shared> = RefCell::default());

pub struct Ui {
    pub p: Paint,
    pub look: Look,
    pub design: State,
    pub size: (f32, f32),
    pub mouse: (f32, f32),
    pub now: Instant,
    pub start: Instant,
    /// when the listener last scrolled
    pub wheeled: Instant,
    pub took: f32,
    pub turn: u64,
    /// something moves, so the next picture follows at once
    pub again: bool,
    /// where the page may draw and be clicked now
    clips: Vec<Rect>,
    hits: Vec<Hit>,
    next: Vec<Hit>,
    hot: Option<u64>,
    down: Option<u64>,
    up: Option<u64>,
    clicked: Option<u64>,
    /// what the Tab key went to
    tabbed: Option<u64>,
    second: Option<u64>,
    pub press: (f32, f32),
    scrolls: HashMap<u64, Scroll>,
    fields: HashMap<u64, Field>,
    layer: usize,
    window: HWND,
    texts: HashMap<u64, (IDWriteTextLayout, (f32, f32), u64)>,
    shapes: HashMap<u64, Drawn>,
    pub album: Album,
    pub pictures: Arc<Pictures>,
    pub arrived: Arc<dyn Fn(Wanted, Option<super::pictures::Pixels>) + Send + Sync>,
    shade: Option<ID2D1Bitmap1>,
    wanted: Option<u64>,
    glow: Option<(u32, windows::Win32::Graphics::Direct2D::ID2D1Bitmap1)>,
    ambient: [Option<(String, ID2D1Bitmap1, Instant)>; 2],
    pub choices: Option<Choices>,
    picked: Option<(u64, usize)>,
    tip: Option<(u64, String, Rect)>,
    hot_since: Instant,
    fades: HashMap<u64, (f32, u64)>,
    /// goes up when the graphics card went away and everything it held with it
    pub device: u32,
    pub hand: bool,
    /// another shape for the mouse
    pub point: Option<tao::window::CursorIcon>,
    /// what shows through the holes of an icon that is cut out of a disc
    pub cut: Option<u32>,
    /// where every button is, while the pencils of Customize lie over them: the slot, the button around it, the middle of the icon
    pub spots: Option<Vec<(String, Rect, f32)>>,
    /// a picture for a button that is switched off is seen through
    pub faded: bool,
    pub ring: f32,
    pub rang: (bool, Option<Instant>),
    pub picking: Option<super::customize::Picking>,
    pub recolored: Option<(u64, u32)>,
    fonts: [String; 6],
}

#[derive(serde::Deserialize)]
struct IconFile { size: f64, shapes: Vec<Drawing> }
static ICONS: LazyLock<HashMap<String, IconFile>> = LazyLock::new(|| serde_json::from_str(include_str!("icons.json")).unwrap());

impl Ui {
    pub fn new(p: Paint, window: HWND, pictures: Arc<Pictures>, arrived: Arc<dyn Fn(Wanted, Option<super::pictures::Pixels>) + Send + Sync>) -> Ui {
        let now = Instant::now();
        let fonts = [p.family().to_string(), p.find_family(&["Arial Rounded MT Bold", "Nunito", "Trebuchet MS", "Arial"]), p.find_family(&["Georgia", "Times New Roman"]), p.find_family(&["Consolas", "Roboto Mono", "Courier New"]), p.find_family(&["Avenir Next Condensed", "Arial Narrow", "Roboto Condensed", "Arial"]), p.find_family(&["Segoe UI", p.family()])];
        Ui { p, look: Look::green(), design: State::default(), size: (0.0, 0.0), mouse: (-1.0, -1.0), now, start: now, wheeled: now.checked_sub(Duration::from_secs(60)).unwrap_or(now), took: 0.0, turn: 0, again: false, clips: vec![], hits: vec![], next: vec![], hot: None, down: None, up: None, clicked: None, tabbed: None, second: None,
            press: (0.0, 0.0), scrolls: HashMap::new(), fields: HashMap::new(), layer: 0, window, texts: HashMap::new(), shapes: HashMap::new(), album: Album { have: HashMap::new() }, pictures, arrived, shade: None, wanted: None, glow: None, ambient: [None, None],
            choices: None, picked: None, tip: None, hot_since: now, fades: HashMap::new(), device: 0, hand: false, point: None, cut: None, spots: None, faded: false, ring: 0.0, rang: (false, None), picking: None, recolored: None, fonts }
    }
    /// One of the fonts of Customize.
    pub fn set_font(&mut self, name: &str) {
        let n = ["default", "rounded", "serif", "mono", "narrow", "system"].iter().position(|f| *f == name).unwrap_or(0);
        if self.p.family() != self.fonts[n] { self.p.use_family(&self.fonts[n]); }
    }
    pub fn owner(&self) -> isize { self.window.0 as isize }
    pub fn holding(&self) -> bool { self.down.is_some() }
    pub fn mouse_down(&self) -> bool { self.down.is_some() }
    /// After the graphics card went away nothing made with it can be used.
    pub fn renew(&mut self, p: Paint) {
        self.p = p;
        self.device += 1;
        self.shapes.clear();
        self.texts.clear();
        self.album.have.clear();
        self.shade = None;
        self.glow = None;
        self.ambient = [None, None];
    }

    // ---- what the window reports ----

    fn at(&self, spot: (f32, f32), wanted: impl Fn(&Hit) -> bool) -> Option<u64> { self.hits.iter().rev().find(|h| h.at.has(spot) && (h.kind == Kind::Plain || wanted(h))).filter(|h| wanted(h)).map(|h| h.id) }
    pub fn moved(&mut self, x: f32, y: f32) { self.mouse = (x, y); }
    pub fn pressed(&mut self) {
        self.press = self.mouse;
        self.tabbed = None;
        self.down = self.at(self.mouse, |h| h.kind == Kind::Touch);
        // a click beside a text box ends the typing
        if self.typing() { unsafe { let _ = SetFocus(Some(self.window)); } }
    }
    pub fn released(&mut self) {
        self.up = self.down.take();
        self.clicked = self.up.filter(|down| self.at(self.mouse, |h| h.kind == Kind::Touch) == Some(*down));
    }
    pub fn pressed_second(&mut self) { self.second = self.at(self.mouse, |h| h.kind == Kind::Touch); }
    pub fn wheel(&mut self, by: f32) {
        if self.choices.is_some() { self.choices = None; }
        if let Some(scroll) = self.at(self.mouse, |h| h.kind == Kind::Scroll).and_then(|id| self.scrolls.get_mut(&id)) { scroll.to = (scroll.to - by).clamp(0.0, (scroll.tall - scroll.area.h).max(0.0)); scroll.slow = false; self.wheeled = Instant::now(); }
    }
    /// Keys pressed in a text box, with the box they were pressed in.
    pub fn keys(&mut self) -> Vec<(u64, Key)> {
        let keys = FIELDS.with_borrow_mut(|f| std::mem::take(&mut f.keys));
        keys.into_iter().filter_map(|(window, key)| Some((*self.fields.iter().find(|f| f.1.window.0 as isize == window)?.0, key))).collect()
    }
    pub fn typing(&self) -> bool { let on = unsafe { GetFocus() }; self.fields.values().any(|f| f.shown && f.window == on) }

    // ---- a picture ----

    pub fn begin(&mut self) {
        let now = Instant::now();
        // after a rest the time since the last picture says nothing: what starts to move now would jump
        self.took = now.duration_since(self.now).as_secs_f32().min(if self.again { 0.05 } else { 1.0 / 60.0 });
        self.now = now;
        self.turn += 1;
        self.size = self.p.size;
        self.again = self.clicked.is_some() || self.second.is_some() || self.up.is_some() || self.picked.is_some();
        self.clips = vec![rect(0.0, 0.0, self.size.0, self.size.1)];
        self.hits = std::mem::take(&mut self.next);
        let hot = if self.down.is_some() { self.down } else { self.at(self.mouse, |h| h.kind == Kind::Touch) };
        if hot != self.hot { (self.hot, self.hot_since, self.again) = (hot, now, true); }
        (self.layer, self.hand, self.point, self.tip) = (0, false, None, None);
        for window in FIELDS.with_borrow_mut(|f| std::mem::take(&mut f.changed)) {
            let Some(field) = self.fields.values_mut().find(|f| f.window.0 as isize == window) else { continue };
            let text = typed(field.window);
            field.changed |= text != field.text;
            field.text = text;
        }
        for scroll in self.scrolls.values_mut() {
            let most = (scroll.tall - scroll.area.h).max(0.0);
            scroll.to = scroll.to.min(most);
            let (at, speed) = glide(scroll.at, scroll.speed, scroll.to, if scroll.slow { 12.0 } else { 24.0 }, self.took);
            (scroll.at, scroll.speed) = (at.clamp(0.0, most.max(scroll.to)), speed);
            if (scroll.to - at).abs() < 0.3 && speed.abs() < 15.0 { (scroll.at, scroll.speed) = (scroll.to, 0.0); } else { self.again = true; }
        }
        self.p.begin(self.look.bg.into());
    }
    pub fn end(&mut self) -> Result<()> {
        if let Some(on) = self.tabbed {
            match self.next.iter().rev().find(|h| h.id == on) {
                Some(hit) => { let at = hit.at.inset(-3.0, -3.0); self.p.border(at.d(), (at.h / 2.0).min(11.0), 2.0, Ink(0xFFFFFF, 0.95)); }
                None => self.tabbed = None,
            }
        }
        if let Some((_, text, at)) = self.tip.take() { self.draw_tip(&text, at); }
        (self.clicked, self.second, self.up, self.picked) = (None, None, None, self.picked.take().filter(|_| false));
        self.show_fields();
        let turn = self.turn;
        self.texts.retain(|_, t| t.2 + 600 > turn);
        self.fades.retain(|_, f| f.1 + 2 > turn);
        if self.album.have.len() > 500 { self.album.have.retain(|_, seen| !matches!(seen, Seen::Here { used, .. } if *used + 200 < turn)); }
        self.p.end()
    }

    /// What is drawn from here on lies over everything before it: nothing below can be clicked, and text boxes below are only drawn.
    pub fn cover_page(&mut self, dark: Ink, blur: f32) -> Touch {
        self.layer += 1;
        let all = rect(0.0, 0.0, self.size.0, self.size.1);
        if blur > 0.0 { self.p.frost(all.d(), 0.0, blur); }
        self.p.round(all.d(), 0.0, dark);
        self.next.push(Hit { id: 1, at: all, kind: Kind::Plain, stop: false });
        self.touch(id(("page below", self.layer)), all)
    }
    /// Part of the page that clicks don't go through.
    pub fn wall(&mut self, at: Rect) { self.next.push(Hit { id: 1, at: at.cut(self.clip()), kind: Kind::Plain, stop: false }); }
    pub fn raise(&mut self) { self.layer += 1; }
    pub fn layer(&self) -> usize { self.layer }

    pub fn clip(&self) -> Rect { *self.clips.last().unwrap() }
    pub fn push(&mut self, at: Rect) { let cut = at.cut(self.clip()); self.p.clip(cut.d()); self.clips.push(cut); }
    /// Draws with nothing but this area to clip by.
    pub fn with_room(&mut self, at: Rect, draw: impl FnOnce(&mut Ui)) { let old = std::mem::replace(&mut self.clips, vec![at]); draw(self); self.clips = old; }
    pub fn pop(&mut self) { self.p.unclip(); self.clips.pop(); }
    pub fn sees(&self, at: Rect) -> bool { let cut = at.cut(self.clip()); cut.w > 0.0 && cut.h > 0.0 }

    pub fn touch(&mut self, id: u64, at: Rect) -> Touch {
        let cut = at.cut(self.clip());
        if cut.w > 0.0 && cut.h > 0.0 { self.next.push(Hit { id, at: cut, kind: Kind::Touch, stop: false }); }
        let over = self.hot == Some(id);
        Touch { over, held: self.down == Some(id), clicked: self.clicked == Some(id), second: self.second == Some(id), dropped: self.up == Some(id) }
    }
    /// Clickable, with the hand as the pointer.
    pub fn button(&mut self, id: u64, at: Rect) -> Touch { let touch = self.touch(id, at); self.hand |= touch.over; self.stop(id); touch }
    /// The Tab key stops at what was just drawn.
    pub fn stop(&mut self, id: u64) { if let Some(hit) = self.next.last_mut().filter(|h| h.id == id) { hit.stop = true; } }
    /// Goes from 0 to 1 and back in a moment.
    pub fn fade(&mut self, id: u64, on: bool) -> f32 { self.fade_over(id, on, 0.12) }
    pub fn fade_over(&mut self, id: u64, on: bool, seconds: f32) -> f32 {
        let step = self.took / seconds;
        let known = self.fades.entry(id).or_insert((if on { 1.0 } else { 0.0 }, 0));
        known.0 = if on { (known.0 + step).min(1.0) } else { (known.0 - step).max(0.0) };
        known.1 = self.turn;
        self.again |= known.0 > 0.0 && known.0 < 1.0;
        known.0
    }
    pub fn hint(&mut self, touch: Touch, id: u64, text: &str, at: Rect) {
        if !touch.over || touch.held { return; }
        if self.now.duration_since(self.hot_since) > Duration::from_millis(500) { self.tip = Some((id, text.into(), at)); } else { self.again = true; }
    }
    fn draw_tip(&mut self, text: &str, at: Rect) {
        let t = ty(12.0, 500);
        let (w, h) = self.measure(text, t, 300.0);
        let mut place = rect((at.x + at.w / 2.0 - w / 2.0 - 9.0).clamp(6.0, (self.size.0 - w - 24.0).max(6.0)), at.y - h - 16.0, w + 18.0, h + 10.0);
        if place.y < 4.0 { place.y = at.bottom() + 6.0; }
        self.fill(place, 7.0, self.look.dialog);
        self.border(place, 7.0, Ink(0xFFFFFF, 0.12));
        self.text(text, place.x + 9.0, place.y + 5.0, 300.0, t, self.look.text());
    }

    // ---- drawing ----

    pub fn fill(&self, at: Rect, corner: f32, ink: impl Into<Ink>) { if self.sees(at) { self.p.round(at.d(), corner, ink.into()); } }
    pub fn border(&self, at: Rect, corner: f32, ink: impl Into<Ink>) { if self.sees(at) { self.p.border(at.d(), corner, 1.0, ink.into()); } }
    pub fn line(&self, x: f32, y: f32, w: f32, ink: impl Into<Ink>) { self.fill(rect(x, y, w, 1.0), 0.0, ink); }

    pub fn layout(&mut self, text: &str, t: Type, width: f32) -> (IDWriteTextLayout, (f32, f32)) {
        let key = id((text, self.p.family(), t.size.to_bits(), t.weight, t.space.to_bits(), t.lines, t.align, t.even, t.rows.to_bits(), width.to_bits()));
        let turn = self.turn;
        if let Some(known) = self.texts.get_mut(&key) { known.2 = turn; return (known.0.clone(), known.1); }
        let (layout, size) = self.p.set(text, t, width).expect("Windows can set a text");
        self.texts.insert(key, (layout.clone(), size, turn));
        (layout, size)
    }
    pub fn measure(&mut self, text: &str, t: Type, width: f32) -> (f32, f32) { self.layout(text, t, width).1 }
    /// Draws the text with its top at [y] and says how wide and tall it is.
    pub fn text(&mut self, text: &str, x: f32, y: f32, width: f32, t: Type, ink: impl Into<Ink>) -> (f32, f32) {
        let (layout, size) = self.layout(text, t, width);
        if self.sees(rect(x, y, width.max(1.0), size.1)) { self.p.put(&layout, x, y, ink.into()); }
        size
    }
    /// In the middle of the area, seen from above.
    pub fn label(&mut self, text: &str, at: Rect, t: Type, ink: impl Into<Ink>) -> f32 {
        let (_, (w, h)) = self.layout(text, t, at.w);
        self.text(text, at.x, at.y + (at.h - h) / 2.0, at.w, t, ink);
        w
    }
    /// The same, held to the right end of the area.
    pub fn ending(&mut self, text: &str, at: Rect, t: Type, ink: impl Into<Ink>) -> f32 { self.label(text, at, t.right(), ink) }
    /// Pieces one after another on one line. What does not fit ends in dots.
    pub fn pieces(&mut self, all: &[(&str, Ink, i32)], x: f32, middle: f32, width: f32, size: f32) -> f32 {
        let mut at = x;
        for (text, ink, weight) in all {
            let left = x + width - at;
            if left < size { break; }
            let (w, h) = self.measure(text, ty(size, *weight), left);
            self.text(text, at, middle - h / 2.0, left, ty(size, *weight), *ink);
            at += w;
        }
        at - x
    }

    fn drawing(&mut self, d: &Drawing) -> Option<&Drawn> {
        let key = id((&d.d, d.round, d.joined, d.even));
        if !self.shapes.contains_key(&key) {
            let shape = self.p.shape(&svg_path(&d.d), d.even == Some(true)).ok()?;
            let pen = self.p.pen(d.round, d.joined).ok();
            self.shapes.insert(key, Drawn { shape, pen });
        }
        self.shapes.get(&key)
    }
    pub fn drawings(&mut self, shapes: &[Drawing], at: Rect, of: f32, thicker: f32, ink: Ink) {
        if !self.sees(at) { return; }
        for d in shapes {
            let Some(drawn) = self.drawing(d) else { continue };
            let (shape, pen) = (drawn.shape.clone(), drawn.pen.clone());
            let turn = d.m.as_ref().filter(|m| m.len() == 6).map(|m| std::array::from_fn(|n| m[n] as f32));
            self.p.stroke(&shape, (at.x, at.y, at.w, of), turn, d.fill, d.stroke as f32 * thicker, pen.as_ref(), ink);
        }
    }
    /// One of the site's icons in the middle of the area.
    pub fn icon(&mut self, name: &str, at: Rect, size: f32, ink: impl Into<Ink>) {
        let Some(file) = ICONS.get(name) else { return };
        self.drawings(&file.shapes, at.center(size), file.size as f32, 1.0, ink.into());
    }
    /// An icon the listener can change in Customize.
    pub fn slot(&mut self, slot: &str, at: Rect, size: f32, ink: impl Into<Ink>) {
        let ink = ink.into();
        let Some(known) = DESIGN.slot(slot) else { return };
        let own = self.design.set.slots.get(slot).cloned();
        let base = DESIGN.base(slot, own.as_ref(), &self.design.set.look);
        let faded = std::mem::take(&mut self.faded);
        self.mark(slot, at);
        let Some(own) = own else { return self.base(&base, known.size as f32, &known.shapes, at.center(size), ink) };
        let size = size * own.size.unwrap_or(1.0) as f32;
        let picture = base.t == "img" || own.ink.is_some();
        let part = if picture && faded { 0.5 } else { 1.0 };
        let whole = own.fill == Some(true) && known.button && picture;
        let ink = match (&own.color, &own.bg) { (Some(c), _) => super::look::number(c).into(), (None, Some(bg)) if !whole => super::look::number(ink_on(bg)).into(), _ => ink };
        if known.button && let Some(ground) = &own.bg { self.fill(at, at.h.min(at.w) / 2.0, super::look::number(ground)); }
        let (spot, corner) = if whole { (at, at.h.min(at.w) / 2.0) } else { (at.center(size), 0.0) };
        if base.t == "img" { self.image(base.v.as_deref().unwrap_or(""), spot, corner, part); } else { self.base(&base, known.size as f32, &known.shapes, spot, ink); }
        if let Some(drawn) = &own.ink { self.image(drawn, spot, corner, part); }
    }
    /// Remembers where a button is for the pencils.
    pub fn mark(&mut self, slot: &str, at: Rect) {
        if self.spots.is_none() || !self.sees(at) { return; }
        let middle = (at.x + at.w / 2.0, at.middle());
        let around = self.next.iter().rev().find(|h| h.kind == Kind::Touch && h.at.has(middle)).map_or(at, |h| h.at);
        self.spots.as_mut().unwrap().push((slot.into(), around, middle.0));
    }
    /// A shape of 24 units, filled with a colour or a picture.
    pub fn figure(&mut self, d: &str, even: bool, at: Rect, turn: Option<[f32; 6]>, picture: Option<&ID2D1Bitmap1>, ink: Ink) {
        let Some(shape) = self.drawing(&Drawing { d: d.into(), fill: true, stroke: 0.0, round: false, joined: false, even: Some(even), m: None }).map(|d| d.shape.clone()) else { return };
        match picture {
            Some(picture) => self.p.poured(&shape, (at.x, at.y, at.w), turn.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), picture),
            None => self.p.stroke(&shape, (at.x, at.y, at.w, 24.0), turn, true, 0.0, None, ink),
        }
    }
    pub fn look_up(&mut self, url: &str, side: f32) -> Option<ID2D1Bitmap1> { self.find(url, side).map(|f| f.0) }
    /// The slot's own icon where Customize has one, and the plain icon otherwise.
    pub fn slot_or(&mut self, name: &str, at: Rect, size: f32, ink: impl Into<Ink>) {
        let slot = match name { "recent" => "history", "trophy" => "leaderboard", "note" => "library", "pick" => "switch", "forward" => "arrow", "down" => "dropdown", _ => name };
        if DESIGN.slot(slot).is_some() { self.slot(slot, at, size, ink); } else { self.icon(name, at, size, ink); }
    }
    /// What an icon is made from, in one of the styles of Customize.
    pub fn base(&mut self, base: &Base, of: f32, plain: &[Drawing], at: Rect, ink: Ink) {
        let what = base.v.as_deref().unwrap_or("");
        match base.t.as_str() {
            "blank" => {}
            "img" => self.image(what, at, 0.0, 1.0),
            "shape" => if let Some(figure) = DESIGN.shape(what) { self.drawings(&figure.shapes, at, 24.0, 1.0, ink) },
            _ => match what {
                "thin" | "bold" => {
                    // a solid icon has no line to make thinner, so its edge is drawn instead
                    let solid = plain.iter().all(|d| d.fill);
                    let wide = if what == "bold" { 3.2 } else { 1.0 } * f64::from(of) / 24.0;
                    let lines: Vec<Drawing> = plain.iter().map(|d| if solid { Drawing { fill: what == "bold", stroke: wide, round: true, joined: true, ..d.clone() } } else { Drawing { stroke: if d.stroke > 0.0 { wide } else { 0.0 }, ..d.clone() } }).collect();
                    self.drawings(&lines, at, of, 1.0, ink);
                }
                "outline" => {
                    let lines: Vec<Drawing> = plain.iter().map(|d| Drawing { fill: false, stroke: 1.8 * f64::from(of) / 24.0, round: true, joined: true, ..d.clone() }).collect();
                    self.drawings(&lines, at, of, 1.0, ink);
                }
                "ring" => { self.p.border(at.center(at.w * 0.9708).d(), at.w / 2.0, at.w * 0.0708, ink); self.drawings(plain, at.center(at.w * 0.56), of, 1.0, ink); }
                "disc" | "tile" => {
                    self.fill(at, at.w * if what == "disc" { 0.5 } else { 0.25 }, ink);
                    let below = self.cut.unwrap_or(self.look.bg);
                    self.drawings(plain, at.center(at.w * 0.56), of, 1.0, below.into());
                }
                _ => self.drawings(plain, at, of, 1.0, ink),
            },
        }
    }

    // ---- pictures ----

    fn find(&mut self, url: &str, side: f32) -> Option<(ID2D1Bitmap1, f32)> {
        if url.is_empty() { return None; }
        let need = (side * self.p.scale).ceil() as u32;
        let size = [64, 128, 256, 512, 1024].into_iter().find(|s| *s >= need).unwrap_or(1024);
        let key = (url.to_string(), size);
        let (now, turn) = (self.now, self.turn);
        let ask = match self.album.have.get_mut(&key) {
            Some(Seen::Here { picture, since, used }) => {
                *used = turn;
                let part = (now.duration_since(*since).as_secs_f32() / 0.18).min(1.0);
                self.again |= part < 1.0;
                return Some((picture.clone(), part));
            }
            Some(Seen::Coming) => false,
            Some(Seen::Missing(at)) => now.duration_since(*at) > Duration::from_secs(20),
            None => true,
        };
        if ask {
            self.album.have.insert(key.clone(), Seen::Coming);
            let tell = self.arrived.clone();
            self.pictures.ask(key.clone(), move |found| tell(key, found));
        }
        // meanwhile the same picture in another size
        [64, 128, 256, 512, 1024].into_iter().rev().find_map(|other| match self.album.have.get(&(url.to_string(), other)) { Some(Seen::Here { picture, .. }) => Some((picture.clone(), 1.0)), _ => None })
    }
    pub fn arrive(&mut self, wanted: Wanted, found: Option<super::pictures::Pixels>) {
        let seen = match found.and_then(|f| self.p.picture(f.w, f.h, &f.bytes).ok()) {
            Some(picture) => Seen::Here { picture, since: Instant::now(), used: self.turn },
            None => Seen::Missing(Instant::now()),
        };
        self.album.have.insert(wanted, seen);
    }
    pub fn image(&mut self, url: &str, at: Rect, corner: f32, alpha: f32) {
        if self.sees(at) && let Some((picture, part)) = self.find(url, at.w.max(at.h)) { self.p.image(&picture, at.d(), corner, part * alpha); }
    }
    /// A cover, or the first letter of what it belongs to.
    pub fn cover(&mut self, name: &str, url: &str, at: Rect, corner: f32) {
        if !self.sees(at) { return; }
        let found = self.find(url, at.w);
        if found.as_ref().is_none_or(|f| f.1 < 1.0) {
            self.fill(at, corner, super::look::over(self.look.bg, Ink(0xFFFFFF, 0.08)));
            if url.is_empty() { if corner >= at.w / 2.0 { self.first_letter(name, at); } else { self.drawn_cover(name, at, corner); } }
        }
        if let Some((picture, part)) = found { self.p.image(&picture, at.d(), corner, part); }
    }
    fn first_letter(&mut self, name: &str, at: Rect) {
        let first: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
        let ink = self.look.text();
        self.fill(at, at.w / 2.0, Ink(0xFFFFFF, 0.12));
        self.label(&first, at, ty(at.w * 0.395, 800).middle(), ink);
    }
    /// The cover the site draws for an era that has none.
    fn drawn_cover(&mut self, era: &str, at: Rect, corner: f32) {
        let era = if era.trim().is_empty() { "Unknown Era" } else { era.trim() };
        let hash = era.to_lowercase().encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c.into())).unsigned_abs();
        let (hue, zoom) = (hash % 360, at.w / 512.0);
        let next = (hue + 34 + hash % 26) % 360;
        self.p.sloped(at.d(), corner, (at.x, at.y), (at.right(), at.bottom()), &[(0.0, hsl(hue, 0.46, 0.30).into()), (1.0, hsl(next, 0.52, 0.13).into())]);
        self.push(at);
        self.fill(rect(at.x + 260.0 * zoom, at.y - 46.0 * zoom, 300.0 * zoom, 300.0 * zoom), 150.0 * zoom, Ink(hsl(hue, 0.6, 0.62), 0.13));
        self.fill(rect(at.x - 24.0 * zoom, at.y + 310.0 * zoom, 240.0 * zoom, 240.0 * zoom), 120.0 * zoom, Ink(hsl(next, 0.6, 0.6), 0.10));
        let lines = wrapped(&era.to_uppercase());
        let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
        let size = (((415.0 / longest - 1.5) / 0.62).floor()).clamp(26.0, 84.0);
        let lead = (size * 1.18).round();
        for (n, line) in lines.iter().enumerate() {
            let middle = 256.0 + (n as f32 - (lines.len() - 1) as f32 / 2.0) * lead;
            self.label(line, rect(at.x, at.y + (middle - lead / 2.0) * zoom, at.w, lead * zoom), ty((size * zoom).max(1.0), 700).space(1.5 * zoom).middle(), Ink(0xFFFFFF, 0.93));
        }
        self.pop();
    }
    pub fn shadow(&mut self, at: Rect, blur: f32, down: f32, alpha: f32) {
        if self.shade.is_none() { let s = shadow(); self.shade = self.p.picture(s.w, s.h, &s.bytes).ok(); }
        if let Some(shade) = &self.shade { self.p.stretch(shade, at.inset(-blur, -blur).moved(0.0, down).d(), alpha); }
    }
    /// The page's ground: the cover of the song that is on, spread out softly.
    pub fn ground(&mut self, url: &str, strength: f32) {
        let (w, h) = self.size;
        let page = rect(0.0, 0.0, w, h);
        if self.ambient[1].as_ref().map_or("", |a| a.0.as_str()) != url {
            let key = (url.to_string(), 0u32);
            match self.album.have.get(&key) {
                Some(Seen::Here { picture, .. }) => { self.ambient.swap(0, 1); self.ambient[1] = Some((url.into(), picture.clone(), self.now)); }
                Some(_) => {}
                None if url.is_empty() => self.ambient.swap(0, 1),
                None => {
                    self.album.have.insert(key.clone(), Seen::Coming);
                    let tell = self.arrived.clone();
                    self.pictures.ask((key.0.clone(), 64), move |found| tell(key, found.map(|f| blurred(&f))));
                }
            }
            if url.is_empty() { self.ambient[1] = None; }
        }
        let part = self.ambient[1].as_ref().map_or(1.0, |a| (self.now.duration_since(a.2).as_secs_f32() / 0.7).min(1.0));
        if let Some(old) = self.ambient[0].as_ref().filter(|_| part < 1.0) { self.p.stretch(&old.1, page.d(), strength * (1.0 - part)); }
        if let Some(new) = &self.ambient[1] { self.p.stretch(&new.1, page.d(), strength * part); }
        self.again |= part < 1.0;
        let look = self.look;
        if self.glow.as_ref().is_none_or(|g| g.0 != look.accent) {
            // half an oval of light from the top edge; a picture of it looks the same on every graphics card
            let mut bytes = vec![0; 128 * 64 * 4];
            for (n, dot) in bytes.chunks_exact_mut(4).enumerate() {
                let (x, y) = (((n % 128) as f32 + 0.5) / 64.0 - 1.0, ((n / 128) as f32 + 0.5) / 64.0);
                let part = (1.0 - (x * x + y * y).sqrt()).max(0.0);
                for (byte, shift) in dot.iter_mut().zip([0, 8, 16]) { *byte = ((look.accent >> shift & 255) as f32 * part) as u8; }
                dot[3] = (255.0 * part) as u8;
            }
            self.glow = self.p.picture(128, 64, &bytes).ok().map(|made| (look.accent, made));
        }
        if let Some(glow) = &self.glow { self.p.stretch(&glow.1, rect(w * -0.22, 0.0, w * 1.44, h * 0.36).d(), 0.1); }
        self.p.sloped(page.d(), 0.0, (0.0, 0.0), (0.0, h), &[(0.0, Ink(look.bg, 0.45)), (0.45, Ink(look.bg, 0.8)), (0.78, Ink(look.bg, 0.96)), (1.0, Ink(look.bg, 1.0))]);
        if let Some(own) = self.design.set.bg.clone() { self.image(&own.src, page, 0.0, 1.0); self.fill(page, 0.0, Ink(look.bg, own.dim as f32)); }
    }

    // ---- scrolling ----

    /// Everything until `unroll` moves with the wheel. Gives how far it has moved.
    pub fn roll(&mut self, id: u64, at: Rect) -> f32 {
        self.next.push(Hit { id, at: at.cut(self.clip()), kind: Kind::Scroll, stop: false });
        let scroll = self.scrolls.entry(id).or_default();
        scroll.area = at;
        // on whole pixels: text only stands on those, and covers would move against it
        let moved = (scroll.at * self.p.scale).round() / self.p.scale;
        self.push(at);
        moved
    }
    /// [tall] is how tall all of it is.
    pub fn unroll(&mut self, key: u64, tall: f32) {
        self.pop();
        let scroll = self.scrolls.entry(key).or_default();
        if (scroll.tall - tall).abs() > 0.5 { self.again = true; }
        scroll.tall = tall;
        let Scroll { at, area, grip, .. } = *scroll;
        let most = tall - area.h;
        if most <= 1.0 { return; }
        let long = (area.h * area.h / tall).max(36.0);
        let room = area.h - long - 4.0;
        let bar = rect(area.right() - 11.0, area.y + 2.0 + room * at / most, 11.0, long);
        let touch = self.touch(id((key, "grip")), bar);
        let scroll = self.scrolls.get_mut(&key).unwrap();
        scroll.grip = if touch.held { grip.or(Some(self.mouse.1 - bar.y)) } else { None };
        if let Some(grip) = scroll.grip {
            scroll.to = ((self.mouse.1 - grip - area.y - 2.0) / room * most).clamp(0.0, most);
            (scroll.at, scroll.speed) = (scroll.to, 0.0);
        }
        let on = touch.over || touch.held;
        let near = area.has(self.mouse);
        self.fill(rect(bar.x + if on { 2.0 } else { 4.0 }, bar.y, if on { 7.0 } else { 5.0 }, bar.h), 3.5, Ink(0xFFFFFF, if on { 0.4 } else if near { 0.22 } else { 0.1 }));
    }
    pub fn scroll_to(&mut self, id: u64, to: f32, at_once: bool) {
        let scroll = self.scrolls.entry(id).or_default();
        scroll.to = to.clamp(0.0, (scroll.tall - scroll.area.h).max(0.0));
        if at_once { (scroll.at, scroll.speed) = (scroll.to, 0.0); }
        self.again = true;
    }
    /// Slower, for the lyrics.
    pub fn glide_to(&mut self, id: u64, to: f32) { self.scroll_to(id, to, false); if let Some(scroll) = self.scrolls.get_mut(&id) { scroll.slow = true; } }
    #[cfg(debug_assertions)]
    pub fn moving_at(&self) -> Option<f32> { self.scrolls.values().find(|s| s.at != s.to).map(|s| s.at) }
    pub fn scrolled(&self, id: u64) -> f32 { self.scrolls.get(&id).map_or(0.0, |s| s.to) }
    pub fn forget(&mut self, id: u64) { self.scrolls.remove(&id); }

    // ---- text boxes, which are Windows' own ----

    /// Gives whether the text was changed by typing.
    pub fn field(&mut self, id: u64, at: Rect, hint: &str, size: f32, ground: u32, secret: bool, limit: usize, many: bool) -> bool {
        let (turn, layer, ink) = (self.turn, self.layer, self.look.text);
        if !self.fields.contains_key(&id) {
            let style = WS_CHILD | WINDOW_STYLE(if many { ES_MULTILINE | ES_AUTOVSCROLL } else { ES_AUTOHSCROLL | if secret { ES_PASSWORD } else { 0 } } as u32);
            // a surface of its own, which Windows puts over the drawing; a plain one lies hidden below it
            let Ok(window) = (unsafe { CreateWindowExW(WS_EX_LAYERED, w!("EDIT"), w!(""), style, 0, 0, 10, 10, Some(self.window), None, None, None) }) else { return false };
            unsafe {
                let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
                let _ = SetWindowSubclass(window, Some(in_field), 1, 0);
            }
            self.fields.insert(id, Field { window, text: String::new(), at: Rect::default(), shown: false, clear: false, used: 0, layer, size: 0.0, changed: false, limit: 0, ground: u32::MAX, ink: 0, family: String::new() });
        }
        let scale = self.p.scale;
        let family = self.p.family().to_string();
        let field = self.fields.get_mut(&id).unwrap();
        (field.used, field.layer) = (turn, layer);
        if field.size != size * scale || field.family != family {
            field.size = size * scale;
            field.family = family.clone();
            unsafe {
                let font = CreateFontW(-(size * scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, &HSTRING::from(family));
                SendMessageW(field.window, WM_SETFONT, Some(WPARAM(font.0 as _)), Some(LPARAM(1)));
            }
        }
        if field.limit != limit { field.limit = limit; unsafe { SendMessageW(field.window, EM_SETLIMITTEXT, Some(WPARAM(limit)), None) }; }
        if (field.ground, field.ink) != (ground, ink) {
            (field.ground, field.ink) = (ground, ink);
            let turned = |c: u32| c >> 16 & 255 | c & 0xFF00 | (c & 255) << 16;
            unsafe {
                let old = FIELDS.with_borrow_mut(|f| f.inks.insert(field.window.0 as isize, (turned(ink), turned(ground), CreateSolidBrush(COLORREF(turned(ground))))));
                if let Some(old) = old { let _ = DeleteObject(old.2.into()); }
                let _ = InvalidateRect(Some(field.window), None, true);
            }
        }
        let tall = (size * 1.4).ceil();
        let place = if many { at } else { rect(at.x, at.y + (at.h - tall) / 2.0, at.w, tall) };
        if field.at != place {
            field.at = place;
            unsafe { let _ = SetWindowPos(field.window, None, (place.x * scale) as i32, (place.y * scale) as i32, (place.w * scale) as i32, (place.h * scale) as i32, SWP_NOZORDER | SWP_NOACTIVATE); }
        }
        let (changed, text, on) = (std::mem::take(&mut field.changed), field.text.clone(), field.window == unsafe { GetFocus() });
        if self.wanted == Some(id) { self.wanted = None; self.focus(id); }
        // drawn as well: this is what shows while the real box is empty or lies below something
        if many { if !on || text.is_empty() { let (words, ink) = if text.is_empty() { (hint.to_string(), self.look.muted()) } else { (text, self.look.text()) }; self.push(at); self.text(&words, at.x, at.y, at.w, ty(size, 400).wrap(), ink); self.pop(); } }
        else if text.is_empty() { let dim = self.look.dim(); self.label(hint, at, ty(size, 400), dim); }
        else if !text.is_empty() { let shown = if secret { "\u{25CF}".repeat(text.chars().count()) } else { text }; let ink = self.look.text(); self.label(&shown, at, ty(size, 400), ink); }
        changed
    }
    fn show_fields(&mut self) {
        let (turn, layer, here) = (self.turn, self.layer, unsafe { GetFocus() });
        for field in self.fields.values_mut() {
            // an empty box nobody types in stays away, so that the hint below it is seen
            let on = field.used == turn && field.layer == layer && (field.window == here || !field.text.is_empty());
            // while it is empty only its cursor is drawn, and the hint below shows through
            let clear = field.text.is_empty();
            if clear != field.clear {
                field.clear = clear;
                let ground = field.ground >> 16 & 255 | field.ground & 0xFF00 | (field.ground & 255) << 16;
                unsafe { let _ = SetLayeredWindowAttributes(field.window, COLORREF(ground), 255, if clear { LWA_COLORKEY } else { LWA_ALPHA }); }
            }
            if on != field.shown {
                field.shown = on;
                unsafe {
                    if !on && field.window == here { let _ = SetFocus(Some(self.window)); }
                    let _ = ShowWindow(field.window, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
                }
            }
        }
    }
    pub fn typed(&self, id: u64) -> &str { self.fields.get(&id).map_or("", |f| &f.text) }
    pub fn write(&mut self, id: u64, text: &str) {
        if let Some(field) = self.fields.get_mut(&id) && field.text != text {
            field.text = text.into();
            unsafe { let _ = SetWindowTextW(field.window, &HSTRING::from(text)); }
            field.changed = false;
            FIELDS.with_borrow_mut(|f| f.changed.retain(|w| *w != field.window.0 as isize));
        }
    }
    pub fn leave_field(&mut self) { unsafe { let _ = SetFocus(Some(self.window)); } self.again = true; }
    #[cfg(debug_assertions)]
    pub fn type_for_test(&mut self, text: &str) { let on = unsafe { GetFocus() }; for c in text.encode_utf16() { unsafe { SendMessageW(on, WM_CHAR, Some(WPARAM(c as usize)), None) }; } }
    pub fn focused(&self, id: u64) -> bool { self.fields.get(&id).is_some_and(|f| f.window == unsafe { GetFocus() }) }
    /// The box may not have been drawn yet; then it gets the keys once it is.
    pub fn focus(&mut self, id: u64) {
        if !self.fields.contains_key(&id) { self.wanted = Some(id); self.again = true; return; }
        if let Some(field) = self.fields.get_mut(&id) {
            field.shown = true;
            unsafe {
                let _ = ShowWindow(field.window, SW_SHOW);
                let _ = SetFocus(Some(field.window));
                SendMessageW(field.window, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            self.again = true;
        }
    }
    /// The Tab key: on to the next button or text box, or back to the one before. [from] is the box that is typed in.
    pub fn tab(&mut self, from: Option<u64>, back: bool) {
        // nothing under a question or a list that is open
        let all = &self.next[self.next.iter().rposition(|h| h.kind == Kind::Plain && h.at.w >= self.size.0 && h.at.h >= self.size.1).map_or(0, |n| n + 1)..];
        let mut stops: Vec<(u64, Rect)> = vec![];
        for hit in all.iter().filter(|h| h.stop) { if !stops.iter().any(|s| s.0 == hit.id) { stops.push((hit.id, hit.at)); } }
        if stops.is_empty() { return; }
        let now = from.or(self.tabbed).and_then(|on| stops.iter().position(|s| s.0 == on));
        let (id, at) = stops[match now { None => if back { stops.len() - 1 } else { 0 }, Some(n) => (n + if back { stops.len() - 1 } else { 1 }) % stops.len() }];
        // brings what lies at the edge of a list further in, with what comes after it
        let middle = (at.x + at.w / 2.0, at.middle());
        if let Some(scroll) = all.iter().rev().find(|h| h.kind == Kind::Scroll && h.at.has(middle)).and_then(|h| self.scrolls.get_mut(&h.id)) {
            let most = (scroll.tall - scroll.area.h).max(0.0);
            let (above, below) = (at.y - scroll.area.y - 50.0, at.bottom() - scroll.area.bottom() + 50.0);
            let by = if below > 0.0 { below } else if above < 0.0 { above } else { 0.0 };
            if by != 0.0 { scroll.to = (scroll.to + by).clamp(0.0, most); scroll.slow = false; }
        }
        self.again = true;
        if self.fields.contains_key(&id) { self.tabbed = None; self.focus(id); return; }
        if from.is_some() { self.leave_field(); }
        self.tabbed = Some(id);
    }
    /// Enter or space on what the Tab key went to. False when it is nowhere.
    pub fn use_tabbed(&mut self) -> bool { let on = self.tabbed.is_some(); if on { self.clicked = self.tabbed; self.again = true; } on }
    pub fn drop_field(&mut self, id: u64) {
        if let Some(field) = self.fields.remove(&id) {
            if let Some(old) = FIELDS.with_borrow_mut(|f| f.inks.remove(&(field.window.0 as isize))) { unsafe { let _ = DeleteObject(old.2.into()); } }
            unsafe { let _ = DestroyWindow(field.window); }
        }
    }

    // ---- a list of choices ----

    pub fn choose(&mut self, id: u64, at: Rect, names: Vec<String>, on: usize) { self.choices = Some(Choices { id, at, names, on }); self.again = true; }
    pub fn picked(&self, id: u64) -> Option<usize> { self.picked.filter(|p| p.0 == id).map(|p| p.1) }
    pub fn draw_choices(&mut self) {
        let Some(open) = self.choices.take() else { return };
        let gone = self.cover_page(Ink(0, 0.0), 0.0);
        let look = self.look;
        let t = ty(13.5, 500);
        let wide = open.names.iter().map(|n| self.measure(n, t, 400.0).0).fold(open.at.w - 44.0, f32::max) + 54.0;
        let tall = (open.names.len() as f32 * 34.0 + 10.0).min(self.size.1 * 0.6);
        let mut at = rect((open.at.right() - wide).max(8.0).min(self.size.0 - wide - 8.0), open.at.bottom() + 5.0, wide, tall);
        if open.at.x + wide < self.size.0 - 8.0 { at.x = open.at.x; }
        if at.bottom() > self.size.1 - 8.0 { at.y = (open.at.y - tall - 5.0).max(8.0); }
        self.shadow(at, 26.0, 12.0, 0.7);
        self.fill(at, 12.0, look.dialog);
        self.border(at, 12.0, Ink(0xFFFFFF, 0.12));
        self.wall(at);
        let list = id((open.id, "choices"));
        if gone.clicked { self.forget(list); return; }
        let moved = self.roll(list, at.inset(1.0, 5.0));
        let mut done = false;
        for (n, name) in open.names.iter().enumerate() {
            let row = rect(at.x + 5.0, at.y + 5.0 + n as f32 * 34.0 - moved, at.w - 10.0, 34.0);
            if !self.sees(row) { continue; }
            let touch = self.button(id((open.id, "choice", n)), row);
            if touch.over { self.fill(row, 8.0, Ink(0xFFFFFF, 0.08)); }
            self.label(name, rect(row.x + 11.0, row.y, row.w - 40.0, row.h), t, if n == open.on { look.accent() } else { look.text() });
            if n == open.on { self.icon("check", rect(row.right() - 30.0, row.y, 24.0, row.h), 15.0, look.accent()); }
            if touch.clicked { self.picked = Some((open.id, n)); done = true; }
        }
        self.unroll(list, open.names.len() as f32 * 34.0);
        if done { self.forget(list); self.again = true; } else { self.choices = Some(open); }
    }
}

pub fn hsl(hue: u32, sat: f32, light: f32) -> u32 {
    let part = |n: f32| { let k = (n + hue as f32 / 30.0) % 12.0; ((light - sat * light.min(1.0 - light) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u32 };
    part(0.0) << 16 | part(8.0) << 8 | part(4.0)
}
/// An era's name in rows short enough for a cover.
fn wrapped(name: &str) -> Vec<String> {
    const MOST: usize = 11;
    let mut parts: Vec<String> = vec![];
    for word in name.split_whitespace() {
        let letters: Vec<char> = word.chars().collect();
        if letters.len() as f32 <= MOST as f32 * 1.4 { parts.push(word.into()); } else { parts.extend(letters.chunks(MOST).map(|c| c.iter().collect::<String>())); }
    }
    let mut lines: Vec<String> = vec![];
    for part in parts {
        match lines.last_mut() { Some(line) if line.chars().count() + 1 + part.chars().count() <= MOST => { line.push(' '); line.push_str(&part); } _ => lines.push(part) }
    }
    // what is left over goes into the third row
    if lines.len() > 3 { let rest = lines.split_off(2).join(" "); lines.push(if rest.chars().count() > 14 { rest.chars().take(13).chain(['…']).collect() } else { rest }); }
    lines
}

fn typed(window: HWND) -> String {
    unsafe {
        let mut text = vec![0; GetWindowTextLengthW(window) as usize + 1];
        let n = GetWindowTextW(window, &mut text);
        String::from_utf16_lossy(&text[..n as usize])
    }
}
unsafe extern "system" fn in_field(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let key = match (message, VIRTUAL_KEY(w.0 as u16)) { (WM_KEYDOWN, VK_RETURN) => Some(Key::Enter), (WM_KEYDOWN, VK_ESCAPE) => Some(Key::Escape), (WM_KEYDOWN, VK_TAB) => Some(Key::Tab), (WM_KEYDOWN, VK_UP) => Some(Key::Up), (WM_KEYDOWN, VK_DOWN) => Some(Key::Down), _ => None };
    if let Some(key) = key {
        FIELDS.with_borrow_mut(|f| f.keys.push((window.0 as isize, key)));
        unsafe { let _ = GetParent(window).map(|p| PostMessageW(Some(p), WM_NULL, WPARAM(0), LPARAM(0))); }
        return LRESULT(0);
    }
    // the box beeps at these
    if message == WM_CHAR && [9, 13, 27].contains(&w.0) { return LRESULT(0); }
    // Ctrl+A came late to Windows' boxes
    if message == WM_KEYDOWN && w.0 == 0x41 && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 { unsafe { SendMessageW(window, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) }; return LRESULT(0); }
    unsafe { DefSubclassProc(window, message, w, l) }
}
/// Added to the main window: the colours of the text boxes, and word that one was typed in.
pub unsafe extern "system" fn in_window(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if message == WM_CTLCOLOREDIT && let Some((ink, ground, brush)) = FIELDS.with_borrow(|f| f.inks.get(&l.0).copied()) {
        let dc = HDC(w.0 as _);
        unsafe { SetTextColor(dc, COLORREF(ink)); SetBkColor(dc, COLORREF(ground)); }
        return LRESULT(brush.0 as _);
    }
    if message == WM_COMMAND && (w.0 >> 16) as u32 & 0xFFFF == EN_CHANGE {
        // the sender is asked for its text later: this can arrive while a picture is being drawn
        FIELDS.with(|f| if let Ok(mut f) = f.try_borrow_mut() { f.changed.push(l.0); });
    }
    unsafe { DefSubclassProc(window, message, w, l) }
}
pub fn waiting() -> bool { FIELDS.with_borrow(|f| !f.changed.is_empty() || !f.keys.is_empty()) }

#[cfg(test)]
mod scrolling {
    use super::glide;
    #[test]
    fn a_page_starts_and_stops_softly() {
        for hertz in [60.0, 144.0, 240.0] {
            let (mut at, mut speed, mut last, mut fastest, mut first) = (0.0, 0.0, 0.0, 0.0f32, None);
            for _ in 0..(hertz * 0.4) as usize { (at, speed) = glide(at, speed, 100.0, 24.0, 1.0 / hertz); first.get_or_insert(at); assert!(at >= last && at <= 100.01, "{at}"); fastest = fastest.max(at - last); last = at; }
            assert!(first.unwrap() < 7.0 && fastest < 16.0 && at > 99.0, "{hertz}: {first:?} {fastest} {at}");
        }
        // the same way on every screen
        let run = |n: usize| (0..n).fold((0.0, 0.0), |(at, speed), _| glide(at, speed, 100.0, 24.0, 0.1 / n as f32)).0;
        assert!((run(6) - run(24)).abs() < 0.1);
    }
}
