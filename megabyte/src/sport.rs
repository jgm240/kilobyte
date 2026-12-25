//! Sports: fields and courts seen from above, as wallpapers and as savers in
//! which the game plays itself; and the balls that fly in another.
use crate::fine::{blend, cloud, each, rise, soft, unit};
use crate::gfx::{Canvas, Color, Rect};
use crate::look::{hash, is_dark, Look};
use crate::three::Scene;
use std::cell::RefCell;
use std::f32::consts::TAU;

/// How far it is to the outline of a box, `hx` and `hy` half as large.
fn frame(x: f32, y: f32, hx: f32, hy: f32) -> f32 {
    let (dx, dy) = (x.abs() - hx, y.abs() - hy);
    if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() } else { dx.max(dy).abs() }
}
fn ring(x: f32, y: f32, r: f32) -> f32 {
    ((x * x + y * y).sqrt() - r).abs()
}
/// To a straight line from a to b.
fn stroke(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
    ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
}

/// Every field: its size in metres, and how much room there is around it.
pub fn size(name: &str) -> Option<(f32, f32, f32)> {
    Some(match name {
        "soccer" => (105.0, 68.0, 7.0),
        "gridiron" => (109.7, 48.8, 8.0),
        "basketball" => (28.0, 15.0, 2.2),
        "tennis" => (23.77, 10.97, 3.6),
        "rink" => (60.0, 30.0, 3.0),
        "swimming" => (50.0, 25.0, 3.0),
        "athletics" => (176.0, 92.0, 6.0),
        "tabletennis" => (2.74, 1.525, 0.5),
        _ => return None,
    })
}

/// Metres a pixel, for a picture of this size.
fn scale(name: &str, w: i32, h: i32) -> f32 {
    let (a, b, room) = size(name).unwrap_or((100.0, 60.0, 5.0));
    ((a + 2.0 * room) / w as f32).max((b + 2.0 * room) / h as f32)
}

