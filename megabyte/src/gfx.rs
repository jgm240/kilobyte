//! Pixels: rectangles, colours and the canvas everything is drawn on.
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use crate::font::{self, Vga};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn and(&self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (w, h) = (self.right().min(o.right()) - x, self.bottom().min(o.bottom()) - y);
        // (nothing in common: no rows either, so that nobody draws some of width 0 outside)
        if w > 0 && h > 0 { Rect::new(x, y, w, h) } else { Rect::new(x, y, 0, 0) }
    }
    pub fn or(&self, o: Rect) -> Rect {
        if self.empty() {
            return o;
        }
        if o.empty() {
            return *self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn hits(&self, o: Rect) -> bool {
        !self.and(o).empty()
    }
    pub fn inset(&self, n: i32) -> Rect {
        Rect::new(self.x + n, self.y + n, self.w - 2 * n, self.h - 2 * n)
    }
    pub fn shift(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

/// 0x00RRGGBB.
pub type Color = u32;

/// `a` towards `b`, t of 256.
pub fn mix(a: Color, b: Color, t: u32) -> Color {
    let ch = |s: u32| (((a >> s & 255) * (256 - t) + (b >> s & 255) * t) >> 8) & 255;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

pub fn luma(c: Color) -> u32 {
    ((c >> 16 & 255) * 54 + (c >> 8 & 255) * 183 + (c & 255) * 19) >> 8
}

/// The 4x4 ordered-dither matrix.
pub const BAYER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

#[derive(Clone)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<Color>,
    clip: Rect,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        Canvas { w, h, px: vec![0; (w * h) as usize], clip: Rect::new(0, 0, w, h) }
    }
    pub fn all(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
    pub fn clip(&self) -> Rect {
        self.clip
    }
    /// Draw only inside `r` from now on; gives back what it was.
    pub fn set_clip(&mut self, r: Rect) -> Rect {
        std::mem::replace(&mut self.clip, r.and(Rect::new(0, 0, self.w, self.h)))
    }
    /// Only inside `r` as well as the present clip.
    pub fn push_clip(&mut self, r: Rect) -> Rect {
        let c = self.clip.and(r);
        self.set_clip(c)
    }
    pub fn put(&mut self, x: i32, y: i32, c: Color) {
        if self.clip.contains(x, y) {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
        pub fn get(&self, x: i32, y: i32) -> Color {
        if self.all().contains(x, y) { self.px[(y * self.w + x) as usize] } else { 0 }
    }
    pub fn fill(&mut self, r: Rect, c: Color) {
        let r = r.and(self.clip);
        for y in r.y..r.bottom() {
            let a = (y * self.w + r.x) as usize;
            self.px[a..a + r.w as usize].fill(c);
        }
    }
    /// Mix `c` over what is there, `a` of 256.
    pub fn shade(&mut self, r: Rect, c: Color, a: u32) {
        let r = r.and(self.clip);
        for y in r.y..r.bottom() {
            let i = (y * self.w + r.x) as usize;
            for p in &mut self.px[i..i + r.w as usize] {
                *p = mix(*p, c, a);
            }
        }
    }
    /// `t` of 16 pixels in the colour `c` (ordered dither).
    pub fn dither(&mut self, r: Rect, c: Color, t: u32) {
        let r = r.and(self.clip);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                if BAYER[(y & 3) as usize][(x & 3) as usize] < t {
                    self.px[(y * self.w + x) as usize] = c;
                }
            }
        }
    }
    /// A frame `n` pixels thick, inside `r`.
    pub fn frame(&mut self, r: Rect, n: i32, c: Color) {
        self.fill(Rect::new(r.x, r.y, r.w, n), c);
        self.fill(Rect::new(r.x, r.bottom() - n, r.w, n), c);
        self.fill(Rect::new(r.x, r.y + n, n, r.h - 2 * n), c);
        self.fill(Rect::new(r.right() - n, r.y + n, n, r.h - 2 * n), c);
    }
    /// A filled box with its corners stepped off, two pixels at a time (in the
    /// modern style: smooth).
    pub fn round(&mut self, r: Rect, rad: i32, c: Color) {
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0);
        if modern() && rad > 1 {
            for y in 0..rad {
                for x in 0..rad {
                    let a = arc(rad, x, y);
                    for (px, py) in [(r.x + x, r.y + y), (r.right() - 1 - x, r.y + y), (r.x + x, r.bottom() - 1 - y), (r.right() - 1 - x, r.bottom() - 1 - y)] {
                        if a > 0 && self.clip.contains(px, py) {
                            let i = (py * self.w + px) as usize;
                            self.px[i] = mix(self.px[i], c, a);
                        }
                    }
                }
            }
            self.fill(Rect::new(r.x + rad, r.y, r.w - 2 * rad, rad), c);
            self.fill(Rect::new(r.x + rad, r.bottom() - rad, r.w - 2 * rad, rad), c);
            self.fill(Rect::new(r.x, r.y + rad, r.w, r.h - 2 * rad), c);
            return;
        }
        for d in (0..rad).step_by(2) {
            let (x, n) = (step(rad, d), 2.min(rad - d));
            self.fill(Rect::new(r.x + x, r.y + d, r.w - 2 * x, n), c);
            self.fill(Rect::new(r.x + x, r.bottom() - d - n, r.w - 2 * x, n), c);
        }
        self.fill(Rect::new(r.x, r.y + rad, r.w, r.h - 2 * rad), c);
    }
    /// With the corners of Looks.
    pub fn chip(&mut self, r: Rect, c: Color) {
        self.round(r, radius(), c);
    }
    /// What is inside a chip's outline of `n` pixels.
    pub fn chip_in(&mut self, r: Rect, n: i32, c: Color) {
        self.round(r.inset(n), corner(r) - n, c);
    }
    pub fn chip_line(&mut self, r: Rect, line: Color, c: Color) {
        self.chip(r, line);
        self.chip_in(r, 1, c);
    }
    /// The shadow of a box with such corners: what can be seen of it.
    pub fn shadow(&mut self, r: Rect, rad: i32, by: i32, c: Color) {
        if !SHADOWS.load(Relaxed) {
            return;
        }
        if modern() {
            return self.soft_shadow(r);
        }
        let s = r.shift(by, by);
        let side = |b: Rect, y: i32| {
            let d = (y - b.y).min(b.bottom() - 1 - y);
            let x = if d < 0 { return None } else { step(rad, d) };
            Some((b.x + x, b.right() - x))
        };
        let v = s.and(self.clip);
        for y in v.y..v.bottom() {
            let (Some((a, b)), over) = (side(s, y), side(r, y)) else { continue };
            for x in a.max(v.x)..b.min(v.right()) {
                if over.is_none_or(|(a, b)| x < a || x >= b) {
                    let i = (y * self.w + x) as usize;
                    self.px[i] = mix(self.px[i], c, 105);
                }
            }
        }
    }
    /// A soft one all around, a little lower than the box.
    fn soft_shadow(&mut self, r: Rect) {
        let v = shadow_box(r, 0).and(self.clip);
        let s = Rect::new(r.x + 2, r.y + 4, r.w - 4, r.h - 2);
        for y in v.y..v.bottom() {
            let dy = (s.y - y).max(y - s.bottom() + 1).max(0);
            let inside = y >= r.y && y < r.bottom();
            let mut x = v.x;
            while x < v.right() {
                if inside && x >= r.x && x < r.right() {
                    x = r.right();
                    continue;
                }
                let dx = (s.x - x).max(x - s.right() + 1).max(0);
                let d = (((dx * dx + dy * dy) as f32).sqrt() * 16.0) as i32;
                let k = (12 * 16 - d).max(0);
                if k > 0 {
                    let i = (y * self.w + x) as usize;
                    self.px[i] = mix(self.px[i], 0, (k * k * 58 / (192 * 192)) as u32);
                }
                x += 1;
            }
        }
    }
    /// What is under the corners, to put it back when square things were drawn
    /// over them.
    pub fn corners(&self, r: Rect, rad: i32) -> Corners {
        let v = |x: i32, y: i32| Rect::new(x, y, rad, rad);
        let at = [v(r.x, r.y), v(r.right() - rad, r.y), v(r.x, r.bottom() - rad), v(r.right() - rad, r.bottom() - rad)];
        Corners { r, rad, px: if rad > 2 { at.iter().flat_map(|q| (0..rad * rad).map(|i| self.get(q.x + i % rad, q.y + i / rad))).collect() } else { vec![] }, at }
    }
    pub fn cut(&mut self, k: &Corners, line: Color) {
        let (r, rad) = (k.r, k.rad);
        for (i, p) in k.px.iter().enumerate() {
            let n = (rad * rad) as usize;
            let (q, i) = (k.at[i / n], (i % n) as i32);
            let (x, y) = (q.x + i % rad, q.y + i / rad);
            let (dx, dy) = ((x - r.x).min(r.right() - 1 - x), (y - r.y).min(r.bottom() - 1 - y));
            if modern() {
                let (out, inner) = (arc(rad, dx, dy), if dx < 1 || dy < 1 { 0 } else { arc(rad - 1, dx - 1, dy - 1) });
                if out < 256 || inner < 256 {
                    let had = mix(line, self.get(x, y), inner);
                    self.put(x, y, mix(*p, had, out));
                }
                continue;
            }
            if dx < step(rad, dy) {
                self.put(x, y, *p);
            } else if dx < 1 || dy < 1 || dx - 1 < step(rad - 1, dy - 1) {
                self.put(x, y, line);
            }
        }
    }
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Color) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut e) = (x0, y0, dx + dy);
        loop {
            self.put(x, y, c);
            if x == x1 && y == y1 {
                return;
            }
            let e2 = 2 * e;
            if e2 >= dy {
                e += dy;
                x += sx;
            }
            if e2 <= dx {
                e += dx;
                y += sy;
            }
        }
    }
    /// Copy a picture of `w` pixels a row with its top left corner at x, y.
    pub fn blit(&mut self, src: &[Color], w: i32, h: i32, x: i32, y: i32) {
        let r = Rect::new(x, y, w, h).and(self.clip);
        for yy in r.y..r.bottom() {
            let s = ((yy - y) * w + r.x - x) as usize;
            let d = (yy * self.w + r.x) as usize;
            self.px[d..d + r.w as usize].copy_from_slice(&src[s..s + r.w as usize]);
        }
    }
    /// The same picture drawn to fill `r`, nearest pixels.
    pub fn stretch(&mut self, src: &[Color], w: i32, h: i32, r: Rect) {
        if w < 1 || h < 1 || r.empty() {
            return;
        }
        let v = r.and(self.clip);
        for y in v.y..v.bottom() {
            let sy = ((y - r.y) as i64 * h as i64 / r.h as i64) as i32;
            for x in v.x..v.right() {
                let sx = ((x - r.x) as i64 * w as i64 / r.w as i64) as i32;
                self.px[(y * self.w + x) as usize] = src[(sy * w + sx) as usize];
            }
        }
    }

    // --- text -------------------------------------------------------------
    /// The desktop's own font (16 pixels a line); gives where the next text goes.
    pub fn text(&mut self, x: i32, y: i32, s: &str, c: Color) -> i32 {
        self.text_big(x, y, s, c, 1)
    }
    /// The same `n` times as large.
    pub fn text_big(&mut self, x: i32, y: i32, s: &str, c: Color, n: i32) -> i32 {
        let mut x = x;
        for ch in s.chars() {
            let g = font::ui().glyph(ch);
            if x < self.clip.right() && x + g.w * n > self.clip.x {
                for (row, bits) in g.rows.iter().enumerate() {
                    for col in 0..g.w {
                        if bits >> col & 1 == 1 {
                            if n == 1 {
                                self.put(x + col, y + row as i32, c);
                            } else {
                                self.fill(Rect::new(x + col * n, y + row as i32 * n, n, n), c);
                            }
                        }
                    }
                }
            }
            x += (g.w + 1) * n;
        }
        x
    }
    /// Cut with "…" to fit `w` pixels.
    pub fn text_fit(&mut self, x: i32, y: i32, w: i32, s: &str, c: Color) -> i32 {
        let t = fit(s, w);
        self.text(x, y, &t, c)
    }
    pub fn text_center(&mut self, r: Rect, s: &str, c: Color) {
        let t = fit(s, r.w);
        self.text(r.x + (r.w - text_width(&t)) / 2, r.y + (r.h - 15) / 2, &t, c);
    }
    /// One character of the terminal's font in its 8x16 cell.
    pub fn cell(&mut self, x: i32, y: i32, ch: char, fg: Color, bg: Option<Color>, bold: bool) {
        let r = Rect::new(x, y, 8, 16);
        if !self.clip.hits(r) {
            return;
        }
        let g = Vga::get().glyph(ch);
        let inside = r.and(self.clip) == r;
        for (row, bits) in g.iter().enumerate() {
            let bits = if bold { bits | bits >> 1 } else { *bits };
            if inside {
                let i = ((y + row as i32) * self.w + x) as usize;
                for (col, p) in self.px[i..i + 8].iter_mut().enumerate() {
                    if bits >> (7 - col) & 1 == 1 {
                        *p = fg;
                    } else if let Some(b) = bg {
                        *p = b;
                    }
                }
            } else {
                for col in 0..8 {
                    if bits >> (7 - col) & 1 == 1 {
                        self.put(x + col, y + row as i32, fg);
                    } else if let Some(b) = bg {
                        self.put(x + col, y + row as i32, b);
                    }
                }
            }
        }
    }
}

