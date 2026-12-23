//! Wallpapers in full resolution: the same scenes as the pixel ones (look.rs)
//! and some more, painted point by point for a picture of any size. Drawn
//! small and with few colours they are pixel pictures again.
use crate::gfx::{mix, Canvas, Color, BAYER};
use crate::look::{hash, Look};
use crate::three;

/// Every pixel from its place (0 to 1 down, and as far across as it is wide),
/// on as many processors as there are.
fn each(c: &mut Canvas, f: impl Fn(f32, f32, i32, i32) -> Color + Sync) {
    let (w, h) = (c.w as usize, c.h);
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let rows = (h as usize).div_ceil(n).max(1);
    std::thread::scope(|s| {
        for (k, part) in c.px.chunks_mut((rows * w).max(1)).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, p) in part.iter_mut().enumerate() {
                    let (x, y) = ((i % w) as i32, (k * rows + i / w) as i32);
                    *p = f(x as f32 / h as f32, y as f32 / h as f32, x, y);
                }
            });
        }
    });
}

fn unit(x: i32, y: i32) -> f32 {
    (hash(x, y) & 0xffff) as f32 / 65535.0
}
fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// 0 below `a`, 1 above `b`.
fn rise(a: f32, b: f32, v: f32) -> f32 {
    soft((v - a) / (b - a))
}
fn blend(a: Color, b: Color, t: f32) -> Color {
    mix(a, b, (t.clamp(0.0, 1.0) * 256.0) as u32)
}
fn noise(x: f32, y: f32, seed: i32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (soft(x - i), soft(y - j));
    let (i, j) = (i as i32, j as i32);
    let at = |a: i32, b: i32| unit(a.wrapping_add(seed.wrapping_mul(7919)), b.wrapping_sub(seed.wrapping_mul(104729)));
    let (p, q) = (at(i, j) + (at(i + 1, j) - at(i, j)) * u, at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * u);
    p + (q - p) * v
}
/// Noise of several sizes, 0 to 1.
fn cloud(x: f32, y: f32, seed: i32, deep: i32) -> f32 {
    let (mut sum, mut part, mut all, mut k) = (0.0, 0.5, 0.0, 1.0);
    for o in 0..deep {
        sum += part * noise(x * k, y * k, seed + o);
        all += part;
        part *= 0.5;
        k *= 2.03;
    }
    sum / all
}

/// The sky from the top (0) down to the horizon (1); a grain keeps it smooth.
fn sky(l: &Look, t: f32, x: i32, y: i32) -> Color {
    let n = l.sky.len() as f32 - 1.0;
    let t = (t.clamp(0.0, 0.9999) + (unit(x, y) - 0.5) * 0.006).clamp(0.0, 0.9999) * n;
    blend(l.sky[t as usize], l.sky[t as usize + 1], t.fract())
}
fn star(x: f32, y: f32, size: f32, seed: i32) -> f32 {
    let (i, j) = ((x / size).floor(), (y / size).floor());
    let (a, b) = (i as i32, j as i32);
    let r = unit(a + seed, b);
    if r < 0.86 {
        return 0.0;
    }
    let (cx, cy) = (0.2 + 0.6 * unit(a, b + seed), 0.2 + 0.6 * unit(a - seed, b));
    let d = ((x / size - i - cx).powi(2) + (y / size - j - cy).powi(2)).sqrt();
    let k = 0.05 + 0.07 * unit(b, a);
    (1.0 - d / k).clamp(0.0, 1.0) * (0.35 + 4.6 * (r - 0.86))
}
fn ridge(x: f32, seed: i32) -> f32 {
    cloud(x, 0.5, seed, 7)
}