pub fn paint(name: &str, l: &Look, w: i32, h: i32) -> Option<Canvas> {
    if matches!(name, "balls" | "tools" | "toolroll") {
        return crate::three::moment(name, l, w, h);
    }
    size(name)?;
    let mut c = Canvas::new(w, h);
    let m = scale(name, w, h);
    let night = is_dark(l);
    let tone = |p: Color| if night { blend(p, 0x05070c, 0.18) } else { p };
    let (cw, ch) = (w as f32 / 2.0, h as f32 / 2.0);
    each(&mut c, |_, _, i, j| {
        let (x, y) = ((i as f32 + 0.5 - cw) * m, (j as f32 + 0.5 - ch) * m);
        // how much of a line `wide` metres wide, `d` from here, this pixel has
        let line = |d: f32, wide: f32| ((wide.max(m * 1.2) / 2.0 - d) / m + 0.5).clamp(0.0, 1.0);
        let inside = |hx: f32, hy: f32| x.abs() < hx && y.abs() < hy;
        let grain = |k: f32, seed: i32| cloud(x * k, y * k, seed, 4) - 0.5;
        let dark = 1.0 - 0.28 * ((x / (cw * m)).powi(2) + (y / (ch * m)).powi(2)) / 2.0;
        let p = match name {
            "soccer" => {
                let mown = ((x + 200.0) / 5.25) as i32 & 1 == 0;
                let g = blend(if mown { 0x3f9a45 } else { 0x348a3c }, 0x1c5a28, (0.35 + 1.1 * grain(1.6, 1) + 0.5 * grain(14.0, 2)).clamp(0.0, 1.0) * 0.5);
                let ax = 52.5 - x.abs();
                let d = [
                    frame(x, y, 52.5, 34.0),
                    if inside(52.5, 34.0) { x.abs() } else { 9.0 },
                    ring(x, y, 9.15),
                    frame(ax - 8.25, y, 8.25, 20.16),
                    frame(ax - 2.75, y, 2.75, 9.16),
                    if ax > 16.5 { ring(ax - 11.0, y, 9.15) } else { 9.0 },
                    if inside(52.5, 34.0) { ring(ax, 34.0 - y.abs(), 1.0) } else { 9.0 },
                ].into_iter().fold(f32::MAX, f32::min);
                let spots = (x * x + y * y).sqrt().min(((ax - 11.0).powi(2) + y * y).sqrt());
                let mut p = blend(g, 0xf4f8f2, line(d, 0.14).max(line(spots, 0.5)) * 0.92);
                // the goals and their nets
                if (-2.4..0.0).contains(&ax) && y.abs() < 3.66 {
                    let net = ((ax * 2.6).fract().abs() < 0.16 || (y * 2.6).rem_euclid(1.0) < 0.16) as i32 as f32;
                    p = blend(p, 0xe8ece8, 0.16 + 0.42 * net);
                }
                blend(p, 0xffffff, line(frame(ax + 1.2, y, 1.2, 3.66), 0.16))
            }
            "gridiron" => {
                let five = ((x + 500.0) / 9.144) as i32 & 1 == 0;
                let mut p = blend(if five { 0x3d9147 } else { 0x36863f }, 0x1c5a28, (0.35 + 1.1 * grain(1.6, 3) + 0.5 * grain(14.0, 4)).clamp(0.0, 1.0) * 0.5);
                if x.abs() > 45.72 && inside(54.85, 24.4) {
                    p = blend(p, blend(l.accent, 0x101820, 0.25), 0.82 + 0.3 * grain(6.0, 5));
                }
                let yards = x / 0.9144;
                let mut a = line(frame(x, y, 54.85, 24.4), 0.3);
                if inside(45.9, 24.4) {
                    a = a.max(line((yards - (yards / 5.0).round() * 5.0).abs() * 0.9144, 0.12));
                    let one = (yards - yards.round()).abs() * 0.9144;
                    for at in [2.82, 21.6] {
                        if (y.abs() - at).abs() < 0.35 || (y.abs() - 23.7).abs() < 0.35 {
                            a = a.max(line(one, 0.1));
                        }
                    }
                }
                p = blend(p, 0xf4f8f2, a * 0.92);
                // the goal posts
                let post = stroke(x.abs(), y, (54.85, -2.82), (54.85, 2.82));
                blend(p, 0xffd84a, line(post, 0.3))
            }
            "basketball" => {
                let board = (y / 0.075).floor();
                let run = (x / 1.35 + unit(board as i32, 6) * 3.0).floor();
                let tint = unit(board as i32 * 7 + run as i32, 7);
                let wood = blend(blend(0xe0b478, 0xc8955a, tint), 0x9a6a3a, (0.25 + 0.9 * (cloud(x * 2.0, y * 60.0, 8, 4) - 0.35)).clamp(0.0, 0.6));
                let mut p = blend(wood, 0x6a4420, line(((y / 0.075).fract() - 0.5).abs() * -0.075 + 0.0375, 0.004) * 0.35);
                let ax = 14.0 - x.abs();
                let paint = blend(l.accent, 0x1a1c24, 0.18);
                if !inside(14.0, 7.5) {
                    p = blend(p, paint, 0.86);
                }
                if ax > 0.0 && ax < 5.8 && y.abs() < 2.45 {
                    p = blend(p, paint, 0.86);
                }
                if (x * x + y * y).sqrt() < 1.8 {
                    p = blend(p, paint, 0.86);
                }
                let hoop = ax - 1.575;
                let arc = if ax > 2.99 { ring(hoop, y, 6.75) } else if ax > 0.0 { (y.abs() - 6.6).abs() } else { 9.0 };
                let d = [
                    frame(x, y, 14.0, 7.5),
                    if inside(14.0, 7.5) { x.abs() } else { 9.0 },
                    ring(x, y, 1.8),
                    frame(ax - 2.9, y, 2.9, 2.45),
                    if ax > 5.8 { ring(ax - 5.8, y, 1.8) } else { 9.0 },
                    arc,
                    if hoop > 0.0 { ring(hoop, y, 1.25) } else { 9.0 },
                ].into_iter().fold(f32::MAX, f32::min);
                p = blend(p, 0xfbf7ee, line(d, 0.05) * 0.95);
                p = blend(p, 0xffffff, line(stroke(ax, y, (1.2, -0.9), (1.2, 0.9)), 0.07));
                p = blend(p, 0xf05a28, line(ring(hoop, y, 0.225), 0.04));
                // the lamps shine in the varnish
                blend(p, 0xffffff, 0.13 * rise(2.6, 0.0, ((x.rem_euclid(7.0) - 3.5).powi(2) * 2.0 + (y.rem_euclid(5.0) - 2.5).powi(2) * 0.6).sqrt()))
            }
            "tennis" => {
                let clay = blend(l.accent, 0x3a3440, 0.22);
                let base = if inside(11.885, 5.485) { clay } else { blend(clay, 0x101820, 0.42) };
                let mut p = blend(base, 0x101018, (0.18 + 0.5 * grain(9.0, 9) + 0.6 * grain(0.6, 10)).clamp(0.0, 0.5) * 0.6);
                let d = [
                    frame(x, y, 11.885, 5.485),
                    if inside(11.885, 5.485) { (y.abs() - 4.115).abs() } else { 9.0 },
                    if inside(6.4, 4.115) { y.abs() } else { 9.0 },
                    if y.abs() < 4.115 { (x.abs() - 6.4).abs() } else { 9.0 },
                    stroke(x.abs(), y, (11.785, 0.0), (11.885, 0.0)),
                ].into_iter().fold(f32::MAX, f32::min);
                p = blend(p, 0xfbfbf6, line(d, 0.07) * 0.95);
                // the net, and its shadow
                if y.abs() < 6.4 {
                    p = blend(p, 0x000000, 0.35 * rise(0.55, 0.0, (x - 0.28).abs()));
                    p = blend(p, 0x1c2028, line(x.abs(), 0.1));
                    p = blend(p, 0xffffff, line((x + 0.03).abs(), 0.05));
                }
                p
            }
            "rink" => {
                let r = 8.5;
                let (dx, dy) = ((x.abs() - (30.0 - r)).max(0.0), (y.abs() - (15.0 - r)).max(0.0));
                let out = (dx * dx + dy * dy).sqrt() - r;
                let out = if dx > 0.0 && dy > 0.0 { out } else { (x.abs() - 30.0).max(y.abs() - 15.0) };
                let scratch = (cloud(x * 0.5 + 3.0 * cloud(x * 0.2, y * 0.2, 11, 3), y * 22.0, 12, 4) - 0.5).abs();
                let mut p = blend(0xe9f3fa, 0xc4dcec, (0.25 + 1.6 * grain(0.25, 13)).clamp(0.0, 1.0) * 0.6);
                p = blend(p, 0xffffff, rise(0.03, 0.0, scratch) * 0.5);
                if out > 0.0 {
                    p = blend(blend(l.accent, 0x10141c, 0.55), 0x10141c, 0.3 + 0.6 * grain(0.8, 14));
                } else {
                    let ax = x.abs();
                    let red = [line(ax, 0.3), line((ax - 26.0).abs(), 0.06), line(ring(ax - 20.0, y.abs() - 7.0, 4.5), 0.07), line(((ax - 20.0).powi(2) + (y.abs() - 7.0).powi(2)).sqrt(), 0.6), line(((ax - 7.0).powi(2) + (y.abs() - 7.0).powi(2)).sqrt(), 0.6)].into_iter().fold(0.0, f32::max);
                    let blue = [line((ax - 8.83).abs(), 0.3), line(ring(x, y, 4.5), 0.07), line((x * x + y * y).sqrt(), 0.32)].into_iter().fold(0.0, f32::max);
                    if ax < 26.0 && ((ax - 26.0).powi(2) + y * y).sqrt() < 1.8 {
                        p = blend(p, 0x6ab4e8, 0.55);
                    }
                    p = blend(blend(p, 0xd23040, red * 0.8), 0x2c5cc0, blue * 0.8);
                    if (26.0..27.1).contains(&ax) && y.abs() < 0.92 {
                        p = blend(p, 0xd8dce4, 0.6);
                    }
                    p = blend(p, 0xd23040, line(frame(ax - 26.55, y, 0.55, 0.92), 0.12));
                }
                p = blend(p, 0xf8d23c, line((out - 0.15).abs(), 0.25));
                blend(p, 0xfafcff, line((out - 0.5).abs(), 0.45))
            }
            "swimming" => {
                if !inside(25.0, 12.5) {
                    let tile = line((x.rem_euclid(1.0) - 0.5).abs().max((y.rem_euclid(1.0) - 0.5).abs()) * -1.0 + 0.5, 0.05);
                    let p = blend(blend(0xe8e2d4, 0xd4ccba, 0.5 + grain(3.0, 15)), 0xa8a090, tile * 0.6);
                    // the starting blocks
                    let block = x < -25.0 && x > -25.9 && (y.rem_euclid(2.5) - 1.25).abs() < 0.32;
                    if block { blend(l.accent, 0xffffff, 0.1) } else { p }
                } else {
                    // light plays on the bottom
                    let (u, v) = (x * 0.55 + 0.8 * cloud(x * 0.4, y * 0.4, 16, 3), y * 0.55 + 0.8 * cloud(y * 0.4, x * 0.4, 17, 3));
                    let net = (cloud(u, v, 18, 3) - 0.5).abs().min((cloud(u + 9.0, v + 4.0, 19, 3) - 0.5).abs());
                    let mut p = blend(0x1f8fc8, 0x46b8e0, (0.5 + grain(0.3, 20)).clamp(0.0, 1.0));
                    let lane = (y.rem_euclid(2.5) - 1.25).abs();
                    let mark = lane < 0.125 && x.abs() < 23.0 || lane < 0.5 && (x.abs() - 23.0).abs() < 0.125;
                    p = blend(p, 0x0f3c68, mark as i32 as f32 * 0.6);
                    p = blend(p, 0xe8fbff, rise(0.03, 0.0, net) * 0.28);
                    // the ropes
                    let at = (y / 2.5).round() * 2.5;
                    if (y - at).abs() < 0.11 + m && y.abs() < 11.3 {
                        let near = x.abs() > 20.0;
                        let col = if near { 0xe03c40 } else if (x / 0.5).floor() as i32 & 1 == 0 { 0xffffff } else { l.accent };
                        p = blend(p, col, line((y - at).abs(), 0.2));
                    }
                    p
                }
            }
            "athletics" => {
                // eight lanes around a green
                let (half, r0, wide) = (42.2, 36.5, 1.22);
                let dx = (x.abs() - half).max(0.0);
                let d = (dx * dx + y * y).sqrt() - r0;
                let green = blend(if ((x + 300.0) / 6.0) as i32 & 1 == 0 { 0x3f9a45 } else { 0x368d3e }, 0x1c5a28, (0.35 + 1.1 * grain(1.0, 21) + 0.5 * grain(9.0, 22)).clamp(0.0, 1.0) * 0.5);
                if d < 0.0 {
                    let q = [frame(x, y, 42.0, 27.0), if inside(42.0, 27.0) { x.abs() } else { 9.0 }, ring(x, y, 8.0), frame(42.0 - x.abs() - 6.5, y, 6.5, 16.0)].into_iter().fold(f32::MAX, f32::min);
                    blend(green, 0xf4f8f2, line(q, 0.14) * 0.8)
                } else if d < 8.0 * wide {
                    let red = blend(blend(l.accent, 0xb8482c, 0.5), 0x40141a, (0.2 + 0.6 * grain(16.0, 23) + 0.4 * grain(0.5, 24)).clamp(0.0, 0.6));
                    let k = d / wide;
                    let mut p = blend(red, 0xffffff, line((k - k.round()).abs() * wide, 0.06) * 0.9);
                    // where they start and end
                    if y > 0.0 && (x - half).abs() < 0.5 {
                        let check = ((x * 8.0).floor() as i32 + (y * 8.0).floor() as i32) & 1 == 0;
                        p = blend(p, if check { 0xffffff } else { 0x202028 }, 0.9);
                    }
                    p
                } else {
                    blend(green, 0x18301c, 0.25)
                }
            }
            _ => {
                // table tennis: the table, its net, the floor around it
                let floor = blend(blend(0x8a3a34, l.hills[1], 0.5), 0x14101a, (0.3 + 0.6 * grain(4.0, 25) + 0.4 * grain(40.0, 26)).clamp(0.0, 0.7));
                let shade = rise(0.12, -0.05, (x - 0.05).abs() - 1.37).min(rise(0.12, -0.05, (y - 0.07).abs() - 0.7625));
                let mut p = blend(floor, 0, 0.5 * shade);
                if inside(1.37, 0.7625) {
                    p = blend(blend(l.accent, 0x18305c, 0.45), 0x0c1424, (0.15 + 0.4 * grain(60.0, 27)).clamp(0.0, 0.4));
                    p = blend(p, 0xfbfbf6, line((frame(x, y, 1.37, 0.7625) - 0.01).abs(), 0.02).max(line(y.abs(), 0.004)));
                }
                if y.abs() < 0.9 {
                    p = blend(p, 0, 0.3 * rise(0.06, 0.0, (x - 0.04).abs()));
                    p = blend(p, 0x1c2430, line(x.abs(), 0.014));
                    p = blend(p, 0xffffff, line((x + 0.004).abs(), 0.005));
                }
                // two bats and a ball
                for (bx, by, turn, col) in [(-1.05, 0.38, 0.7f32, 0xc8303c), (1.0, -0.42, 3.6, 0x20222c)] {
                    let (s, co) = turn.sin_cos();
                    let (u, v) = ((x - bx) * co + (y - by) * s, -(x - bx) * s + (y - by) * co);
                    p = blend(p, 0, 0.35 * rise(0.095, 0.075, ((u - 0.012).powi(2) + (v - 0.016).powi(2)).sqrt()));
                    p = blend(p, 0xc89a62, line((u + 0.115).abs(), 0.1).min(line(v.abs(), 0.026)));
                    let r = (u * u + (v * 1.04).powi(2)).sqrt();
                    p = blend(blend(p, 0xe8d2a8, line(r, 0.158)), blend(col, 0xffffff, 0.12 * rise(0.05, 0.0, ((u - 0.02).powi(2) + (v + 0.03).powi(2)).sqrt())), line(r, 0.15));
                }
                let b = ((x - 0.42).powi(2) + (y - 0.2).powi(2)).sqrt();
                p = blend(p, 0, 0.35 * rise(0.03, 0.01, ((x - 0.432).powi(2) + (y - 0.217).powi(2)).sqrt()));
                blend(p, 0xfff6e4, line(b, 0.04))
            }
        };
        blend(0, tone(p), dark.clamp(0.0, 1.0))
    });
    Some(c)
}

