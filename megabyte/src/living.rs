//! The living valley: a wallpaper that follows the day and the year. The sun
//! rises when it does, the moon has its phase, trees change with the seasons,
//! and it rains or snows when it does outside. Snow lies down on the windows.
use crate::gfx::{mix, Canvas, Color, Rect, BAYER};
use crate::look::{hash, ridge};
use crate::more::{self, Sky};
use crate::sys;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moment {
    /// Minutes since midnight.
    pub minute: i32,
    pub month: usize,
    /// Of the year, 0 to 365.
    day: i32,
    /// 0 new, 0.5 full, 1 new again.
    moon: f32,
}
impl Moment {
    pub fn at(minute: i32, month: usize, day_of_month: i32) -> Moment {
        const BEFORE: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let day = BEFORE[month.min(11)] + day_of_month - 1;
        Moment { minute, month: month.min(11), day, moon: (day as f32 / 29.53).fract() }
    }
    pub fn moon(&self) -> f32 {
        self.moon
    }
    pub fn now() -> Moment {
        let t = sys::now();
        let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() / 86400.0);
        // (a new moon was on 6 January 2000)
        let moon = ((days - 10962.76) / 29.530588).rem_euclid(1.0) as f32;
        Moment { moon, ..Moment::at(t.hour * 60 + t.min, t.month as usize, t.day) }
    }
    /// When the sun rises and sets, in hours, somewhere in the middle of the north.
    pub fn sun(&self) -> (f32, f32) {
        let long = 12.0 + 4.0 * (std::f32::consts::TAU * (self.day - 80) as f32 / 365.0).sin();
        (12.4 - long / 2.0, 12.4 + long / 2.0)
    }
    /// 0 deep night to 1 day, and how red the sky is.
    pub fn light(&self) -> (f32, f32) {
        let (up, down) = self.sun();
        let t = self.minute as f32 / 60.0;
        let soft = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        let l = soft((t - up + 0.8) / 1.6) * soft((down + 0.8 - t) / 1.6);
        let red = (-((t - up) / 0.75).powi(2)).exp().max((-((t - down) / 0.85).powi(2)).exp());
        (l, red)
    }
    pub fn winter(&self) -> bool {
        matches!(self.month, 11 | 0 | 1)
    }
}

/// What the air does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Air {
    pub sky: Sky,
    clouds: f32,
    /// Snow on the ground, 0 to 1.
    pub white: f32,
}
impl Air {
    pub fn clouds(&self) -> f32 {
        self.clouds
    }
    pub fn of(sky: Sky, degrees: f32, m: &Moment) -> Air {
        let clouds = match sky { Sky::Sun => 0.12, Sky::Some => 0.45, Sky::Fog => 0.6, Sky::Cloud => 0.85, _ => 0.95 };
        // (at Christmas there is snow, whatever the weather says)
        let feast = m.month == 11 && (357..=360).contains(&m.day);
        let white = if sky == Sky::Snow || feast { 1.0 } else if degrees <= 0.0 && m.winter() { 0.6 } else { 0.0 };
        Air { sky, clouds, white }
    }
    /// As it is outside; `own` is the one chosen in Settings.
    pub fn now(m: &Moment, own: &str) -> Air {
        let there = if own.is_empty() || own == "auto" { more::weather_now() } else { None };
        let (sky, degrees) = there.unwrap_or((named(own).unwrap_or(Sky::Some), if own == "snow" { -2.0 } else { 9.0 }));
        Air::of(sky, degrees, m)
    }
}
pub fn named(s: &str) -> Option<Sky> {
    Some(match s { "sun" => Sky::Sun, "some" => Sky::Some, "clouds" => Sky::Cloud, "rain" => Sky::Rain, "snow" => Sky::Snow, "storm" => Sky::Storm, "fog" => Sky::Fog, _ => return None })
}
/// As it looks at this moment. `own`: the weather chosen in Settings.
pub fn now(w: i32, h: i32, own: &str) -> Canvas {
    let m = Moment::now();
    paint(w, h, &m, &Air::now(&m, own))
}

