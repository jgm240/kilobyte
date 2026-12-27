//! An opened hard disk on a wooden desk, under a lamp on the ceiling, seen
//! from above at an angle: the platter spins, a mirror that shows the ceiling
//! and its lamp, and the arm swings its head from track to track. Its lid, a
//! screwdriver and a few screws lie beside it. A wallpaper and a screen saver,
//! drawn in all the pixels of the screen.
//!
//! Every pixel is a ray from the camera (millimetres; x to the right, y away,
//! z up). What stands still is worked out once (`base`). Of the box where
//! things move (`area`), each pixel also keeps where its ray meets the arm's
//! height, where its mirror image and its shadow do: a picture then only looks
//! those up (`draw`).
use crate::gfx::{Canvas, Color, Rect};
use crate::look::{hash, Look};
use std::f32::consts::TAU;

// --- the drive, in its own millimetres: u along it, v across, z up ----------
const BODY: (f32, f32) = (147.0, 101.6);
const HEIGHT: f32 = 26.0;
/// The floor inside, the platter's top, the arm's, the clamp's, the pivot's.
const FLOOR: f32 = 9.0;
const DISC_Z: f32 = 13.0;
const ARM_Z: f32 = 15.0;
const HUB_Z: f32 = 18.5;
const PIVOT_Z: f32 = 21.0;
const PLATTER: (f32, f32, f32) = (52.0, 50.8, 47.5);
const HUB: f32 = 12.5;
const PIVOT: (f32, f32) = (118.0, 78.0);
const ARM: f32 = 66.0;
const TAIL: f32 = 13.0;
const TRACKS: (f32, f32) = (19.0, 45.5);
/// Turns a second (much slower than a real one, so that it can be seen).
const SPIN: f32 = 0.55;
/// The drive on the desk: where its middle is, and how it is turned.
const DRIVE_AT: (f32, f32, f32) = (0.0, 0.0, -0.13);
/// The lamp on the ceiling: where, how large; the ceiling's height.
const LAMP: [f32; 3] = [-40.0, 900.0, 1100.0];
const LAMP_R: f32 = 78.0;
const CEILING: f32 = 1100.0;

type V = [f32; 3];
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt().max(1e-9);
    mul(a, 1.0 / l)
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn q8(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}
fn rgb(c: [f32; 3]) -> Color {
    q8(c[0]) << 16 | q8(c[1]) << 8 | q8(c[2])
}
fn lin(c: Color) -> [f32; 3] {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}
fn over(under: Color, top: Color, a: f32) -> Color {
    if a <= 0.0 {
        return under;
    }
    if a >= 1.0 {
        return top;
    }
    let (u, t) = (lin(under), lin(top));
    rgb([u[0] + (t[0] - u[0]) * a, u[1] + (t[1] - u[1]) * a, u[2] + (t[2] - u[2]) * a])
}
fn light(c: Color, f: f32) -> Color {
    let p = lin(c);
    rgb([p[0] * f, p[1] * f, p[2] * f])
}
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn noise(x: i32, y: i32) -> f32 {
    (hash(x, y) & 1023) as f32 / 1023.0 - 0.5
}
/// Smooth noise over the plane.
fn soft(u: f32, v: f32) -> f32 {
    let (x, y) = (u.floor() as i32, v.floor() as i32);
    let (fx, fy) = (u - u.floor(), v - v.floor());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = noise(x, y) + (noise(x + 1, y) - noise(x, y)) * sx;
    let b = noise(x, y + 1) + (noise(x + 1, y + 1) - noise(x, y + 1)) * sx;
    a + (b - a) * sy
}

// --- shapes on a plane (distances, negative inside) ---------------------------
fn circle(u: f32, v: f32, c: (f32, f32), r: f32) -> f32 {
    (u - c.0).hypot(v - c.1) - r
}
fn rounded(u: f32, v: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy, hx, hy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let (dx, dy) = ((u - cx).abs() - hx, (v - cy).abs() - hy);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}
fn beam(u: f32, v: f32, a: (f32, f32), b: (f32, f32), ra: f32, rb: f32) -> (f32, f32) {
    let (bx, by) = (b.0 - a.0, b.1 - a.1);
    let (px, py) = (u - a.0, v - a.1);
    let h = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    ((px - bx * h).hypot(py - by * h) - (ra + (rb - ra) * h), h)
}
fn outline(u: f32, v: f32) -> f32 {
    rounded(u, v, 0.0, 0.0, BODY.0, BODY.1, 5.0)
}
fn well(u: f32, v: f32) -> f32 {
    rounded(u, v, 4.0, 4.0, BODY.0 - 4.0, BODY.1 - 4.0, 7.0)
}
fn magnet(u: f32, v: f32) -> f32 {
    rounded(u, v, 120.0, 66.0, 143.0, 97.5, 6.0)
}
fn filter(u: f32, v: f32) -> f32 {
    rounded(u, v, 6.5, 80.0, 14.5, 96.0, 1.5)
}
fn rotate(u: f32, v: f32, a: f32) -> (f32, f32) {
    (u * a.cos() - v * a.sin(), u * a.sin() + v * a.cos())
}
/// A screw's six-pointed recess of radius `r`, around 0, 0.
fn star(u: f32, v: f32, r: f32) -> bool {
    let a = v.atan2(u);
    u.hypot(v) < r * (0.62 + 0.38 * (3.0 * a).cos().abs())
}
fn arm_point(a: f32, len: f32) -> (f32, f32) {
    (PIVOT.0 + len * a.cos(), PIVOT.1 + len * a.sin())
}
/// The arm's angle where the head is `rh` from the platter's centre.
fn angle_for(rh: f32) -> f32 {
    let to = (PLATTER.1 - PIVOT.1).atan2(PLATTER.0 - PIVOT.0);
    let dist = |a: f32| {
        let p = arm_point(a, ARM);
        (p.0 - PLATTER.0).hypot(p.1 - PLATTER.1)
    };
    let (mut lo, mut hi) = (to, to + 1.2);
    for _ in 0..40 {
        let m = (lo + hi) / 2.0;
        if dist(m) < rh { lo = m } else { hi = m }
    }
    (lo + hi) / 2.0
}
/// Where the head is between the innermost (0) and the outermost track (1) at
/// `t`: it seeks, settles and reads, and now and then rests longer.
fn seek(t: f32) -> f32 {
    const STEP: f32 = 0.9;
    let n = (t / STEP).floor() as i32;
    let into = t - n as f32 * STEP;
    let place = |n: i32| (hash(n, 77) % 1000) as f32 / 1000.0 * 0.9;
    let (from, to) = (place(n - 1), place(n));
    let to = if n.rem_euclid(7) == 3 { from } else { to };
    let go = smooth(0.0, 0.22, into);
    let after = (into - 0.22).max(0.0);
    let settle = if into > 0.22 { (-after * 22.0).exp() * (after * 70.0).sin() * 0.012 * (to - from).abs().min(0.3) / 0.3 } else { 0.0 };
    from + (to - from) * go + settle
}