// --- games that play themselves ----------------------------------------------------------
thread_local!(static FIELD: RefCell<Option<(String, Look, Canvas)>> = const { RefCell::new(None) });

/// The empty field, painted once.
fn ground(s: &mut Scene, name: &str, l: &Look) {
    FIELD.with(|f| {
        let mut f = f.borrow_mut();
        if !f.as_ref().is_some_and(|(n, k, c)| n == name && k == l && (c.w, c.h) == (s.w, s.h)) {
            *f = paint(name, l, s.w, s.h).map(|c| (name.to_string(), *l, c));
        }
        if let Some((_, _, c)) = &*f {
            s.px.copy_from_slice(&c.px);
        }
    });
}

/// From metres to pixels, and what is drawn there.
struct Top<'a> {
    s: &'a mut Scene,
    m: f32,
}
impl Top<'_> {
    fn new<'a>(s: &'a mut Scene, name: &str) -> Top<'a> {
        let m = scale(name, s.w, s.h);
        Top { s, m }
    }
    fn at(&self, p: (f32, f32)) -> (f32, f32) {
        (self.s.w as f32 / 2.0 + p.0 / self.m, self.s.h as f32 / 2.0 + p.1 / self.m)
    }
    /// A disc with a smooth edge, `r` metres (at least `least` pixels).
    fn disc(&mut self, p: (f32, f32), r: f32, least: f32, col: Color, a: f32) {
        let ((x, y), r) = (self.at(p), (r / self.m).max(least));
        for j in (y - r - 1.0).max(0.0) as i32..((y + r + 2.0) as i32).min(self.s.h) {
            for i in (x - r - 1.0).max(0.0) as i32..((x + r + 2.0) as i32).min(self.s.w) {
                let d = ((i as f32 + 0.5 - x).powi(2) + (j as f32 + 0.5 - y).powi(2)).sqrt();
                let k = (j * self.s.w + i) as usize;
                self.s.px[k] = blend(self.s.px[k], col, (r - d + 0.5).clamp(0.0, 1.0) * a);
            }
        }
    }
    /// Somebody from above: shoulders, a head, and a shadow.
    fn player(&mut self, p: (f32, f32), r: f32, shirt: Color, hair: Color) {
        self.disc((p.0 + r * 0.35, p.1 + r * 0.45), r, 3.0, 0, 0.3);
        self.disc(p, r * 1.05, 3.2, blend(shirt, 0, 0.45), 1.0);
        self.disc(p, r * 0.9, 2.6, shirt, 1.0);
        self.disc(p, r * 0.45, 1.4, hair, 1.0);
    }
    /// The score at the upper edge.
    fn board(&mut self, t: &str, colours: [Color; 2], l: &Look) {
        let n = (self.s.h / 400).max(1);
        let w = crate::gfx::text_width(t) * n + 40 * n;
        let r = Rect::new((self.s.w - w) / 2, 6 * n, w, 24 * n);
        let mut c = Canvas::new(r.w, r.h);
        let all = c.all();
        c.fill(all, 0x14161c);
        c.fill(Rect::new(0, 0, 8 * n, r.h), colours[0]);
        c.fill(Rect::new(r.w - 8 * n, 0, 8 * n, r.h), colours[1]);
        c.text_big(20 * n, 4 * n, t, if is_dark(l) { l.glow } else { 0xffffff }, n);
        for y in 0..r.h {
            for x in 0..r.w {
                let (i, j) = (r.x + x, r.y + y);
                if (0..self.s.w).contains(&i) && (0..self.s.h).contains(&j) {
                    self.s.px[(j * self.s.w + i) as usize] = c.px[(y * c.w + x) as usize];
                }
            }
        }
    }
}

