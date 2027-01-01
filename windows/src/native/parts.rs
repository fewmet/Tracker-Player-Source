//! The site's own buttons, switches and boxes. Sizes are the site's.

use super::{look::RED, ui::{Rect, Touch, Ui, id, rect}};
use crate::paint::{Ink, ty};

pub const WHITE: u32 = 0xFFFFFF;
pub const fn white(part: f32) -> Ink { Ink(WHITE, part) }

impl Ui {
    pub fn round_button(&mut self, key: u64, middle: (f32, f32), size: f32, icon: &str, drawing: f32, ink: Ink, ground: Ink, tip: &str) -> Touch {
        let at = rect(middle.0 - size / 2.0, middle.1 - size / 2.0, size, size);
        let touch = self.button(key, at.inset(-4.0, -4.0));
        if ground.1 > 0.0 { self.fill(at, size / 2.0, ground); }
        let part = self.fade(key, touch.over);
        if part > 0.0 { self.fill(at, size / 2.0, white(0.08 * part)); }
        if crate::rules::design::DESIGN.slot(icon).is_some() { self.slot(icon, at, drawing, ink); } else { self.icon(icon, at, drawing, ink); }
        self.hint(touch, key, tip, at);
        touch
    }
    /// "Play all" and "Shuffle all". Gives how wide it is.
    pub fn pill(&mut self, key: u64, x: f32, y: f32, text: &str, icon: &str, strong: bool, on: bool) -> (Touch, f32) {
        let t = ty(14.0, 600).space(-0.2);
        let pack = self.design.set.look.pack.is_some();
        let drawn = if pack { 26.0 } else { 15.0 };
        let wide = self.measure(text, t, 400.0).0 + 32.0 + if icon.is_empty() { 0.0 } else { drawn + 7.0 };
        let at = rect(x, y, wide, 38.0);
        let touch = if on { self.button(key, at) } else { Touch::default() };
        let look = self.look;
        self.fill(at, 19.0, if strong { look.accent().a(if on { 1.0 } else { 0.4 }) } else { look.soft() });
        if strong && pack && let Some(metal) = self.metal() { self.p.image(&metal, at.d(), 19.0, if on { 1.0 } else { 0.4 }); }
        let part = self.fade(key, touch.over);
        if part > 0.0 { self.fill(at, 19.0, white(0.1 * part)); }
        let ink = if strong { Ink::from(look.ink) } else { look.accent() }.a(if on { 1.0 } else { 0.5 });
        let mut from = x + 16.0;
        if !icon.is_empty() { self.slot(if strong { "playAll" } else { "shuffleAll" }, rect(from, y, drawn, 38.0), drawn, ink); from += drawn + 7.0; }
        self.label(text, rect(from, y, wide, 38.0), t, ink);
        (touch, wide)
    }
    /// A choice in a row of choices.
    pub fn chip(&mut self, key: u64, x: f32, y: f32, text: &str, on: bool) -> (Touch, f32) {
        let t = ty(12.5, 600);
        let at = rect(x, y, self.measure(text, t, 300.0).0 + 28.0, 32.9);
        let (touch, look) = (self.button(key, at), self.look);
        self.fill(at, 16.5, if on { look.accent() } else { look.surface() });
        if !on { self.border(at, 16.5, look.hair()); if touch.over { self.fill(at, 16.5, white(0.05)); } }
        self.label(text, at.inset(14.0, 0.0).wider(4.0), t, if on { look.ink.into() } else if touch.over { look.text() } else { look.muted() });
        (touch, at.w)
    }
    /// Shows what is chosen, and opens the list.
    pub fn select(&mut self, key: u64, at: Rect, names: &[String], on: usize, big: bool) -> Option<usize> {
        let (touch, look) = (self.button(key, at), self.look);
        let corner = if big { 12.0 } else { at.h / 2.0 };
        self.fill(at, corner, look.surface());
        self.border(at, corner, if touch.over { white(0.24) } else if big { white(0.14) } else { look.hair() });
        let side = if big { 16.0 } else { 14.0 };
        self.label(names.get(on).map_or("", |n| n), rect(at.x + side, at.y, at.w - side - if big { 32.0 } else { 27.0 }, at.h), if big { ty(16.0, 400) } else { ty(12.5, 600) }, look.text());
        self.icon("choose", rect(at.right() - if big { 24.0 } else { 21.0 }, at.y, 10.0, at.h), 10.0, look.dim());
        if touch.clicked { self.choose(key, at, names.to_vec(), on); }
        self.picked(key)
    }
    /// The same inside a card of the settings: only the green words.
    pub fn plain_select(&mut self, key: u64, right: f32, at: Rect, names: &[String], on: usize) -> Option<usize> {
        let (t, look) = (ty(15.5, 500), self.look);
        let name = names.get(on).cloned().unwrap_or_default();
        let wide = self.measure(&name, t, 300.0).0;
        let spot = rect(right - 16.0 - wide, at.y, wide + 16.0, at.h);
        let touch = self.button(key, spot);
        self.label(&name, spot, t, look.accent());
        self.icon("choose", rect(right - 10.0, at.y, 10.0, at.h), 10.0, look.dim());
        if touch.clicked { self.choose(key, rect(spot.x - 60.0, at.middle() - 14.0, spot.w + 60.0, 28.0), names.to_vec(), on); }
        self.picked(key)
    }
    /// The small grey button at the end of a row in the settings.
    pub fn small_button(&mut self, key: u64, right: f32, middle: f32, text: &str) -> bool {
        let (t, look) = (ty(13.0, 600).space(-0.1), self.look);
        let wide = self.measure(text, t, 200.0).0 + 28.0;
        let at = rect(right - wide, middle - 16.0, wide, 32.0);
        let touch = self.button(key, at);
        self.fill(at, 16.0, look.surface_high());
        if touch.over { self.fill(at, 16.0, white(0.06)); }
        self.label(text, at, t.middle(), look.text());
        touch.clicked
    }
    pub fn link(&mut self, key: u64, x: f32, y: f32, text: &str, ink: Ink) -> (Touch, f32) {
        let t = ty(13.0, 600);
        let (w, h) = self.measure(text, t, 600.0);
        let touch = self.button(key, rect(x, y, w, h).inset(-6.0, -8.0));
        self.text(text, x, y, 600.0, t, ink);
        if touch.over { self.line(x, y + h - 1.0, w, ink.a(0.6)); }
        (touch, w)
    }
    pub fn capitals(&mut self, text: &str, x: f32, y: f32, width: f32) -> f32 { let dim = self.look.dim(); self.text(&text.to_uppercase(), x, y, width, ty(12.0, 700).space(0.7), dim).1 }
    /// The bar at the top of a window.
    pub fn grabber(&mut self, at: Rect) { self.fill(rect(at.x + at.w / 2.0 - 18.0, at.y + 11.0, 36.0, 5.0), 2.5, white(0.22)); }
    /// The wide button under a form or a list.
    pub fn go(&mut self, key: u64, at: Rect, text: &str, on: bool, ground: Option<(Ink, Ink)>, corner: f32) -> bool {
        let look = self.look;
        let (ground, ink) = if !on { (look.surface_high(), look.dim()) } else { ground.unwrap_or((look.accent(), look.ink.into())) };
        let touch = if on { self.button(key, at) } else { Touch::default() };
        self.fill(at, corner, ground);
        let part = self.fade(key, touch.over);
        if part > 0.0 { self.fill(at, corner, white(0.1 * part)); }
        self.label(text, at, ty(15.0, 700).middle(), ink);
        touch.clicked
    }
    pub fn check(&mut self, at: Rect, on: bool) {
        let look = self.look;
        if on { self.fill(at, 6.0, look.accent()); self.icon("check", at, at.w * 0.72, look.ink); } else { self.p.border(at.d(), 6.0, 2.0, white(0.26)); }
    }
    pub fn switch(&mut self, key: u64, x: f32, middle: f32, on: bool) {
        let part = self.fade(id((key, "switch")), on);
        let at = rect(x, middle - 13.0, 44.0, 26.0);
        self.fill(at, 13.0, white(0.18));
        let accent = self.look.accent();
        self.fill(at, 13.0, accent.a(part));
        self.fill(rect(x + 2.0 + 18.0 * part, middle - 11.0, 22.0, 22.0), 11.0, WHITE);
    }
    /// The site's field for searching.
    pub fn search_field(&mut self, key: u64, at: Rect, hint: &str) -> bool {
        let look = self.look;
        self.fill(at, 12.0, white(0.1));
        let on = self.focused(key);
        if on { self.p.border(at.inset(-2.0, -2.0).d(), 14.0, 2.0, look.soft()); }
        if self.touch(key, at).clicked { self.focus(key); }
        self.stop(key);
        self.slot("searchField", rect(at.x + 13.0, at.y, 16.0, at.h), 16.0, look.dim());
        let ground = super::look::over(super::look::over(look.bg, Ink(look.sheet, 0.7)), white(0.1));
        let mut changed = self.field(key, rect(at.x + 38.0, at.y, at.w - 80.0, at.h), hint, 16.0, ground, false, 200, false);
        if !self.typed(key).is_empty() && self.round_button(id((key, "clear")), (at.right() - 21.0, at.middle()), 30.0, "clear", 18.0, look.dim(), Ink(0, 0.0), "").clicked { self.write(key, ""); self.focus(key); changed = true; }
        changed
    }
    /// A box to type in.
    pub fn input(&mut self, key: u64, at: Rect, hint: &str, secret: bool, limit: usize, below: u32) -> bool {
        self.input_of(key, at, hint, secret, limit, below, 12.0, 16.0)
    }
    pub fn input_of(&mut self, key: u64, at: Rect, hint: &str, secret: bool, limit: usize, below: u32, corner: f32, size: f32) -> bool {
        let look = self.look;
        self.fill(at, corner, white(0.06));
        self.border(at, corner, if self.focused(key) { look.accent() } else { white(0.14) });
        if self.touch(key, at).clicked { self.focus(key); }
        self.stop(key);
        self.field(key, at.inset(14.0, 0.0), hint, size, super::look::over(below, white(0.06)), secret, limit, false)
    }
    /// For more than one line.
    pub fn big_input(&mut self, key: u64, at: Rect, hint: &str, limit: usize, below: u32) -> bool {
        let look = self.look;
        self.fill(at, 12.0, white(0.06));
        self.border(at, 12.0, if self.focused(key) { look.accent() } else { white(0.14) });
        if self.touch(key, at).clicked { self.focus(key); }
        self.stop(key);
        self.field(key, at.inset(14.0, 12.0), hint, 16.0, super::look::over(below, white(0.06)), false, limit, true)
    }
    pub fn empty(&mut self, text: &str, at: Rect) -> f32 {
        let dim = self.look.dim();
        let t = ty(14.0, 600).wrap();
        if self.layer() == 0 { self.text(text, at.x, at.y + 26.0, at.w, t, dim).1 + 52.0 } else { self.text(text, at.x + 10.0, at.y + 34.0, at.w - 20.0, t.middle(), dim).1 + 68.0 }
    }
    pub fn problem(&mut self, text: &str, x: f32, y: f32, width: f32) -> f32 { if text.is_empty() { 0.0 } else { self.text(text, x, y, width, ty(13.0, 400).wrap(), RED).1 + 10.0 } }
}
impl Rect { pub fn wider(self, by: f32) -> Rect { Rect { w: self.w + by, ..self } } }