/// The arm at angle `a`: the block round the pivot, the beam, the coil.
struct Arm {
    a: f32,
    head: (f32, f32),
    tail: (f32, f32),
    /// Where it can be at all (for a quick no).
    bounds: (f32, f32, f32, f32),
}
impl Arm {
    fn at(a: f32) -> Arm {
        let (head, tail) = (arm_point(a, ARM), arm_point(a, -TAIL));
        let bounds = (head.0.min(tail.0).min(PIVOT.0) - 10.0, head.1.min(tail.1).min(PIVOT.1) - 10.0, head.0.max(tail.0).max(PIVOT.0) + 10.0, head.1.max(tail.1).max(PIVOT.1) + 10.0);
        Arm { a, head, tail, bounds }
    }
    fn near(&self, u: f32, v: f32) -> bool {
        let b = self.bounds;
        u > b.0 && u < b.2 && v > b.1 && v < b.3
    }
    fn dist(&self, u: f32, v: f32) -> f32 {
        let block = circle(u, v, PIVOT, 8.0);
        let (b, _) = beam(u, v, PIVOT, self.head, 4.6, 1.0);
        let (c, _) = beam(u, v, PIVOT, self.tail, 5.5, 7.5);
        block.min(b).min(c)
    }
    /// Its colour where it is lit `lit` (0 to 1).
    fn colour(&self, u: f32, v: f32, lit: f32) -> Color {
        let (coil, _) = beam(u, v, PIVOT, self.tail, 5.5, 7.5);
        let c = if coil < 0.0 && circle(u, v, PIVOT, 7.0) > 0.0 {
            if circle(u, v, self.tail, 3.4) < 0.0 {
                0x2c2a2f
            } else {
                light(0xc07a3e, 1.0 + (circle(u, v, self.tail, 0.0) * 6.0).sin() * 0.07)
            }
        } else if circle(u, v, PIVOT, 4.2) < 0.0 {
            let (ru, rv) = rotate(u - PIVOT.0, v - PIVOT.1, -self.a);
            if star(ru, rv, 1.1) { 0x2a2b30 } else { 0xd8dce2 }
        } else if circle(u, v, PIVOT, 8.0) < 0.0 {
            if circle(u, v, PIVOT, 7.2) > 0.0 { 0xb3b8c1 } else { 0x858a94 }
        } else {
            let (_, along) = beam(u, v, PIVOT, self.head, 4.6, 1.0);
            if along > 0.985 {
                0x25262b
            } else {
                let groove = beam(u, v, PIVOT, self.head, 0.5, 0.25).0 < 0.0 && along < 0.78;
                light(if along > 0.78 { 0xdadde2 } else { 0xa9afb9 }, if groove { 0.8 } else { 1.0 })
            }
        };
        light(c, 0.45 + 0.75 * lit)
    }
}

/// What a ray meets first.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Desk,
    Ceiling,
    Lid,
    Driver,
    Screw(usize),
    /// The drive: its outside, its rim, its walls inside, the floor, the platter, ...
    Side,
    Rim,
    Wall,
    Floor,
    Platter,
    Edge,
    HubTop,
    HubSide,
    PivotTop,
    PivotSide,
    Magnet,
    Filter,
}

/// One pixel of the moving box: what does not move, and where to look.
#[derive(Clone, Copy)]
struct Px {
    still: Color,
    hit: Hit,
    /// The drive's coordinates of: the hit; its ray at the arm's height (if
    /// that comes first); its mirror image there; its shadow there.
    at: (f32, f32),
    arm: Option<(f32, f32)>,
    mirror: Option<(f32, f32)>,
    shade: Option<(f32, f32)>,
    lit: f32,
}

// --- what lies on the desk (the world's millimetres) ---------------------------
const LID: (f32, f32, f32) = (-172.0, 152.0, 0.18);
const DRIVER: [(f32, f32); 3] = [(18.0, -78.0), (74.0, -88.0), (128.0, -98.0)];
const SCREWS: [(f32, f32); 4] = [(-112.0, -70.0), (-96.0, -84.0), (-82.0, -64.0), (-128.0, -88.0)];

/// The label on the lid: what such a label says (made up, with no maker's
/// name), a barcode and a few boxes of fine print.
fn label() -> Canvas {
    let mut c = Canvas::new(870, 560);
    c.fill(c.all(), 0xf1eee6);
    let ink = 0x2b2a2e;
    c.fill(Rect::new(0, 0, 870, 110), 0x2e3138);
    c.text_big(36, 28, "HARD DISK DRIVE", 0xf1eee6, 4);
    c.text_big(36, 140, "3.5 INCH  2 TB  7200 RPM", ink, 3);
    c.text_big(36, 200, "SATA 6 Gb/s   256 MB CACHE", ink, 2);
    c.text_big(36, 244, "S/N  MB24-7Q3K9X1   DATE 2026-11", ink, 2);
    c.text_big(36, 288, "DC +5V 0.55A   +12V 0.45A", ink, 2);
    // a barcode: bars of a few widths
    let mut x = 36;
    let mut n = 9u32;
    while x < 520 {
        n = n.wrapping_mul(1103515245).wrapping_add(12345);
        let w = 3 + (n >> 16) as i32 % 3 * 3;
        if (n >> 20) & 1 == 0 {
            c.fill(Rect::new(x, 350, w, 110), ink);
        }
        x += w;
    }
    c.text_big(36, 476, "2  4 0 7 1 9  3 3 0 5 2 6  8", ink, 2);
    // fine print in boxes, as the side of a label has it
    for (i, y) in [340i32, 400, 460].iter().enumerate() {
        c.fill(Rect::new(570, *y, 260, 2), ink);
        for k in 0..3i32 {
            let w = 220 - (k * 37 + i as i32 * 23) % 90;
            c.fill(Rect::new(572, y + 12 + k * 14, w, 5), 0x7a787c);
        }
    }
    c.fill(Rect::new(0, 540, 870, 20), 0x2e3138);
    c
}