fn dice(n: i32, seed: i32) -> f32 {
    (hash(n, seed) & 0xffff) as f32 / 65536.0
}

/// Where the two teams stand when nothing happens (own goal at the left).
const PLAN: [(f32, f32); 11] = [(-50.0, 0.0), (-34.0, -22.0), (-37.0, -8.0), (-37.0, 8.0), (-34.0, 22.0), (-15.0, -24.0), (-19.0, -8.0), (-19.0, 8.0), (-15.0, 24.0), (4.0, -9.0), (4.0, 9.0)];

/// The ball between two passes.
#[derive(Clone, Copy)]
struct Play {
    team: usize,
    who: usize,
    at: (f32, f32),
    score: [u32; 2],
    /// Into the net just now.
    goal: bool,
}

/// What has happened after `n` passes. (Always the same for the same number,
/// so that a picture needs to know nothing but the time.)
fn story(game: i32, n: i32) -> [Play; 2] {
    let kick = |team: usize, score: [u32; 2]| Play { team, who: 9, at: (0.0, 0.0), score, goal: false };
    let mut p = kick(0, [0, 0]);
    let mut old = p;
    for k in 1..=n {
        old = p;
        let r = dice(k * 31 + game * 977, 501);
        let way = if p.team == 0 { 1.0 } else { -1.0 };
        if p.goal {
            p = kick(1 - p.team, p.score);
            continue;
        }
        let ahead = p.at.0 * way;
        if ahead > 30.0 && r < 0.42 {
            // a shot
            let into = r < 0.17;
            p.at = (52.8 * way, (dice(k, 502 + game) - 0.5) * if into { 5.4 } else { 13.0 });
            if into {
                p.score[p.team] += 1;
                p.goal = true;
            } else {
                p.team = 1 - p.team;
                p.who = 0;
                p.at.0 = 49.5 * way;
            }
            continue;
        }
        if r > 0.80 {
            p.team = 1 - p.team;
        }
        let way = if p.team == 0 { 1.0 } else { -1.0 };
        let dx = (dice(k, 503 + game) - 0.28) * 27.0 * way;
        let dy = (dice(k, 504 + game) - 0.5) * 34.0;
        p.at = ((p.at.0 + dx).clamp(-46.0, 46.0), (p.at.1 * 0.8 + dy).clamp(-30.0, 30.0));
        // whoever of the team is nearest gets it
        let team = p.team;
        let far = |i: usize| { let q = stand(team, i, p.at); (q.0 - p.at.0).powi(2) + (q.1 - p.at.1).powi(2) };
        p.who = (1..11).filter(|i| p.team != old.team || *i != old.who).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(9);
    }
    [old, p]
}