fn part(a: Color, b: Color, f: f32) -> Color {
    mix(a, b, (f.clamp(0.0, 1.0) * 256.0) as u32)
}

pub fn paint(w: i32, h: i32, m: &Moment, a: &Air) -> Canvas {
    let n = 2;
    let mut c = Canvas::new((w + n - 1) / n, (h + n - 1) / n);
    let (cw, ch) = (c.w, c.h);
    let (light, red) = m.light();
    let grey = a.clouds * if matches!(a.sky, Sky::Rain | Sky::Storm) { 0.85 } else { 0.6 };
    let red = red * (1.0 - grey * 0.8);
    // --- the sky
    let top = part(part(0x070b20, 0x3f86d8, light), 0x4a3272, red * 0.75);
    let low = part(part(0x1f2a58, 0xbfe3f5, light), 0xff9c5c, red * 0.95);
    let dull = part(0x12162a, 0x93a2b4, light);
    let (top, low) = (part(top, part(dull, 0x000000, 0.12), grey), part(low, dull, grey * 0.9));
    let ground = ch * 62 / 100;
    for y in 0..ch {
        let t = (y as f32 / ground as f32).min(1.0) * 20.0;
        let (step, rest) = (t.floor(), t.fract());
        for x in 0..cw {
            let up = (rest * 16.0 > BAYER[(y & 3) as usize][(x & 3) as usize] as f32) as i32 as f32;
            c.px[(y * cw + x) as usize] = part(top, low, (step + up) / 20.0);
        }
    }
    let dark = ((0.45 - light) / 0.45).clamp(0.0, 1.0) * (1.0 - a.clouds * 0.9);
    if dark > 0.05 {
        for y in 0..ground {
            for x in 0..cw {
                let k = hash(x, y);
                if k % 1100 < 2 && (k >> 12) as i32 % ground.max(1) > y / 2 {
                    let i = (y * cw + x) as usize;
                    c.px[i] = part(c.px[i], 0xfff6e0, dark * if k % 1100 == 0 { 0.95 } else { 0.45 });
                }
            }
        }
    }
    let t = m.minute as f32 / 60.0;
    let (up, down) = m.sun();
    let disc = |c: &mut Canvas, x: f32, y: f32, r: i32, col: Color, f: &dyn Fn(i32, i32) -> bool, strong: f32| {
        let (cx, cy) = ((x * cw as f32) as i32, y as i32);
        for j in -r..=r {
            for i in -r..=r {
                if i * i + j * j <= r * r + r / 2 && f(i, j) && (0..cw).contains(&(cx + i)) && (0..ch).contains(&(cy + j)) {
                    let k = ((cy + j) * cw + cx + i) as usize;
                    c.px[k] = part(c.px[k], col, strong);
                }
            }
        }
    };
    let shine = 1.0 - (a.clouds - 0.3).max(0.0) * 1.35;
    if t > up - 0.7 && t < down + 0.7 {
        let f = (t - up) / (down - up);
        let y = ground as f32 * (0.98 - 0.80 * (f * std::f32::consts::PI).sin().max(-0.2));
        let col = part(0xfff3b0, 0xffb060, red);
        for (r, s) in [(ch / 9, 0.12), (ch / 13, 0.18)] {
            disc(&mut c, 0.12 + 0.76 * f, y, r, col, &|i, j| (i + j) & 1 == 0, s * shine * 2.0);
        }
        disc(&mut c, 0.12 + 0.76 * f, y, ch / 19, col, &|_, _| true, shine.max(0.0));
    } else {
        let long = 24.0 - (down - up);
        let f = (if t > down { t - down } else { t + 24.0 - down }) / long;
        let y = ground as f32 * (0.95 - 0.72 * (f * std::f32::consts::PI).sin());
        let r = ch / 24;
        // the lit side: right while it grows, left while it shrinks
        let edge = (m.moon * std::f32::consts::TAU).cos();
        let lit = move |i: i32, j: i32| {
            let half = ((r * r - j * j).max(0) as f32).sqrt();
            if m.moon < 0.5 { i as f32 >= edge * half } else { i as f32 <= -edge * half }
        };
        disc(&mut c, 0.12 + 0.76 * f, y, r, 0x2a3050, &|_, _| true, 0.35 * shine.max(0.0));
        disc(&mut c, 0.12 + 0.76 * f, y, r, 0xf4f1dc, &lit, shine.max(0.0));
    }
    // --- clouds: they drift with the day
    let body = part(part(0x2a3150, 0xffffff, light), 0xffb08a, red * 0.6);
    let body = part(body, part(0x1a1e30, 0x8d98a8, light), if a.clouds > 0.7 { 0.65 } else { 0.0 });
    let under = part(body, part(0x10142a, 0x7f92b0, light), 0.45);
    for k in 0..(a.clouds * 16.0) as i32 {
        let far = hash(k, 81) % 100;
        let wide = ch / 9 + (hash(k, 82) as i32 % (ch / 6 + 1)).abs();
        let x = (hash(k, 83) % (cw as u32 * 2).max(1)) as i32 + m.minute * (2 + far as i32 / 40) / 3;
        let x = x.rem_euclid(cw + 3 * wide) - wide * 3 / 2;
        let y = ch / 20 + (hash(k, 84) % (ground as u32 * 55 / 100).max(1)) as i32;
        for p in 0..7 {
            let r = wide * (10 + (hash(k * 9 + p, 85) % 14) as i32) / 60;
            let (px, py) = (x + (p - 3) * wide / 4, y - if (2..5).contains(&p) { r / 2 } else { 0 });
            for j in -r..=r / 3 {
                let half = ((r * r - j * j).max(0) as f32).sqrt() as i32;
                for q in (px - half).max(0)..(px + half).min(cw) {
                    if (0..ground).contains(&(py + j)) {
                        c.px[((py + j) * cw + q) as usize] = if j > -r / 5 && BAYER[(j & 3) as usize][(q & 3) as usize] < 11 { under } else { body };
                    }
                }
            }
        }
    }
    // --- the land. What light does to a colour:
    let lit = |p: Color| part(part(part(p, 0x080c22, (1.0 - light) * 0.74), 0xff8a50, red * 0.22), dull, grey * 0.22);
    let grass = match m.month { 2..=4 => 0x74c05c, 5..=7 => 0x58a84c, 8 => 0x86a04a, 9 | 10 => 0xa8903e, _ => 0x7c9468 };
    let snow = lit(part(0xffffff, 0xdce8f8, 0.35));
    let land = |c: &mut Canvas, base: i32, high: i32, step: i32, seed: i32, col: Color, far: f32| {
        // (snow far away is a little blue, so that one hill stands out from the next)
        let snow = part(snow, lit(0x9db4d8), far);
        for x in 0..cw {
            let top = base - (ridge(x, step, seed) * 3 + ridge(x, step / 3, seed + 9)) * high / 4096;
            for y in top.max(0)..ch {
                let d = y - top;
                let b = BAYER[(y & 3) as usize][(x & 3) as usize] as i32;
                let p = if a.white > 0.0 && (d as f32) < 1.0 + a.white * (3.0 + (200 - b * 9) as f32) { snow } else if d < 1 || d < 9 && b > d + 5 { part(col, 0xffffff, 0.16 * light.max(0.25)) } else if hash(x / 2, y) % 61 == 0 { part(col, 0x000000, 0.12) } else { col };
                c.px[(y * cw + x) as usize] = p;
            }
        }
    };
    let ridge_top = |x: i32, base: i32, high: i32, step: i32, seed: i32| base - (ridge(x, step, seed) * 3 + ridge(x, step / 3, seed + 9)) * high / 4096;
    // far mountains, with white tops in every month
    for x in 0..cw {
        let top = ch * 66 / 100 - (ridge(x, ch / 3, 41) * 3 + ridge(x, ch / 11, 42)) * (ch * 40 / 100) / 4096;
        let line = ch * 40 / 100 + (ridge(x, ch / 24, 43) * ch / 20) / 1024 + if a.white > 0.0 { ch / 5 } else { 0 };
        for y in top.max(0)..ch {
            let rock = lit(if ridge(x + y / 2, ch / 14, 44) > 520 { 0x7a86a8 } else { 0x67739a });
            let p = if y < line { snow } else { rock };
            c.px[(y * cw + x) as usize] = part(p, low, 0.35);
        }
    }
    let hills = [(ch * 76 / 100, ch * 20 / 100, ch * 45 / 100, 51, 0.45), (ch * 86 / 100, ch * 17 / 100, ch * 38 / 100, 61, 0.2), (ch * 97 / 100, ch * 12 / 100, ch * 52 / 100, 71, 0.0)];
    for (k, (base, high, step, seed, far)) in hills.into_iter().enumerate() {
        let col = lit(part(part(grass, 0x24543a, 0.12 * k as f32), 0x7f98b8, far));
        land(&mut c, base, high, step, seed, col, 0.28 - 0.13 * k as f32);
        // the trees on it
        let many = [26, 15, 7][k] * cw / (ch * 8 / 5).max(1);
        for i in 0..many {
            let x = (hash(i, seed + 1) % cw as u32) as i32;
            let y = ridge_top(x, base, high, step, seed) + (hash(i, seed + 2) % (ch as u32 / 26).max(1)) as i32 + 2;
            let s = ch * [4, 7, 12][k] / 100 + (hash(i, seed + 3) % (ch as u32 / 40).max(1)) as i32;
            tree(&mut c, x, y, s, hash(i, seed + 4), m, a, &lit, snow);
        }
        if k == 1 {
            let x = cw * 73 / 100;
            house(&mut c, x, ridge_top(x, base, high, step, seed) + ch / 60, ch / 14, m, a, light, &lit, snow);
        }
    }
    if a.sky == Sky::Fog {
        for y in ch * 40 / 100..ch {
            for x in 0..cw {
                let i = (y * cw + x) as usize;
                let v = ridge(x + y, ch / 3, 91) as f32 / 1024.0;
                let thick = ((y - ch * 40 / 100) as f32 / (ch as f32 * 0.14)).min(1.0);
                c.px[i] = part(c.px[i], dull, (0.35 + 0.35 * v) * thick);
            }
        }
    }
    // twice as large
    let mut out = Canvas::new(w, h);
    for (i, p) in out.px.iter_mut().enumerate() {
        *p = c.px[(i as i32 / w / n * cw + i as i32 % w / n) as usize];
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn tree(c: &mut Canvas, x: i32, y: i32, s: i32, k: u32, m: &Moment, a: &Air, lit: &dyn Fn(Color) -> Color, snow: Color) {
    let s = s.max(4);
    if k % 3 == 0 {
        // a fir: green all year
        c.fill(Rect::new(x - s / 14, y - s / 6, (s / 7).max(1), s / 6 + 1), lit(0x5a3c28));
        for j in 0..s {
            let f = j as f32 / s as f32;
            let w = ((f + (f * 3.0).fract() * 0.28) * s as f32 * 0.34) as i32;
            let py = y - s / 6 - s + j;
            for q in -w..=w {
                let shade = if q > w / 3 { 0x1c4a34 } else { 0x2a6644 };
                let white = a.white > 0.0 && (f * 3.0).fract() < 0.38 * a.white && BAYER[(py & 3) as usize][(q & 3) as usize] < 13;
                c.put(x + q, py, if white { snow } else { lit(shade) });
            }
        }
        return;
    }
    c.fill(Rect::new(x - s / 14, y - s / 2, (s / 8).max(1), s / 2 + 1), lit(0x6a4a34));
    let leaf = match m.month {
        3 | 4 if k % 5 == 1 => 0xf4b4cc,
        2..=4 => 0x7cc458,
        5..=8 => 0x3f9444,
        9 => [0xd8a030, 0xc86028, 0xa8a038][k as usize % 3],
        10 if k % 2 == 0 => 0xb87030,
        _ => {
            // bare
            for (dx, up) in [(-3, 9), (-2, 11), (0, 12), (2, 11), (3, 8)] {
                c.line(x, y - s / 2, x + dx * s / 12, y - s / 2 - up * s / 24, lit(0x6a4a34));
                if a.white > 0.0 {
                    c.put(x + dx * s / 12, y - s / 2 - up * s / 24, snow);
                }
            }
            return;
        }
    };
    for (dx, dy, r) in [(-20, -62, 24), (18, -60, 25), (0, -80, 27), (0, -58, 26)] {
        let (cx, cy, r) = (x + dx * s / 100, y + dy * s / 100, r * s / 100);
        for j in -r..=r {
            for i in -r..=r {
                if i * i + j * j <= r * r {
                    let shade = if i + j > r / 2 { part(leaf, 0x102030, 0.28) } else if i + j < -r && BAYER[(j & 3) as usize][(i & 3) as usize] < 9 { part(leaf, 0xffffff, 0.2) } else { leaf };
                    c.put(cx + i, cy + j, if a.white > 0.0 && j < -r / 3 { snow } else { lit(shade) });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn house(c: &mut Canvas, x: i32, y: i32, s: i32, m: &Moment, a: &Air, light: f32, lit: &dyn Fn(Color) -> Color, snow: Color) {
    let s = s.max(8);
    let w = s * 15 / 10;
    let t = m.minute / 60;
    // smoke, when it is cold or evening
    if m.winter() || !(8..18).contains(&t) {
        for i in 0..9 {
            let r = 1 + i / 2;
            let px = x + w / 4 + ridge(i * 40 + m.minute, 60, 5) * i / 700;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                for q in 0..r * r {
                    let (u, v) = (px + dx + q % r, y - s * 17 / 10 - i * s / 7 + dy + q / r);
                    if (u + v) & 1 == 0 {
                        let p = c.get(u, v);
                        c.put(u, v, part(p, lit(0xd8d8e0), 0.7 - 0.06 * i as f32));
                    }
                }
            }
        }
    }
    c.fill(Rect::new(x + w / 5, y - s * 16 / 10, s / 5, s / 2), lit(0x8a4a3c));
    c.fill(Rect::new(x - w / 2, y - s * 8 / 10, w, s * 8 / 10), lit(0xf0e2c4));
    c.fill(Rect::new(x - w / 2, y - s / 12, w, s / 12 + 1), lit(0x9a8a78));
    let roof = s * 7 / 10;
    for j in 0..roof {
        let half = w * 3 / 10 + (w * 32 / 100) * j / roof;
        let py = y - s * 8 / 10 - roof + j;
        c.fill(Rect::new(x - half, py, 2 * half, 1), if a.white > 0.0 && j < roof * 8 / 10 { snow } else if j % 3 == 2 { lit(0x8a3a30) } else { lit(0xb8503e) });
    }
    // somebody is at home in the evening
    let home = light < 0.55 && !(1..5).contains(&t);
    let pane = if home { 0xffd878 } else { lit(0x88b0c8) };
    for dx in [-w * 33 / 100, w * 12 / 100] {
        let q = Rect::new(x + dx, y - s * 58 / 100, s / 4 + 1, s / 4 + 1);
        c.fill(q.inset(-1), lit(0x6a4a34));
        c.fill(q, pane);
        c.fill(Rect::new(q.x + q.w / 2, q.y, 1, q.h), lit(0x6a4a34));
        if home {
            for i in 0..60 {
                let (u, v) = (q.x - q.w / 2 + (hash(i, 6) % (2 * q.w as u32)) as i32, y + (hash(i, 7) % (s as u32 / 3).max(1)) as i32);
                let p = c.get(u, v);
                c.put(u, v, part(p, 0xffd060, 0.3));
            }
        }
    }
    c.fill(Rect::new(x - w * 7 / 100, y - s * 5 / 10, s / 4, s / 2), lit(0x7a4a30));
    if m.month == 11 {
        // lights along the roof, and a tree with a star
        const LIGHTS: [Color; 4] = [0xff5a5a, 0xffd35c, 0x6ae07a, 0x6ac0ff];
        for i in 0..=8 {
            c.put(x - w * 62 / 100 + w * 124 / 100 * i / 8, y - s * 8 / 10 + (i % 2), LIGHTS[i as usize % 4]);
        }
        let (tx, th) = (x + w, s * 13 / 10);
        tree(c, tx, y + s / 10, th, 0, m, a, lit, snow);
        for i in 0..9 {
            let f = 0.25 + 0.09 * i as f32;
            let half = (f * th as f32 * 0.24) as i32 + 1;
            let (u, v) = (tx + (hash(i, 8) % (2 * half as u32 + 1)) as i32 - half, y + s / 10 - th / 6 - th + (f * th as f32) as i32);
            c.fill(Rect::new(u, v, 1 + (s > 20) as i32, 1 + (s > 20) as i32), LIGHTS[i as usize % 4]);
        }
        let top = y + s / 10 - th / 6 - th;
        for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            c.put(tx + dx, top + dy, 0xffe070);
        }
    }
}

// --- what falls -------------------------------------------------------------------------------------------
/// Drops or flakes in front of the wallpaper.
pub struct Falling {
    snow: bool,
    size: (i32, i32),
    all: Vec<(f32, f32, f32)>,
    /// Lightning: how long it still shines.
    pub flash: u8,
    storm: bool,
    step: u32,
}
impl Falling {
    pub fn new(sky: Sky, w: i32, h: i32) -> Option<Falling> {
        let snow = sky == Sky::Snow;
        if !snow && !matches!(sky, Sky::Rain | Sky::Storm) {
            return None;
        }
        let many = if snow { 70 } else { 80 };
        let all = (0..many).map(|i| ((hash(i, 21) % w.max(1) as u32) as f32, (hash(i, 22) % h.max(1) as u32) as f32, 0.6 + (hash(i, 23) % 100) as f32 / 125.0)).collect();
        Some(Falling { snow, size: (w, h), all, flash: 0, storm: sky == Sky::Storm, step: 0 })
    }
    fn place(&self, i: usize) -> Rect {
        let (x, y, k) = self.all[i];
        if self.snow {
            let n = if k > 1.05 { 6 } else if k > 0.8 { 4 } else { 2 };
            Rect::new(x as i32 & !1, y as i32 & !1, n, n)
        } else {
            Rect::new(x as i32 & !1, y as i32 & !1, 2, (12.0 * k) as i32 & !1)
        }
    }
    /// One step on; what has to be drawn again.
    pub fn fall(&mut self) -> Vec<Rect> {
        self.step += 1;
        let mut v = Vec::with_capacity(self.all.len());
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        for i in 0..self.all.len() {
            let old = self.place(i);
            let p = &mut self.all[i];
            if self.snow {
                p.1 += 3.6 * p.2;
                p.0 += ((self.step as f32 * 0.05 + i as f32).sin()) * 1.4;
            } else {
                p.1 += 34.0 * p.2;
                p.0 -= 3.0 * p.2;
            }
            if p.1 > h {
                p.1 = -14.0;
                p.0 = (hash(i as i32, self.step as i32) % self.size.0.max(1) as u32) as f32;
            }
            p.0 = p.0.rem_euclid(w);
            v.push(old);
            v.push(self.place(i));
        }
        if self.storm {
            let was = self.flash;
            self.flash = if self.flash > 0 { self.flash - 1 } else if hash(self.step as i32, 77) % 170 == 0 { 3 } else { 0 };
            if was != self.flash {
                return vec![Rect::new(0, 0, self.size.0, self.size.1)];
            }
        }
        v
    }
    pub fn draw(&self, c: &mut Canvas) {
        if self.flash > 1 {
            c.shade(c.all(), 0xe8f0ff, 70);
        }
        let clip = c.clip();
        for r in (0..self.all.len()).map(|i| self.place(i)).filter(|r| r.hits(clip)) {
            if self.snow {
                c.fill(r, 0xffffff);
            } else {
                c.shade(r, 0xc8dcf4, 130);
            }
        }
    }
}

/// Snow that lies on the upper edge of a window: `deep` pixels at most.
pub fn cover(c: &mut Canvas, r: Rect, deep: i32, seed: i32) {
    if deep <= 0 || !Rect::new(r.x - 2, r.y - deep, r.w + 4, deep + 4).hits(c.clip()) {
        return;
    }
    for x in (0..r.w).step_by(2) {
        let edge = x.min(r.w - x) / 2 + 1;
        let up = (deep * (600 + ridge(x, 34, seed) * 400 / 1024) / 1000).min(edge) & !1;
        let down = (ridge(x, 14, seed + 1) * deep / 2600) & !1;
        c.fill(Rect::new(r.x + x, r.y - up, 2, up + down), 0xffffff);
        c.fill(Rect::new(r.x + x, r.y + down - 2, 2, 2), 0xd4e2f4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bright(c: &Canvas, y0: i32, y1: i32) -> u64 {
        let v = &c.px[(y0 * c.w) as usize..(y1 * c.w) as usize];
        v.iter().map(|p| crate::gfx::luma(*p) as u64).sum::<u64>() / v.len() as u64
    }

    #[test]
    fn days_are_bright_and_winters_white() {
        let look = |minute, month, sky| {
            let m = Moment::at(minute, month, 15);
            paint(640, 400, &m, &Air::of(sky, 5.0, &m))
        };
        let (noon, night) = (look(780, 5, Sky::Sun), look(60, 5, Sky::Sun));
        assert!(bright(&noon, 0, 120) > bright(&night, 0, 120) + 80 && bright(&noon, 300, 400) > bright(&night, 300, 400) + 40);
        // in June it is light at six in the morning, in December it is not
        assert!(Moment::at(360, 5, 21).light().0 > 0.9 && Moment::at(360, 11, 21).light().0 < 0.1);
        assert!(bright(&look(780, 0, Sky::Snow), 300, 400) > bright(&look(780, 0, Sky::Rain), 300, 400) + 40);
        let m = Moment::at(780, 11, 24);
        assert_eq!(Air::of(Sky::Rain, 12.0, &m).white, 1.0);
    }

    #[test]
    fn every_moment_can_be_painted() {
        for (w, h) in [(640, 400), (181, 113), (40, 30), (1, 1)] {
            for month in 0..12 {
                for (i, sky) in ["sun", "some", "clouds", "rain", "snow", "storm", "fog"].iter().enumerate() {
                    if w > 200 && (month + i) % 5 != 0 { continue; }
                    let m = Moment::at((month as i32 * 131 + i as i32 * 200) % 1440, month, 1 + i as i32 * 4);
                    let c = paint(w, h, &m, &Air::of(named(sky).unwrap(), 3.0, &m));
                    assert_eq!((c.w, c.h), (w, h));
                }
            }
        }
    }

    #[test]
    fn what_falls_stays_on_the_screen() {
        assert!(Falling::new(Sky::Sun, 800, 600).is_none());
        for s in [Sky::Rain, Sky::Snow, Sky::Storm] {
            let mut f = Falling::new(s, 800, 600).unwrap();
            let mut c = Canvas::new(800, 600);
            for _ in 0..500 {
                f.fall();
                assert!(f.all.iter().all(|p| (0.0..800.0).contains(&p.0) && p.1 <= 600.0));
            }
            f.draw(&mut c);
            assert!(c.px.iter().any(|p| *p != 0));
            cover(&mut c, Rect::new(100, 100, 300, 200), 8, 3);
            assert_eq!(c.get(250, 97), 0xffffff);
        }
    }
}