/// What a wallpaper of this name looks like at `w` x `h`, or None: there is none.
pub fn paint(name: &str, l: &Look, w: i32, h: i32) -> Option<Canvas> {
    let mut c = Canvas::new(w, h);
    let wide = w as f32 / h.max(1) as f32;
    let one = 1.0 / h.max(1) as f32;
    // a circle's edge, a pixel wide
    let inside = |d: f32, r: f32| ((r - d) / one + 0.5).clamp(0.0, 1.0);
    let far = |x: f32, y: f32, a: f32, b: f32| ((x - a).powi(2) + (y - b).powi(2)).sqrt();
    match name {
        "hills" => {
            let (sx, sy, r) = (wide * 0.6875, 0.45, 0.14);
            each(&mut c, |x, y, i, j| {
                let mut p = sky(l, y / 0.78, i, j);
                p = blend(p, l.glow, star(x, y, 0.03, 3) * (1.0 - rise(0.1, 0.5, y)));
                let d = far(x, y, sx, sy);
                p = blend(p, l.glow, 0.42 * (-d * 4.2).exp());
                let streak = cloud(x * 2.0, y * 15.0, 5, 5);
                p = blend(p, l.sky[4], rise(0.56, 0.8, streak) * 0.55 * rise(0.02, 0.2, y));
                p = blend(p, blend(l.glow, l.sky[4], ((y - sy + r) / (2.6 * r)).max(0.0)), inside(d, r) * (1.0 - 0.5 * rise(0.6, 0.85, streak)));
                for k in 0..6 {
                    let f = k as f32 / 5.0;
                    let top = 0.62 + 0.30 * f - (ridge(x * (1.3 + 0.7 * f) + 9.0 * k as f32, 30 + k) - 0.35) * (0.42 - 0.2 * f);
                    if y <= top {
                        continue;
                    }
                    let body = if f < 0.5 { blend(l.hills[0], l.hills[1], f * 2.0) } else { blend(l.hills[1], l.hills[2], f * 2.0 - 1.0) };
                    // far ones lie in the haze; light catches the edge under the sun
                    let haze = blend(body, l.sky[3], 0.42 * (1.0 - f));
                    let deep = y - top;
                    let lit = 0.45 * (1.0 - (x - sx).abs() / wide) * (1.0 - rise(0.0, 0.035, deep));
                    let grain = (cloud(x * 26.0, y * 60.0, 70 + k, 4) - 0.5) * 0.28;
                    let body = blend(haze, body, rise(0.0, 0.25, deep));
                    let body = if grain > 0.0 { blend(body, l.sky[2], grain) } else { blend(body, l.line, -grain) };
                    p = blend(p, blend(body, l.sky[4], lit), ((y - top) / one).min(1.0));
                }
                p
            });
        }
        "sky" => {
            let (sx, sy, r) = (wide * 0.6875, 0.4, 0.14);
            each(&mut c, |x, y, i, j| {
                let mut p = sky(l, y, i, j);
                p = blend(p, l.glow, star(x, y, 0.028, 9) * (1.0 - rise(0.2, 0.65, y)));
                let d = far(x, y, sx, sy);
                p = blend(p, l.glow, 0.5 * (-d * 3.6).exp());
                p = blend(p, l.glow, inside(d, r));
                // clouds with a light and a dark side
                let at = |x: f32, y: f32| cloud(x * 2.6 + 0.5 * cloud(x * 5.0, y * 7.0, 11, 3), y * 5.6, 21, 6);
                let v = at(x, y);
                let thick = rise(0.5 - 0.08 * y, 0.72, v) * rise(0.12, 0.5, y);
                let light = (at(x - 0.012, y + 0.012) - v) * -6.0 + 0.55;
                p = blend(p, blend(blend(l.sky[1], l.sky[2], 0.6), blend(l.sky[4], 0xffffff, 0.35), light), thick * 0.9);
                p
            });
        }
        "city" => {
            each(&mut c, |x, y, i, j| {
                let mut p = sky(l, y * 1.05, i, j);
                p = blend(p, l.glow, star(x, y, 0.024, 4) * (1.0 - rise(0.2, 0.7, y)));
                let d = far(x, y, wide * 0.24, 0.2);
                p = blend(blend(p, l.glow, 0.25 * (-d * 6.0).exp()), l.glow, inside(d, 0.055) * (1.0 - inside(far(x, y, wide * 0.24 + 0.028, 0.186), 0.05)));
                for k in 0..5i32 {
                    let f = k as f32 / 4.0;
                    let unit_w = 0.05 + 0.055 * f;
                    let n = ((x + 0.031 * k as f32) / unit_w).floor();
                    let (id, u) = (n as i32, (x + 0.031 * k as f32) / unit_w - n);
                    let r = unit(id, 400 + k);
                    let tall = (0.62 - 0.4 * f) * (0.55 + 0.75 * r) + if r > 0.88 { 0.09 } else { 0.0 };
                    let top = 1.0 - tall;
                    let gap = 0.05 + 0.1 * unit(id, 420 + k);
                    // some step in at the top, some have a mast
                    let step = if unit(id, 440 + k) > 0.5 { 0.03 } else { 0.0 };
                    let on = u > gap && u < 1.0 - gap && (y > top + step || (y > top && (0.28..0.72).contains(&u)));
                    let mast = unit(id, 460 + k) > 0.72 && (u - 0.5).abs() * unit_w < one.max(0.0012) && y > top - 0.05 && y <= top;
                    let body = if f < 0.5 { blend(l.hills[0], l.hills[1], f * 2.0) } else { blend(l.hills[1], l.hills[2], f * 2.0 - 1.0) };
                    let body = blend(body, l.sky[3], 0.3 * (1.0 - f));
                    if mast {
                        p = body;
                    }
                    if !on {
                        continue;
                    }
                    let cell = 0.0085 + 0.0035 * f;
                    let (cx, cy) = ((u - gap) * unit_w / cell, (y - top) / (cell * 1.45));
                    let (wx, wy) = (cx.floor(), cy.floor());
                    let lamp = unit(id * 97 + wx as i32, wy as i32 * 13 + k * 1000);
                    let pane = (0.22..0.8).contains(&cx.fract()) && (0.25..0.78).contains(&cy.fract()) && wy >= 1.0;
                    let mut q = blend(body, l.line, 0.25 * u + 0.12);
                    if pane {
                        q = if lamp > 0.66 { blend(q, blend(l.glow, l.sky[4], unit(wx as i32, id)), 0.35 + 0.6 * f * unit(id, wx as i32 + wy as i32) + 0.05) } else { blend(q, l.line, 0.3) };
                    }
                    p = blend(q, l.sky[3], 0.35 * (1.0 - f) * rise(0.6, 1.0, y));
                }
                p
            });
        }
        "blocks" => {
            // a wall of cubes seen from above, growing to the sides
            each(&mut c, |x, y, i, j| {
                let s = 0.062;
                let up = |n: i32| 0.18 + 0.55 * noise(n as f32 * 0.21, 0.3, 5) + 0.05 * unit(n, 6);
                let base = sky(l, y, i, j);
                let base = blend(base, l.glow, star(x, y, 0.03, 8) * (1.0 - rise(0.2, 0.6, y)));
                let (n, m) = ((x / s).floor() as i32, ((1.0 - y) / s).floor() as i32);
                if m as f32 * s > up(n) {
                    return base;
                }
                let (u, v) = (x / s - n as f32, 1.0 - ((1.0 - y) / s - m as f32));
                let body = [l.hills[0], l.hills[1], l.hills[2], l.sky[2], blend(l.sky[2], l.accent, 0.4)][(hash(n, m) % 5) as usize];
                let edge = u.min(v).min(1.0 - u).min(1.0 - v);
                let b = 0.11;
                let mut p = blend(body, l.line, 0.22 * (u + v) / 2.0 + 0.1 * (cloud(x * 90.0, y * 90.0, 3, 2) - 0.5));
                if edge < b {
                    p = if v == edge { blend(body, 0xffffff, 0.3) } else if u == edge { blend(body, 0xffffff, 0.17) } else if 1.0 - v == edge { blend(body, 0, 0.45) } else { blend(body, 0, 0.3) };
                }
                if edge < 0.02 { blend(p, l.line, 0.7) } else { p }
            });
        }
        "weave" => {
            each(&mut c, |x, y, _, _| {
                let s = 0.04;
                let (n, m) = ((x / s).floor() as i32, (y / s).floor() as i32);
                let (u, v) = ((x / s).fract() - 0.5, (y / s).fract() - 0.5);
                let over = (n + m) & 1 == 0;
                let (across, along) = if over { (v, u) } else { (u, v) };
                let band = if over { blend(l.hills[1], l.hills[0], 0.6) } else { l.hills[1] };
                // each band is round, dips at its ends and has threads
                let round = 1.0 - (across * 2.15).powi(2);
                let dip = 1.0 - (along * 2.0).powi(4);
                let thread = 0.5 + 0.5 * ((if over { y } else { x }) * 1500.0 * 0.6).sin();
                let light = (round * 0.65 + dip * 0.35 - 0.35 + 0.07 * thread).clamp(0.0, 1.0);
                if across.abs() > 0.465 { l.line } else { blend(blend(band, l.line, 0.65), blend(band, l.sky[2], 0.35), light) }
            });
        }
        "plain" => each(&mut c, |x, y, i, j| {
            let d = far(x / wide, y, 0.5, 0.42);
            blend(blend(l.hills[1], l.hills[0], 0.35), l.hills[2], d * 1.1 + (unit(i, j) - 0.5) * 0.012)
        }),
        "beach" => {
            let (sx, sea) = (wide * 0.62, 0.56);
            each(&mut c, |x, y, i, j| {
                let d = far(x, y, sx, sea - 0.09);
                let light = |x: f32, y: f32| {
                    let mut p = sky(l, y / sea, i, j);
                    let d = far(x, y, sx, sea - 0.09);
                    p = blend(p, l.glow, 0.55 * (-d * 4.0).exp());
                    let v = cloud(x * 1.6, y * 12.0, 31, 6);
                    blend(p, blend(l.sky[4], 0xffffff, 0.25), rise(0.52, 0.78, v) * 0.55 * rise(0.02, 0.2, y))
                };
                let mut p = if y < sea {
                    blend(light(x, y), l.glow, inside(d, 0.085))
                } else {
                    // the sea mirrors the sky, broken by waves that grow towards us
                    let near = ((y - sea) / (1.0 - sea)).clamp(0.0, 1.0);
                    let wave = noise(x * (90.0 - 60.0 * near) + 3.0 * noise(x * 8.0, y * 30.0, 4), (y - sea + 0.01).ln() * 26.0, 41);
                    let back = light(x + (wave - 0.5) * 0.05, sea - (y - sea) * 0.9);
                    let water = blend(blend(back, l.sky[1], 0.35 + 0.35 * near), l.hills[1], 0.25 * wave);
                    let path = (-((x - sx) / (0.035 + 0.25 * near)).powi(2)).exp();
                    blend(water, l.glow, path * rise(0.42, 0.72, wave) * 0.9)
                };
                // the shore, with foam along it
                let shore = 0.83 + 0.05 * (x * 2.2 + 0.7).sin() + 0.02 * noise(x * 7.0, 0.0, 51);
                if y > shore {
                    let sand = blend(blend(l.sky[4], l.hills[1], 0.34), l.hills[1], rise(0.0, 0.3, y - shore) * 0.75);
                    let wet = 1.0 - rise(0.012, 0.05, y - shore);
                    let grain = unit(i, j) * 0.09 + cloud(x * 30.0, y * 90.0, 61, 3) * 0.16;
                    p = blend(blend(sand, l.line, grain), l.sky[2], wet * 0.45);
                }
                let foam = (y - shore + 0.006 + 0.008 * noise(x * 40.0, 1.0, 53)).abs();
                p = blend(p, 0xffffff, (1.0 - foam / 0.007).clamp(0.0, 1.0) * 0.75);
                // a palm at the left, dark before the sky
                let (rx, ry) = (wide * 0.13, 0.95);
                let t = ((ry - y) / 0.62).clamp(0.0, 1.0);
                let stem = rx + 0.13 * t * t;
                let ring = 0.0016 * ((t * 60.0).fract() - 0.5);
                if y < ry && y > ry - 0.62 && (x - stem).abs() < 0.0125 - 0.006 * t + ring {
                    p = blend(l.hills[2], l.sky[3], 0.25 * rise(-0.01, 0.01, x - stem));
                }
                let (cx, cy) = (rx + 0.13, ry - 0.62);
                for k in 0..9 {
                    let a = -2.95 + k as f32 * 0.345;
                    let len = 0.2 + 0.05 * unit(k, 71);
                    // a leaf hangs down along its length
                    let (dx, dy) = (x - cx, y - cy);
                    let along = dx * a.cos() + dy * a.sin();
                    let u = along / len;
                    if !(0.0..1.0).contains(&u) {
                        continue;
                    }
                    let (mx, my) = (a.cos() * along, a.sin() * along + 0.17 * u * u);
                    let off = (dy - my) * a.cos().abs().max(0.35) + (dx - mx) * a.sin() * 0.4;
                    let teeth = 0.55 + 0.45 * ((u * 44.0).fract() - 0.5).abs() * 2.0;
                    let near = ((dx - mx).powi(2) + (dy - my).powi(2)).sqrt() < 0.05;
                    if near && off > -0.004 && off < 0.036 * (u * (1.0 - u) * 4.0).powf(0.6) * teeth {
                        p = blend(l.hills[2], l.hills[1], u * 0.5);
                    }
                }
                p
            });
        }
        "forest" => {
            each(&mut c, |x, y, i, j| {
                let mut p = sky(l, y * 1.15, i, j);
                p = blend(p, l.glow, star(x, y, 0.03, 6) * (1.0 - rise(0.1, 0.45, y)));
                let d = far(x, y, wide * 0.36, 0.3);
                p = blend(blend(p, l.glow, 0.45 * (-d * 4.5).exp()), l.glow, inside(d, 0.075));
                for k in 0..6i32 {
                    let f = k as f32 / 5.0;
                    let ground = 0.5 + 0.48 * f - 0.16 * (cloud(x * (1.0 + 0.4 * f) + 5.0 * k as f32, 0.2, 80 + k, 3) - 0.5);
                    let body = if f < 0.5 { blend(l.hills[0], l.hills[1], f * 2.0) } else { blend(l.hills[1], l.hills[2], f * 2.0 - 1.0) };
                    let body = blend(body, l.sky[3], 0.5 * (1.0 - f) * (1.0 - f));
                    let step = 0.016 + 0.04 * f;
                    let mut on = y > ground;
                    if !on {
                        // firs: branches in tiers, each tree a little different
                        for n in -1..=1 {
                            let id = (x / step).floor() as i32 + n;
                            let mid = (id as f32 + 0.25 + 0.5 * unit(id, 90 + k)) * step;
                            let foot = 0.5 + 0.48 * f - 0.16 * (cloud(mid * (1.0 + 0.4 * f) + 5.0 * k as f32, 0.2, 80 + k, 3) - 0.5) + 0.01;
                            let tall = step * (2.2 + 1.9 * unit(id, 95 + k));
                            let t = (y - foot + tall) / tall;
                            if !(0.0..1.0).contains(&t) {
                                continue;
                            }
                            let tiers = 6.0;
                            let saw = (t * tiers).fract();
                            let half = step * 0.62 * (0.1 + 0.9 * t) * (0.55 + 0.45 * saw);
                            on |= (x - mid).abs() < half || ((x - mid).abs() < step * 0.05 && t > 0.9);
                        }
                    }
                    if on {
                        p = blend(body, l.line, 0.12 * noise(x * 160.0, y * 220.0, 33));
                    }
                    // mist between the rows
                    let mist = cloud(x * 2.2 + k as f32, y * 7.0, 100 + k, 4);
                    p = blend(p, l.sky[3], (1.0 - f) * 0.5 * rise(0.35, 0.75, mist) * rise(ground - 0.07, ground + 0.05, y) * (1.0 - rise(ground + 0.05, ground + 0.16, y)));
                }
                p
            });
        }
        "space" => {
            let (px, py, r) = (wide * 0.69, 0.46, 0.22);
            each(&mut c, |x, y, i, j| {
                let base = blend(l.sky[0], 0x05040c, 0.7);
                let bend = cloud(x * 2.0, y * 2.0, 110, 4);
                let v = cloud(x * 1.8 + 1.4 * bend, y * 2.6 + bend, 120, 6);
                let u = cloud(x * 2.4 - bend, y * 2.2 + 2.0, 130, 6);
                let mut p = blend(base, l.sky[2], rise(0.42, 0.85, v) * 0.8);
                p = blend(p, l.accent, rise(0.55, 0.9, u) * 0.5);
                p = blend(p, l.sky[4], rise(0.62, 0.95, v * 0.5 + u * 0.55) * 0.55);
                p = blend(p, 0xffffff, star(x, y, 0.012, 1) * 0.6 + star(x, y, 0.035, 2) + star(x, y, 0.09, 5) * 0.9);
                p = blend(p, 0x05040c, (unit(i, j) - 0.5).abs() * 0.05);
                // the planet, lit from the left, and its ring
                let (dx, dy) = (x - px, y - py);
                let d = (dx * dx + dy * dy).sqrt();
                let (tx, ty) = (dx * 0.94 + dy * 0.34, dy * 0.94 - dx * 0.34);
                let ring = (tx * tx + (ty / 0.24).powi(2)).sqrt() / r;
                let bands = 0.45 + 0.55 * noise(ring * 34.0, 0.5, 140);
                let on_ring = rise(1.32, 1.36, ring) * (1.0 - rise(2.0, 2.06, ring)) * bands * if (1.68..1.73).contains(&ring) { 0.1 } else { 0.85 };
                if on_ring > 0.0 && ty < 0.0 {
                    p = blend(p, blend(l.glow, l.sky[3], (ring - 1.3) / 0.7), on_ring);
                }
                if d < r + one {
                    let z = (r * r - d * d).max(0.0).sqrt() / r;
                    let light = ((-dx * 0.72 - dy * 0.42) / r + z * 0.55).clamp(0.0, 1.0);
                    let lat = (ty / r).clamp(-1.0, 1.0).asin() * 5.0 + 0.8 * cloud(tx * 7.0, ty * 22.0, 150, 4);
                    let body = blend(blend(l.sky[3], l.sky[4], noise(lat * 1.6, 3.0, 151)), l.accent, 0.5 * noise(lat * 3.1, 9.0, 152));
                    let q = blend(blend(l.sky[0], 0, 0.6), body, light * 1.15 + 0.03);
                    let q = blend(q, l.glow, (1.0 - z).powi(3) * light * 0.8);
                    p = blend(p, q, inside(d, r));
                }
                if on_ring > 0.0 && ty >= 0.0 {
                    p = blend(p, blend(l.glow, l.sky[3], (ring - 1.3) / 0.7), on_ring);
                }
                p
            });
        }
        "floppies" | "sticks" | "drives" | "ssds" | "discs" | "gadgets" => {
            each(&mut c, |x, y, i, j| {
                let mut p = blend(sky(l, 0.62 * y, i, j), l.line, 0.25);
                p = blend(p, l.glow, star(x, y, 0.03, 12) * 0.7 + star(x, y, 0.011, 13) * 0.35);
                blend(p, l.sky[2], rise(0.5, 0.9, cloud(x * 1.7, y * 2.4, 160, 5)) * 0.55)
            });
            // (too large to be drawn twice as large: the edges are fine enough)
            return three::still(name, &c, l, h <= 1700 && w > 400);
        }
        _ => return None,
    }
    Some(c)
}

/// The same as a pixel picture: half as many pixels, few shades, ordered dots.
pub fn pixels(name: &str, l: &Look, w: i32, h: i32) -> Option<Canvas> {
    let mut c = paint(name, l, (w + 1) / 2, (h + 1) / 2)?;
    for y in 0..c.h {
        for x in 0..c.w {
            let p = &mut c.px[(y * c.w + x) as usize];
            let dot = BAYER[(y & 3) as usize][(x & 3) as usize] as i32 * 2 - 15;
            let ch = |s: u32| {
                let v = (*p >> s & 255) as i32 + dot * 17 / 32;
                ((v + 8).clamp(0, 255) / 17 * 17) as u32
            };
            *p = ch(16) << 16 | ch(8) << 8 | ch(0);
        }
    }
    let mut out = Canvas::new(w, h);
    out.stretch(&c.px, c.w, c.h, crate::gfx::Rect::new(0, 0, c.w * 2, c.h * 2));
    Some(out)
}