/// A player's place while the ball is there: the whole team moves with it.
fn stand(team: usize, i: usize, ball: (f32, f32)) -> (f32, f32) {
    let way = if team == 0 { 1.0 } else { -1.0 };
    let (x, y) = PLAN[i];
    if i == 0 {
        return ((x + 2.5) * way, (ball.1 * 0.12).clamp(-3.0, 3.0));
    }
    let b = ball.0 * way;
    (((x + 7.0 + b * 0.55 + if i > 8 { 6.0 } else { 0.0 }).clamp(-46.0, 47.0)) * way, (y * 0.86 + ball.1 * 0.3) * way.signum())
}

fn soccer(s: &mut Scene, t: f32, l: &Look) {
    ground(s, "soccer", l);
    const PASS: f32 = 1.5;
    const GAME: f32 = 180.0;
    let game = (t / GAME) as i32;
    let t = t % GAME;
    let n = (t / PASS) as i32;
    let f = (t / PASS).fract();
    let [a, b] = story(game, n + 1);
    // the first part of a pass it is at somebody's feet, then it rolls
    let go = soft(((f - 0.35) / 0.6).clamp(0.0, 1.0));
    let mix2 = |p: (f32, f32), q: (f32, f32), k: f32| (p.0 + (q.0 - p.0) * k, p.1 + (q.1 - p.1) * k);
    let before = story(game, n)[0];
    let ball = mix2(a.at, b.at, go);
    let slow = mix2(mix2(before.at, a.at, 0.5 + 0.5 * f.min(1.0)), b.at, 0.45 * soft(f));
    let shirts = [l.accent, if is_dark(l) { 0xf0f2f6 } else { 0x2a3040 }];
    let mut top = Top::new(s, "soccer");
    for team in 0..2 {
        for i in 0..11usize {
            let mut p = stand(team, i, slow);
            let k = (team * 11 + i) as f32;
            p.0 += (t * 0.7 + k * 1.9).sin() * 1.1;
            p.1 += (t * 0.6 + k * 2.7).cos() * 1.1;
            // who has the ball is at it, who gets it runs there
            if team == a.team && i == a.who && !a.goal {
                p = mix2(p, a.at, 1.0 - soft((f - 0.4).max(0.0)));
            }
            if team == b.team && i == b.who && !b.goal {
                p = mix2(p, b.at, soft(f));
            }
            if a.goal && team == a.team {
                // hands up: around the corner flag
                let way = if team == 0 { 1.0 } else { -1.0 };
                p = mix2(p, (44.0 * way + (k * 2.4).cos() * 4.0, 24.0 + (k * 2.4).sin() * 4.0), soft((f * 1.4).min(1.0)) * (i > 0) as i32 as f32);
            }
            let keeper = i == 0;
            top.player(p, 0.95, if keeper { [0xf2b632, 0x4fc06a][team] } else { shirts[team] }, [0x3a2a20, 0x8a5a34, 0x1c1614, 0xc89a52][(k as usize * 7) % 4]);
        }
    }
    let up = (go * (1.0 - go) * 4.0) * ((b.at.0 - a.at.0).abs() / 24.0).min(1.0);
    top.disc((ball.0 + 0.4 + up * 1.6, ball.1 + 0.5 + up * 2.0), 0.5, 2.0, 0, 0.35);
    top.disc((ball.0, ball.1 - up * 1.4), 0.55 + 0.3 * up, 2.4, 0xffffff, 1.0);
    top.disc((ball.0, ball.1 - up * 1.4), 0.22, 0.9, 0x20222a, 1.0);
    let minute = (t / GAME * 90.0) as i32;
    let score = a.score;
    let text = if a.goal { format!("GOAL!   {} : {}", score[0], score[1]) } else { format!("{} : {}   {}'", score[0], score[1], minute) };
    top.board(&text, shirts, l);
}

