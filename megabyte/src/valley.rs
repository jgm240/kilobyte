//! The living valley in full resolution: the place, the weather and the season
//! of living.rs, painted smoothly for a picture of any size.
use crate::fine::{blend, cloud, each, noise, rise, soft, star, unit};
use crate::gfx::{Canvas, Color, Rect};
use crate::living::{Air, Moment};
use crate::look::hash;
use crate::more::Sky;
use std::f32::consts::{PI, TAU};

/// The line of a hill at `x` (as wide as the picture is high: 1), 0 to 1.
fn line(x: f32, step: f32, seed: i32) -> f32 {
    let at = |v: f32, seed: i32| {
        let i = v.floor();
        let (a, b) = (unit(i as i32, seed), unit(i as i32 + 1, seed));
        a + (b - a) * soft(v - i)
    };
    at(x / step, seed) * 0.72 + at(x / step * 3.0, seed + 9) * 0.21 + at(x / step * 11.0, seed + 5) * 0.04 + at(x / step * 37.0, seed + 7) * 0.012
}

/// Draw over a part of the picture: `f` gives a colour and how much of it.
fn over(c: &mut Canvas, r: Rect, f: impl Fn(f32, f32) -> (Color, f32)) {
    let r = r.and(Rect::new(0, 0, c.w, c.h));
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            let (p, a) = f(x as f32 + 0.5, y as f32 + 0.5);
            if a > 0.002 {
                let i = (y * c.w + x) as usize;
                c.px[i] = blend(c.px[i], p, a);
            }
        }
    }
}
fn around(x: f32, y: f32, rx: f32, up: f32, down: f32) -> Rect {
    Rect::new((x - rx) as i32 - 2, (y - up) as i32 - 2, (2.0 * rx) as i32 + 5, (up + down) as i32 + 5)
}
/// How much of a point lies in a box with smooth edges.
fn boxed(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    ((x - x0).min(x1 - x) + 0.5).clamp(0.0, 1.0) * ((y - y0).min(y1 - y) + 0.5).clamp(0.0, 1.0)
}

/// The light at that moment: what it does to a colour.
struct Light {
    day: f32,
    red: f32,
    grey: f32,
    dull: Color,
    /// Where the light comes from, -1 left to 1 right.
    side: f32,
}
impl Light {
    fn on(&self, p: Color) -> Color {
        blend(blend(blend(p, 0x080c22, (1.0 - self.day) * 0.74), 0xff8a50, self.red * 0.22), self.dull, self.grey * 0.22)
    }
}

