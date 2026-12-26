//! Glass: the dock, menus and (if wanted) windows let through what lies behind
//! them, frosted, bent at the edge as a thick pane does it, and with light on
//! the edge. How clear and how thick it is are settings.
//!
//! Everything is drawn as always, on its solid ground. `lift` remembers what is
//! there before that, and `lay` then replaces the ground, which is known by its
//! colours, with the glass. So text and pictures stay as sharp as they were.
use crate::gfx::{luma, mix, Canvas, Color, Rect};
use crate::look::{Look, Settings};

/// Cells of the coarse picture the frost is made of.
const CELL: i32 = 4;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Glass {
    pub on: bool,
    /// Windows as a whole, not only their title bars.
    pub windows: bool,
    /// In percent: how much is let through, how thick it seems, how frosted.
    pub clear: i32,
    pub depth: i32,
    pub frost: i32,
}

/// What was under a pane.
pub struct Pane {
    r: Rect,
    rad: i32,
    v: Rect,
    back: Vec<Color>,
}

impl Glass {
    pub fn wanted(s: &Settings, l: &Look) -> Glass {
        // (the look with the strongest contrast stays as it is)
        if l.id == "contrast" { Glass::default() } else { Glass::of(s) }
    }
    fn of(s: &Settings) -> Glass {
        let get = |k: &str| s.get(k, crate::tune::usual(k)).parse::<i32>().unwrap_or(50).clamp(0, 100);
        let how = s.get("glass", "0");
        Glass { on: how == "bars" || how == "all", windows: how == "all", clear: get("glass_clear"), depth: get("glass_depth"), frost: get("glass_frost") }
    }
    /// Boxes of the blur to each side, in cells; it goes over them twice.
    fn cells(&self) -> i32 {
        if self.frost == 0 { 0 } else { 1 + self.frost / 34 }
    }
    /// How wide the edge is that bends the light.
    fn edge(&self) -> f32 {
        if self.depth == 0 { 0.0 } else { 4.0 + self.depth as f32 * 0.12 }
    }
    fn bend(&self) -> f32 {
        self.depth as f32 * 0.2
    }
    /// How far away something can be and still be seen in a point of the glass.
    pub fn reach(&self) -> i32 {
        (self.cells() * 2 + 2) * CELL + (self.bend() * 1.2) as i32 + 2
    }

    /// Remember what is under the box `r`, as far as it is drawn now. `part`: only
    /// this piece of it is glass.
    pub fn lift(&self, c: &Canvas, r: Rect, rad: i32, part: Rect) -> Option<Pane> {
        let v = r.and(part).and(c.clip());
        if !self.on || v.empty() {
            return None;
        }
        let mut back = Vec::with_capacity((v.w * v.h) as usize);
        for y in v.y..v.bottom() {
            let a = (y * c.w + v.x) as usize;
            back.extend(c.px[a..a + v.w as usize].iter().map(|p| p & 0xffffff));
        }
        Some(Pane { r, rad, v, back })
    }

    /// The ground of the pane, where it has one of the colours of `ground`,
    /// becomes glass. `text`: what has to stay readable on it, the usual and the dimmer.
    pub fn lay(&self, c: &mut Canvas, p: Option<Pane>, ground: &[Color], rim: Color, text: [Color; 2]) {
        let Some(p) = p else { return };
        let soft = self.frosted(&p);
        let (w, v) = (c.w as usize, p.v);
        // (large ones by several at once)
        let hands = if v.w * v.h > 160_000 { std::thread::available_parallelism().map_or(1, |n| n.get()).min(4) } else { 1 };
        let rows = (v.h as usize).div_ceil(hands);
        let px = &mut c.px[v.y as usize * w..v.bottom() as usize * w];
        std::thread::scope(|s| {
            for (i, part) in px.chunks_mut(rows * w).enumerate() {
                let (p, soft) = (&p, &soft);
                let mut work = move || {
                    for (n, row) in part.chunks_mut(w).enumerate() {
                        let y = v.y + (i * rows + n) as i32;
                        self.row(p, soft, y, &mut row[v.x as usize..v.right() as usize], ground, rim, text);
                    }
                };
                if hands == 1 { work() } else { let _ = s.spawn(work); }
            }
        });
    }