fn tennis(s: &mut Scene, t: f32, l: &Look) {
    ground(s, "tennis", l);
    const HIT: f32 = 1.05;
    let n = (t / HIT) as i32;
    let f = (t / HIT).fract();
    // each stroke goes to the other side; now and then the point is over
    let spot = |k: i32| {
        let side = if k & 1 == 0 { -1.0 } else { 1.0 };
        ((9.6 + 2.6 * dice(k, 521)) * side, (dice(k, 522) - 0.5) * 7.0)
    };
    let (a, b) = (spot(n), spot(n + 1));
    let ball = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
    let shirts = [l.accent, 0xf4f4f0];
    let mut top = Top::new(s, "tennis");
    for side in 0..2 {
        // each runs to where the ball will be
        let mine = |k: i32| k & 1 == side;
        let (from, to) = if mine(n) { (spot(n), spot(n + 2)) } else { (spot(n - 1), spot(n + 1)) };
        let k = if mine(n) { f * 0.5 } else { 0.5 + f * 0.5 };
        let k = soft((k * 1.25 - 0.1).clamp(0.0, 1.0));
        let out = if side == 0 { -0.8 } else { 0.8 };
        let p = (from.0 + (to.0 - from.0) * k + out, from.1 + (to.1 - from.1) * k);
        let swing = if mine(n) { 1.0 - f * 3.0 } else { f * 3.0 - 2.0 }.clamp(0.0, 1.0);
        let reach = 0.62 + 0.25 * swing;
        let turn = (if side == 0 { 0.0 } else { std::f32::consts::PI }) + 1.1 - 1.9 * swing;
        let r = (p.0 + reach * turn.cos(), p.1 + reach * turn.sin());
        top.player(p, 0.42, shirts[side as usize], [0x4a3020, 0xc09040][side as usize]);
        for i in 1..5 {
            top.disc((p.0 + (r.0 - p.0) * i as f32 / 5.0, p.1 + (r.1 - p.1) * i as f32 / 5.0), 0.05, 0.9, 0x2c2c34, 1.0);
        }
        top.disc(r, 0.23, 2.6, 0x2c2c34, 1.0);
        top.disc(r, 0.17, 1.6, 0xe8ecd8, 0.8);
    }
    // it bounces once on its way
    let high = if f < 0.72 { (f / 0.72 * std::f32::consts::PI).sin() } else { ((f - 0.72) / 0.28 * std::f32::consts::PI).sin() * 0.35 };
    top.disc((ball.0 + 0.1 + high * 0.6, ball.1 + 0.12 + high * 0.8), 0.09, 1.7, 0, 0.35);
    top.disc((ball.0, ball.1 - high * 0.5), 0.10 + 0.05 * high, 2.1, 0xdcf03c, 1.0);
    let points = n / 9;
    let won = (0..points % 24).filter(|k| hash(*k, 531 + points / 24) & 1 == 0).count() as i32;
    let say = |p: i32| ["0", "15", "30", "40"][(p % 4) as usize];
    let lost = points % 24 - won;
    top.board(&format!("{} : {}    {} : {}", won / 4, lost / 4, say(won), say(lost)), shirts, l);
}