pub fn paint(w: i32, h: i32, m: &Moment, a: &Air) -> Canvas {
    let mut c = Canvas::new(w, h);
    let wide = w as f32 / h as f32;
    let hh = h as f32;
    let (day, red) = m.light();
    let grey = a.clouds() * if matches!(a.sky, Sky::Rain | Sky::Storm) { 0.85 } else { 0.6 };
    let red = red * (1.0 - grey * 0.8);
    let top = blend(blend(0x070b20, 0x3f86d8, day), 0x4a3272, red * 0.75);
    let low = blend(blend(0x1f2a58, 0xbfe3f5, day), 0xff9c5c, red * 0.95);
    let dull = blend(0x12162a, 0x93a2b4, day);
    let (top, low) = (blend(top, blend(dull, 0, 0.12), grey), blend(low, dull, grey * 0.9));
    const GROUND: f32 = 0.62;
    let t = m.minute as f32 / 60.0;
    let (up, down) = m.sun();
    let is_day = t > up - 0.7 && t < down + 0.7;
    // --- where the sun or the moon is
    let along = if is_day { (t - up) / (down - up) } else { (if t > down { t - down } else { t + 24.0 - down }) / (24.0 - (down - up)) };
    let (sx, sy) = (wide * (0.12 + 0.76 * along), if is_day { GROUND * (0.98 - 0.80 * (along * PI).sin().max(-0.2)) } else { GROUND * (0.95 - 0.72 * (along * PI).sin()) });
    let shine = (1.0 - (a.clouds() - 0.3).max(0.0) * 1.35).clamp(0.0, 1.0);
    let light = Light { day, red, grey, dull, side: ((sx / wide) * 2.0 - 1.0).clamp(-1.0, 1.0) };
    let sun = blend(0xfff3c4, 0xffb060, red);
    let dark = ((0.45 - day) / 0.45).clamp(0.0, 1.0) * (1.0 - a.clouds() * 0.9);
    let edge = (m.moon() * TAU).cos();
    let drift = m.minute as f32 * 0.0022;
    let cover = 0.70 - 0.42 * a.clouds();
    let (body, shade) = {
        let b = blend(blend(0x2a3150, 0xffffff, day), 0xffb08a, red * 0.6);
        let b = blend(b, blend(0x1a1e30, 0x8d98a8, day), if a.clouds() > 0.7 { 0.65 } else { 0.0 });
        (b, blend(b, blend(0x10142a, 0x6f82a2, day), 0.62))
    };
    let snow_far = blend(light.on(0xe6effa), low, 0.12);
    each(&mut c, |x, y, i, j| {
        let grain = (unit(i, j) - 0.5) * 0.008;
        let mut p = blend(top, low, (y / GROUND).min(1.0).powf(0.9) + grain);
        if dark > 0.03 && y < GROUND {
            p = blend(p, 0xfff6e0, (star(x, y, 0.021, 31) + 0.55 * star(x + 7.0, y, 0.012, 35)) * dark * (1.0 - rise(0.3, GROUND, y)));
        }
        let d = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt();
        if is_day {
            // the sun and the air around it
            p = blend(p, sun, shine * (0.50 * (-d * 7.0).exp() + 0.35 * (-d * 26.0).exp()));
            p = blend(p, blend(sun, 0xffffff, 0.55), shine * rise(0.0545, 0.0525, d));
        } else {
            let r = 0.041;
            p = blend(p, 0xcfd8ff, 0.22 * shine * (-d * 11.0).exp());
            if d < r * 1.05 {
                let (u, v) = ((x - sx) / r, (y - sy) / r);
                let half = (1.0 - v * v).max(0.0).sqrt();
                // the lit side: right while it grows, left while it shrinks
                let lit = if m.moon() < 0.5 { rise(-0.06, 0.06, u - edge * half) } else { rise(-0.06, 0.06, -edge * half - u) };
                let seas = 0.74 + 0.36 * cloud(u * 1.7 + 4.0, v * 1.7, 91, 4);
                let face = blend(0x1c2340, blend(0x9d9c98, 0xfdf9e4, seas), 0.10 + 0.90 * lit);
                p = blend(p, face, shine * rise(r * 1.02, r * 0.98, d));
            }
        }
        // clouds: flatter towards the horizon, lit from where the sun is
        if y < GROUND && a.clouds() > 0.02 {
            let far = 1.0 / (0.22 + (GROUND - y) * 1.5);
            let at = |dx: f32, dy: f32| cloud((x + dx) * 1.15 * far.powf(0.55) + drift, (y + dy) * 3.1 * far.powf(0.55), 61, 6);
            let v = at(0.0, 0.0);
            let thick = rise(cover, cover + 0.17, v);
            if thick > 0.0 {
                let to = at((sx - x).clamp(-1.0, 1.0) * 0.022, (sy - y).clamp(-0.5, 0.5) * 0.022 - 0.008);
                let k = (0.55 + (v - to) * 7.5 - 0.42 * rise(cover + 0.05, cover + 0.34, v)).clamp(0.0, 1.0);
                p = blend(p, blend(shade, body, k), thick * (0.93 - 0.35 * rise(0.42, GROUND, y)));
            }
        }
        // --- far mountains, with white tops in every month
        let top_of = |x: f32| {
            // (sharp above, wide below: peaks, not hills)
            let v = 0.70 * line(x, 0.33, 41) + 0.30 * line(x, 0.12, 42);
            0.645 - 0.47 * v.powf(1.35) - 0.012 * cloud(x * 42.0, 0.5, 45, 3)
        };
        let peak = top_of(x);
        if y > peak - 0.004 {
            // (which way a slope looks: folds that run down from the ridge)
            let bend = cloud(x * 5.0, y * 5.0, 46, 3) * 0.16;
            let crest = |k: f32, seed: i32| 1.0 - (2.0 * cloud((x + bend) * k + (y - peak) * k * 0.9, (y + bend) * k * 0.7, seed, 4) - 1.0).abs();
            let fold = (0.6 * crest(8.0, 44) + 0.4 * crest(21.0, 47) - 0.5) * 1.25;
            let slope = (top_of(x + 0.006) - top_of(x - 0.006)) / 0.012;
            let sunny = (0.5 + 0.42 * slope * -light.side.signum() * light.side.abs().max(0.35) + (fold - 0.28) * 1.6).clamp(0.0, 1.0);
            let rock = blend(0x4a5478, 0x94a0be, sunny);
            let edge = 0.40 + if a.white > 0.0 { 0.2 } else { 0.0 } + (cloud(x * 13.0, y * 13.0, 43, 4) - 0.5) * 0.13;
            let white = rise(edge + 0.012, edge - 0.012, y);
            let q = blend(light.on(rock), blend(blend(snow_far, light.on(0x8296c4), 0.62), snow_far, sunny), white);
            // the air before it
            let q = blend(q, low, 0.30 + 0.34 * rise(0.40, 0.66, y));
            p = blend(p, q, ((y - peak) * hh + 0.5).clamp(0.0, 1.0));
        }
        p
    });
    // --- three hills, each with its trees, one before the other
    let grass = match m.month { 2..=4 => 0x74c05c, 5..=7 => 0x58a84c, 8 => 0x86a04a, 9 | 10 => 0xa8903e, _ => 0x7c9468 };
    let snow = light.on(blend(0xd6e4ff, 0xf0f5fc, day));
    let hills = [(0.76, 0.20, 0.45, 51, 0.45), (0.86, 0.17, 0.38, 61, 0.2), (0.97, 0.12, 0.52, 71, 0.0f32)];
    for (k, (base, high, step, seed, far)) in hills.into_iter().enumerate() {
        let top_of = |x: f32| base - high * line(x, step, seed);
        let near = k as f32;
        let col = blend(blend(grass, 0x24543a, 0.12 * near), 0x7f98b8, far);
        land(&mut c, &top_of, |x, y, d| {
            let slope = (top_of(x + 0.01) - top_of(x - 0.01)) / 0.02;
            let sunny = 0.5 - 0.9 * slope * light.side + (cloud(x * 5.0, y * 9.0, seed, 4) - 0.5) * 0.7;
            // blades of grass, longer in front
            let fine = cloud(x * (90.0 + 60.0 * (2.0 - near)), y * (22.0 + 12.0 * (2.0 - near)), seed + 3, 3) - 0.5;
            let g = blend(blend(col, 0x173a2c, 0.30), blend(col, 0xf4f6b4, 0.24), (sunny + fine * (0.35 + 0.4 * near)).clamp(0.0, 1.0));
            let g = blend(g, 0xffffff, 0.14 * rise(0.012, 0.0, d) * day.max(0.25));
            let mut p = light.on(g);
            if a.white > 0.0 {
                let s = blend(blend(snow, light.on(0x9fb6de), 0.50 + 0.10 * far), snow, (sunny + fine * 0.10).clamp(0.0, 1.0));
                // (thin snow lets the grass through)
                let thin = rise(1.02 - a.white * 1.1, 1.14 - a.white * 1.1, 0.35 + 0.65 * cloud(x * 30.0, y * 60.0, seed + 5, 4));
                p = blend(p, s, thin.max(rise(0.02, 0.0, d)));
            } else if near > 0.5 && (3..=8).contains(&m.month) {
                // flowers in the meadow
                let f = star(x, y * 1.6, 0.011 + 0.006 * near, seed + 11);
                p = blend(p, light.on([0xfff6d8, 0xf7d24a, 0xf29ab8][(hash((x * 90.0) as i32, (y * 140.0) as i32) % 3) as usize]), (f * 2.2).min(0.9) * rise(0.01, 0.05, d));
            }
            p
        });
        let many = ([26.0, 15.0, 7.0][k] * wide / 1.6) as i32;
        let mut trees: Vec<(f32, f32, f32, u32)> = (0..many)
            .map(|i| {
                let x = unit(i, seed + 1) * wide;
                (x, top_of(x) + unit(i, seed + 2) / 26.0 + 0.005, [0.042, 0.072, 0.125][k] + unit(i, seed + 3) / 38.0, hash(i, seed + 4))
            })
            .collect();
        trees.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (x, y, s, id) in trees {
            tree(&mut c, x * hh, y * hh, s * hh, id, m, a, &light, snow);
        }
        if k == 1 {
            let x = wide * 0.73;
            house(&mut c, x * hh, (top_of(x) + 1.0 / 60.0) * hh, hh / 14.0, m, a, &light, snow);
        }
    }
    if a.sky == Sky::Fog {
        let before = c.px.clone();
        each(&mut c, |x, y, i, j| {
            let v = cloud(x * 1.4 + drift, y * 4.5, 95, 5);
            blend(before[(j * w + i) as usize], blend(dull, 0xffffff, 0.12 * day), ((0.30 + 0.80 * v) * (0.72 + 0.28 * rise(0.34, 0.58, y))).min(0.94))
        });
    }
    c
}