    fn row(&self, p: &Pane, soft: &[Color], y: i32, row: &mut [Color], ground: &[Color], rim: Color, text: [Color; 2]) {
        let (r, v) = (p.r, p.v);
        let least = 256 - self.clear as u32 * 236 / 100;
        let (edge, bend, depth) = (self.edge(), self.bend(), self.depth as f32 / 100.0);
        // (corners bend evenly, also those that are square)
        let round = (p.rad as f32).max(edge * 0.7).min(r.w.min(r.h) as f32 / 2.0);
        let dy = (y - r.y).min(r.bottom() - 1 - y);
        let away = crate::gfx::step(p.rad, dy);
        let at = ((y - v.y) * v.w) as usize;
        // a sheen from above, over the upper part
        let sheen = (depth * 26.0 * (1.0 - (y - r.y) as f32 / (r.h as f32 * 0.5).clamp(20.0, 220.0))).max(0.0) as u32;
        for (i, px) in row.iter_mut().enumerate() {
            let x = v.x + i as i32;
            let dx = (x - r.x).min(r.right() - 1 - x);
            if dx < away {
                continue;                       // (beside a round corner)
            }
            let drawn = *px & 0xffffff;
            let line = drawn == rim && dx.min(dy) < p.rad.max(1);
            if !line && !ground.contains(&drawn) {
                continue;
            }
            let mut g = soft[at + i];
            let (mut light, mut shade) = (sheen, 0u32);
            // near the edge?
            let (fx, fy) = (dx as f32 + 0.5, dy as f32 + 0.5);
            let (d, nx, ny) = if fx < round && fy < round {
                let (a, b) = (round - fx, round - fy);
                let h = (a * a + b * b).sqrt().max(0.001);
                (round - h, a / h, b / h)
            } else if fx < fy { (fx, 1.0, 0.0) } else { (fy, 0.0, 1.0) };
            if d < edge {
                let nx = if x - r.x < r.right() - 1 - x { -nx } else { nx };
                let ny = if y - r.y < r.bottom() - 1 - y { -ny } else { ny };
                let t = (1.0 - d.max(0.0) / edge).clamp(0.0, 1.0);
                let far = bend * t * t;
                // what is seen there comes from further inside, each colour from
                // a little elsewhere, and it is clearer than in the middle
                let see = |k: f32| {
                    let sx = (x - (nx * far * k) as i32).clamp(v.x, v.right() - 1);
                    let sy = (y - (ny * far * k) as i32).clamp(v.y, v.bottom() - 1);
                    let j = ((sy - v.y) * v.w + sx - v.x) as usize;
                    mix(soft[j], p.back[j], (t * 150.0) as u32)
                };
                g = see(0.82) & 0xff0000 | see(1.0) & 0xff00 | see(1.18) & 0xff;
                // light from above, a little from the left
                let to = -(nx * 0.45 + ny * 0.89);
                let thin = (1.0 - d / 2.2).max(0.0);
                if to > 0.0 {
                    light += (depth * to * (150.0 * thin + 46.0 * t * t)) as u32;
                } else {
                    // it leaves again on the other side
                    light = (depth * -to * 92.0 * thin) as u32;
                    shade = (depth * -to * 70.0 * t * (1.0 - thin)) as u32;
                }
            }
            let mut a = least + if line { 0 } else { ground_more(drawn, ground) };
            // enough of the ground that the text can be read
            for (ink, part) in [(text[0], 58), (text[1], 78)] {
                let (lt, lp, lg) = (luma(ink) as i32, luma(drawn) as i32, luma(g) as i32);
                let s = if lp >= lt { 1 } else { -1 };
                let (mp, mg) = (s * (lp - lt), s * (lg - lt));
                let need = mp * part / 100;
                if mg < need && mp > mg {
                    a = a.max(((need - mg) * 256 / (mp - mg)) as u32);
                }
            }
            let mut o = mix(g, drawn, a.min(256));
            if shade > 0 {
                o = mix(o, 0, shade.min(120));
            }
            if light > 0 {
                o = mix(o, 0xffffff, light.min(215));
            }
            *px = o;
        }
    }

