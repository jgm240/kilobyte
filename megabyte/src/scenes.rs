//! More wallpapers, painted point by point like those of fine.rs.
use crate::fine::{blend, cloud, each, noise, ridge, rise, sky, soft, star, unit};
use crate::gfx::{Canvas, Color};
use crate::look::{is_dark, Look};
use std::f32::consts::TAU;

fn far(x: f32, y: f32, a: f32, b: f32) -> f32 {
    ((x - a).powi(2) + (y - b).powi(2)).sqrt()
}

pub fn paint(name: &str, l: &Look, w: i32, h: i32) -> Option<Canvas> {
    let mut c = Canvas::new(w, h);
    let wide = w as f32 / h.max(1) as f32;
    let one = 1.0 / h.max(1) as f32;
    // an edge as wide as a pixel: 1 inside
    let edge = |d: f32| (d / one + 0.5).clamp(0.0, 1.0);
    let night = is_dark(l);
    let land = |k: f32| if k < 0.5 { blend(l.hills[0], l.hills[1], k * 2.0) } else { blend(l.hills[1], l.hills[2], k * 2.0 - 1.0) };
    match name {
        "lake" => {
            let shore = 0.6;
            let above = |x: f32, y: f32, i: i32, j: i32| {
                let mut p = sky(l, y / shore, i, j);
                p = blend(p, l.glow, 0.5 * (-far(x, y, wide * 0.3, shore * 0.72) * 3.4).exp());
                if night {
                    p = blend(p, l.glow, star(x, y, 0.03, 5) * (1.0 - rise(0.05, 0.4, y)));
                }
                p = blend(p, l.sky[4], 0.5 * rise(0.55, 0.8, cloud(x * 1.8, y * 11.0, 61, 5)) * rise(0.03, 0.2, y));
                for k in 0..4 {
                    let f = k as f32 / 3.0;
                    let top = shore - (0.36 - 0.1 * f) * ridge(x * (1.6 + 0.9 * f) + 7.0 * k as f32, 90 + k) - 0.02 + 0.09 * f;
                    if y > top {
                        let rock = land(0.15 + 0.75 * f);
                        let v = cloud(x * 14.0 + y * 9.0, y * 30.0, 95 + k, 5);
                        let side = (ridge(x * (1.6 + 0.9 * f) + 7.0 * k as f32 + 0.004, 90 + k) - ridge(x * (1.6 + 0.9 * f) + 7.0 * k as f32, 90 + k)) * 90.0;
                        let mut q = blend(rock, l.sky[4], (0.18 + side * 0.4 + (v - 0.5) * 0.5).clamp(0.0, 0.6));
                        // snow on the highest ones
                        if k < 2 {
                            q = blend(q, 0xffffff, rise(0.16 + 0.08 * v, 0.02, y - top) * rise(0.38, 0.24, top) * 0.85);
                        }
                        p = blend(p, blend(q, l.sky[3], 0.42 * (1.0 - f)), edge(y - top));
                    }
                }
                p
            };
            each(&mut c, |x, y, i, j| {
                if y < shore {
                    return above(x, y, i, j);
                }
                // the water: all of it again, upside down and shaken
                let d = y - shore;
                let wave = (cloud(x * 5.0, y * 90.0 / (1.0 + 5.0 * d), 71, 4) - 0.5) * (0.012 + 0.12 * d);
                let p = above(x + wave, (shore - d * 0.92 - wave.abs() * 0.4).max(0.0), i, j);
                let p = blend(p, l.hills[2], 0.2 + 0.45 * d);
                blend(p, l.glow, 0.35 * rise(0.62, 0.8, cloud(x * 3.0, y * 140.0 / (1.0 + 4.0 * d), 72, 3)) * (1.0 - d * 2.0).max(0.0))
            });
        }
        "canyon" => each(&mut c, |x, y, i, j| {
            let mut p = sky(l, y / 0.62, i, j);
            p = blend(p, l.glow, 0.5 * (-far(x, y, wide * 0.72, 0.36) * 4.0).exp());
            p = blend(p, l.glow, edge(0.055 - far(x, y, wide * 0.72, 0.33)));
            for k in 0..5 {
                let f = k as f32 / 4.0;
                // table mountains: flat on top, steep at the sides
                let v = noise(x * (1.5 + f) + 3.1 * k as f32, 0.4, 130 + k);
                let step = soft((v - 0.42 + 0.02 * f) * 9.0);
                let top = 0.46 + 0.17 * f + (0.12 + 0.05 * f) * (1.0 - step) + 0.012 * (cloud(x * 20.0, 0.2, 140 + k, 3) - 0.5);
                if y > top - one {
                    let d = y - top;
                    let layer = cloud(0.6 + x * 0.15, (d + 0.03 * cloud(x * 4.0, y, 150 + k, 3)) * 46.0, 160 + k, 3);
                    let crack = cloud(x * 60.0, y * 5.0, 170 + k, 4);
                    let rock = blend(blend(l.sky[2], l.sky[3], layer), l.hills[1], 0.30 + 0.45 * f);
                    let q = blend(rock, l.hills[2], ((crack - 0.45) * 1.3 + 0.9 * d * (0.4 + f)).clamp(0.0, 0.85));
                    let q = blend(q, l.glow, 0.45 * rise(0.012, 0.0, d));
                    p = blend(p, blend(q, l.sky[3], 0.5 * (1.0 - f)), edge(d));
                }
            }
            p
        }),
        "lavender" => each(&mut c, |x, y, i, j| {
            let far_y = 0.44;
            let mut p = sky(l, y / far_y * 0.96, i, j);
            p = blend(p, l.glow, 0.6 * (-far(x, y, wide * 0.5, far_y - 0.04) * 3.6).exp());
            p = blend(p, l.sky[4], 0.45 * rise(0.5, 0.8, cloud(x * 2.2, y * 14.0, 181, 5)));
            let hill = far_y - 0.07 * ridge(x * 1.2, 182);
            p = blend(p, blend(l.hills[0], l.sky[3], 0.4), edge(y - hill));
            if y > far_y {
                // rows that meet at the horizon
                let d = (y - far_y) / (1.0 - far_y);
                let u = (x - wide * 0.5) / (d + 0.035) * 1.15;
                let row = (u * 2.4).fract().rem_euclid(1.0);
                let round = (1.0 - ((row - 0.5) * 2.0).powi(2)).max(0.0);
                let grain = cloud(u * 9.0, 14.0 / (d + 0.05), 183, 4);
                let bloom = blend(blend(l.accent, l.hills[2], 0.35), blend(l.accent, l.glow, 0.45), round * (0.35 + 0.9 * grain));
                let soil = blend(l.hills[2], l.hills[1], grain);
                let q = blend(soil, bloom, soft(round * 2.6 - 0.35));
                p = blend(blend(q, l.sky[3], 0.5 * (1.0 - d).powi(3)), l.hills[2], 0.12 * d);
            }
            // a tree alone
            let (tx, ty) = (wide * 0.7, far_y + 0.012);
            let crown = far(x * 0.9, y, tx * 0.9, ty - 0.062) + 0.012 * cloud(x * 40.0, y * 40.0, 184, 3);
            let trunk = (x - tx).abs() < 0.0035 && (ty - 0.04..ty).contains(&y);
            p = blend(p, l.hills[2], edge(0.042 - crown).max(trunk as i32 as f32));
            p
        }),
        "volcano" => each(&mut c, |x, y, i, j| {
            let mid = wide * 0.52;
            let mut p = blend(sky(l, y / 0.9, i, j), l.hills[2], 0.35);
            p = blend(p, l.glow, star(x, y, 0.03, 21) * 0.8 * (1.0 - rise(0.2, 0.6, y)) * night as i32 as f32);
            let mouth = 0.34;
            // smoke, lit from below
            if y < mouth + 0.02 {
                let up = (mouth - y).max(0.0);
                let bend = mid + 0.55 * up * up + 0.05 * (up * 9.0).sin() * up;
                let thick = 0.05 + 0.36 * up;
                let v = cloud(x * 6.0 - up * 3.0, y * 6.0 + up * 2.0, 201, 6);
                let a = (1.0 - (x - bend).abs() / thick + (v - 0.5) * 1.1).clamp(0.0, 1.0);
                let smoke = blend(blend(l.hills[1], l.sky[2], v), blend(l.accent, l.glow, 0.4), (-up * 7.0).exp());
                p = blend(p, smoke, soft(a) * 0.93);
            }
            let slope = mouth + 0.035 * ((x - mid).abs() < 0.06) as i32 as f32 * (1.0 - ((x - mid) / 0.06).powi(2)) + ((x - mid).abs() - 0.045).max(0.0).powf(0.82) * 0.78 + 0.02 * (ridge(x * 5.0, 203) - 0.5);
            if y > slope - one {
                let v = cloud(x * 18.0 + (y - mouth) * 6.0, y * 14.0, 204, 5);
                let mut q = blend(l.hills[2], l.hills[1], v * 0.9);
                // lava runs down in branches
                let run = (x - mid) / (0.05 + (y - mouth).max(0.0) * 0.9);
                let vein = (cloud(run * 3.0, y * 5.0, 205, 4) - 0.5).abs() * (1.0 + 2.6 * run.abs());
                let hot = rise(0.045, 0.0, vein) * rise(0.55, 0.05, y - mouth);
                q = blend(q, blend(l.accent, l.glow, rise(0.02, 0.0, vein)), hot);
                p = blend(p, q, edge(y - slope));
            }
            p = blend(p, l.accent, 0.42 * (-far(x, y, mid, mouth) * 7.0).exp());
            let front = 0.9 - 0.1 * ridge(x * 2.0, 206);
            blend(p, blend(l.hills[2], 0, 0.35), edge(y - front))
        }),
        "islands" => each(&mut c, |x, y, i, j| {
            // land that floats in the sky
            let mut p = sky(l, y, i, j);
            p = blend(p, l.glow, 0.5 * (-far(x, y, wide * 0.2, 0.75) * 2.4).exp());
            p = blend(p, blend(l.sky[4], 0xffffff, 0.3), 0.65 * rise(0.5, 0.78, cloud(x * 1.7, y * 5.0, 221, 6)));
            for (k, (ix, iy, r)) in [(0.22, 0.30, 0.09), (0.82, 0.24, 0.07), (0.64, 0.62, 0.13), (0.36, 0.66, 0.2)].into_iter().enumerate() {
                let (cx, haze) = (wide * ix, 0.45 - 0.13 * k as f32);
                let u = (x - cx) / r;
                if u.abs() > 1.15 {
                    continue;
                }
                let n = 230 + k as i32 * 5;
                let grassy = iy - r * 0.16 * (1.0 - u * u).max(0.0).sqrt() * (0.7 + 0.8 * noise(x * 9.0, 0.1, n));
                let under = iy + r * (1.0 - u.abs().powf(1.5)).max(0.0) * (0.55 + 1.0 * cloud(x * 16.0, 0.3, n + 1, 4));
                let on = u.abs() < 1.0 && y > grassy && y < under;
                if on {
                    let v = cloud(x * 30.0, y * 30.0, n + 2, 4);
                    let turf = blend(blend(l.accent, l.hills[1], 0.45), l.glow, 0.35 * v);
                    let rock = blend(blend(l.hills[0], l.hills[2], (y - iy).max(0.0) / r), l.sky[3], 0.35 * v);
                    let q = if y < iy + r * (0.04 + 0.07 * v) { turf } else { rock };
                    p = blend(p, blend(q, l.sky[3], haze), edge(y - grassy).min(edge(under - y)));
                }
                // trees, and water that falls from it
                for t in 0..5 {
                    let tx = cx + r * (unit(t, n) * 1.5 - 0.75);
                    let ty = iy - r * 0.15;
                    let d = far(x, y * 0.9, tx, (ty - r * 0.1) * 0.9) + r * 0.03 * cloud(x * 90.0, y * 90.0, n, 2);
                    p = blend(p, blend(blend(l.hills[2], l.accent, 0.2 + 0.1 * t as f32), l.sky[3], haze), edge(r * (0.07 + 0.05 * unit(t, n + 1)) - d));
                }
                let fall = (x - cx - r * 0.55).abs();
                if fall < r * 0.035 && y > iy - r * 0.05 && y < iy + r * 2.2 {
                    p = blend(p, 0xffffff, 0.75 * (1.0 - (y - iy) / (r * 2.2)) * (0.6 + 0.6 * cloud(x * 200.0, y * 25.0, n, 3)));
                }
            }
            p
        }),
        "lighthouse" => {
            let (lx, ly, sea) = (wide * 0.7, 0.36, 0.68);
            each(&mut c, |x, y, i, j| {
                let dusk = |p: Color| blend(p, l.hills[2], if night { 0.35 } else { 0.05 });
                let mut p = dusk(sky(l, y / sea, i, j));
                p = blend(p, l.glow, star(x, y, 0.028, 31) * (1.0 - rise(0.2, 0.6, y)));
                p = blend(p, blend(l.hills[0], l.sky[3], 0.35), 0.6 * rise(0.5, 0.75, cloud(x * 2.0, y * 8.0, 251, 6)));
                // two beams
                let (dx, dy) = (x - lx, y - ly);
                let a = dy.atan2(dx);
                for to in [0.13f32, 3.32] {
                    let off = (a - to + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
                    let r = (dx * dx + dy * dy).sqrt();
                    p = blend(p, l.glow, 0.75 * rise(0.13, 0.02, off.abs()) * (-r * 1.1).exp());
                }
                if y > sea {
                    let d = (y - sea) / (1.0 - sea);
                    let v = cloud(x * 6.0 / (0.3 + d), 26.0 / (0.16 + d), 252, 5);
                    let water = blend(l.hills[1], l.hills[2], 0.3 + 0.6 * d);
                    p = blend(water, blend(l.sky[3], l.glow, 0.4), rise(0.55, 0.85, v) * (0.75 - 0.3 * d));
                    p = blend(p, l.glow, 0.45 * rise(0.12, 0.0, (x - lx + 0.04).abs()) * rise(0.45, 0.8, v));
                }
                // the rock and the tower
                let rock = sea + 0.06 - 0.17 * (1.0 - ((x - lx - 0.03) / 0.3).powi(2)) * (0.55 + 0.6 * ridge(x * 6.0, 253));
                if y > rock - 0.01 {
                    let v = cloud(x * 30.0, y * 30.0, 254, 5);
                    p = blend(p, blend(l.hills[2], l.hills[0], v * 0.7), edge(y - rock));
                }
                let (top, foot) = (ly + 0.022, 0.6);
                if y > top && y < foot {
                    let half = 0.022 + 0.016 * (y - top) / (foot - top);
                    let u = (x - lx) / half;
                    if u.abs() < 1.05 {
                        let band = ((y - top) * 13.0) as i32 % 2 == 0;
                        let q = blend(if band { l.accent } else { 0xf4f0ea }, l.hills[2], 0.18 + 0.4 * rise(-0.6, 1.0, u));
                        p = blend(p, q, edge(half - (x - lx).abs()));
                    }
                }
                for (hx, hy, y0, col) in [(0.034, 0.005, ly + 0.022, l.hills[2]), (0.017, 0.020, ly, l.glow), (0.023, 0.006, ly - 0.022, l.hills[2]), (0.012, 0.008, ly - 0.032, l.accent)] {
                    p = blend(p, col, edge(hx - (x - lx).abs()).min(edge(hy - (y - y0).abs())));
                }
                blend(p, l.glow, 0.8 * (-far(x, y, lx, ly) * 26.0).exp())
            });
        }
        "planet" => each(&mut c, |x, y, _, _| {
            let deep = |p: Color| blend(p, 0x04040a, 0.62);
            let neb = cloud(x * 1.6, y * 1.6, 271, 7);
            let mut p = deep(blend(l.sky[0], l.sky[1], y));
            p = blend(p, blend(l.accent, l.sky[1], 0.4), 0.42 * rise(0.45, 0.85, neb));
            for (s, k) in [(0.05, 1), (0.022, 2)] {
                p = blend(p, 0xffffff, star(x, y, s, 40 + k));
            }
            let (cx, cy, r) = (wide * 0.62, 0.56, 0.27);
            // turned a little: the ring is seen from above
            let (s, co) = 0.42f32.sin_cos();
            let (dx, dy) = (x - cx, y - cy);
            let (u, v) = (dx * co + dy * s, -dx * s + dy * co);
            let ring = (u * u + (v / 0.23).powi(2)).sqrt() / r;
            let band = |ring: f32| {
                let a = rise(1.28, 1.34, ring) * rise(2.2, 2.12, ring) * (1.0 - 0.85 * rise(0.03, 0.0, (ring - 1.86).abs()));
                (blend(l.glow, l.sky[3], noise(ring * 42.0, 0.5, 272)), a * (0.35 + 0.6 * noise(ring * 70.0, 0.2, 273)))
            };
            let d = far(x, y, cx, cy);
            let (tint, a) = band(ring);
            if v < 0.0 {
                p = blend(p, tint, a);
            }
            if d < r + one {
                let (nx, ny) = (u / r, v / r);
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                let light = (-nx * 0.62 - ny * 0.42 + nz * 0.62).max(0.0);
                let swirl = cloud(nx * 1.6 + 0.3 * cloud(nx * 3.0, ny * 9.0, 274, 3), ny * 7.5, 275, 5);
                let body = blend(blend(l.sky[2], l.sky[3], swirl * 1.3), l.sky[4], rise(0.5, 0.8, swirl) * 0.7);
                let q = blend(0x050409, body, light.powf(0.8) + 0.03);
                p = blend(p, q, edge(r - d));
                p = blend(p, l.accent, 0.35 * rise(0.75, 1.0, d / r) * light * (d < r) as i32 as f32);
            }
            if v >= 0.0 {
                p = blend(p, tint, a);
            }
            // a moon
            let m = far(x, y, wide * 0.2, 0.26);
            let shade = ((x - wide * 0.2) * -0.7 + (y - 0.26) * -0.4) / 0.045;
            let q = blend(0x08070c, l.sky[4], (0.45 + 0.6 * shade).clamp(0.0, 1.0) * (0.7 + 0.5 * cloud(x * 40.0, y * 40.0, 276, 4)));
            blend(p, q, edge(0.045 - m))
        }),
        "galaxy" => each(&mut c, |x, y, _, _| {
            let (dx, dy) = ((x - wide * 0.5) * 0.92 + (y - 0.5) * 0.35, ((y - 0.5) * 0.94 - (x - wide * 0.5) * 0.35) / 0.52);
            let r = (dx * dx + dy * dy).sqrt();
            let a = dy.atan2(dx);
            let mut p = blend(0x030308, l.sky[0], 0.35 + 0.3 * cloud(x * 2.0, y * 2.0, 291, 5));
            for (s, k) in [(0.045, 1), (0.02, 2), (0.012, 3)] {
                p = blend(p, 0xffffff, star(x, y, s, 50 + k) * 0.8);
            }
            let dust = cloud(dx * 9.0, dy * 9.0, 292, 6);
            let turn = a * 2.0 + (r + 0.06).ln() * 5.4 + (dust - 0.5) * 1.5;
            let arm = (0.5 + 0.5 * turn.cos()).powf(1.6);
            let glow = (-r * 4.6).exp();
            let thick = (arm * (-r * 2.9).exp() * 1.7 * (0.35 + 1.1 * dust)).clamp(0.0, 1.0);
            p = blend(p, blend(l.sky[2], l.sky[3], dust), thick);
            p = blend(p, blend(l.accent, l.glow, 0.35), (thick * rise(0.58, 0.8, cloud(dx * 26.0, dy * 26.0, 293, 4))).clamp(0.0, 1.0) * 0.8);
            p = blend(p, 0x07050a, 0.55 * rise(0.55, 0.78, cloud(dx * 7.0 + 3.0, dy * 7.0, 294, 6)) * (-r * 2.0).exp() * rise(0.04, 0.16, r));
            p = blend(p, 0xffffff, star(x, y, 0.007, 58) * thick * 1.2);
            blend(p, blend(l.glow, 0xffffff, 0.4), (glow * glow * 1.5).min(1.0))
        }),
        "window" => {
            // the lights of a street through a wet pane
            let lamp = |x: f32, y: f32| {
                let mut p = blend(blend(l.sky[0], 0x06060c, 0.45), l.sky[1], y * 0.8);
                for k in 0..46 {
                    let (bx, by) = (unit(k, 301) * wide, 0.12 + 0.76 * unit(k, 302).powf(0.8));
                    let r = 0.03 + 0.055 * unit(k, 303);
                    let d = far(x, y, bx, by);
                    if d < r * 1.1 {
                        let col = [l.accent, l.glow, l.sky[3], blend(l.accent, 0xffffff, 0.4), l.sky[2]][k as usize % 5];
                        p = blend(p, col, (0.32 + 0.22 * rise(r * 0.7, r, d)) * rise(r * 1.05, r * 0.95, d));
                    }
                }
                p
            };
            each(&mut c, |x, y, _, _| {
                let mut p = lamp(x, y);
                for (size, many, seed) in [(0.11, 0.45, 311), (0.055, 0.5, 312), (0.024, 0.55, 313)] {
                    let (gx, gy) = ((x / size).floor(), (y / size).floor());
                    let (a, b) = (gx as i32, gy as i32);
                    if unit(a + seed, b) > many {
                        continue;
                    }
                    let r = size * (0.16 + 0.17 * unit(a, b + seed));
                    let (cx, cy) = ((gx + 0.35 + 0.3 * unit(b, a + seed)) * size, (gy + 0.35 + 0.3 * unit(a - seed, b)) * size);
                    let (dx, dy) = ((x - cx) / r, (y - cy) / r / (1.0 + 0.18 * unit(a, b)));
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < 1.05 {
                        // a drop turns the picture over
                        let bend = lamp(cx - dx * 0.16, (cy - dy * 0.16).clamp(0.0, 1.0));
                        let mut q = blend(bend, 0, 0.32 * rise(0.55, 1.0, d) * (0.4 - dy * 0.6 + 0.3).clamp(0.0, 1.0));
                        q = blend(q, 0xffffff, 0.8 * rise(0.24, 0.1, ((dx + 0.38).powi(2) + (dy + 0.45).powi(2)).sqrt()));
                        q = blend(q, l.glow, 0.32 * rise(0.6, 0.95, d) * dy.max(0.0));
                        p = blend(p, q, edge((1.0 - d) * r));
                    }
                }
                p
            });
        }
        "lights" => each(&mut c, |x, y, i, j| {
            let mut p = blend(l.sky[0], l.sky[1], (x / wide * 0.6 + y * 0.5).clamp(0.0, 1.0));
            for k in 0..70 {
                let (cx, cy) = (unit(k, 321) * wide * 1.1 - 0.05 * wide, unit(k, 322) * 1.1 - 0.05);
                let r = 0.03 + 0.15 * unit(k, 323).powi(2);
                let d = far(x, y, cx, cy);
                if d < r * 1.08 {
                    let col = [l.accent, l.sky[3], l.glow, l.sky[2]][k as usize % 4];
                    let blur = 0.02 + 0.25 * unit(k, 324);
                    let a = rise(r * 1.05, r * (1.0 - blur), d) * (0.10 + 0.13 * unit(k, 325)) * (0.75 + 0.5 * rise(r * 0.6, r * 0.97, d));
                    p = blend(p, col, a);
                }
            }
            blend(p, 0, (unit(i, j) - 0.5) * 0.016 + 0.008)
        }),
        "contours" => each(&mut c, |x, y, i, j| {
            // a map of a land nobody has seen
            let at = |x: f32, y: f32| cloud(x * 1.35 + 4.0, y * 1.35, 341, 4);
            let v = at(x, y);
            let slope = ((at(x + one, y) - v).powi(2) + (at(x, y + one) - v).powi(2)).sqrt().max(1e-6);
            let lines = 26.0;
            let g = v * lines;
            let near = (g - g.round()).abs() / (slope * lines);
            let thick = if (g.round() as i32) % 5 == 0 { 1.5 } else { 0.75 };
            let base = blend(if night { l.sky[0] } else { l.sky[4] }, l.sky[2], ((g.floor() / lines - 0.3) * 1.3).clamp(0.0, 1.0) * 0.75);
            let p = blend(base, if night { l.sky[4] } else { l.hills[2] }, (thick + 0.5 - near).clamp(0.0, 1.0) * 0.55);
            blend(p, 0, (unit(i, j) - 0.5) * 0.012 + 0.006)
        }),
        "hexagons" => each(&mut c, |x, y, _, _| {
            let s = 0.062;
            // which of the six-sided cells this is
            let (q, r) = ((x * 0.57735 - y / 3.0) / s, y * 2.0 / 3.0 / s);
            let (mut a, mut b, e) = (q.round(), r.round(), (-q - r).round());
            let (da, db, de) = ((a - q).abs(), (b - r).abs(), (e + q + r).abs());
            if da > db && da > de {
                a = -b - e;
            } else if db > de {
                b = -a - e;
            }
            let (cx, cy) = (s * 1.73205 * (a + b / 2.0), s * 1.5 * b);
            let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
            let d = s * 0.866 - (dx * 0.5 + dy * 0.866).max(dx).max(0.0);
            let v = cloud(cx * 1.3, cy * 1.3, 361, 4) * 0.75 + 0.35 * unit(a as i32, b as i32);
            let body = blend(blend(l.sky[0], l.sky[2], rise(0.25, 0.85, v)), l.sky[3], rise(0.72, 1.0, v) * 0.8);
            let lit = blend(body, 0xffffff, 0.10 * (1.0 - (y - cy) / s).clamp(0.0, 1.6));
            let p = blend(lit, 0, 0.3 * rise(0.007, 0.002, d));
            blend(blend(l.sky[0], 0, 0.45), p, edge(d - 0.0016))
        }),
        "folds" => each(&mut c, |x, y, i, j| {
            // cloth that lies in folds, lit from one side
            let warp = |x: f32, y: f32| cloud(x * 0.9 + 0.7 * cloud(x * 0.8, y * 0.8, 381, 3), y * 0.9 + 0.8 * cloud(y * 0.7, x * 0.9, 382, 3), 383, 3);
            let e = 0.004;
            let wave = |x: f32, y: f32| (warp(x, y) * 21.0).sin() * 0.5 + 0.18 * (warp(x, y) * 47.0).sin();
            let v = wave(x, y);
            let light = (0.5 + (wave(x + e, y) - v) * 3.4 + (wave(x, y + e) - v) * 2.6).clamp(0.0, 1.0);
            let p = blend(l.sky[1], l.sky[3], light);
            let p = blend(p, l.glow, 0.55 * rise(0.8, 1.0, light));
            blend(p, l.sky[0], 0.6 * rise(0.35, 0.0, light) + (unit(i, j) - 0.5) * 0.01)
        }),
        "terrazzo" => each(&mut c, |x, y, i, j| {
            let paper = if night { blend(l.sky[0], l.sky[1], 0.5) } else { blend(l.sky[4], 0xffffff, 0.55) };
            let mut p = blend(paper, l.hills[1], 0.10 * cloud(x * 60.0, y * 60.0, 401, 3));
            for (size, seed) in [(0.13, 411), (0.075, 412), (0.035, 413)] {
                let (gx, gy) = ((x / size).floor() as i32, (y / size).floor() as i32);
                for (a, b) in (-1..2).flat_map(|a| (-1..2).map(move |b| (gx + a, gy + b))) {
                    if unit(a + seed, b) > 0.5 {
                        continue;
                    }
                    let (cx, cy) = ((a as f32 + unit(a, b + seed)) * size, (b as f32 + unit(b, a - seed)) * size);
                    let r = size * (0.2 + 0.2 * unit(a - b, seed));
                    let (dx, dy) = (x - cx, y - cy);
                    if dx.abs().max(dy.abs()) > r * 1.6 {
                        continue;
                    }
                    // a splinter: what five straight cuts leave
                    let d = (0..5).map(|k| {
                        let (s, co) = (TAU * (k as f32 + 0.7 * unit(a * 7 + k, b + seed)) / 5.0).sin_cos();
                        r * (0.65 + 0.5 * unit(a + k, b * 3 + seed)) - (dx * co + dy * s)
                    }).fold(f32::MAX, f32::min);
                    let col = [l.accent, l.sky[2], l.sky[3], l.hills[1], blend(l.accent, l.glow, 0.5)][(unit(a * 3, b * 5 + seed) * 4.99) as usize];
                    p = blend(p, blend(col, 0xffffff, 0.12 * cloud(x * 80.0, y * 80.0, seed, 3)), edge(d));
                }
            }
            blend(p, 0, (unit(i, j) - 0.5) * 0.02 + 0.01)
        }),
        _ => return crate::sport::paint(name, l, w, h),
    }
    Some(c)
}