/// A hill: all that is below its line.
fn land(c: &mut Canvas, top: &(impl Fn(f32) -> f32 + Sync), f: impl Fn(f32, f32, f32) -> Color + Sync) {
    let (w, h) = (c.w, c.h as f32);
    let line: Vec<f32> = (0..w).map(|x| top((x as f32 + 0.5) / h)).collect();
    let first = (line.iter().fold(1.0f32, |a, b| a.min(*b)) * h) as i32 - 1;
    let first = first.clamp(0, c.h);
    // (only the part of the picture that it covers)
    let mut part = Canvas::new(w, (c.h - first).max(1));
    let old = &c.px;
    each(&mut part, |_, _, i, j| {
        let (y, at) = ((j + first) as f32 + 0.5, line[i as usize] * h);
        let cover = (y - at + 0.5).clamp(0.0, 1.0);
        let under = old.get(((j + first) * w + i) as usize).copied().unwrap_or(0);
        if cover <= 0.0 { under } else { blend(under, f((i as f32 + 0.5) / h, y / h, (y - at) / h), cover) }
    });
    let from = (first * w) as usize;
    let n = c.px.len() - from;
    c.px[from..].copy_from_slice(&part.px[..n]);
}

#[allow(clippy::too_many_arguments)]
fn tree(c: &mut Canvas, x: f32, y: f32, s: f32, id: u32, m: &Moment, a: &Air, l: &Light, snow: Color) {
    let seed = (id % 9973) as i32;
    let side = l.side;
    // its shadow on the ground
    over(c, around(x, y, s * 0.42, s * 0.07, s * 0.09), |px, py| {
        let d = (((px - x + side * s * 0.10) / (s * 0.36)).powi(2) + ((py - y) / (s * 0.06)).powi(2)).sqrt();
        (0x0a1424, 0.34 * rise(1.0, 0.2, d))
    });
    if id % 3 == 0 {
        // a fir: green all year, four storeys of branches
        over(c, around(x, y, s * 0.06, s * 0.2, 1.0), |px, py| (l.on(0x5a3c28), boxed(px, py, x - s * 0.045, y - s * 0.2, x + s * 0.045, y)));
        let (top, long) = (y - s * 1.16, s * 1.06);
        over(c, around(x, y - s * 0.1, s * 0.44, s * 1.08, 0.0), |px, py| {
            let v = (py - top) / long;
            if !(0.0..=1.0).contains(&v) {
                return (0, 0.0);
            }
            let storey = v * 4.2;
            let f = storey.fract();
            let u = px - x;
            let jag = (noise(u / s * 34.0, storey.floor() * 9.0, seed) - 0.5) * 0.09 + (noise(u / s * 90.0, py / s * 40.0, seed + 1) - 0.5) * 0.04;
            let half = (0.03 + 0.30 * v * (0.52 + 0.62 * f) + jag * v.sqrt()) * s;
            let inside = ((half - u.abs()) / (s * 0.008).max(0.7) + 0.5).clamp(0.0, 1.0);
            let needles = noise(px / s * 85.0, py / s * 60.0, seed + 2);
            let lit = 0.5 + 0.5 * (u / half.max(1.0)) * side - 0.30 * (1.0 - f) + (needles - 0.5) * 0.8;
            let mut p = l.on(blend(0x133526, 0x3f8457, lit.clamp(0.0, 1.0)));
            if a.white > 0.0 {
                p = blend(p, blend(snow, l.on(0x9fb4d8), 1.0 - lit.clamp(0.0, 1.0)), rise(0.34 * a.white + 0.16, 0.10, f + (needles - 0.5) * 0.35) * 0.95);
            }
            (p, inside)
        });
        return;
    }
    // --- a tree with leaves, or without them in winter
    let bark = |px: f32, u: f32| l.on(blend(0x4a3222, 0x8a674a, (0.5 + 0.5 * u * side + (noise(px / s * 60.0, 3.0, seed) - 0.5) * 0.5).clamp(0.0, 1.0)));
    let limb = |c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, w0: f32, w1: f32| {
        let r = Rect::new((x0.min(x1) - w0) as i32 - 1, y0.min(y1) as i32 - 1, ((x1 - x0).abs() + 2.0 * w0) as i32 + 3, (y1 - y0).abs() as i32 + 3);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let long = (dx * dx + dy * dy).max(0.01);
        over(c, r, |px, py| {
            let t = (((px - x0) * dx + (py - y0) * dy) / long).clamp(0.0, 1.0);
            let half = (w0 + (w1 - w0) * t) / 2.0;
            let d = ((px - x0 - t * dx).powi(2) + (py - y0 - t * dy).powi(2)).sqrt();
            // (thinner than a dot: paler)
            let p = if a.white > 0.3 && t > 0.05 && py < y0 + t * dy { blend(bark(px, 0.0), snow, 0.55) } else { bark(px, ((px - x0 - t * dx) / half.max(0.4)).clamp(-1.0, 1.0)) };
            (p, (half - d + 0.5).clamp(0.0, 1.0).min((2.0 * half).max(0.25)))
        });
    };
    limb(c, x, y, x + s * 0.015, y - s * 0.52, s * 0.095, s * 0.05);
    let leaf = match m.month {
        3 | 4 if id % 5 == 1 => 0xf4b4cc,
        2..=4 => 0x7cc458,
        5..=8 => 0x3f9444,
        9 => [0xd8a030, 0xc86028, 0xa8a038][id as usize % 3],
        10 if id % 2 == 0 => 0xb87030,
        _ => {
            // bare: branches that part twice
            for i in 0..5 {
                let a0 = -0.95 + 0.475 * i as f32 + (unit(i, seed) - 0.5) * 0.25;
                let (n, from) = (s * (0.30 + 0.10 * unit(i, seed + 1)), y - s * (0.40 + 0.03 * i as f32));
                let (x1, y1) = (x + n * a0.sin(), from - n * a0.cos());
                limb(c, x + s * 0.01, from, x1, y1, s * 0.035, s * 0.016);
                for k in 0..3 {
                    let b = a0 + (k as f32 - 1.0) * 0.55 + (unit(i * 7 + k, seed + 2) - 0.5) * 0.3;
                    let n2 = n * (0.45 + 0.25 * unit(i * 7 + k, seed + 3));
                    let (x2, y2) = (x1 + n2 * b.sin(), y1 - n2 * b.cos());
                    limb(c, x1, y1, x2, y2, s * 0.016, s * 0.007);
                    for q in 0..2 {
                        let d = b + (q as f32 - 0.5) * 0.9;
                        limb(c, x2, y2, x2 + n2 * 0.5 * d.sin(), y2 - n2 * 0.5 * d.cos(), s * 0.008, s * 0.004);
                    }
                }
            }
            return;
        }
    };
    // the crown: balls of leaves, the ones behind first
    let mut balls: Vec<(f32, f32, f32)> = vec![(0.0, -0.62, 0.27), (-0.20, -0.60, 0.21), (0.20, -0.59, 0.22), (-0.10, -0.80, 0.21), (0.12, -0.82, 0.20), (0.0, -0.93, 0.15), (-0.27, -0.72, 0.13), (0.28, -0.72, 0.13)];
    for (i, b) in balls.iter_mut().enumerate() {
        b.0 += (unit(i as i32, seed + 4) - 0.5) * 0.09;
        b.1 += (unit(i as i32, seed + 5) - 0.5) * 0.06;
    }
    over(c, around(x, y - s * 0.3, s * 0.52, s * 0.88, 0.0), |px, py| {
        let (u, v) = ((px - x) / s, (py - y) / s);
        let (mut inside, mut lit) = (0.0f32, 0.0f32);
        for (i, (bx, by, r)) in balls.iter().enumerate() {
            let (dx, dy) = (u - bx, v - by);
            let rough = 1.0 + (cloud(u * 15.0 + i as f32 * 3.0, v * 15.0, seed + 6, 3) - 0.5) * 0.62;
            let d = (dx * dx + dy * dy).sqrt() / (r * rough);
            let k = rise(1.0, 1.0 - (1.6 / (r * s)).clamp(0.02, 0.5), d);
            if k > 0.0 {
                // each ball has a bright and a dark side
                let z = (1.0 - d * d).max(0.0).sqrt();
                let n = (dx / r) * side * 0.65 - (dy / r) * 0.75 + z * 0.35;
                lit = lit * (1.0 - k) + (0.42 + 0.48 * n) * k;
                inside = inside.max(k);
            }
        }
        if inside <= 0.0 {
            return (0, 0.0);
        }
        let leaves = noise(px / s * 62.0, py / s * 62.0, seed + 7);
        let v2 = (lit + (leaves - 0.5) * 0.75).clamp(0.0, 1.0);
        let mut p = l.on(blend(blend(leaf, 0x0c2430, 0.62), blend(leaf, 0xfff8c8, 0.34), v2));
        if a.white > 0.0 {
            p = blend(p, snow, rise(0.62, 0.86, v2) * a.white);
        }
        (p, inside)
    });
}