fn swimming(s: &mut Scene, t: f32, l: &Look) {
    ground(s, "swimming", l);
    const RACE: f32 = 46.0;
    let race = (t / RACE) as i32;
    let t = t % RACE;
    let mut top = Top::new(s, "swimming");
    let mut order: Vec<(f32, i32)> = vec![];
    for lane in 0..8 {
        let y = (lane as f32 - 3.5) * 2.5;
        let fast = 2.55 + 0.42 * dice(lane + race * 9, 541);
        let go = (t - 3.0).max(0.0);
        let way = (go * fast + 0.6 * (go * 0.3 + lane as f32).sin() * (go / 6.0).min(1.0)).min(100.0);
        order.push((-way, lane));
        let back = way > 50.0;
        let x = if back { 75.0 - way } else { way - 25.0 } + if go <= 0.0 { -0.5 } else { 0.0 };
        let dir = if back { -1.0 } else { 1.0 };
        let cap = [0xe8483c, 0xf0b429, 0x4fc06a, l.accent, 0xf4f4f8, 0x3f7fe0, 0xb060d8, 0x30323c][lane as usize];
        if go > 0.0 && way < 100.0 {
            // the wake
            for i in 0..26 {
                let d = i as f32 * 0.22;
                let w = 0.12 + d * 0.13;
                let k = (dice(i + (t * 14.0) as i32 * 7, 542 + lane) - 0.5) * 2.0;
                top.disc((x - dir * (0.9 + d), y + k * w), 0.13, 1.0, 0xffffff, 0.75 * (1.0 - i as f32 / 26.0));
            }
        }
        // arms in turn, body, cap
        let a = t * 5.2 + lane as f32;
        if go > 0.0 {
            for k in 0..2 {
                let b = a + k as f32 * std::f32::consts::PI;
                let side = if k == 0 { 0.34 } else { -0.34 };
                for i in 1..5 {
                    let r = i as f32 / 4.0 * 0.75;
                    top.disc((x + dir * (0.05 + r * b.cos()), y + side * (0.6 + 0.4 * r)), 0.075, 1.0, 0xe0a880, if b.sin() > 0.0 { 1.0 } else { 0.4 });
                }
            }
        }
        for i in 0..7 {
            top.disc((x - dir * (0.1 + i as f32 * 0.17), y), 0.24 - 0.018 * i as f32, 1.6, if i > 3 { 0x26324c } else { 0xe0a880 }, 0.92);
        }
        top.disc((x + dir * 0.2, y), 0.17, 1.8, cap, 1.0);
    }
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let go = (t - 3.0).max(0.0);
    let text = if t < 3.0 { ["On your marks", "Set…", "Go!"][(t as usize).min(2)].to_string() } else { format!("{:.1} s    1st: lane {}    2nd: lane {}", go * 1.25, order[0].1 + 1, order[1].1 + 1) };
    top.board(&text, [0x3f7fe0, l.accent], l);
}