/// The world's x, y of the drive's u, v, and back.
fn to_world(u: f32, v: f32) -> (f32, f32) {
    let (px, py) = (u - BODY.0 / 2.0, -(v - BODY.1 / 2.0));
    let (c, s) = (DRIVE_AT.2.cos(), DRIVE_AT.2.sin());
    (DRIVE_AT.0 + px * c - py * s, DRIVE_AT.1 + px * s + py * c)
}
fn to_drive(x: f32, y: f32) -> (f32, f32) {
    let (px, py) = (x - DRIVE_AT.0, y - DRIVE_AT.1);
    let (c, s) = (DRIVE_AT.2.cos(), DRIVE_AT.2.sin());
    let (a, b) = (px * c + py * s, -px * s + py * c);
    (a + BODY.0 / 2.0, -b + BODY.1 / 2.0)
}
fn lid_local(x: f32, y: f32) -> (f32, f32) {
    let (px, py) = (x - LID.0, y - LID.1);
    let (c, s) = (LID.2.cos(), LID.2.sin());
    (px * c + py * s + BODY.0 / 2.0, -(-px * s + py * c) + BODY.1 / 2.0)
}

pub struct Hdd {
    pub w: i32,
    pub h: i32,
    cam: V,
    fwd: V,
    right: V,
    up: V,
    f: f32,
    /// Pixels a millimetre near the drive (for the edges of what moves).
    s: f32,
    pub base: Canvas,
    pub area: Rect,
    pub frame: Vec<Color>,
    px: Vec<Px>,
    swing: (f32, f32),
    /// The lid's label, 10 pixels a millimetre (87 x 56 mm).
    label: Canvas,
}

impl Hdd {
    pub fn new(w: i32, h: i32, k: i32, l: &Look) -> Hdd {
        let _ = l;
        let target = [0.0, 18.0, 6.0];
        let e = 52f32.to_radians();
        let dist = 470.0;
        let cam = add(target, [0.0, -dist * e.cos(), dist * e.sin()]);
        let fwd = norm(sub(target, cam));
        let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
        let up = cross(right, fwd);
        let f = (w.min((h as f32 * 1.6) as i32) as f32 / 2.0) / 19f32.to_radians().tan();
        let s = f / dist;
        let swing = (angle_for(TRACKS.0), angle_for(TRACKS.1 + 2.5));
        let mut d = Hdd { w, h, cam, fwd, right, up, f, s, base: Canvas::new(w, h), area: Rect::default(), frame: vec![], px: vec![], swing, label: label() };
        d.area = d.moving_area(k.max(1));
        d.paint();
        d.draw(0.0);
        d
    }

    fn ray(&self, x: f32, y: f32) -> V {
        let (px, py) = ((x - self.w as f32 / 2.0) / self.f, -(y - self.h as f32 / 2.0) / self.f);
        norm(add(self.fwd, add(mul(self.right, px), mul(self.up, py))))
    }
    /// Where a point of the world is on the screen.
    fn screen(&self, p: V) -> (f32, f32) {
        let d = sub(p, self.cam);
        let z = dot(d, self.fwd).max(1e-3);
        (self.w as f32 / 2.0 + dot(d, self.right) / z * self.f, self.h as f32 / 2.0 - dot(d, self.up) / z * self.f)
    }