pub struct Corners {
    r: Rect,
    rad: i32,
    px: Vec<Color>,
    at: [Rect; 4],
}

// --- the two styles ------------------------------------------------------------------
#[cfg(not(test))]
static MODERN: AtomicBool = AtomicBool::new(true);
#[cfg(test)]
thread_local!(static MODERN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// The modern style: flat and square. (Otherwise the classic one, with stepped
/// corners and hard shadows.)
pub fn modern() -> bool {
    #[cfg(not(test))]
    return MODERN.load(Relaxed);
    #[cfg(test)]
    return MODERN.with(|m| m.get());
}
pub fn set_modern(on: bool) {
    #[cfg(not(test))]
    MODERN.store(on, Relaxed);
    #[cfg(test)]
    MODERN.with(|m| m.set(on));
}
/// A box with its shadow.
pub fn shadow_box(r: Rect, by: i32) -> Rect {
    if modern() { Rect::new(r.x - 11, r.y - 9, r.w + 22, r.h + 24) } else { Rect::new(r.x, r.y, r.w + by, r.h + by) }
}
/// How much of a pixel belongs to a round corner, of 256.
fn arc(rad: i32, x: i32, y: i32) -> u32 {
    if x >= rad || y >= rad {
        return 256;
    }
    let (dx, dy) = (rad as f32 - x as f32 - 0.5, rad as f32 - y as f32 - 0.5);
    ((rad as f32 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * 256.0) as u32
}

static SHADOWS: AtomicBool = AtomicBool::new(true);
pub fn set_shadows(on: bool) {
    SHADOWS.store(on, Relaxed);
}
static RADIUS: AtomicI32 = AtomicI32::new(6);

/// How round everything is, in pixels (Looks).
pub fn radius() -> i32 {
    RADIUS.load(Relaxed)
}
pub fn set_radius(n: i32) {
    RADIUS.store(n.clamp(0, 24) & !1, Relaxed);
}
/// The same for a box, which may be too small for it.
pub fn corner(r: Rect) -> i32 {
    radius().min(r.w / 2).min(r.h / 2).max(0)
}

/// How far a round corner goes in, `d` pixels from the edge: in steps of two.
fn step(rad: i32, d: i32) -> i32 {
    if d < 0 || d >= rad {
        return 0;
    }
    let (r, i) = (rad as f32 / 2.0, (d / 2) as f32);
    if rad < 4 {
        return rad;
    }
    let k = r - i - 0.5;
    (((r - (r * r - k * k).max(0.0).sqrt() - 0.25).ceil() as i32) * 2).clamp(0, rad)
}

pub fn text_width(s: &str) -> i32 {
    let f = font::ui();
    s.chars().map(|c| f.glyph(c).w + 1).sum::<i32>() - if s.is_empty() { 0 } else { 1 }
}

pub fn fit(s: &str, w: i32) -> String {
    if text_width(s) <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = text_width("…") + 1;
    for ch in s.chars() {
        used += font::ui().glyph(ch).w + 1;
        if used > w {
            break;
        }
        out.push(ch);
    }
    let t = out.trim_end().len();
    out.truncate(t);
    out.push('…');
    out
}

/// Break text into lines of at most `w` pixels, at spaces where possible.
pub fn wrap(s: &str, w: i32) -> Vec<String> {
    let mut lines = vec![];
    for part in s.lines() {
        let mut line = String::new();
        for word in part.split(' ') {
            let longer = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
            if text_width(&longer) <= w || line.is_empty() {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            }
            if text_width(&line) > w {
                line = fit(&line, w);
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.and(Rect::new(5, 5, 10, 10)), Rect::new(5, 5, 5, 5));
        assert!(!a.hits(Rect::new(10, 0, 5, 5)));
        assert_eq!(a.or(Rect::new(20, 0, 5, 5)), Rect::new(0, 0, 25, 10));
        assert_eq!(Rect::default().or(a), a);
    }

    #[test]
    fn drawing_stays_inside_the_clip() {
        let mut c = Canvas::new(20, 20);
        c.set_clip(Rect::new(5, 5, 5, 5));
        c.fill(Rect::new(-100, -100, 500, 500), 7);
        c.text(-3, 0, "Hello", 7);
        c.cell(3, 3, 'A', 7, Some(7), true);
        c.shadow(Rect::new(-5, -5, 100, 100), 4, 3, 7);
        c.round(Rect::new(-5, -5, 100, 100), 4, 7);
        assert_eq!(c.px.iter().filter(|p| **p == 7).count(), 25);
        c.set_clip(Rect::new(-50, -50, 1000, 1000));
        c.blit(&[1, 2, 3, 4], 2, 2, -1, 19);
        assert_eq!(c.get(0, 19), 2);
        c.stretch(&[1, 2, 3, 4], 2, 2, Rect::new(-10, -10, 100, 100));
    }

    #[test]
    fn soft_shadows_end_wherever_one_looks() {
        set_modern(true);
        let r = Rect::new(20, 20, 30, 20);
        let mut all = Canvas::new(80, 70);
        all.px.fill(0xffffff);
        let mut parts = all.clone();
        all.shadow(r, 0, 6, 0);
        // piece by piece it is the same
        for y in (0..70).step_by(7) {
            for x in (0..80).step_by(9) {
                parts.set_clip(Rect::new(x, y, 9, 7));
                parts.shadow(r, 0, 6, 0);
            }
        }
        assert!(all.px == parts.px && all.get(35, 30) == 0xffffff && all.get(35, 42) != 0xffffff && all.get(2, 2) == 0xffffff);
        for r in [Rect::new(-50, 5, 10, 10), Rect::new(200, 5, 10, 10), Rect::new(5, 5, 0, 0)] {
            parts.shadow(r, 0, 6, 0);
        }
    }

    #[test]
    fn text_is_cut_and_wrapped() {
        assert_eq!(fit("Hi", 100), "Hi");
        let t = fit("A long line of text", 60);
        assert!(t.ends_with('…') && text_width(&t) <= 60, "{}", t);
        for l in wrap("one two three four five six seven", 60) {
            assert!(text_width(&l) <= 60);
        }
        assert_eq!(wrap("a\nb", 60), ["a", "b"]);
    }

    #[test]
    fn corners_are_as_round_as_asked() {
        let ins = |rad: i32| (0..rad).step_by(2).map(|d| step(rad, d)).collect::<Vec<_>>();
        assert_eq!((ins(2), ins(6)), (vec![2], vec![4, 2, 0]));
        assert!(ins(20).windows(2).all(|w| w[0] >= w[1]) && ins(20)[0] >= 10);
        let r = Rect::new(4, 4, 40, 30);
        for rad in [0, 2, 6, 14, 60] {
            let mut c = Canvas::new(60, 50);
            c.round(r, rad, 7);
            assert_eq!((c.get(4, 4) == 7, c.get(24, 4), c.get(4, 19), c.get(24, 19)), (rad == 0, 7, 7, 7), "{}", rad);
            // the shadow never falls on the box itself
            c.shadow(r, rad.min(15), 6, 0xffffff);
            assert!(c.get(24, 19) == 7 && c.px.iter().any(|p| ![0, 7].contains(p)));
        }
        // square things drawn over the corners are cut off again
        let mut c = Canvas::new(60, 50);
        let k = c.corners(r, 10);
        c.fill(r, 7);
        c.cut(&k, 5);
        let mut d = Canvas::new(60, 50);
        d.round(r, 10, 7);
        assert!(c.px.iter().zip(&d.px).all(|(a, b)| (*a == 0) == (*b == 0)));
    }
}