/// One moment of a game.
pub fn play(s: &mut Scene, name: &str, t: f32, l: &Look) -> bool {
    match name {
        "soccer" => soccer(s, t, l),
        "tennis" => tennis(s, t, l),
        "swimming" => swimming(s, t, l),
        _ => return false,
    }
    true
}

// --- the balls ---------------------------------------------------------------------------------
/// The colour of a ball where it looks to (x, y, z).
pub fn ball_colour(kind: usize, (x, y, z): (f32, f32, f32)) -> Color {
    let turn = z.atan2(x);
    match kind {
        // black patches at the corners of a body with twenty faces
        0 => {
            let g = 0.525_731_1f32;
            let k = 0.850_650_8f32;
            let near = [(0.0, g, k), (0.0, g, -k), (g, k, 0.0), (-g, k, 0.0), (k, 0.0, g), (-k, 0.0, g)].iter().map(|v| (v.0 * x + v.1 * y + v.2 * z).abs()).fold(0.0, f32::max);
            if near > 0.935 { 0x20222a } else if near > 0.915 { 0x9aa0aa } else { 0xf4f5f7 }
        }
        1 => {
            // two circles around it, and two bows at the sides
            let bow = ((z.abs() - 0.86).powi(2) + (y * 0.9).powi(2)).sqrt() - 0.62;
            let seam = x.abs().min(y.abs()).min(bow.abs());
            if seam < 0.035 { 0x2a1a14 } else { blend(0xe0762c, 0xb85418, 0.25 + 0.2 * (turn * 40.0).sin() * (y * 60.0).sin()) }
        }
        2 => {
            let v = (0.44 * (2.0 * turn).cos() - y).abs();
            if v < 0.05 { 0xf6f8e8 } else { blend(0xd4ea3a, 0xb4cc28, 0.5 + 0.5 * (turn * 60.0).sin() * (y * 70.0).cos()) }
        }
        3 => {
            let v = (0.52 * (2.0 * turn).cos() - y).abs();
            if v < 0.03 || (v < 0.09 && (turn * 26.0).sin() > 0.55) { 0xc82c38 } else { 0xf6f2ea }
        }
        4 => {
            let k = ((turn + TAU / 2.0) / TAU * 6.0 + y * 0.9) as i32;
            let seam = (((turn + TAU / 2.0) / TAU * 18.0 + y * 2.7).fract() - 0.5).abs();
            if seam > 0.47 { 0x6a7a94 } else { [0x2f62c8, 0xf6f4ee, 0xf2c230][k.rem_euclid(3) as usize] }
        }
        5 => if y.abs() > 0.95 { 0xffffff } else { [0xe8483c, 0xffffff, 0x3f8fe0, 0xffffff, 0xf2c230, 0xffffff][((turn + TAU / 2.0) / TAU * 5.999) as usize] },
        6 => {
            // for bowling: three holes
            let hole = [(0.12f32, 0.94f32), (-0.12, 0.94), (0.0, 0.80)].iter().any(|(a, b)| (x - a).powi(2) + (y - b).powi(2) * 1.6 < 0.006 && z < 0.35);
            if hole { 0x08080c } else { blend(0x40246a, 0x9a58c8, cloud(turn * 1.4, y * 3.0, 551, 4) * 1.2 - 0.25) }
        }
        _ => {
            let (a, b) = (turn * 9.0 * (1.0 - y * y).sqrt().max(0.2), y * 11.0);
            if (a.sin() * b.sin()) > 0.55 { 0xc9ccd2 } else { 0xf8f8f8 }
        }
    }
}
pub const BALLS: usize = 8;
