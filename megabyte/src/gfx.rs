//! Pixels: rectangles, colours and the canvas everything is drawn on.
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
    #[cfg(test)]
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
    /// Every other pixel, like a shadow on an old computer.
    pub fn checker(&mut self, r: Rect, c: Color) {
        let r = r.and(self.clip);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                if (x + y) & 1 == 0 {
                    self.px[(y * self.w + x) as usize] = c;
                }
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
    /// A filled box with its corners stepped off, two pixels at a time.
    pub fn chip(&mut self, r: Rect, c: Color) {
        self.fill(Rect::new(r.x + 2, r.y, r.w - 4, r.h), c);
        self.fill(Rect::new(r.x, r.y + 2, 2, r.h - 4), c);
        self.fill(Rect::new(r.right() - 2, r.y + 2, 2, r.h - 4), c);
    }
    /// The same with an outline.
    pub fn chip_line(&mut self, r: Rect, line: Color, c: Color) {
        self.chip(r, line);
        self.chip(r.inset(2), c);
        // (the inside's corners are square: the steps are the outline's)
        self.fill(r.inset(2), c);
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
        c.checker(Rect::new(-5, -5, 100, 100), 7);
        assert_eq!(c.px.iter().filter(|p| **p == 7).count(), 25);
        c.set_clip(Rect::new(-50, -50, 1000, 1000));
        c.blit(&[1, 2, 3, 4], 2, 2, -1, 19);
        assert_eq!(c.get(0, 19), 2);
        c.stretch(&[1, 2, 3, 4], 2, 2, Rect::new(-10, -10, 100, 100));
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
}