    /// The same as `back`, frosted. The cells lie in the same places whatever
    /// part of the screen is drawn, so that parts fit together.
    fn frosted(&self, p: &Pane) -> Vec<Color> {
        let (v, n) = (p.v, self.cells());
        if n == 0 {
            return p.back.clone();
        }
        let (x0, y0) = (v.x.div_euclid(CELL), v.y.div_euclid(CELL));
        let (cw, ch) = (((v.right() - 1).div_euclid(CELL) - x0 + 1) as usize, ((v.bottom() - 1).div_euclid(CELL) - y0 + 1) as usize);
        let mut sum = vec![[0u32; 4]; cw * ch];
        for y in 0..v.h {
            let cy = ((v.y + y).div_euclid(CELL) - y0) as usize * cw;
            let row = &p.back[(y * v.w) as usize..((y + 1) * v.w) as usize];
            for (x, c) in row.iter().enumerate() {
                let s = &mut sum[cy + ((v.x + x as i32).div_euclid(CELL) - x0) as usize];
                s[0] += c >> 16 & 255;
                s[1] += c >> 8 & 255;
                s[2] += c & 255;
                s[3] += 1;
            }
        }
        // (with eight more bits, so that nothing is lost on the way)
        let mut a: Vec<[u32; 3]> = sum.iter().map(|s| [0, 1, 2].map(|i| (s[i] << 8) / s[3].max(1))).collect();
        let mut b = a.clone();
        for _ in 0..2 {
            for y in 0..ch {
                smooth(&a[y * cw..], &mut b[y * cw..], cw, 1, n as usize);
            }
            for x in 0..cw {
                smooth(&b[x..], &mut a[x..], ch, cw, n as usize);
            }
        }
        // back to pixels, evenly from cell to cell
        let place = |z: i32, z0: i32, most: usize| {
            let q = z * 2 + 1 - CELL;                           // (half pixels from the first middle)
            let i = q.div_euclid(2 * CELL) - z0;
            let t = q.rem_euclid(2 * CELL) as u32 * 32 / CELL as u32 / 2;     // of 32
            (i.clamp(0, most as i32 - 1) as usize, (i + 1).clamp(0, most as i32 - 1) as usize, t * 2)
        };
        let across: Vec<(usize, usize, u32)> = (v.x..v.right()).map(|x| place(x, x0, cw)).collect();
        let mut out = Vec::with_capacity(p.back.len());
        let mut line = vec![[0u32; 3]; cw];
        for y in v.y..v.bottom() {
            let (i, j, t) = place(y, y0, ch);
            for (x, l) in line.iter_mut().enumerate() {
                let (p, q) = (a[i * cw + x], a[j * cw + x]);
                *l = [0, 1, 2].map(|k| (p[k] * (64 - t) + q[k] * t) >> 6);
            }
            out.extend(across.iter().map(|(i, j, t)| {
                let [r, g, b] = [0, 1, 2].map(|k| ((line[*i][k] * (64 - t) + line[*j][k] * t) >> 14).min(255));
                r << 16 | g << 8 | b
            }));
        }
        out
    }
}

/// Fields and lists (the second colour) are a little deeper than the rest.
fn ground_more(c: Color, ground: &[Color]) -> u32 {
    if ground.len() > 1 && c == ground[1] && c != ground[0] { 22 } else { 0 }
}