#[allow(clippy::too_many_arguments)]
fn house(c: &mut Canvas, x: f32, y: f32, s: f32, m: &Moment, a: &Air, l: &Light, snow: Color) {
    let w = s * 1.5;
    let hour = m.minute / 60;
    let home = l.day < 0.55 && !(1..5).contains(&hour);
    // smoke, when it is cold or evening
    if m.winter() || !(8..18).contains(&hour) {
        let sway = m.minute as f32 * 0.07;
        let (sx, sy) = (x + w / 5.0 + s * 0.1, y - s * 1.62);
        over(c, around(sx + s * 0.4, sy, s * 1.1, s * 2.2, 0.0), |px, py| {
            let up = (sy - py) / s;
            if up < 0.0 {
                return (0, 0.0);
            }
            let mid = sx + s * (0.10 * up * up + 0.10 * (up * 2.1 + sway).sin() * up.min(1.0));
            let half = s * (0.05 + 0.16 * up);
            let v = cloud(px / s * 3.0, py / s * 2.4 + sway, 97, 4);
            (l.on(0xdcdce6), 0.75 * rise(half, 0.0, (px - mid).abs()) * (0.2 + 1.2 * v) * rise(2.2, 0.3, up))
        });
    }
    over(c, around(x, y, w * 0.72, s * 0.05, s * 0.12), |px, py| (0x0a1424, 0.35 * rise(1.0, 0.3, (((px - x) / (w * 0.66)).powi(2) + ((py - y) / (s * 0.10)).powi(2)).sqrt())));
    // the chimney
    let (cx, cy) = (x + w / 5.0, y - s * 1.6);
    over(c, around(cx + s * 0.1, y - s, s * 0.2, s * 0.7, 0.0), |px, py| {
        let row = ((py - cy) / (s * 0.045)).floor();
        let gap = ((py - cy) / (s * 0.045)).fract() < 0.16 || (((px - cx) / (s * 0.09)) + row * 0.5).rem_euclid(1.0) < 0.09;
        let p = if gap { 0x6c4a40 } else { blend(0x8a4a3c, 0xa9604c, unit(row as i32, ((px - cx) / (s * 0.09)) as i32)) };
        (if a.white > 0.0 && py < cy + s * 0.05 { snow } else { l.on(p) }, boxed(px, py, cx, cy, cx + s / 5.0, cy + s * 0.6))
    });
    // walls of boards on a foot of stone
    over(c, around(x, y, w * 0.5, s * 0.82, 0.0), |px, py| {
        let v = (py - (y - s * 0.8)) / s;
        let board = rise(0.12, 0.0, (v / 0.07).rem_euclid(1.0));
        let p = blend(0xf3e7cd, 0xc3b190, 0.55 * board + 0.25 * noise(px / s * 9.0, py / s * 40.0, 98));
        // (the roof throws a shadow)
        let p = blend(p, 0x6a5a58, 0.5 * rise(0.17, 0.02, v) + 0.12 * (1.0 + (px - x) / w * -2.0 * l.side).clamp(0.0, 1.0));
        let p = if v > 0.71 { blend(0x7d7468, 0xb0a698, noise(px / s * 13.0, py / s * 17.0, 99)) } else { p };
        (l.on(p), boxed(px, py, x - w / 2.0, y - s * 0.8, x + w / 2.0, y))
    });
    // windows, with somebody at home in the evening
    for dx in [-0.33, 0.12] {
        let (qx, qy, q) = (x + w * dx, y - s * 0.58, s * 0.25);
        if home {
            over(c, around(qx + q / 2.0, qy + q / 2.0, s * 0.95, s * 0.7, s * 0.95), |px, py| {
                let d = (((px - qx - q / 2.0) / (s * 0.8)).powi(2) + ((py - qy - q) / (s * 0.75)).powi(2)).sqrt();
                (0xffc860, 0.34 * rise(1.0, 0.0, d))
            });
        }
        over(c, around(qx + q / 2.0, qy + q / 2.0, q * 0.75, q * 0.75, q * 0.75), |px, py| {
            let f = s * 0.026;
            let (u, v) = ((px - qx) / q, (py - qy) / q);
            let bar = (u - 0.5).abs() * q < f * 0.45 || (v - 0.45).abs() * q < f * 0.45;
            let pane = if home { blend(0xffe9a8, 0xffbe58, v + (u - 0.5).abs()) } else { l.on(blend(0xb9dcec, 0x5f8dab, (v + u * 0.4).clamp(0.0, 1.0))) };
            let frame = boxed(px, py, qx, qy, qx + q, qy + q);
            (blend(l.on(0xf7f3ea), if bar { l.on(0xf7f3ea) } else { pane }, frame), boxed(px, py, qx - f, qy - f, qx + q + f, qy + q + f))
        });
    }
    // the door
    let (dx, dy, dw) = (x - w * 0.07, y - s * 0.5, s * 0.25);
    over(c, around(dx + dw / 2.0, y, dw * 0.7, s * 0.55, 0.0), |px, py| {
        let (u, v) = ((px - dx) / dw, (py - dy) / (s * 0.5));
        let panel = (0.16..0.84).contains(&u) && ((0.10..0.44).contains(&v) || (0.54..0.90).contains(&v));
        let knob = ((u - 0.86).powi(2) + ((v - 0.52) * 2.0).powi(2)).sqrt() < 0.07;
        (l.on(if knob { 0xf0c860 } else if panel { 0x7a4a30 } else { 0x935c3d }), boxed(px, py, dx, dy, dx + dw, y))
    });
    // the roof: rows of tiles
    let (ry, rh) = (y - s * 1.5, s * 0.7);
    over(c, around(x, y - s * 0.78, w * 0.66, s * 0.74, 0.0), |px, py| {
        let v = (py - ry) / rh;
        let half = w * (0.30 + 0.32 * v.clamp(0.0, 1.0));
        let inside = (half - (px - x).abs() + 0.5).clamp(0.0, 1.0) * ((py - ry).min(ry + rh - py) + 0.5).clamp(0.0, 1.0);
        if inside <= 0.0 {
            return (0, 0.0);
        }
        let row = (v * 11.0).floor();
        let u = (px - x) / half * 9.0 + row * 0.5;
        let tile = unit(u.floor() as i32, row as i32 + 700);
        let deep = rise(0.25, 0.0, (v * 11.0).fract()) + 0.7 * rise(0.10, 0.0, (u.fract() - 0.5).abs() - 0.42);
        let p = blend(blend(0xa8443a, 0xd06a52, tile), 0x5c2422, (0.55 * deep).clamp(0.0, 0.8));
        let mut p = l.on(blend(p, 0xffd0a0, 0.16 * (-(px - x) / half * -l.side).clamp(0.0, 1.0)));
        if a.white > 0.0 {
            let end = 0.84 + 0.10 * noise(px / s * 12.0, 1.0, 96);
            p = blend(p, blend(snow, l.on(0xaec0e0), 0.35 * v), rise(end + 0.02, end - 0.02, v) * a.white.max(0.8));
        }
        (p, inside)
    });
    if m.month == 11 {
        // lights along the roof, and a tree with a star
        const LIGHTS: [Color; 4] = [0xff5a5a, 0xffd35c, 0x6ae07a, 0x6ac0ff];
        let glow = |c: &mut Canvas, px: f32, py: f32, r: f32, col: Color| {
            let far = r * (2.0 + 4.0 * (1.0 - l.day));
            over(c, around(px, py, far, far, far), |u, v| {
                let d = ((u - px).powi(2) + (v - py).powi(2)).sqrt();
                (blend(col, 0xffffff, 0.7 * rise(r, 0.0, d)), rise(r + 0.7, r - 0.7, d).max(0.55 * (1.0 - l.day * 0.7) * rise(far, 0.0, d).powi(2)))
            });
        };
        let r = (s * 0.022).max(0.8);
        for i in 0..=14 {
            let f = i as f32 / 14.0;
            glow(c, x - w * 0.61 + w * 1.22 * f, y - s * 0.79 + s * 0.035 * (f * 7.0 * PI).sin().abs(), r, LIGHTS[i % 4]);
        }
        let (tx, ty, th) = (x + w, y + s * 0.1, s * 1.3);
        tree(c, tx, ty, th, 0, m, a, l, snow);
        for i in 0..22 {
            let f = 0.16 + 0.78 * (i as f32 / 22.0);
            let u = (unit(i, 8) - 0.5) * 2.0 * f * th * 0.24;
            glow(c, tx + u, ty - th * 1.16 + f * th * 1.04, r, LIGHTS[i as usize % 4]);
        }
        let top = ty - th * 1.17;
        over(c, around(tx, top, s * 0.3, s * 0.3, s * 0.3), |u, v| {
            let (dx, dy) = (u - tx, v - top);
            let (d, t) = ((dx * dx + dy * dy).sqrt(), dy.atan2(dx) + PI / 2.0);
            let point = s * 0.085 * (0.45 + 0.55 * ((t * 5.0 / TAU).rem_euclid(1.0) * 2.0 - 1.0).abs().powf(1.4));
            (0xffe070, ((point - d) + 0.5).clamp(0.0, 1.0).max(0.5 * rise(s * 0.28, 0.0, d).powi(2)))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_painted_in_every_weather_and_month() {
        for month in 0..12 {
            let m = Moment::at((month as i32 * 137) % 1440, month, 14);
            for sky in [Sky::Sun, Sky::Rain, Sky::Snow, Sky::Fog] {
                let a = Air::of(sky, if sky == Sky::Snow { -3.0 } else { 8.0 }, &m);
                for (w, h) in [(320, 200), (90, 160), (1, 1)] {
                    assert_eq!(paint(w, h, &m, &a).px.len(), (w * h) as usize);
                }
            }
        }
        // noon is brighter than midnight, and the same moment gives the same picture
        let bright = |minute: i32| {
            let m = Moment::at(minute, 6, 1);
            paint(160, 100, &m, &Air::of(Sky::Sun, 20.0, &m)).px.iter().map(|p| crate::gfx::luma(*p) as u64).sum::<u64>()
        };
        assert!(bright(720) > 2 * bright(10));
        assert_eq!(bright(720), bright(720));
    }
}
