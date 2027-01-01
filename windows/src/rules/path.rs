use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step { Move(f64, f64), Line(f64, f64), Curve([f64; 6]), Close }

struct Reader<'a> { s: &'a [u8], i: usize }
impl Reader<'_> {
    fn gap(&mut self) { while self.s.get(self.i).is_some_and(|c| matches!(c, b' ' | b',' | 9..=13)) { self.i += 1; } }
    fn digits(&mut self) { while self.s.get(self.i).is_some_and(u8::is_ascii_digit) { self.i += 1; } }
    fn number(&mut self) -> Option<f64> {
        self.gap();
        let from = self.i;
        if matches!(self.s.get(self.i), Some(b'-' | b'+')) { self.i += 1; }
        self.digits();
        if self.s.get(self.i) == Some(&b'.') { self.i += 1; self.digits(); }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(self.s.get(self.i + 1), Some(b'-' | b'+')));
            if self.s.get(self.i + 1 + sign).is_some_and(u8::is_ascii_digit) { self.i += 1 + sign; self.digits(); }
        }
        std::str::from_utf8(&self.s[from..self.i]).ok()?.parse().ok()
    }
    fn numbers<const N: usize>(&mut self) -> Option<[f64; N]> {
        let mut out = [0.0; N];
        for n in &mut out { *n = self.number()?; }
        Some(out)
    }
    /// The two flags of an arc may be written against what follows: "a1 1 0 013 4".
    fn flag(&mut self) -> Option<bool> {
        self.gap();
        let on = match self.s.get(self.i)? { b'0' => false, b'1' => true, _ => return None };
        self.i += 1;
        Some(on)
    }
}

/// The steps of an SVG path. Bends of every kind come out as cubic curves. A path that makes no sense ends where it stops making sense.
pub fn svg_path(text: &str) -> Vec<Step> {
    let mut out = Vec::new();
    let _ = read(&mut Reader { s: text.as_bytes(), i: 0 }, &mut out);
    out
}
fn read(r: &mut Reader, out: &mut Vec<Step>) -> Option<()> {
    let (mut x, mut y, mut start_x, mut start_y) = (0.0, 0.0, 0.0, 0.0);
    // the last control point, which S and T mirror
    let (mut bend, mut cubic): (Option<(f64, f64)>, bool) = (None, false);
    let mut command = 0u8;
    loop {
        r.gap();
        let c = *r.s.get(r.i)?;
        if c.is_ascii_alphabetic() && c != b'e' && c != b'E' {
            command = c;
            r.i += 1;
            if command | 32 == b'z' {
                out.push(Step::Close);
                (x, y, bend, command) = (start_x, start_y, None, 0);
                continue;
            }
        }
        let near = command >= b'a';
        let (ox, oy) = if near { (x, y) } else { (0.0, 0.0) };
        let mirrored = |bend: Option<(f64, f64)>| bend.map_or((x, y), |(a, b)| (2.0 * x - a, 2.0 * y - b));
        let quad = |a: f64, b: f64, e: f64, f: f64| Step::Curve([x + (a - x) * 2.0 / 3.0, y + (b - y) * 2.0 / 3.0, e + (a - e) * 2.0 / 3.0, f + (b - f) * 2.0 / 3.0, e, f]);
        match command | 32 {
            b'm' => {
                let [a, b] = r.numbers()?;
                (x, y, bend) = (ox + a, oy + b, None);
                (start_x, start_y) = (x, y);
                out.push(Step::Move(x, y));
                command = if near { b'l' } else { b'L' }; // more pairs after a move are lines
            }
            b'l' | b'h' | b'v' => {
                match command | 32 {
                    b'h' => x = ox + r.number()?,
                    b'v' => y = oy + r.number()?,
                    _ => { let [a, b] = r.numbers()?; (x, y) = (ox + a, oy + b); }
                }
                out.push(Step::Line(x, y));
                bend = None;
            }
            b'c' | b's' => {
                let first = if command | 32 == b'c' { let [a, b] = r.numbers()?; (ox + a, oy + b) } else { mirrored(bend.filter(|_| cubic)) };
                let [c, d, e, f] = r.numbers()?;
                out.push(Step::Curve([first.0, first.1, ox + c, oy + d, ox + e, oy + f]));
                (x, y, bend, cubic) = (ox + e, oy + f, Some((ox + c, oy + d)), true);
            }
            b'q' | b't' => {
                let first = if command | 32 == b'q' { let [a, b] = r.numbers()?; (ox + a, oy + b) } else { mirrored(bend.filter(|_| !cubic)) };
                let [e, f] = r.numbers()?;
                out.push(quad(first.0, first.1, ox + e, oy + f));
                (x, y, bend, cubic) = (ox + e, oy + f, Some(first), false);
            }
            b'a' => {
                let [rx, ry, turn] = r.numbers()?;
                let (large, sweep) = (r.flag()?, r.flag()?);
                let [e, f] = r.numbers()?;
                arc(out, (x, y), (rx, ry, turn), large, sweep, (ox + e, oy + f));
                (x, y, bend) = (ox + e, oy + f, None);
            }
            _ => return None,
        }
    }
}
fn arc(out: &mut Vec<Step>, (x, y): (f64, f64), (rx, ry, turn): (f64, f64, f64), large: bool, sweep: bool, (ex, ey): (f64, f64)) {
    if (ex, ey) == (x, y) { return; }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 { return out.push(Step::Line(ex, ey)); }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((x - ex) / 2.0, (y - ey) / 2.0);
    let (px, py) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let over = px * px / (rx * rx) + py * py / (ry * ry);
    if over > 1.0 { rx *= over.sqrt(); ry *= over.sqrt(); }
    let under = rx * rx * py * py + ry * ry * px * px;
    let k = if large == sweep { -1.0 } else { 1.0 } * ((rx * rx * ry * ry - under) / under).max(0.0).sqrt();
    let (cx, cy) = (k * rx * py / ry, -k * ry * px / rx);
    let (mid_x, mid_y) = (cos * cx - sin * cy + (x + ex) / 2.0, sin * cx + cos * cy + (y + ey) / 2.0);
    let from = ((py - cy) / ry).atan2((px - cx) / rx);
    let mut by = ((-py - cy) / ry).atan2((-px - cx) / rx) - from;
    if sweep && by < 0.0 { by += TAU; } else if !sweep && by > 0.0 { by -= TAU; }
    let parts = ((by.abs() / (PI / 2.0) - 1e-9).ceil() as usize).max(1);
    let step = by / parts as f64;
    let h = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |u: f64, v: f64| (mid_x + cos * rx * u - sin * ry * v, mid_y + sin * rx * u + cos * ry * v);
    for n in 0..parts {
        let (a, b) = ((from + n as f64 * step).sin_cos(), (from + (n + 1) as f64 * step).sin_cos());
        let (one, two) = (at(a.1 - h * a.0, a.0 + h * a.1), at(b.1 + h * b.0, b.0 - h * b.1));
        let end = if n == parts - 1 { (ex, ey) } else { at(b.1, b.0) };
        out.push(Step::Curve([one.0, one.1, two.0, two.1, end.0, end.1]));
    }
}