    /// The box round the platter and wherever the arm goes, on multiples of `k`.
    fn moving_area(&self, k: i32) -> Rect {
        let mut pts = vec![];
        for i in 0..=36 {
            let a = i as f32 / 36.0 * TAU;
            pts.push((PLATTER.0 + (PLATTER.2 + 1.5) * a.cos(), PLATTER.1 + (PLATTER.2 + 1.5) * a.sin()));
        }
        for i in 0..=24 {
            let a = self.swing.0 + (self.swing.1 - self.swing.0) * i as f32 / 24.0;
            for len in [ARM + 6.0, -TAIL - 9.0] {
                pts.push(arm_point(a, len));
            }
        }
        for (dx, dy) in [(-12.0, -12.0), (12.0, -12.0), (-12.0, 12.0), (12.0, 12.0)] {
            pts.push((PIVOT.0 + dx, PIVOT.1 + dy));
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (u, v) in pts {
            let (x, y) = to_world(u, v);
            for z in [FLOOR, DISC_Z, HUB_Z + 1.0] {
                let (sx, sy) = self.screen([x, y, z]);
                (x0, y0, x1, y1) = (x0.min(sx), y0.min(sy), x1.max(sx), y1.max(sy));
            }
        }
        let pad = 6.0;
        let lo = |v: f32| ((v - pad).floor() as i32).div_euclid(k) * k;
        let hi = |v: f32| ((v + pad).ceil() as i32 + k - 1).div_euclid(k) * k;
        let r = Rect::new(lo(x0), lo(y0), 0, 0);
        Rect::new(r.x, r.y, hi(x1) - r.x, hi(y1) - r.y).and(Rect::new(0, 0, self.w, self.h))
    }

    /// The still picture, and for the moving box what to look up.
    fn paint(&mut self) {
        let (w, h) = (self.w, self.h);
        let a = self.area;
        let mut px = Vec::with_capacity((a.w * a.h).max(0) as usize);
        for y in 0..h {
            for x in 0..w {
                let d = self.ray(x as f32 + 0.5, y as f32 + 0.5);
                let p = self.trace(self.cam, d, x, y);
                self.base.px[(y * w + x) as usize] = p.still;
                if a.contains(x, y) {
                    px.push(p);
                }
            }
        }
        self.px = px;
    }

    /// What a ray from `o` in direction `d` shows (and what the moving box needs).
    fn trace(&self, o: V, d: V, x: i32, y: i32) -> Px {
        let (hit, p, n, at) = self.first(o, d, false);
        let mut out = Px { still: 0, hit, at, arm: None, mirror: None, shade: None, lit: 1.0 };
        let inside = is_inside_drive(hit);
        // the arm's height: does the ray come there before what it hits?
        if inside && p[2] < ARM_Z && o[2] > ARM_Z {
            let t = (ARM_Z - o[2]) / d[2];
            let q = add(o, mul(d, t));
            out.arm = Some(to_drive(q[0], q[1]));
        }
        let lamp = norm(sub(LAMP, p));
        let lit = dot(n, lamp).max(0.0) * self.shadow(p, lamp);
        out.lit = lit;
        // below the arm: where its shadow would fall
        if inside && p[2] < ARM_Z {
            let t = (ARM_Z - p[2]) / lamp[2].max(1e-3);
            let q = add(p, mul(lamp, t));
            out.shade = Some(to_drive(q[0], q[1]));
        }
        out.still = if hit == Hit::Platter {
            // a mirror: what is above, as the ray comes back up
            let r = [d[0], d[1], -d[2]];
            let t = (ARM_Z - p[2]) / r[2].max(1e-3);
            let q = add(p, mul(r, t));
            out.mirror = Some(to_drive(q[0], q[1]));
            let seen = lin(self.mirrored(p, r));
            let rr = (at.0 - PLATTER.0).hypot(at.1 - PLATTER.1);
            // a little of its own grey, finer rings, darker at the rim
            let ring = 1.0 + (rr * 11.0).sin() * 0.012 + (rr * 2.7).sin() * 0.018;
            // (silver: what it shows, a little cooler, hardly coloured)
            let grey = (seen[0] + seen[1] + seen[2]) / 3.0;
            let m = |v: f32, k: f32| ((v * 0.35 + grey * 0.65) * 0.9 + 0.07) * ring * k;
            let c = if rr > PLATTER.2 - 0.6 { [0.45, 0.46, 0.5] } else { [m(seen[0], 0.98), m(seen[1], 1.0), m(seen[2], 1.05)] };
            rgb(c)
        } else {
            self.shade(hit, p, n, d, at, lit, x, y)
        };
        out
    }

    /// The first thing a ray meets: what, where (world), its normal, and the
    /// drive's u, v there. (`mirror`: seen in the platter: the desk's things
    /// do not matter then.)
    fn first(&self, o: V, d: V, mirror: bool) -> (Hit, V, V, (f32, f32)) {
        let mut best = (f32::MAX, Hit::Ceiling, [0.0, 0.0, 1.0f32]);
        let take = |t: f32, h: Hit, n: V, best: &mut (f32, Hit, V)| {
            if t > 1e-3 && t < best.0 {
                *best = (t, h, n);
            }
        };
        let at = |t: f32| {
            let q = add(o, mul(d, t));
            to_drive(q[0], q[1])
        };
        let plane = |z: f32| if d[2].abs() > 1e-6 { (z - o[2]) / d[2] } else { -1.0 };
        if !mirror {
            take(plane(0.0), Hit::Desk, [0.0, 0.0, 1.0], &mut best);
            let t = plane(1.6);
            let q = add(o, mul(d, t));
            let (lu, lv) = lid_local(q[0], q[1]);
            if rounded(lu, lv, 0.0, 0.0, BODY.0, BODY.1, 5.0) < 0.0 {
                take(t, Hit::Lid, [0.0, 0.0, 1.0], &mut best);
            }
            for (i, s) in SCREWS.iter().enumerate() {
                let t = plane(2.2);
                let q = add(o, mul(d, t));
                if (q[0] - s.0).hypot(q[1] - s.1) < 2.4 {
                    take(t, Hit::Screw(i), [0.0, 0.0, 1.0], &mut best);
                }
            }
            // the screwdriver: its handle, then the shaft, lying
            for (a, b, r) in [(DRIVER[0], DRIVER[1], 9.0), (DRIVER[1], DRIVER[2], 2.2)] {
                if let Some((t, n)) = capsule(o, d, [a.0, a.1, r], [b.0, b.1, r], r) {
                    take(t, Hit::Driver, n, &mut best);
                }
            }
        }
        // the drive: from above into its well, or on its outside
        let top = plane(HEIGHT);
        let going_down = d[2] < 0.0;
        if top > 0.0 && going_down {
            let (u, v) = at(top);
            if outline(u, v) < 0.0 {
                if well(u, v) >= 0.0 {
                    take(top, Hit::Rim, [0.0, 0.0, 1.0], &mut best);
                } else {
                    self.in_well(o, d, top, &mut best);
                }
            } else if let Some((t, n)) = march(top, plane(0.0), &at, d, &outline, false) {
                take(t, Hit::Side, n, &mut best);
            }
        } else if mirror && o[2] < HEIGHT {
            // (from the platter up: the well's walls and what stands in it)
            self.in_well(o, d, 0.0, &mut best);
        } else if !mirror && o[2] > 0.0 && going_down {
            if let Some((t, n)) = march(top.max(0.0), plane(0.0), &at, d, &outline, false) {
                take(t, Hit::Side, n, &mut best);
            }
        }
        if best.1 == Hit::Ceiling {
            best.0 = plane(CEILING).max(0.0);
            best.2 = [0.0, 0.0, -1.0];
        }
        let p = add(o, mul(d, best.0));
        (best.1, p, best.2, to_drive(p[0], p[1]))
    }

    /// Inside the well, from `t0` on: its walls, the floor, and what stands there.
    fn in_well(&self, o: V, d: V, t0: f32, best: &mut (f32, Hit, V)) {
        let take = |t: f32, h: Hit, n: V, best: &mut (f32, Hit, V)| {
            if t > t0 + 1e-3 && t < best.0 {
                *best = (t, h, n);
            }
        };
        let at = |t: f32| {
            let q = add(o, mul(d, t));
            to_drive(q[0], q[1])
        };
        let plane = |z: f32| if d[2].abs() > 1e-6 { (z - o[2]) / d[2] } else { -1.0 };
        let end = if d[2] < 0.0 { plane(FLOOR) } else { plane(HEIGHT) };
        if let Some((t, n)) = march(t0, end, &at, d, &well, true) {
            take(t, Hit::Wall, n, best);
        }
        if d[2] < 0.0 {
            take(plane(FLOOR), Hit::Floor, [0.0, 0.0, 1.0], best);
        }
        let tops: [(f32, Hit, &dyn Fn(f32, f32) -> f32); 5] = [
            (DISC_Z, Hit::Platter, &|u, v| circle(u, v, (PLATTER.0, PLATTER.1), PLATTER.2)),
            (HUB_Z, Hit::HubTop, &|u, v| circle(u, v, (PLATTER.0, PLATTER.1), HUB)),
            (PIVOT_Z, Hit::PivotTop, &|u, v| circle(u, v, PIVOT, 8.0)),
            (14.0, Hit::Magnet, &magnet),
            (12.0, Hit::Filter, &filter),
        ];
        for (z, h, f) in tops {
            // (a top is seen from above only)
            if d[2] < 0.0 {
                let t = plane(z);
                let (u, v) = at(t);
                if f(u, v) < 0.0 {
                    take(t, h, [0.0, 0.0, 1.0], best);
                }
            }
        }
        for (c, r, z0, z1, h) in [((PLATTER.0, PLATTER.1), HUB, DISC_Z, HUB_Z, Hit::HubSide), (PIVOT, 8.0, FLOOR, PIVOT_Z, Hit::PivotSide), ((PLATTER.0, PLATTER.1), PLATTER.2, DISC_Z - 1.3, DISC_Z, Hit::Edge)] {
            if let Some((t, n)) = cylinder(o, d, c, r, z0, z1) {
                take(t, h, n, best);
            }
        }
    }

    /// How much light from the lamp comes to `p` (0 in shadow).
    fn shadow(&self, p: V, l: V) -> f32 {
        if l[2] <= 0.0 {
            return 0.0;
        }
        let (pu, pv) = to_drive(p[0], p[1]);
        let in_well = p[2] >= FLOOR - 0.1 && p[2] < HEIGHT - 0.1 && well(pu, pv) < 0.0;
        let mut lit: f32 = 1.0;
        for z in [0.8, 3.0, 6.0, 10.0, 12.5, 14.0, 16.0, 18.0, 20.0, 23.0, 25.5] {
            if z <= p[2] + 0.2 {
                continue;
            }
            let t = (z - p[2]) / l[2];
            let q = add(p, mul(l, t));
            let (u, v) = to_drive(q[0], q[1]);
            let mut solid = if in_well { -well(u, v) } else { outline(u, v) };
            if in_well || outline(u, v) < 0.0 {
                if (DISC_Z - 1.3..=DISC_Z).contains(&z) {
                    solid = solid.min(circle(u, v, (PLATTER.0, PLATTER.1), PLATTER.2));
                }
                if (DISC_Z..=HUB_Z).contains(&z) {
                    solid = solid.min(circle(u, v, (PLATTER.0, PLATTER.1), HUB));
                }
                if z <= PIVOT_Z {
                    solid = solid.min(circle(u, v, PIVOT, 8.0));
                }
                if z <= 14.0 {
                    solid = solid.min(magnet(u, v));
                }
            }
            lit = lit.min(smooth(-0.6, 1.5 + z * 0.08, solid));
            // the screwdriver's handle, round
            if z < 18.0 {
                let r = 9.0 * (1.0 - ((z - 9.0) / 9.0).powi(2)).max(0.0).sqrt();
                let (dd, _) = beam(q[0], q[1], DRIVER[0], DRIVER[1], r, r);
                lit = lit.min(smooth(-0.5, 3.0, dd));
            }
        }
        lit
    }

    /// A faint mirror on a surface: what is above it, more of it at a slant.
    fn gloss(&self, c: Color, p: V, n: V, d: V, k: f32) -> Color {
        let r = sub(d, mul(n, 2.0 * dot(d, n)));
        if r[2] <= 0.02 {
            return c;
        }
        let slant = (1.0 - dot(n, mul(d, -1.0)).max(0.0)).powi(5);
        over(c, self.ceiling_toward(p, r), (k + (0.5 - k) * slant).min(0.6))
    }

    /// Cast aluminium: fine grain, a little cloud, no lines.
    fn cast(&self, c: Color, p: V, x: i32, y: i32) -> Color {
        light(c, 1.0 + noise(x, y) * 0.035 + soft(p[0] * 0.15 + p[2] * 0.1, p[1] * 0.15) * 0.05)
    }

    /// The colour of a still surface.
    #[allow(clippy::too_many_arguments)]
    fn shade(&self, hit: Hit, p: V, n: V, d: V, (u, v): (f32, f32), lit: f32, x: i32, y: i32) -> Color {
        let ambient = 0.34;
        // (and a soft light from the room behind the camera)
        let fill = dot(n, mul(d, -1.0)).max(0.0) * 0.28;
        let diffuse = |base: Color, lit: f32| light(base, ambient + fill + 0.8 * lit);
        let spec = |c: Color, power: f32, k: f32| {
            let l = norm(sub(LAMP, p));
            let hv = norm(sub(l, d));
            over(c, 0xfff6e8, (dot(n, hv).max(0.0).powf(power) * k).min(1.0))
        };
        match hit {
            Hit::Ceiling => self.ceiling(p),
            Hit::Desk => {
                // oak: honey-coloured, its growth rings bent by the wood's own
                // waves, the open pores as fine dark dashes along the grain,
                // pale flecks across it, and the boards' seams
                let board = ((p[1] + 1000.0) / 165.0).floor();
                let (wx, wy) = (p[0] + board * 913.0, p[1] + board * 37.0);
                let figure = wy * 0.06 + soft(wx * 0.003, wy * 0.007) * 3.6 + soft(wx * 0.014, wy * 0.035) * 0.8;
                let ring = figure.fract();
                let late = smooth(0.55, 0.85, ring) * (1.0 - smooth(0.9, 1.0, ring));
                let pores = smooth(0.25, 0.75, soft(wx * 0.9, wy * 2.4)) * smooth(0.3, 0.7, ring) * 0.16;
                let fibre = soft(wx * 0.01, wy * 1.3) * 0.07;
                let fleck = smooth(0.78, 0.92, soft(wx * 0.35, wy * 0.04)) * 0.10;
                let tone = soft(wx * 0.002, board * 3.1) * 0.10;
                let mut c = over(0xc9a06a, 0x95683a, late * 0.6);
                c = light(c, 1.0 + fibre + tone + fleck - pores + noise(x, y) * 0.02);
                if ((p[1] + 1000.0) / 165.0).fract() < 0.005 {
                    c = light(c, 0.55);
                }
                // the lamp's pool, dimmer away from it and at the screen's edges
                let pool = (-((p[0] + 10.0).powi(2) + (p[1] - 40.0).powi(2)) / 160000.0).exp();
                let (ex, ey) = ((x as f32 / self.w as f32 - 0.5) * 2.0, (y as f32 / self.h as f32 - 0.5) * 2.0);
                let edge = (1.0 - (ex * ex * 0.22 + ey * ey * 0.3)).max(0.3);
                // what stands on it darkens it close by
                let (du, dv) = to_drive(p[0], p[1]);
                let near = (-outline(du, dv).max(0.0) / 6.0).exp() * 0.4;
                let mut c = spec(diffuse(c, lit * (0.45 + 0.65 * pool)), 60.0, 0.22);
                c = self.gloss(c, p, n, d, 0.04);
                // (what stands on it shows in the lacquer close by, blurred away further up)
                let r = sub(d, mul(n, 2.0 * dot(d, n)));
                let (hit, q, rn, at) = self.first(add(p, [0.0, 0.0, 0.01]), r, false);
                if !matches!(hit, Hit::Ceiling | Hit::Desk) {
                    let far = q[2];
                    let k = 0.16 * (-far / 14.0).exp();
                    if k > 0.004 {
                        let lit2 = dot(rn, norm(sub(LAMP, q))).max(0.0) * 0.7;
                        c = over(c, self.shade(hit, q, rn, r, at, lit2, x, y), k);
                    }
                }
                light(c, edge * (1.0 - near))
            }
            Hit::Lid => {
                let (lu, lv) = lid_local(p[0], p[1]);
                let e = rounded(lu, lv, 0.0, 0.0, BODY.0, BODY.1, 5.0);
                let on_label = rounded(lu, lv, 30.0, 14.0, 117.0, 70.0, 1.5) < 0.0;
                let hole = [(3.6, 3.6), (BODY.0 - 3.6, 3.6), (3.6, BODY.1 - 3.6), (BODY.0 - 3.6, BODY.1 - 3.6)].iter().any(|h| circle(lu, lv, *h, 1.3) < 0.0);
                if on_label {
                    // (paper: matt, read from the label's own picture)
                    let (lx, ly) = (((lu - 30.0) * 10.0) as i32, ((lv - 14.0) * 10.0) as i32);
                    let c = self.label.px[(ly.clamp(0, 559) * 870 + lx.clamp(0, 869)) as usize];
                    return spec(diffuse(light(c, 0.97 + noise(x, y) * 0.02), lit), 12.0, 0.08);
                }
                let mut c = if hole { 0x2a2b30 } else { self.cast(0xc8ccd3, p, x, y) };
                if e > -0.8 {
                    c = light(c, 1.12);
                }
                self.gloss(spec(diffuse(c, lit), 30.0, 0.25), p, n, d, 0.18)
            }
            Hit::Screw(i) => {
                let s = SCREWS[i];
                let (ru, rv) = rotate(p[0] - s.0, p[1] - s.1, i as f32 * 0.7);
                let c = if star(ru, rv, 0.9) { 0x222327 } else { 0xb9bec6 };
                spec(diffuse(c, lit), 40.0, 0.5)
            }
            Hit::Driver => {
                let (_, along) = beam(p[0], p[1], DRIVER[0], DRIVER[2], 0.0, 0.0);
                let handle = (p[0] - DRIVER[1].0) * (DRIVER[2].0 - DRIVER[1].0) + (p[1] - DRIVER[1].1) * (DRIVER[2].1 - DRIVER[1].1) < 0.0;
                let collar = !handle && along < 0.56;
                if handle {
                    // black, with ribs along it (by how its surface turns)
                    let (ax, ay) = (DRIVER[1].0 - DRIVER[0].0, DRIVER[1].1 - DRIVER[0].1);
                    let side = (n[0] * -ay + n[1] * ax) / ax.hypot(ay);
                    let rib = ((side.atan2(n[2]) * 7.0).sin() * 0.5 + 0.5).powi(3);
                    self.gloss(spec(diffuse(light(0x1f2024, 0.85 + 0.3 * rib), lit), 30.0, 0.25), p, n, d, 0.06)
                } else if collar {
                    let r = sub(d, mul(n, 2.0 * dot(d, n)));
                    over(diffuse(0xc9ccd2, lit), self.ceiling_toward(p, r), 0.7)
                } else {
                    // steel: the ceiling's light runs along it
                    let r = sub(d, mul(n, 2.0 * dot(d, n)));
                    over(diffuse(0x9aa0a8, lit), self.ceiling_toward(p, r), 0.55)
                }
            }
            Hit::Side => self.gloss(spec(diffuse(self.cast(0xb4b8bf, p, x, y), lit), 20.0, 0.15), p, n, d, 0.14),
            Hit::Rim => {
                let brush = noise(0, (v * 18.0) as i32) * 0.05 + noise((u * 0.7) as i32, (v * 40.0) as i32) * 0.02;
                let hole = [(3.6, 3.6), (BODY.0 - 3.6, 3.6), (3.6, BODY.1 - 3.6), (BODY.0 - 3.6, BODY.1 - 3.6), (74.0, 2.4), (74.0, BODY.1 - 2.4)].iter().any(|h| circle(u, v, *h, 1.3) < 0.0);
                let edge = outline(u, v) > -0.7 || well(u, v) < 0.7;
                let c = if hole { 0x24252a } else { light(self.cast(0xcdd0d6, p, x, y), 1.0 + brush * 0.4 + if edge { 0.1 } else { 0.0 }) };
                self.gloss(spec(diffuse(c, lit), 24.0, 0.3), p, n, d, if hole { 0.0 } else { 0.16 })
            }
            Hit::Wall => self.gloss(spec(diffuse(self.cast(0xaeb2ba, p, x, y), lit), 16.0, 0.1), p, n, d, 0.12),
            Hit::Floor => {
                let deep = smooth(0.0, 4.0, -well(u, v));
                let under = smooth(-1.0, 3.0, circle(u, v, (PLATTER.0, PLATTER.1), PLATTER.2 + 1.0));
                let mut c = light(self.cast(0x9a9fa8, p, x, y), (0.6 + 0.4 * deep) * (0.55 + 0.45 * under));
                // the cable to the arm, and the ramp the head parks on
                for (a, b) in [((124.5, 69.0), (137.5, 61.0)), ((137.5, 61.0), (139.5, 36.0))] {
                    let (dd, along) = beam(u, v, a, b, 2.4, 2.4);
                    if dd < 0.0 {
                        // (amber film, copper lines under it)
                        let line = ((dd + 2.4) * 3.0).fract() < 0.18 && along > 0.02;
                        c = over(c, if line { 0x9a5a24 } else { 0xc0782a }, 0.85);
                    }
                }
                let (ra, rb) = (arm_point(self.swing.1 + 0.02, ARM), arm_point(self.swing.1 + 0.09, ARM));
                if beam(u, v, ra, rb, 1.5, 1.1).0 < 0.0 && circle(u, v, (PLATTER.0, PLATTER.1), PLATTER.2 + 0.6) > 0.0 {
                    c = 0x26272c;
                }
                self.gloss(diffuse(c, lit), p, n, d, 0.08)
            }
            Hit::Edge => diffuse(0x8d929c, lit * 0.8),
            Hit::HubTop => {
                let r = (u - PLATTER.0).hypot(v - PLATTER.1);
                let c = if r < 1.0 { 0x55585f } else if r < 3.8 { 0xdfe2e7 } else { light(0xbfc3ca, if r > HUB - 0.8 { 1.12 } else { 1.0 }) };
                self.gloss(spec(diffuse(c, lit), 30.0, 0.35), p, n, d, 0.25)
            }
            Hit::HubSide => self.gloss(spec(diffuse(0xa5aab3, lit), 20.0, 0.3), p, n, d, 0.3),
            Hit::PivotTop => {
                let c = if circle(u, v, PIVOT, 4.2) < 0.0 { 0xd8dce2 } else { 0x9ea3ad };
                spec(diffuse(c, lit), 24.0, 0.3)
            }
            Hit::PivotSide => spec(diffuse(0x8a8f99, lit), 20.0, 0.2),
            Hit::Magnet => spec(diffuse(0x3b3e47, lit), 20.0, 0.15),
            Hit::Filter => diffuse(light(0xe6e4dc, if (x / 2 + y / 2) % 2 == 0 { 0.96 } else { 1.0 }), lit),
            Hit::Platter => diffuse(0x8f949e, lit),
        }
    }

    /// The ceiling at `p`, with its lamp.
    fn ceiling(&self, p: V) -> Color {
        let d = (p[0] - LAMP[0]).hypot(p[1] - LAMP[1]);
        let core = smooth(LAMP_R + 3.0, LAMP_R - 3.0, d);
        let ring = smooth(LAMP_R + 16.0, LAMP_R + 6.0, d) * (1.0 - core);
        let glow = (-(d - LAMP_R).max(0.0) / 320.0).exp() * 0.38;
        // (lit by its lamp: lighter near it, a warm grey further away)
        let far = (-(d / 1400.0).powi(2)).exp();
        let base = [0.30 * far + 0.12, 0.29 * far + 0.11, 0.30 * far + 0.13];
        rgb([base[0] + glow * 0.95 + core * 0.8 + ring * 0.3, base[1] + glow * 0.88 + core * 0.78 + ring * 0.3, base[2] + glow * 0.75 + core * 0.72 + ring * 0.32])
    }
    fn ceiling_toward(&self, p: V, r: V) -> Color {
        self.ceiling(add(p, mul(r, ((CEILING - p[2]) / r[2].max(1e-3)).max(0.0))))
    }

    /// What the mirror at `p` shows in direction `r` (upwards): the well's
    /// walls, the clamp, or the ceiling.
    fn mirrored(&self, p: V, r: V) -> Color {
        let (hit, q, n, at) = self.first(p, r, true);
        match hit {
            Hit::Ceiling | Hit::Desk => self.ceiling_toward(p, r),
            _ => {
                let lit = dot(n, norm(sub(LAMP, q))).max(0.0) * 0.8;
                light(self.shade(hit, q, n, r, at, lit, 0, 0), 0.9)
            }
        }
    }

    /// The picture at `t` seconds: the platter turned, the arm where it seeks.
    pub fn draw(&mut self, t: f32) {
        let turn = t * SPIN * TAU;
        let arm = Arm::at(self.swing.0 + (self.swing.1 - self.swing.0) * seek(t));
        let s = self.s;
        self.frame.clear();
        self.frame.reserve(self.px.len());
        for p in &self.px {
            let mut c = p.still;
            match p.hit {
                Hit::Platter => {
                    // what turns: faint marks of the data, ring by ring
                    let (du, dv) = (p.at.0 - PLATTER.0, p.at.1 - PLATTER.1);
                    let r = du.hypot(dv);
                    if r > TRACKS.0 - 2.0 && r < TRACKS.1 + 1.0 {
                        let th = dv.atan2(du);
                        let at = (((th - turn) / TAU).rem_euclid(1.0) * 96.0) as i32;
                        let mark = noise(at, (r * 1.6) as i32) * 0.05 + if at % 24 == 0 { 0.03 } else { 0.0 };
                        c = light(c, 1.0 + mark);
                    }
                    // the arm, seen in the mirror
                    if let Some((u, v)) = p.mirror {
                        if arm.near(u, v) {
                            let d = arm.dist(u, v);
                            if d < 0.3 {
                                c = over(c, light(arm.colour(u, v, 0.6), 0.8), ((0.3 - d) * s).clamp(0.0, 1.0) * 0.85);
                            }
                        }
                    }
                }
                Hit::HubTop => {
                    // the clamp's screws go round
                    for k in 0..6 {
                        let ang = turn + k as f32 * TAU / 6.0;
                        let (cu, cv) = (PLATTER.0 + 8.4 * ang.cos(), PLATTER.1 + 8.4 * ang.sin());
                        let d = circle(p.at.0, p.at.1, (cu, cv), 1.75);
                        if d < 0.2 {
                            let (ru, rv) = rotate(p.at.0 - cu, p.at.1 - cv, -ang);
                            let sc = if star(ru, rv, 0.65) { 0x2a2b30 } else { light(0xa7abb3, 0.5 + 0.7 * p.lit) };
                            c = over(c, sc, ((0.2 - d) * s).clamp(0.0, 1.0));
                        }
                    }
                }
                _ => {}
            }
            // the arm's shadow, a little soft
            if let Some((u, v)) = p.shade {
                if arm.near(u, v) {
                    let d = arm.dist(u, v);
                    if d < 1.2 {
                        c = light(c, 1.0 - 0.45 * smooth(1.2, -0.8, d) * p.lit.max(0.25));
                    }
                }
            }
            // and the arm itself, over what is below it
            if let Some((u, v)) = p.arm {
                if arm.near(u, v) {
                    let d = arm.dist(u, v);
                    if d < 0.3 {
                        c = over(c, arm.colour(u, v, 0.75), ((0.3 - d) * s).clamp(0.0, 1.0));
                    }
                }
            }
            self.frame.push(c);
        }
    }

    /// The whole picture as it is now (for a thumbnail, and to look at).
    pub fn picture(&self) -> Canvas {
        let mut c = Canvas::new(self.w, self.h);
        c.px.clone_from(&self.base.px);
        c.blit(&self.frame, self.area.w, self.area.h, self.area.x, self.area.y);
        c
    }
}

fn is_inside_drive(h: Hit) -> bool {
    matches!(h, Hit::Floor | Hit::Platter | Hit::Edge | Hit::Magnet | Hit::Filter | Hit::Wall | Hit::HubSide | Hit::PivotSide | Hit::HubTop)
}

/// Where a ray, from `t0` to `t1`, first meets the side of the shape `f`
/// (from outside, or from inside with `out`): sphere tracing on the plane.
fn march(t0: f32, t1: f32, at: &dyn Fn(f32) -> (f32, f32), d: V, f: &dyn Fn(f32, f32) -> f32, out: bool) -> Option<(f32, V)> {
    let speed = d[0].hypot(d[1]).max(1e-4);
    let mut t = t0;
    for _ in 0..80 {
        if t > t1 {
            return None;
        }
        let (u, v) = at(t);
        let s = if out { -f(u, v) } else { f(u, v) };
        if s < 0.02 {
            let n = side_normal(u, v, f);
            return Some((t, if out { [-n[0], -n[1], 0.0] } else { n }));
        }
        t += s.max(0.02) / speed;
    }
    None
}
/// The outward normal (world) of a shape's side at u, v.
fn side_normal(u: f32, v: f32, f: &dyn Fn(f32, f32) -> f32) -> V {
    let e = 0.05;
    let (gu, gv) = (f(u + e, v) - f(u - e, v), f(u, v + e) - f(u, v - e));
    let (a, b) = to_world(u + gu, v + gv);
    let (c, d) = to_world(u, v);
    norm([a - c, b - d, 0.0])
}
/// A ray against a standing cylinder of the drive (centre in u, v).
fn cylinder(o: V, d: V, c: (f32, f32), r: f32, z0: f32, z1: f32) -> Option<(f32, V)> {
    let (cx, cy) = to_world(c.0, c.1);
    let (ox, oy) = (o[0] - cx, o[1] - cy);
    let a = d[0] * d[0] + d[1] * d[1];
    let b = 2.0 * (ox * d[0] + oy * d[1]);
    let k = ox * ox + oy * oy - r * r;
    let disc = b * b - 4.0 * a * k;
    if disc < 0.0 || a < 1e-9 || k < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    let z = o[2] + d[2] * t;
    (t > 0.0 && z >= z0 && z <= z1).then(|| (t, norm([ox + d[0] * t, oy + d[1] * t, 0.0])))
}
/// A ray against a lying capsule from a to b (world), radius r.
fn capsule(o: V, d: V, a: V, b: V, r: f32) -> Option<(f32, V)> {
    let (ba, oa) = (sub(b, a), sub(o, a));
    let (baba, bard, baoa, rdoa, oaoa) = (dot(ba, ba), dot(ba, d), dot(ba, oa), dot(d, oa), dot(oa, oa));
    let qa = baba - bard * bard;
    let qb = baba * rdoa - baoa * bard;
    let qc = baba * oaoa - baoa * baoa - r * r * baba;
    let h = qb * qb - qa * qc;
    if h < 0.0 {
        return None;
    }
    let mut t = (-qb - h.sqrt()) / qa;
    let y = baoa + t * bard;
    if y <= 0.0 || y >= baba {
        let oc = if y <= 0.0 { oa } else { sub(o, b) };
        let bq = dot(d, oc);
        let hq = bq * bq - (dot(oc, oc) - r * r);
        if hq < 0.0 {
            return None;
        }
        t = -bq - hq.sqrt();
    }
    if t <= 0.0 {
        return None;
    }
    let pa = sub(add(o, mul(d, t)), a);
    let hh = (dot(pa, ba) / baba).clamp(0.0, 1.0);
    Some((t, norm(sub(pa, mul(ba, hh)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_spins_and_seeks() {
        let l = &crate::look::LOOKS[0];
        let mut d = Hdd::new(320, 208, 2, l);
        assert!(d.area.x % 2 == 0 && d.area.w % 2 == 0 && d.area.h % 2 == 0 && !d.area.empty());
        assert_eq!(d.frame.len(), (d.area.w * d.area.h) as usize);
        let first = d.frame.clone();
        d.draw(0.47);
        assert!(d.frame != first, "it moves");
        for i in 0..200 {
            let x = seek(i as f32 * 0.137);
            assert!((-0.05..=0.95).contains(&x), "{} at {}", x, i);
        }
        let r = |a: f32| {
            let p = arm_point(a, ARM);
            (p.0 - PLATTER.0).hypot(p.1 - PLATTER.1)
        };
        assert!((r(angle_for(TRACKS.0)) - TRACKS.0).abs() < 0.05 && (r(angle_for(TRACKS.1)) - TRACKS.1).abs() < 0.05);
        // the drive's coordinates go there and back
        let (x, y) = to_world(30.0, 20.0);
        let (u, v) = to_drive(x, y);
        assert!((u - 30.0).abs() < 1e-3 && (v - 20.0).abs() < 1e-3);
        if let Some(dir) = std::env::var_os("MB_SHOT") {
            let (w, h) = std::env::var("MB_SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1280), b.parse().unwrap_or(832)))).unwrap_or((1280, 832));
            let mut d = Hdd::new(w, h, 2, l);
            d.draw(2.37);
            crate::png::save(&std::path::Path::new(&dir).join("hdd.png"), &d.picture().px, w, h).unwrap();
        }
    }
}