/// The mean of `n` to each side, along a line of `len` with `by` from one to
/// the next.
fn smooth(from: &[[u32; 3]], to: &mut [[u32; 3]], len: usize, by: usize, n: usize) {
    let at = |i: i64| from[i.clamp(0, len as i64 - 1) as usize * by];
    let all = (2 * n + 1) as u32;
    let mut s = [0u32; 3];
    for i in -(n as i64)..=n as i64 {
        let c = at(i);
        (0..3).for_each(|k| s[k] += c[k]);
    }
    for i in 0..len {
        to[i * by] = [0, 1, 2].map(|k| s[k] / all);
        let (new, old) = (at((i + n + 1) as i64), at(i as i64 - n as i64));
        (0..3).for_each(|k| s[k] = s[k] + new[k] - old[k]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glass(clear: i32, depth: i32, frost: i32) -> Glass {
        Glass { on: true, windows: true, clear, depth, frost }
    }
    /// Something with many colours and sharp edges.
    fn scene() -> Canvas {
        let mut c = Canvas::new(320, 240);
        for y in 0..240 {
            for x in 0..320 {
                let k = (x / 23 + y / 17) % 5;
                c.px[(y * 320 + x) as usize] = [0x204080, 0xf0e0a0, 0xd04030, 0x10a060, 0x080810][k as usize];
            }
        }
        c
    }
    const PANEL: Color = 0x2d2a47;
    const TEXT: Color = 0xf6ecd9;
    fn pane(c: &mut Canvas, g: &Glass, r: Rect) {
        let p = g.lift(c, r, 6, r);
        let k = c.corners(r, 6);
        c.fill(r, PANEL);
        c.text(r.x + 20, r.y + 20, "Text", TEXT);
        c.cut(&k, 0x111111);
        g.lay(c, p, &[PANEL, 0x201d35], 0x111111, [TEXT, 0xa79fc4]);
    }

    #[test]
    fn text_and_corners_stay_as_they_were() {
        let (before, mut c) = (scene(), scene());
        let r = Rect::new(40, 30, 200, 150);
        pane(&mut c, &glass(80, 70, 50), r);
        let mut solid = scene();
        solid.text(60, 50, "Text", TEXT);
        for y in 0..240 {
            for x in 0..320 {
                if solid.get(x, y) == TEXT && Rect::new(60, 50, 60, 16).contains(x, y) {
                    assert_eq!(c.get(x, y), TEXT);
                }
                if !r.contains(x, y) {
                    assert_eq!(c.get(x, y), before.get(x, y));
                }
            }
        }
        assert_eq!(c.get(40, 30), before.get(40, 30));
        assert!(c.get(140, 100) != PANEL && c.get(140, 100) != before.get(140, 100));
    }

    #[test]
    fn a_part_drawn_again_is_the_same() {
        // (what the desktop does when only a little has changed)
        for (d, f) in [(0, 0), (100, 0), (0, 100), (60, 50), (100, 100)] {
            let g = glass(70, d, f);
            let mut all = scene();
            pane(&mut all, &g, Rect::new(37, 29, 231, 163));
            for part in [Rect::new(120, 90, 9, 16), Rect::new(30, 20, 40, 30), Rect::new(255, 180, 30, 30)] {
                let mut c = scene();
                c.set_clip(part.inset(-g.reach()));
                pane(&mut c, &g, Rect::new(37, 29, 231, 163));
                for y in part.y..part.bottom() {
                    for x in part.x..part.right() {
                        assert_eq!(c.get(x, y), all.get(x, y), "{} {} at {} {}", d, f, x, y);
                    }
                }
            }
        }
    }

    #[test]
    fn it_can_be_read_whatever_is_behind() {
        for ground in [0x000000, 0xffffff, 0xf6ecd9, 0x808080, 0x2d2a47] {
            for (panel, text) in [(PANEL, TEXT), (0xf1e6cf, 0x2c2436)] {
                let mut c = Canvas::new(200, 200);
                c.px.fill(ground);
                let r = Rect::new(20, 20, 160, 160);
                let g = glass(100, 0, 50);
                let p = g.lift(&c, r, 0, r);
                c.fill(r, panel);
                g.lay(&mut c, p, &[panel, panel], 0x111111, [text, text]);
                let far = |c| (luma(c) as i32 - luma(text) as i32).abs();
                assert!(far(c.get(100, 100)) >= far(panel) / 2, "{:06x} on {:06x}", text, ground);
            }
        }
    }

    #[test]
    fn the_sliders_do_what_they_say() {
        let mid = |g: Glass| { let mut c = Canvas::new(200, 200); c.px.fill(0x303060); pane(&mut c, &g, Rect::new(20, 20, 160, 160)); c };
        // not clear at all: as without glass
        assert_eq!(mid(glass(0, 0, 50)).get(100, 120), PANEL);
        // the clearer, the nearer to what is behind
        let far = |c: Color| (luma(c) as i32 - luma(0x303060) as i32).abs();
        assert!(far(mid(glass(90, 0, 50)).get(100, 120)) <= far(mid(glass(30, 0, 50)).get(100, 120)));
        // thick glass has light on its upper edge
        assert!(luma(mid(glass(60, 100, 50)).get(100, 21)) > luma(mid(glass(60, 0, 50)).get(100, 21)) + 40);
        assert!(!glass(50, 0, 0).lift(&Canvas::new(5, 5), Rect::new(9, 9, 3, 3), 2, Rect::new(0, 0, 99, 99)).is_some());
        // tiny boxes and large ones
        for (w, h) in [(1, 1), (3, 2), (9, 40), (199, 5)] {
            let mut c = scene();
            pane(&mut c, &glass(80, 100, 100), Rect::new(-5, -3, w, h));
            pane(&mut c, &glass(80, 100, 100), Rect::new(200, 100, w, h));
        }
    }
}
