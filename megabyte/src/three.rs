//! Three dimensions without a graphics card: textured, lit boxes and discs with
//! a depth buffer; the models of things that hold data; and the screen savers.
use crate::gfx::{luma, mix, Canvas, Color, Rect};
use crate::look::{field_colour, hash, Look};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V(pub f32, pub f32, pub f32);

impl V {
    fn add(self, o: V) -> V {
        V(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    fn times(self, k: f32) -> V {
        V(self.0 * k, self.1 * k, self.2 * k)
    }
    fn dot(self, o: V) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    fn cross(self, o: V) -> V {
        V(self.1 * o.2 - self.2 * o.1, self.2 * o.0 - self.0 * o.2, self.0 * o.1 - self.1 * o.0)
    }
    fn unit(self) -> V {
        self.times(1.0 / self.dot(self).sqrt().max(1e-6))
    }
}

/// Turned about x, y and z, then moved and made larger.
#[derive(Clone, Copy)]
pub struct Place {
    rows: [V; 3],
    size: f32,
    at: V,
}

impl Place {
    pub fn new(turn: V, size: f32, at: V) -> Place {
        let ((a, b), (c, d), (e, f)) = (turn.0.sin_cos(), turn.1.sin_cos(), turn.2.sin_cos());
        let rows = [V(d * f, a * c * f - b * e, b * c * f + a * e), V(d * e, a * c * e + b * f, b * c * e - a * f), V(-c, a * d, b * d)];
        Place { rows, size, at }
    }
    fn turn(&self, v: V) -> V {
        V(self.rows[0].dot(v), self.rows[1].dot(v), self.rows[2].dot(v))
    }
    fn put(&self, v: V) -> V {
        self.turn(v).times(self.size).add(self.at)
    }
}

/// Where a texture has nothing.
const HOLE: Color = 0xff000000;

/// A picture on a face, kept at a few sizes so that far things do not flicker.
pub struct Skin {
    sizes: Vec<(i32, i32, Vec<Color>)>,
}

impl Skin {
    fn new(w: i32, h: i32, paint: impl Fn(&mut Canvas)) -> Skin {
        let mut c = Canvas::new(w, h);
        paint(&mut c);
        let mut sizes = vec![(w, h, c.px)];
        while let Some((w, h, px)) = sizes.last().filter(|(w, h, _)| *w > 7 && *h > 7) {
            let (nw, nh) = (w / 2, h / 2);
            let half = (0..nw * nh)
                .map(|i| {
                    let (x, y) = (i % nw * 2, i / nw * 2);
                    let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| px[((y + b) * w + x + a) as usize]);
                    if four.iter().filter(|p| **p == HOLE).count() > 1 {
                        return HOLE;
                    }
                    let solid = four.iter().find(|p| **p != HOLE).copied().unwrap_or(0);
                    let f = four.map(|p| if p == HOLE { solid } else { p });
                    mix(mix(f[0], f[1], 128), mix(f[2], f[3], 128), 128)
                })
                .collect();
            sizes.push((nw, nh, half));
        }
        Skin { sizes }
    }
    fn plain(c: Color) -> Skin {
        Skin { sizes: vec![(1, 1, vec![c])] }
    }
}

/// A corner: where it is and which place of the texture.
type Corner = (V, f32, f32);

pub struct Scene {
    pub w: i32,
    pub h: i32,
    pub px: Vec<Color>,
    depth: Vec<f32>,
    /// What far things fade into, and from where to where.
    pub fog: (Color, f32, f32),
    /// Pixels to the unit at distance one.
    zoom: f32,
    /// How high the horizon is (0.5 the middle).
    pub level: f32,
    /// This is only a part of a taller picture: how tall that is, and where
    /// this part begins.
    whole: i32,
    off: i32,
    /// Large textures without steps.
    smooth: bool,
}

const NEAR: f32 = 0.12;
const LIGHT: V = V(-0.45, -0.62, -0.64);

impl Scene {
    pub fn new(w: i32, h: i32) -> Scene {
        let (w, h) = (w.max(1), h.max(1));
        Scene { w, h, px: vec![0; (w * h) as usize], depth: vec![0.0; (w * h) as usize], fog: (0, 1e6, 2e6), zoom: h.max(w * 5 / 8) as f32, level: 0.5, whole: h, off: 0, smooth: false }
    }
    pub fn clear(&mut self, back: impl Fn(i32, i32) -> Color) {
        self.depth.fill(0.0);
        for y in 0..self.h {
            for x in 0..self.w {
                self.px[(y * self.w + x) as usize] = back(x, y + self.off);
            }
        }
    }
    fn seen(&self, v: V) -> (f32, f32) {
        (self.w as f32 / 2.0 + v.0 * self.zoom / v.2, self.whole as f32 * self.level + v.1 * self.zoom / v.2 - self.off as f32)
    }
    pub fn dot(&mut self, v: V, size: f32, c: Color) {
        if v.2 > NEAR {
            let (x, y) = self.seen(v);
            let n = (size * self.zoom / v.2).clamp(1.0, 9.0) as i32;
            for (i, j) in (0..n * n).map(|k| (x as i32 + k % n, y as i32 + k / n)) {
                if (0..self.w).contains(&i) && (0..self.h).contains(&j) {
                    let k = (j * self.w + i) as usize;
                    if self.depth[k] < 1.0 / v.2 {
                        self.px[k] = c;
                    }
                }
            }
        }
    }

    /// A flat face with its corners in order; `both` shows its back, too.
    fn face(&mut self, q: &[Corner], skin: &Skin, both: bool, bright: f32) {
        let n = q[1].0.sub(q[0].0).cross(q[2].0.sub(q[0].0)).unit().times(-1.0);
        let from = n.dot(q[0].0);
        if from >= 0.0 && !both {
            return;
        }
        let n = if from > 0.0 { n.times(-1.0) } else { n };
        // light from the upper left, and a shine where it is mirrored
        let eye = q[0].0.unit();
        let lit = n.dot(LIGHT.unit()).max(0.0);
        let mirror = n.times(2.0 * n.dot(LIGHT.unit())).sub(LIGHT.unit());
        let shine = mirror.dot(eye.times(-1.0)).max(0.0).powi(18) * 0.55;
        let light = ((0.5 + 0.62 * lit) * bright * 256.0) as u32;
        let shine = (shine * 200.0) as u32;
        // what is behind the eye is cut off
        let mut cut: Vec<Corner> = Vec::with_capacity(q.len() + 2);
        for (i, a) in q.iter().enumerate() {
            let b = &q[(i + 1) % q.len()];
            if a.0 .2 >= NEAR {
                cut.push(*a);
            }
            if (a.0 .2 >= NEAR) != (b.0 .2 >= NEAR) {
                let t = (NEAR - a.0 .2) / (b.0 .2 - a.0 .2);
                cut.push((a.0.add(b.0.sub(a.0).times(t)), a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t));
            }
        }
        for i in 1..cut.len().saturating_sub(1) {
            self.triangle([cut[0], cut[i], cut[i + 1]], skin, light, shine);
        }
    }

    fn triangle(&mut self, t: [Corner; 3], skin: &Skin, light: u32, shine: u32) {
        let p = t.map(|c| self.seen(c.0));
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        if area.abs() < 0.01 {
            return;
        }
        let low = |f: fn(&(f32, f32)) -> f32| p.iter().map(f).fold(f32::MAX, f32::min);
        let high = |f: fn(&(f32, f32)) -> f32| p.iter().map(f).fold(f32::MIN, f32::max);
        let (y0, y1) = (low(|q| q.1).max(0.0) as i32, high(|q| q.1).min(self.h as f32 - 1.0) as i32);
        let (x0, x1) = (low(|q| q.0).max(0.0) as i32, high(|q| q.0).min(self.w as f32 - 1.0) as i32);
        // 1/z, u/z and v/z are straight on the screen
        let inv = t.map(|c| 1.0 / c.0 .2);
        let k = 1.0 / area;
        let weights = |x: f32, y: f32| {
            let b = ((x - p[0].0) * (p[2].1 - p[0].1) - (y - p[0].1) * (p[2].0 - p[0].0)) * k;
            let c = ((p[1].0 - p[0].0) * (y - p[0].1) - (p[1].1 - p[0].1) * (x - p[0].0)) * k;
            (1.0 - b - c, b, c)
        };
        let (step_b, step_c) = ((p[2].1 - p[0].1) * k, -(p[1].1 - p[0].1) * k);
        // the size of the texture that has about one pixel for one here
        let texels = ((t[1].1 - t[0].1) * (t[2].2 - t[0].2) - (t[1].2 - t[0].2) * (t[2].1 - t[0].1)).abs();
        let mut level = 0;
        while level + 1 < skin.sizes.len() && texels * (skin.sizes[level].0 * skin.sizes[level].1) as f32 > area.abs() * 2.6 {
            level += 1;
        }
        let (tw, th, px) = &skin.sizes[level];
        let (fog, near, far) = self.fog;
        for y in y0..=y1 {
            let (_, b0, c0) = weights(x0 as f32 + 0.5, y as f32 + 0.5);
            let row = (y * self.w) as usize;
            for x in x0..=x1 {
                let d = (x - x0) as f32;
                let (b, c) = (b0 + step_b * d, c0 + step_c * d);
                let a = 1.0 - b - c;
                if a < 0.0 || b < 0.0 || c < 0.0 {
                    continue;
                }
                let i = row + x as usize;
                let z = a * inv[0] + b * inv[1] + c * inv[2];
                if z <= self.depth[i] {
                    continue;
                }
                let u = (a * inv[0] * t[0].1 + b * inv[1] * t[1].1 + c * inv[2] * t[2].1) / z;
                let v = (a * inv[0] * t[0].2 + b * inv[1] * t[1].2 + c * inv[2] * t[2].2) / z;
                let mut col = px[(((v * *th as f32) as i32).clamp(0, th - 1) * tw + ((u * *tw as f32) as i32).clamp(0, tw - 1)) as usize];
                if self.smooth && *tw > 1 && col != HOLE {
                    // between the four points around it
                    let (fu, fv) = (u * *tw as f32 - 0.5, v * *th as f32 - 0.5);
                    let (iu, iv) = (fu.floor(), fv.floor());
                    let get = |a: i32, b: i32| {
                        let q = px[((iv as i32 + b).clamp(0, th - 1) * tw + (iu as i32 + a).clamp(0, tw - 1)) as usize];
                        if q == HOLE { col } else { q }
                    };
                    let (ku, kv) = (((fu - iu) * 256.0) as u32, ((fv - iv) * 256.0) as u32);
                    col = mix(mix(get(0, 0), get(1, 0), ku), mix(get(0, 1), get(1, 1), ku), kv);
                }
                if col == HOLE {
                    continue;
                }
                self.depth[i] = z;
                let ch = |s: u32| ((col >> s & 255) * light >> 8).min(255) << s;
                let mut col = ch(16) | ch(8) | ch(0);
                if shine > 0 {
                    col = mix(col, 0xffffff, shine);
                }
                let far_off = 1.0 / z;
                if far_off > near {
                    col = mix(col, fog, (((far_off - near) / (far - near)).min(1.0) * 256.0) as u32);
                }
                self.px[i] = col;
            }
        }
    }

    /// A box around `mid`, half as large as `half` says; its front, back and rim.
    fn cuboid(&mut self, p: &Place, mid: V, half: V, skins: [&Skin; 3], bright: f32) {
        let V(a, b, c) = half;
        let at = |x: f32, y: f32, z: f32| p.put(mid.add(V(x, y, z)));
        // the corners as the eye sees them from the front (which looks to -z)
        let k = [at(-a, -b, -c), at(a, -b, -c), at(a, b, -c), at(-a, b, -c), at(-a, -b, c), at(a, -b, c), at(a, b, c), at(-a, b, c)];
        for (q, skin) in [([0, 1, 2, 3], 0), ([5, 4, 7, 6], 1), ([4, 5, 1, 0], 2), ([3, 2, 6, 7], 2), ([4, 0, 3, 7], 2), ([1, 5, 6, 2], 2)] {
            let c: [Corner; 4] = std::array::from_fn(|i| (k[q[i]], [0.0, 1.0, 1.0, 0.0][i], [0.0, 0.0, 1.0, 1.0][i]));
            self.face(&c, skins[skin], false, bright);
        }
    }

    pub fn onto(&self, c: &mut Canvas, r: Rect) {
        c.stretch(&self.px, self.w, self.h, r);
    }
}

// --- the models ---------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    Floppy,
    Stick,
    Drive,
    Ssd,
    Disc,
    Cassette,
    Cap,
    Ball,
    Driver,
    Pick,
    Jimmy,
    Spudger,
    Tweezers,
    Opener,
    Cup,
    Bit,
}

struct Skins {
    floppy: Vec<[Skin; 3]>,
    stick: Vec<[Skin; 3]>,
    plug: [Skin; 2],
    drive: [Skin; 3],
    ssd: Vec<[Skin; 3]>,
    card: [Skin; 3],
    chip: [Skin; 2],
    disc: Vec<Skin>,
    cassette: Vec<[Skin; 3]>,
    cap: Vec<[Skin; 3]>,
    balls: Vec<Skin>,
}

const BODIES: [Color; 6] = [0x34406e, 0xd9544d, 0x3f9d6b, 0xf0b33c, 0x7a5cc9, 0x3a3a44];

fn skins() -> &'static Skins {
    static ALL: OnceLock<Skins> = OnceLock::new();
    ALL.get_or_init(|| {
        let label = |c: &mut Canvas, r: Rect, t: &str, ink: Color| {
            let w = crate::gfx::text_width(t);
            c.text(r.x + (r.w - w) / 2, r.y + (r.h - 16) / 2, t, ink);
        };
        let floppy = BODIES
            .iter()
            .map(|body| {
                let front = Skin::new(128, 128, |c| {
                    c.fill(c.all(), *body);
                    c.frame(c.all(), 2, mix(*body, 0xffffff, 60));
                    // the shutter, with its window
                    c.fill(Rect::new(32, 0, 66, 44), mix(*body, 0, 90));
                    c.fill(Rect::new(38, 0, 54, 42), 0xc9ccd6);
                    c.fill(Rect::new(38, 0, 54, 2), 0xeef0f6);
                    c.fill(Rect::new(70, 6, 14, 30), mix(*body, 0, 140));
                    // the label
                    c.fill(Rect::new(14, 56, 100, 72), 0xf4efe2);
                    c.fill(Rect::new(14, 56, 100, 18), mix(*body, 0xffffff, 70));
                    label(c, Rect::new(14, 57, 100, 18), "MEGABYTE", 0xffffff);
                    for i in 0..3 {
                        c.fill(Rect::new(22, 86 + 13 * i, 84 - 18 * (i % 2), 2), 0x9a93a8);
                    }
                    c.fill(Rect::new(4, 114, 7, 8), mix(*body, 0, 170));
                    c.fill(Rect::new(117, 114, 7, 8), mix(*body, 0, 170));
                });
                let back = Skin::new(128, 128, |c| {
                    c.fill(c.all(), mix(*body, 0, 25));
                    c.fill(Rect::new(36, 0, 54, 42), 0xb9bcc8);
                    c.fill(Rect::new(44, 6, 14, 30), mix(*body, 0, 140));
                    c.round(Rect::new(40, 48, 48, 48), 24, mix(*body, 0, 110));
                    c.round(Rect::new(44, 52, 40, 40), 20, 0xc9ccd6);
                    c.fill(Rect::new(58, 66, 12, 12), 0x55586a);
                    c.fill(Rect::new(73, 70, 6, 9), 0x55586a);
                });
                [front, back, Skin::plain(mix(*body, 0, 40))]
            })
            .collect();
        let stick = BODIES
            .iter()
            .enumerate()
            .map(|(i, body)| {
                let side = |logo: bool| {
                    Skin::new(56, 120, |c| {
                        c.fill(c.all(), *body);
                        c.fill(Rect::new(0, 0, 56, 9), mix(*body, 0, 70));
                        c.fill(Rect::new(0, 9, 3, 111), mix(*body, 0xffffff, 60));
                        c.round(Rect::new(20, 100, 16, 14), 6, mix(*body, 0, 150));
                        if logo {
                            c.fill(Rect::new(8, 28, 40, 46), mix(*body, 0xffffff, 215));
                            label(c, Rect::new(8, 32, 40, 18), ["32", "64", "128", "256", "8", "16"][i], *body);
                            label(c, Rect::new(8, 50, 40, 18), "GB", *body);
                            c.round(Rect::new(24, 84, 8, 8), 4, 0x8dff9a);
                        } else {
                            crate::icons::logo(c, 14, 40, 4, [0xffffff, mix(*body, 0xffffff, 150)]);
                        }
                    })
                };
                [side(true), side(false), Skin::plain(mix(*body, 0, 50))]
            })
            .collect();
        let plug = [
            Skin::new(40, 40, |c| {
                c.fill(c.all(), 0xc6c9d4);
                c.frame(c.all(), 1, 0xeef0f6);
                c.fill(Rect::new(8, 12, 8, 9), 0x3c3e4c);
                c.fill(Rect::new(24, 12, 8, 9), 0x3c3e4c);
            }),
            Skin::plain(0x9a9dab),
        ];
        let drive = [
            Skin::new(112, 160, |c| {
                c.fill(c.all(), 0xb7bac6);
                c.frame(c.all(), 3, 0xd9dbe4);
                // the round cover over the platters, the arm's corner
                c.round(Rect::new(8, 6, 96, 96), 48, 0x9497a6);
                c.round(Rect::new(11, 9, 90, 90), 45, 0xcbced8);
                c.round(Rect::new(46, 44, 20, 20), 10, 0x8b8e9d);
                c.round(Rect::new(66, 104, 40, 40), 20, 0x9497a6);
                c.round(Rect::new(69, 107, 34, 34), 17, 0xc2c5d0);
                for (x, y) in [(5, 5), (99, 5), (5, 147), (99, 147), (5, 78), (99, 78)] {
                    c.round(Rect::new(x, y, 8, 8), 4, 0x5b5e6e);
                    c.fill(Rect::new(x + 3, y + 1, 2, 6), 0xd9dbe4);
                }
                c.fill(Rect::new(12, 66, 62, 74), 0xfaf7ee);
                c.fill(Rect::new(12, 66, 62, 18), 0x2f8f83);
                label(c, Rect::new(12, 67, 62, 18), "HARD DISK", 0xffffff);
                label(c, Rect::new(12, 86, 62, 18), "2 TB", 0x2c2436);
                for i in 0..22 {
                    let n = (hash(i, 5) % 3) as i32;
                    c.fill(Rect::new(18 + i * 2 + n / 2, 110, 1 + n / 2, 16), 0x2c2436);
                }
                c.fill(Rect::new(18, 131, 40, 2), 0x9a93a8);
            }),
            Skin::new(112, 160, |c| {
                c.fill(c.all(), 0xa3a6b4);
                c.fill(Rect::new(8, 60, 96, 94), 0x1f6b48);
                c.round(Rect::new(32, 8, 48, 48), 24, 0x8b8e9d);
                c.round(Rect::new(46, 22, 20, 20), 10, 0xc6c9d4);
                for (x, y, w, h) in [(20, 74, 28, 28), (60, 70, 22, 14), (62, 94, 28, 20), (22, 114, 16, 12)] {
                    c.fill(Rect::new(x - 2, y - 2, w + 4, h + 4), 0xb9bcc8);
                    c.fill(Rect::new(x, y, w, h), 0x23232c);
                }
                for i in 0..9 {
                    c.fill(Rect::new(10, 66 + i * 9, 5 + i % 3 * 3, 1), 0x4fae7d);
                    c.fill(Rect::new(20 + i * 8, 146, 5, 8), 0xe6c45a);
                }
            }),
            Skin::plain(0x8f92a1),
        ];
        let ssd = [0x4a63d8, 0xff7a59, 0x3fb68b]
            .iter()
            .map(|tint| {
                let face = |front: bool| {
                    Skin::new(100, 140, |c| {
                        c.fill(c.all(), 0x24242e);
                        c.frame(c.all(), 2, 0x4c4c5c);
                        for (x, y) in [(5, 5), (89, 5), (5, 129), (89, 129)] {
                            c.fill(Rect::new(x, y, 6, 6), 0x8b8e9d);
                        }
                        if front {
                            c.fill(Rect::new(14, 22, 72, 62), *tint);
                            for i in 0..14 {
                                c.fill(Rect::new(14 + i, 84 - 2 * i, 72 - i, 2), mix(*tint, 0x24242e, 150));
                            }
                            let ink = if luma(*tint) > 130 { 0x14141a } else { 0xffffff };
                            c.text_big(26, 26, "SSD", ink, 2);
                            label(c, Rect::new(14, 92, 72, 18), "1 TB", 0xffffff);
                            c.fill(Rect::new(30, 114, 40, 2), *tint);
                        } else {
                            c.fill(Rect::new(14, 30, 72, 80), 0xeceae2);
                            for i in 0..6 {
                                c.fill(Rect::new(20, 38 + i * 10, 58 - (hash(i, 8) % 26) as i32, 2), 0x6c6880);
                            }
                            c.fill(Rect::new(58, 84, 20, 20), 0x24242e);
                            c.fill(Rect::new(62, 88, 6, 6), 0xeceae2);
                        }
                    })
                };
                [face(true), face(false), Skin::plain(0x3a3a48)]
            })
            .collect();
        let board = |front: bool| {
            Skin::new(44, 160, |c| {
                c.fill(c.all(), 0x175e8a);
                for i in 0..12 {
                    c.fill(Rect::new(3 + (hash(i, 3) % 8) as i32, 14 + i * 12, 12 + (hash(i, 4) % 20) as i32, 1), 0x4a9cc9);
                    c.fill(Rect::new(3 + i * 3 + if i > 7 { 4 } else { 0 }, 150, 2, 10), 0xe6c45a);
                }
                c.round(Rect::new(17, -5, 10, 10), 5, if front { HOLE } else { 0xe6c45a });
            })
        };
        let card = [board(true), board(false), Skin::plain(0x10435f)];
        let chip = [
            Skin::new(36, 40, |c| {
                c.fill(c.all(), 0x26262f);
                c.fill(Rect::new(4, 4, 4, 4), 0x9a93a8);
                c.fill(Rect::new(6, 18, 24, 2), 0x8b8e9d);
                c.fill(Rect::new(6, 24, 16, 2), 0x8b8e9d);
            }),
            Skin::plain(0x1a1a22),
        ];
        // discs: the shining side with its rainbow, and printed ones
        let ring = |c: &mut Canvas, paint: &dyn Fn(f32, f32) -> Color| {
            for y in 0..128 {
                for x in 0..128 {
                    let (dx, dy) = (x as f32 - 63.5, y as f32 - 63.5);
                    let r = (dx * dx + dy * dy).sqrt();
                    let p = if !(8.0..=63.4).contains(&r) { HOLE } else if r < 14.0 { 0xdfe6ee } else if r < 21.0 { 0xb4bccb } else { paint(r, dy.atan2(dx)) };
                    c.put(x, y, p);
                }
            }
        };
        let mut disc = vec![Skin::new(128, 128, |c| {
            ring(c, &|r, a| {
                let hue = ((r * 11.0 + a * 60.0) as i32).rem_euclid(512);
                let beam = ((a * 2.0).cos().max(0.0).powi(3) * 190.0) as u32;
                let base = if (r as i32) % 6 == 0 { 0xc0c6d4 } else { 0xd4d9e4 };
                if r > 61.0 { 0xeef2f8 } else { mix(base, field_colour(hue, 512, 40, 100), beam) }
            })
        })];
        for tint in [0xe0609f, 0x2fb3c9, 0xf5c542] {
            disc.push(Skin::new(128, 128, |c| {
                ring(c, &|r, a| if r > 61.0 { 0xeef2f8 } else if (a.sin() * r) as i32 / 7 % 3 == 0 && a > 0.0 { mix(tint, 0xffffff, 130) } else { tint });
                c.text(43, 24, "MUSIC", 0x1b1726);
            }));
        }
        let cassette = [0xe0609f, 0x2fb3c9, 0xf5c542, 0xff7a59]
            .iter()
            .map(|tint| {
                let side = |n: &str| {
                    Skin::new(144, 92, |c| {
                        c.fill(c.all(), 0x2c2c36);
                        c.frame(c.all(), 2, 0x4c4c5c);
                        c.fill(Rect::new(10, 8, 124, 58), 0xf4efe2);
                        c.fill(Rect::new(10, 26, 124, 26), *tint);
                        label(c, Rect::new(10, 8, 124, 18), "MY MIX", 0x2c2436);
                        c.text(14, 9, n, 0x2c2436);
                        c.round(Rect::new(30, 28, 84, 22), 10, 0x24242e);
                        for x in [37, 91] {
                            c.round(Rect::new(x, 30, 18, 18), 9, 0xe6e2ee);
                            c.round(Rect::new(x + 5, 35, 8, 8), 4, 0x24242e);
                        }
                        c.fill(Rect::new(60, 34, 24, 10), 0x5c4636);
                        for i in 0..11 {
                            c.fill(Rect::new(28 - i, 76 + i, 88 + 2 * i, 1), 0x3e3e4c);
                        }
                        for x in [40, 68, 98] {
                            c.round(Rect::new(x, 79, 8, 8), 4, 0x16161c);
                        }
                    })
                };
                [side("A"), side("B"), Skin::plain(0x24242e)]
            })
            .collect();
        let cap = "QWERTASDFGMB1234?!@#".chars().enumerate()
            .map(|(i, ch)| {
                let body = [0xeceae2, 0xeceae2, 0xd8d3e6, 0xff7a59, 0x4a86f0][i % 5];
                let ink = if luma(body) > 170 { 0x2c2436 } else { 0xffffff };
                [
                    Skin::new(64, 64, |c| {
                        c.fill(c.all(), mix(body, 0, 28));
                        c.round(Rect::new(6, 4, 52, 52), 8, body);
                        c.text_big(16, 10, &ch.to_string(), ink, 2);
                    }),
                    Skin::plain(mix(body, 0, 150)),
                    Skin::plain(mix(body, 0, 60)),
                ]
            })
            .collect();
        // maps of the balls: all around, and from the upper to the lower end
        let balls = (0..crate::sport::BALLS)
            .map(|k| {
                Skin::new(320, 160, |c| {
                    for j in 0..160 {
                        for i in 0..320 {
                            let (a, b) = ((i as f32 + 0.5) / 320.0 * std::f32::consts::TAU, (j as f32 + 0.5) / 160.0 * std::f32::consts::PI);
                            c.px[(j * 320 + i) as usize] = crate::sport::ball_colour(k, (a.cos() * b.sin(), -b.cos(), a.sin() * b.sin()));
                        }
                    }
                })
            })
            .collect();
        Skins { balls, cassette, cap, floppy, stick, plug, drive, ssd, card, chip, disc }
    })
}

/// Draw one: `n` chooses its colour.
fn thing(s: &mut Scene, what: Thing, n: u32, p: &Place, bright: f32) {
    let k = skins();
    let three = |v: &'static [Skin; 3]| [&v[0], &v[1], &v[2]];
    let pick = |len: usize| n as usize % len;
    match what {
        Thing::Floppy => s.cuboid(p, V::default(), V(0.62, 0.64, 0.035), three(&k.floppy[pick(6)]), bright),
        Thing::Stick => {
            s.cuboid(p, V(0.0, 0.16, 0.0), V(0.3, 0.64, 0.12), three(&k.stick[pick(6)]), bright);
            s.cuboid(p, V(0.0, -0.72, 0.0), V(0.21, 0.24, 0.07), [&k.plug[0], &k.plug[0], &k.plug[1]], bright);
        }
        Thing::Drive => s.cuboid(p, V::default(), V(0.56, 0.8, 0.14), three(&k.drive), bright),
        Thing::Ssd if n % 4 == 3 => {
            s.cuboid(p, V::default(), V(0.21, 0.76, 0.016), three(&k.card), bright);
            for y in [-0.42, 0.02, 0.44] {
                s.cuboid(p, V(0.0, y, -0.035), V(0.16, if y > 0.3 { 0.13 } else { 0.18 }, 0.025), [&k.chip[0], &k.chip[1], &k.chip[1]], bright);
            }
        }
        Thing::Ssd => s.cuboid(p, V::default(), V(0.5, 0.7, 0.05), three(&k.ssd[pick(3)]), bright),
        Thing::Cassette => s.cuboid(p, V::default(), V(0.78, 0.5, 0.07), three(&k.cassette[pick(4)]), bright),
        Thing::Cap => {
            let v = &k.cap[pick(k.cap.len())];
            s.cuboid(p, V(0.0, 0.0, 0.1), V(0.46, 0.46, 0.14), [&v[2], &v[1], &v[2]], bright);
            s.cuboid(p, V(0.0, 0.0, -0.12), V(0.38, 0.38, 0.09), three(v), bright);
        }
        Thing::Ball => {
            let i = pick(k.balls.len());
            s.globe(p, [0.62, 0.66, 0.4, 0.42, 0.6, 0.68, 0.62, 0.34][i], &k.balls[i], bright);
        }
        Thing::Driver | Thing::Pick | Thing::Jimmy | Thing::Spudger | Thing::Tweezers | Thing::Opener | Thing::Cup | Thing::Bit => tool(s, what, n, p, bright),
        Thing::Disc => {
            // two sides a hair apart, and the edge between them
            let r = 0.7;
            for (z, skin) in [(-0.008, &k.disc[0]), (0.008, &k.disc[pick(k.disc.len())])] {
                let x = if z < 0.0 { r } else { -r };
                let c = [(-x, -r), (x, -r), (x, r), (-x, r)].map(|(x, y)| p.put(V(x, y, z)));
                let q: [Corner; 4] = std::array::from_fn(|i| (c[i], [0.0, 1.0, 1.0, 0.0][i], [0.0, 0.0, 1.0, 1.0][i]));
                s.face(&q, skin, false, bright * 1.08);
            }
        }
    }
}

/// The handles.
const GRIPS: [Color; 6] = [0x2f6fd0, 0xe0483c, 0x2f9e68, 0xf0a828, 0x7a52c8, 0x30343e];
const STEEL: Color = 0xc4cad4;

/// What one opens a telephone or a computer with. They stand upright, the end
/// that works at the top (y is down).
fn tool(s: &mut Scene, what: Thing, n: u32, p: &Place, bright: f32) {
    let grip = GRIPS[n as usize % GRIPS.len()];
    let dark = mix(grip, 0, 110);
    match what {
        Thing::Driver => {
            // a cap that turns by itself, a ribbed handle, a thin shaft
            let long = 0.55 + 0.25 * ((n >> 5) % 3) as f32 * 0.5;
            s.lathe(p, V::default(), &[(-0.18 - long, 0.0, STEEL), (-0.16 - long, 0.022, STEEL), (-0.06 - long, 0.045, STEEL), (-0.2, 0.045, 0x9aa2b0), (-0.2, 0.09, dark), (-0.12, 0.115, grip),
                (0.02, 0.105, dark), (0.06, 0.125, grip), (0.2, 0.105, dark), (0.24, 0.125, grip), (0.40, 0.105, dark), (0.44, 0.125, grip), (0.62, 0.115, dark), (0.66, 0.08, STEEL), (0.70, 0.13, 0xe8ecf2), (0.78, 0.13, 0xe8ecf2), (0.80, 0.0, 0)], 12, bright);
        }
        Thing::Pick => {
            // three round corners
            let mut line = vec![];
            for k in 0..3 {
                let a = std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 3.0;
                let (cx, cy) = (0.30 * a.cos(), 0.30 * a.sin());
                for i in -3..=3 {
                    let b = a + i as f32 * 0.33;
                    line.push((cx + 0.17 * b.cos(), cy + 0.17 * b.sin()));
                }
            }
            let blue = [0x3f8ff0, 0x4fb0f4, 0xf08a3c, 0x54c88a][n as usize % 4];
            s.plate(p, &line, 0.0, 0.014, blue, mix(blue, 0xffffff, 110), bright * 1.05);
        }
        Thing::Jimmy => {
            // a thin, wide blade in a wrapped handle
            s.plate(p, &[(-0.13, -0.05), (-0.15, -0.62), (-0.11, -0.80), (0.0, -0.86), (0.11, -0.80), (0.15, -0.62), (0.13, -0.05)], 0.0, 0.010, STEEL, 0xf0f4fa, bright * 1.05);
            s.cuboid(p, V(0.0, 0.38, 0.0), V(0.12, 0.44, 0.045), [&Skin::plain(0x24272f), &Skin::plain(0x24272f), &Skin::plain(0x343842)], bright);
            for i in 0..5 {
                s.cuboid(p, V(0.0, 0.06 + i as f32 * 0.16, 0.0), V(0.128, 0.03, 0.054), [&Skin::plain(grip), &Skin::plain(grip), &Skin::plain(dark)], bright);
            }
            s.plate(p, &[(-0.10, 0.80), (-0.09, 0.98), (0.0, 1.04), (0.09, 0.98), (0.10, 0.80)], 0.0, 0.010, STEEL, 0xf0f4fa, bright);
        }
        Thing::Spudger => {
            let (body, rim) = (0x23252c, 0x3c404a);
            s.cuboid(p, V(0.0, 0.1, 0.0), V(0.062, 0.62, 0.052), [&Skin::plain(body), &Skin::plain(body), &Skin::plain(rim)], bright * 1.15);
            // a point at one end, a flat hook at the other
            s.lathe(p, V::default(), &[(-0.96, 0.0, rim), (-0.90, 0.022, body), (-0.52, 0.072, body), (-0.50, 0.0, 0)], 8, bright * 1.15);
            s.plate(p, &[(-0.062, 0.70), (-0.085, 0.92), (-0.03, 0.96), (-0.02, 0.86), (0.075, 0.90), (0.062, 0.70)], 0.0, 0.018, body, rim, bright * 1.15);
        }
        Thing::Tweezers => {
            for side in [-1.0f32, 1.0] {
                let q = |x: f32, y: f32| (x * side, y);
                let (skin, rim) = (0x2b2e38, 0x565c6a);
                s.plate(p, &[q(0.0, 0.85), q(0.05, 0.85), q(0.15, 0.1), q(0.10, 0.1), q(0.0, 0.70)], 0.0, 0.05, skin, rim, bright * 1.1);
                s.plate(p, &[q(0.10, 0.1), q(0.15, 0.1), q(0.045, -0.62), q(0.02, -0.62)], 0.0, 0.035, skin, rim, bright * 1.1);
                s.plate(p, &[q(0.018, -0.62), q(0.045, -0.62), q(0.012, -0.94), q(0.004, -0.94)], 0.0, 0.016, STEEL, 0xf0f4fa, bright);
            }
            s.cuboid(p, V(0.0, 0.74, 0.0), V(0.05, 0.1, 0.053), [&Skin::plain(grip), &Skin::plain(grip), &Skin::plain(dark)], bright);
        }
        Thing::Opener => {
            // of plastic: flat at both ends, one of them bent
            let (body, rim) = ([0x3f8ff0, 0x2fa8c8, 0xf08a3c][n as usize % 3], 0xe8f0fa);
            s.cuboid(p, V(0.0, 0.0, 0.0), V(0.095, 0.5, 0.05), [&Skin::plain(body), &Skin::plain(body), &Skin::plain(mix(body, 0, 70))], bright);
            s.plate(p, &[(-0.095, -0.5), (-0.12, -0.80), (0.12, -0.80), (0.095, -0.5)], 0.0, 0.016, body, rim, bright);
            s.plate(p, &[(-0.095, 0.5), (-0.10, 0.74), (-0.03, 0.80), (0.10, 0.70), (0.095, 0.5)], 0.02, 0.018, mix(body, 0xffffff, 30), rim, bright);
        }
        Thing::Cup => {
            // a sucker with a ring to pull
            let red = [0xd23c40, 0x30343e, 0x2f6fd0][n as usize % 3];
            s.lathe(p, V::default(), &[(-0.44, 0.0, mix(red, 0, 90)), (-0.44, 0.40, mix(red, 0, 90)), (-0.36, 0.41, red), (-0.24, 0.24, red), (-0.14, 0.10, red), (0.02, 0.085, red), (0.03, 0.0, 0)], 18, bright);
            for i in 0..14 {
                let a = i as f32 / 14.0 * std::f32::consts::TAU;
                let own = Place::new(V(0.0, 0.0, a), 1.0, V::default());
                let place = Place { rows: std::array::from_fn(|k| V(p.rows[k].dot(own.turn(V(1.0, 0.0, 0.0))), p.rows[k].dot(own.turn(V(0.0, 1.0, 0.0))), p.rows[k].dot(own.turn(V(0.0, 0.0, 1.0))))), size: p.size, at: p.put(V(0.22 * a.cos(), 0.22 + 0.22 * a.sin(), 0.0)) };
                s.cuboid(&place, V::default(), V(0.026, 0.055, 0.026), [&Skin::plain(STEEL), &Skin::plain(STEEL), &Skin::plain(0x9aa2b0)], bright);
            }
        }
        _ => {
            // a bit: six sides, a groove, a small star
            s.lathe(p, V::default(), &[(-0.36, 0.0, STEEL), (-0.35, 0.05, STEEL), (-0.16, 0.06, 0xaab2c0), (-0.06, 0.13, 0x8a92a0), (0.1, 0.13, grip), (0.16, 0.13, 0x8a92a0), (0.34, 0.13, 0x8a92a0), (0.36, 0.0, 0)], 6, bright);
        }
    }
}

/// What the roll has in its pockets, from the left, and how large.
const ROLL: [(Thing, u32, f32); 13] = [
    (Thing::Driver, 0, 0.78), (Thing::Driver, 1 + 32, 0.82), (Thing::Driver, 2 + 64, 0.86), (Thing::Driver, 3 + 32, 0.82), (Thing::Driver, 4, 0.78), (Thing::Spudger, 0, 0.92), (Thing::Jimmy, 5, 0.86),
    (Thing::Opener, 0, 0.84), (Thing::Opener, 2, 0.84), (Thing::Tweezers, 1, 0.88), (Thing::Pick, 0, 0.78), (Thing::Pick, 2, 0.78), (Thing::Cup, 0, 0.86),
];

/// A roll of cloth lies open on the bench, with a tool in every pocket. One
/// after the other comes out, turns around and goes back.
fn toolroll(s: &mut Scene, t: f32, l: &Look) {
    // the bench: boards, darker at the edges
    let bench = mix(mix(l.hills[1], 0x6a4a30, 120), 0x140e0a, 60);
    let (w, h) = (s.w as f32, s.whole as f32);
    s.fog = (0, 90.0, 99.0);
    let unit = h / 900.0;
    s.clear(|x, y| {
        let (u, v) = (x as f32 / unit, y as f32 / unit);
        let board = (v / 150.0).floor();
        let grain = crate::fine::cloud(u * 0.004 + board * 7.3, v * 0.09, 601, 4);
        let seam = (v - board * 150.0).min(150.0 - (v - board * 150.0));
        let p = crate::fine::blend(mix(bench, 0, 80), mix(bench, 0xffe0b0, 46), grain);
        let p = crate::fine::blend(p, 0, 0.55 * crate::fine::rise(3.0, 0.5, seam));
        let d = ((x as f32 / w - 0.5).powi(2) + (y as f32 / h - 0.45).powi(2)) * 1.5;
        crate::fine::blend(p, 0, d.min(0.7))
    });
    let sway = V(0.40 + 0.03 * (t * 0.23).sin(), 0.05 * (t * 0.17).sin(), 0.02 * (t * 0.13).sin());
    // (as far away as it takes to see all of it)
    let far = 13.6 * s.zoom / s.w as f32;
    let all = Place::new(sway, 1.0, V(0.0, 0.12, far));
    let cloth = mix(l.accent, 0x2a2c38, 176);
    let (light, deep) = (mix(cloth, 0xffffff, 34), mix(cloth, 0, 70));
    // woven, with a seam around it
    let weave = |c: &mut Canvas, base: Color| {
        for y in 0..c.h {
            for x in 0..c.w {
                let k = hash(x, y) % 24;
                let p = if (x + y) & 1 == 0 { mix(base, 0xffffff, 10 + k / 2) } else { mix(base, 0, 18 + k) };
                c.px[(y * c.w + x) as usize] = p;
            }
        }
    };
    let seam = |c: &mut Canvas, y: i32| (0..c.w / 9).for_each(|i| c.fill(Rect::new(i * 9 + 2, y, 5, 2), mix(l.glow, cloth, 60)));
    type Kept = std::cell::RefCell<Option<(Color, [Skin; 3])>>;
    thread_local!(static CLOTH: Kept = const { std::cell::RefCell::new(None) });
    CLOTH.with(|k| {
        let mut k = k.borrow_mut();
        if k.as_ref().is_none_or(|(c, _)| *c != cloth) {
            *k = Some((cloth, [
                Skin::new(1040, 400, |c| {
                    weave(c, cloth);
                    seam(c, 8);
                    seam(c, c.h - 10);
                }),
                // the pockets: one large piece, sewn on between the tools
                Skin::new(80, 150, |c| {
                    weave(c, light);
                    c.fill(Rect::new(0, 0, c.w, 9), l.accent);
                    c.fill(Rect::new(0, 9, c.w, 3), deep);
                    for x in [0, 77] {
                        c.fill(Rect::new(x, 12, 3, c.h), deep);
                    }
                    (0..c.h / 9).for_each(|j| c.fill(Rect::new(4, 14 + j * 9, 1, 5), l.glow));
                    seam(c, c.h - 8);
                }),
                Skin::plain(deep),
            ]));
        }
        let Some((_, skins)) = &*k else { return };
        let half = 5.6;
        // its shadow, the cloth, the rolled ends
        s.cuboid(&all, V(0.10, 0.12, 0.20), V(half + 0.35, 1.95, 0.02), [&Skin::plain(mix(bench, 0, 170)), &Skin::plain(0), &Skin::plain(0)], 0.9);
        s.cuboid(&all, V(0.0, 0.0, 0.12), V(half, 1.85, 0.05), [&skins[0], &skins[2], &skins[2]], 1.02);
        for side in [-1.0f32, 1.0] {
            s.lathe(&all, V(side * (half + 0.12), 0.0, 0.0), &[(-1.86, 0.0, deep), (-1.86, 0.24, light), (-0.35, 0.24, 0x3a2a20), (-0.15, 0.255, light), (0.95, 0.24, 0x3a2a20), (1.15, 0.255, light), (1.86, 0.24, deep), (1.87, 0.0, 0)], 16, 1.0);
        }
        // which one is out
        const EACH: f32 = 5.0;
        let turn = (t / EACH) as usize;
        let out = turn * 5 % ROLL.len();
        let f = (t / EACH).fract();
        let up = if t <= 0.0 { 0.0 } else { crate::fine::soft((f * 4.5).min((1.0 - f) * 4.5).clamp(0.0, 1.0)) };
        for (i, (what, n, size)) in ROLL.iter().enumerate() {
            let x = (i as f32 + 0.5) / ROLL.len() as f32 * 2.0 * half - half;
            let lift = if i == out { up } else { 0.0 };
            // (picks and the sucker sit higher, or nobody would see them)
            let y = match what { Thing::Pick => 0.12, Thing::Cup => 0.16, _ => 0.42 };
            let spin = if i == out { crate::fine::soft(((f - 0.2) / 0.6).clamp(0.0, 1.0)) * std::f32::consts::TAU * 2.0 } else { 0.0 };
            let own = Place::new(V(0.0, spin, 0.06 * (part(i as u32, 611) - 0.5) + lift * 0.35), 1.0, V::default());
            let p = Place {
                rows: std::array::from_fn(|k| V(all.rows[k].dot(own.turn(V(1.0, 0.0, 0.0))), all.rows[k].dot(own.turn(V(0.0, 1.0, 0.0))), all.rows[k].dot(own.turn(V(0.0, 0.0, 1.0))))),
                size: size * 1.45 * (1.0 + 0.12 * lift),
                // (those at the ends come towards the middle, or one would not see all of them)
                at: all.put(V(x * (1.0 - 0.3 * lift), y - 1.75 * lift, -0.10 - 1.5 * lift)),
            };
            thing(s, *what, *n, &p, 1.08);
        }
        // the pockets lie over their lower ends
        // (one by one: a long one's picture would lean)
        for i in 0..13 {
            let wide = half / 13.0;
            s.cuboid(&all, V(wide * (2 * i + 1) as f32 - half, 1.08, -0.34), V(wide, 0.77, 0.03), [&skins[1], &skins[2], &skins[2]], 1.04);
        }
        // a strap with a buckle
        s.cuboid(&all, V(half - 0.55, -1.45, 0.02), V(0.75, 0.10, 0.03), [&Skin::plain(0x5a3c28), &Skin::plain(0), &Skin::plain(0x3a2618)], 1.0);
        s.cuboid(&all, V(half - 1.15, -1.45, -0.02), V(0.13, 0.17, 0.02), [&Skin::plain(STEEL), &Skin::plain(0), &Skin::plain(0x8a92a0)], 1.1);
    });
}

fn part(i: u32, seed: i32) -> f32 {
    (hash(i as i32, seed) & 0xffff) as f32 / 65536.0
}

/// What flies in the saver or wallpaper of this name.
fn kinds(name: &str) -> Option<&'static [Thing]> {
    use Thing::*;
    Some(match name {
        "floppies" => &[Floppy],
        "sticks" => &[Stick],
        "drives" => &[Drive],
        "ssds" => &[Ssd],
        "discs" => &[Disc],
        "cassettes" => &[Cassette],
        "keys" => &[Cap],
        "balls" => &[Ball],
        "tools" => &[Driver, Spudger, Pick, Jimmy, Driver, Tweezers, Opener, Cup, Driver, Bit, Pick],
        "gadgets" => &[Floppy, Stick, Drive, Ssd, Disc, Cassette],
        _ => return None,
    })
}

/// A picture of them for the desktop: spread evenly, large and small. Fine
/// ones are drawn twice as large and made smaller, for smooth edges.
pub fn still(name: &str, back: &Canvas, l: &Look, smooth: bool) -> Option<Canvas> {
    let what = kinds(name)?;
    if smooth {
        return Some(crisp(back.w, back.h, &|s| spread(s, what, l, &|x, y| back.px[(y / 2 * back.w + x / 2) as usize])));
    }
    let mut s = Scene::new(back.w, back.h);
    spread(&mut s, what, l, &|x, y| back.px[(y * back.w + x) as usize]);
    let mut out = Canvas::new(back.w, back.h);
    out.px = s.px;
    Some(out)
}

/// A picture with smooth edges: drawn twice as large, in strips (all of a
/// large screen at once would take too much memory), and made smaller.
fn crisp(w: i32, h: i32, draw: &dyn Fn(&mut Scene)) -> Canvas {
    let mut out = Canvas::new(w, h);
    let strip = 320;
    for y0 in (0..h).step_by(strip as usize) {
        let n = strip.min(h - y0);
        let mut s = Scene::new(w * 2, n * 2);
        (s.whole, s.off, s.smooth) = (h * 2, y0 * 2, true);
        s.zoom = (h * 2).max(w * 2 * 5 / 8) as f32;
        draw(&mut s);
        for y in 0..n {
            for x in 0..w {
                let at = |a: i32, b: i32| s.px[((y * 2 + b) * s.w + x * 2 + a) as usize];
                out.px[((y0 + y) * w + x) as usize] = mix(mix(at(0, 0), at(1, 0), 128), mix(at(0, 1), at(1, 1), 128), 128);
            }
        }
    }
    out
}

/// One moment of a saver as a wallpaper.
pub fn moment(name: &str, l: &Look, w: i32, h: i32) -> Option<Canvas> {
    Some(match name {
        "toolroll" => crisp(w, h, &|s| toolroll(s, 0.0, l)),
        _ => {
            let what = kinds(name)?;
            let (a, b, h2) = (l.sky[0], l.sky[2], h * 2);
            crisp(w, h, &|s| spread(s, what, l, &|_, y| mix(a, b, (y * 256 / h2.max(1)) as u32)))
        }
    })
}

fn spread(s: &mut Scene, what: &[Thing], l: &Look, back: &dyn Fn(i32, i32) -> Color) {
    s.fog = (mix(l.sky[0], l.sky[1], 128), 5.0, 17.0);
    s.clear(back);
    let (cols, rows) = (6, 4);
    let half = V(s.w as f32 / s.zoom / 2.0, s.whole as f32 / s.zoom / 2.0, 0.0);
    for i in 0..cols * rows {
        let far = 4.2 + 8.5 * part(i, 61).powi(2);
        let x = ((i % cols) as f32 + 0.15 + 0.7 * part(i, 62)) / cols as f32 * 2.0 - 1.0;
        let y = ((i / cols) as f32 + 0.15 + 0.7 * part(i, 63)) / rows as f32 * 2.0 - 1.0;
        let turn = V(-0.7 + 1.4 * part(i, 64), -0.8 + 1.6 * part(i, 65), -0.9 + 1.8 * part(i, 66));
        let p = Place::new(turn, 1.0, V(x * half.0 * far, y * half.1 * far, far));
        thing(s, what[i as usize % what.len()], if what.len() == 1 { i * 3 } else { hash(i as i32, 67) }, &p, 1.0);
    }
}

pub const SAVERS: [(&str, &str); 27] = [
    ("random", "Surprise me"),
    ("hdd", "Open hard drive"),
    ("gadgets", "Everything flies"),
    ("tools", "Tools"),
    ("toolroll", "Tool roll"),
    ("balls", "Sports balls"),
    ("soccer", "Soccer match"),
    ("tennis", "Tennis match"),
    ("swimming", "Swimming race"),
    ("floppies", "Floppy disks"),
    ("sticks", "Flash drives"),
    ("drives", "Hard drives"),
    ("ssds", "SSDs"),
    ("discs", "Discs"),
    ("cassettes", "Cassettes"),
    ("keys", "Keyboard keys"),
    ("city", "Night flight"),
    ("aquarium", "Aquarium"),
    ("balloons", "Balloons"),
    ("fireworks", "Fireworks"),
    ("tunnel", "Tunnel"),
    ("planets", "Planets"),
    ("clock", "Clock"),
    ("photos", "Your photos"),
    ("starfield", "Stars"),
    ("lines", "Knot"),
    ("logo", "Blocks"),
];

pub struct Saver {
    name: &'static str,
    since: Instant,
    look: Look,
    scene: Scene,
    /// Pixels of the screen for one of the picture (slow computers: more).
    grain: i32,
    slow: u32,
    next: Instant,
    /// Pictures of one's own: what there is, and the ones decoded beside.
    photos: Vec<std::path::PathBuf>,
    shown: Option<(usize, crate::natives::Picture)>,
    coming: Option<(usize, std::sync::mpsc::Receiver<Option<crate::natives::Picture>>)>,
    /// The open hard drive (hdd.rs), and the one being painted.
    hdd: Option<Box<crate::hdd::Hdd>>,
    hdd_coming: Option<std::sync::mpsc::Receiver<Box<crate::hdd::Hdd>>>,
}

impl Saver {
    pub fn new(name: &str, l: &Look) -> Saver {
        let mut name = SAVERS.iter().find(|s| s.0 == name).map_or("gadgets", |s| s.0);
        if name == "random" {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() / 1000);
            // (not the photos: there may be none)
            let v: Vec<&str> = SAVERS[1..].iter().map(|s| s.0).filter(|s| *s != "photos").collect();
            name = v[t as usize % v.len()];
        }
        Saver { name, since: Instant::now(), look: *l, scene: Scene::new(1, 1), grain: 1, slow: 0, next: Instant::now(), photos: if name == "photos" { photos() } else { vec![] }, shown: None, coming: None, hdd: None, hdd_coming: None }
    }

    /// Time for the next picture?
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let due = now >= self.next;
        if due {
            self.next = now + Duration::from_millis(33);
        }
        due
    }

    pub fn draw(&mut self, c: &mut Canvas, r: Rect) {
        let t = self.since.elapsed().as_secs_f32();
        if self.name == "photos" {
            return self.draw_photo(c, r, t);
        }
        if self.name == "hdd" {
            return self.draw_hdd(c, r, t);
        }
        let began = Instant::now();
        let (w, h) = ((r.w / self.grain).max(1), (r.h / self.grain).max(1));
        if (self.scene.w, self.scene.h) != (w, h) {
            self.scene = Scene::new(w, h);
        }
        paint(&mut self.scene, self.name, t, &self.look);
        self.scene.onto(c, r);
        // (too much for this computer: larger pixels)
        self.slow = if began.elapsed() > Duration::from_millis(28) { self.slow + 1 } else { 0 };
        if self.slow > 8 && self.grain < 4 {
            self.grain += 1;
            self.slow = 0;
        }
    }
}

impl Saver {
    /// The open hard drive, in all the screen's pixels (painted aside first).
    fn draw_hdd(&mut self, c: &mut Canvas, r: Rect, t: f32) {
        let k = crate::xapp::sharp_k();
        let (w, h) = (r.w * k, r.h * k);
        if let Some(d) = self.hdd_coming.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.hdd = Some(d);
            self.hdd_coming = None;
        }
        match &mut self.hdd {
            Some(d) if (d.w, d.h) == (w, h) => {
                d.draw(t);
                let a = d.area;
                let inner = Rect::new(r.x + a.x / k, r.y + a.y / k, a.w / k, a.h / k);
                if k > 1 {
                    crate::xapp::sharp(c, &d.base.px, (w, h), r, k);
                    crate::xapp::sharp(c, &d.frame, (a.w, a.h), inner, k);
                } else {
                    c.blit(&d.base.px, w, h, r.x, r.y);
                    c.blit(&d.frame, a.w, a.h, inner.x, inner.y);
                }
            }
            _ => {
                // (the desk's colour while it is painted)
                c.fill(r, 0x6a4f33);
                if self.hdd_coming.is_none() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let look = self.look;
                    std::thread::spawn(move || tx.send(Box::new(crate::hdd::Hdd::new(w, h, k, &look))));
                    self.hdd_coming = Some(rx);
                }
            }
        }
    }
}

/// The pictures in the folder Pictures, in any order.
fn photos() -> Vec<std::path::PathBuf> {
    fn walk(d: &std::path::Path, deep: u32, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            if name.starts_with('.') || out.len() > 3000 {
                continue;
            }
            if p.is_dir() {
                if deep > 0 {
                    walk(&p, deep - 1, out);
                }
            } else if crate::icons::file_kind(&name, false) == "image" && !name.starts_with("Screenshot-") {
                out.push(p);
            }
        }
    }
    let mut v = vec![];
    walk(&crate::look::home().join("Pictures"), 2, &mut v);
    crate::games::Dice::new().shuffle(&mut v);
    v
}

impl Saver {
    /// One after another, each moving slowly.
    fn draw_photo(&mut self, c: &mut Canvas, r: Rect, t: f32) {
        c.fill(r, 0x05040c);
        if self.photos.is_empty() {
            let y = r.y + r.h / 2 + ((t * 0.5).sin() * r.h as f32 * 0.2) as i32;
            c.text_center(Rect::new(r.x, y, r.w, 18), "Put photos into your folder Pictures", 0xd8d3e6);
            return;
        }
        let each = 8.0;
        let want = (t / each) as usize;
        if let Some((n, p)) = self.coming.as_ref().and_then(|(n, rx)| rx.try_recv().ok().map(|p| (*n, p))) {
            self.coming = None;
            // (one that cannot be read is left out)
            match p {
                Some(p) => self.shown = Some((n, p)),
                None if self.photos.len() > 1 => { self.photos.remove(n % self.photos.len()); }
                None => self.photos.clear(),
            }
        }
        if self.coming.is_none() && !self.photos.is_empty() && self.shown.as_ref().map(|s| s.0) != Some(want) {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = self.photos[want % self.photos.len()].clone();
            std::thread::spawn(move || tx.send(crate::natives::decode(&p, 1920, 1200)));
            self.coming = Some((want, rx));
        }
        let Some((n, (w, h, px))) = &self.shown else { return };
        let f = ((t / each).fract() + if *n < want { 1.0 } else { 0.0 }).min(1.0);
        // fills the screen, and a little more, from one corner to the other
        let zoom = (r.w as f32 / *w as f32).max(r.h as f32 / *h as f32) * (1.06 + 0.08 * f);
        let (tw, th) = ((*w as f32 * zoom) as i32, (*h as f32 * zoom) as i32);
        let way = if n % 2 == 0 { f } else { 1.0 - f };
        let old = c.push_clip(r);
        c.stretch(px, *w, *h, Rect::new(r.x - ((tw - r.w) as f32 * way) as i32, r.y - ((th - r.h) as f32 * (1.0 - way)) as i32, tw, th));
        let dark = ((1.0 - f * 12.0).max((f - 0.94) * 14.0).clamp(0.0, 1.0) * 256.0) as u32;
        if dark > 0 {
            c.shade(r, 0x05040c, dark);
        }
        c.set_clip(old);
    }
}

fn space(s: &mut Scene, t: f32, l: &Look, streaks: bool) {
    let (top, low) = (mix(l.sky[0], 0, 150), mix(l.sky[1], 0, 120));
    let h = s.whole;
    s.clear(|_, y| mix(top, low, (y * 256 / h) as u32));
    let speed = if streaks { 7.0 } else { 0.9 };
    for i in 0..if streaks { 900 } else { 260 } {
        let z = (part(i, 31) * 40.0 - t * speed).rem_euclid(40.0) + 0.2;
        let (x, y) = (part(i, 32) * 44.0 - 22.0, part(i, 33) * 30.0 - 15.0);
        let bright = ((1.0 - z / 40.0) * 256.0) as u32;
        let tint = [0xffffff, l.glow, 0xbfd4ff][i as usize % 3];
        for k in 0..if streaks { 7 } else { 1 } {
            let c = mix(mix(top, low, 128), tint, bright * (7 - k) / 7);
            s.dot(V(x, y, z + k as f32 * 0.11), 0.028, c);
        }
    }
}

/// One moment of a saver.
pub fn paint(s: &mut Scene, name: &str, t: f32, l: &Look) {
    s.level = 0.5;
    if let Some(what) = kinds(name) {
        space(s, t, l, false);
        s.fog = (mix(l.sky[0], 0, 150), 12.0, 27.5);
        let all = 46;
        for i in 0..all {
            // towards the eye and past it, each turning in its own way
            let go = 1.9 + 1.3 * part(i, 41);
            let long = 27.0;
            let run = part(i, 42) * long + t * go;
            let z = long - run.rem_euclid(long) + 0.3;
            let lap = (run / long).floor() as u32;
            let k = i + lap * all;
            let (x, y) = (part(k, 43) * 2.0 - 1.0, part(k, 44) * 2.0 - 1.0);
            // (nothing flies right into the eye)
            let x = (x.abs() * 0.88 + 0.12) * x.signum();
            let at = V(x * 6.6 + (t * 0.3 + i as f32).sin() * 0.3, y * 4.1, z);
            // most sway and show their faces; every fourth tumbles over
            let sway = |a: i32| (t * (0.5 + 0.6 * part(k, a)) + 6.0 * part(k, a + 1)).sin();
            let over = if i % 4 == 0 { t * (0.5 + 0.5 * part(k, 52)) + 6.0 * part(k, 53) } else { sway(47) * 0.95 };
            let turn = V(sway(45) * 0.65, over, t * 0.7 * (part(k, 49) - 0.5) + 6.0 * part(k, 50));
            thing(s, what[k as usize % what.len()], hash(k as i32, 51), &Place::new(turn, 1.0, at), 1.12);
        }
        return;
    }
    if crate::sport::play(s, name, t, l) {
        return;
    }
    match name {
        "toolroll" => toolroll(s, t, l),
        "starfield" => space(s, t, l, true),
        "aquarium" => aquarium(s, t, l),
        "balloons" => balloons(s, t, l),
        "fireworks" => fireworks(s, t, l),
        "tunnel" => tunnel(s, t, l),
        "planets" => planets(s, t, l),
        "clock" => clock(s, t, l),
        "lines" => {
            space(s, t, l, false);
            s.fog = (mix(l.sky[0], 0, 150), 6.0, 11.0);
            let whole = Place::new(V(t * 0.31, t * 0.43, t * 0.17), 1.0, V((t * 0.21).sin() * 0.8, (t * 0.27).sin() * 0.35, 6.2));
            let n = 190;
            for i in 0..n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                // a trefoil knot that breathes
                let r = 1.55 + (0.75 + 0.15 * (t * 0.5).sin()) * (3.0 * a).cos();
                let at = V(r * (2.0 * a).cos(), r * (2.0 * a).sin(), 0.95 * (3.0 * a).sin());
                let hue = ((a / std::f32::consts::TAU + t * 0.05) * 1536.0) as i32;
                let skin = Skin::plain(field_colour(hue.rem_euclid(1536), 1536, 40, 100));
                let size = 0.15 + 0.05 * (a * 9.0 - t * 3.0).sin();
                let p = Place::new(V(a * 6.0 + t, a * 4.0, 0.0), size, V::default());
                let turned = Place { rows: p.rows.map(|v| v), size, at: whole.put(at) };
                s.cuboid(&turned, V::default(), V(1.0, 1.0, 1.0), [&skin, &skin, &skin], 1.05);
            }
        }
        "logo" => {
            space(s, t, l, false);
            s.fog = (mix(l.sky[0], 0, 150), 12.0, 30.0);
            let whole = Place::new(V((t * 0.5).sin() * 0.35, t * 0.6, (t * 0.33).sin() * 0.12), 1.0, V(0.0, 0.0, 9.5));
            // the blocks fly in, stay for a while and fly apart again
            let cycle = t.rem_euclid(16.0);
            for (row, line) in ["##...##", "###.###", "#######", "##.#.##", "##...##", "##...##"].iter().enumerate() {
                for (col, _) in line.chars().enumerate().filter(|(_, c)| *c == '#') {
                    let i = (row * 7 + col) as u32;
                    let late = part(i, 71) * 1.6;
                    let ease = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
                    let home = ease((cycle - late) / 1.6) * (1.0 - ease((cycle - 13.0 - late) / 1.4));
                    let away = V(part(i, 72) * 24.0 - 12.0, part(i, 73) * 18.0 - 9.0, part(i, 74) * 16.0 - 6.0);
                    let at = V(col as f32 - 3.0, row as f32 - 2.5, 0.0).times(0.92);
                    let at = at.add(away.times(1.0 - home));
                    let tint = if row > 2 { l.glow } else { l.accent };
                    let skin = Skin::plain(tint);
                    let spin = (1.0 - home) * 7.0;
                    let own = Place::new(V(spin * part(i, 75), spin * part(i, 76), 0.0), 1.0, V::default());
                    let rows = std::array::from_fn(|r| {
                        let w = whole.rows[r];
                        V(w.dot(V(own.rows[0].0, own.rows[1].0, own.rows[2].0)), w.dot(V(own.rows[0].1, own.rows[1].1, own.rows[2].1)), w.dot(V(own.rows[0].2, own.rows[1].2, own.rows[2].2)))
                    });
                    s.cuboid(&Place { rows, size: 1.0, at: whole.put(at) }, V::default(), V(0.42, 0.42, 0.42), [&skin, &skin, &skin], 1.05);
                }
            }
        }
        _ => city(s, t, l),
    }
}

impl Scene {
    /// A ball with a map around it.
    fn globe(&mut self, p: &Place, r: f32, skin: &Skin, bright: f32) {
        let (n, rows) = if self.smooth { (64, 32) } else { (22, 11) };
        let at = |i: i32, j: i32| -> Corner {
            let (u, v) = (i as f32 / n as f32, j as f32 / rows as f32);
            let (a, b) = (u * std::f32::consts::TAU, v * std::f32::consts::PI);
            (p.put(V(a.cos() * b.sin() * r, -b.cos() * r, a.sin() * b.sin() * r)), u, v)
        };
        for j in 0..rows {
            for i in 0..n {
                let q = [at(i + 1, j), at(i, j), at(i, j + 1), at(i + 1, j + 1)];
                let q = if j == 0 { vec![q[1], q[2], q[3]] } else if j == rows - 1 { vec![q[0], q[1], q[2]] } else { q.to_vec() };
                let mid = q.iter().fold(V::default(), |a, b| a.add(b.0)).times(1.0 / q.len() as f32);
                if mid.sub(p.at).dot(mid) < 0.0 {
                    self.face(&q, skin, true, bright);
                }
            }
        }
    }

    /// Something turned on a lathe, along y: (where, how thick, colour of the
    /// part that begins there).
    fn lathe(&mut self, p: &Place, mid: V, steps: &[(f32, f32, Color)], n: i32, bright: f32) {
        let at = |i: i32, y: f32, r: f32| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (p.put(mid.add(V(a.cos() * r, y, a.sin() * r))), 0.0, 0.0)
        };
        for w in steps.windows(2) {
            let skin = Skin::plain(w[0].2);
            for i in 0..n {
                let q = [at(i, w[0].0, w[0].1), at(i + 1, w[0].0, w[0].1), at(i + 1, w[1].0, w[1].1), at(i, w[1].0, w[1].1)];
                let q = if w[0].1 < 0.001 { vec![q[0], q[2], q[3]] } else if w[1].1 < 0.001 { vec![q[0], q[1], q[2]] } else { q.to_vec() };
                let m = q.iter().fold(V::default(), |a, b| a.add(b.0)).times(1.0 / q.len() as f32);
                // (outwards from the axis at this height)
                let axis = p.put(mid.add(V(0.0, (w[0].0 + w[1].0) / 2.0, 0.0)));
                let flat = (w[0].0 - w[1].0).abs() < 0.001;
                if flat || m.sub(axis).dot(m) < 0.0 {
                    self.face(&q, &skin, true, bright);
                }
            }
        }
    }

    /// A flat piece `thick` thick: its outline goes round without going back on itself.
    fn plate(&mut self, p: &Place, line: &[(f32, f32)], z: f32, thick: f32, face: Color, rim: Color, bright: f32) {
        let (front, edge) = (Skin::plain(face), Skin::plain(rim));
        let at = |q: (f32, f32), z: f32| (p.put(V(q.0, q.1, z)), 0.0, 0.0);
        for d in [z - thick, z + thick] {
            let q: Vec<Corner> = line.iter().map(|v| at(*v, d)).collect();
            self.face(&q, &front, true, bright);
        }
        for i in 0..line.len() {
            let (a, b) = (line[i], line[(i + 1) % line.len()]);
            self.face(&[at(a, z - thick), at(b, z - thick), at(b, z + thick), at(a, z + thick)], &edge, true, bright);
        }
    }

    /// A ball of flat faces, `n` around; its colour by the angles.
    fn ball(&mut self, p: &Place, squash: V, n: usize, paint: &dyn Fn(usize, usize) -> Color, bright: f32) {
        let rows = n / 2;
        let at = |i: usize, j: usize| {
            let (a, b) = (i as f32 / n as f32 * std::f32::consts::TAU, j as f32 / rows as f32 * std::f32::consts::PI);
            p.put(V(a.cos() * b.sin() * squash.0, -b.cos() * squash.1, a.sin() * b.sin() * squash.2))
        };
        for j in 0..rows {
            for i in 0..n {
                let skin = Skin::plain(paint(i, j));
                let q = [at(i + 1, j), at(i, j), at(i, j + 1), at(i + 1, j + 1)];
                let q = if j == 0 { vec![q[1], q[2], q[3]] } else { q.to_vec() };
                let c: Vec<Corner> = q.into_iter().map(|v| (v, 0.0, 0.0)).collect();
                // (which way round it is seen is worked out here: outwards)
                let mid = c.iter().fold(V::default(), |a, b| a.add(b.0)).times(1.0 / c.len() as f32);
                if mid.sub(p.at).dot(mid) < 0.0 {
                    self.face(&c, &skin, true, bright);
                }
            }
        }
    }
}

fn aquarium(s: &mut Scene, t: f32, l: &Look) {
    let (top, low) = (mix(0x3fc8d8, l.sky[2], 60), mix(0x05203f, l.sky[0], 90));
    let (w, h) = (s.w, s.h);
    s.clear(|x, y| {
        let f = y as f32 / h as f32;
        let c = mix(top, low, (f * 256.0) as u32);
        let ray = ((x as f32 / w as f32 - 0.5) / (0.4 + f) * 14.0 + t * 0.25).sin() * ((x as f32 / w as f32) / (0.5 + f) * 31.0 - t * 0.17).sin();
        let sand = f > 0.93 + 0.012 * (x as f32 / w as f32 * 19.0).sin();
        if sand { mix(0xd8c48a, low, 110) } else { mix(c, 0xe8fff8, ((ray - 0.35).max(0.0) * (1.0 - f) * 130.0) as u32) }
    });
    s.fog = (mix(top, low, 150), 5.0, 19.0);
    // weed sways at the bottom
    for k in 0..24u32 {
        let (x, z) = (part(k, 301) * 13.0 - 6.5, 5.0 + part(k, 302) * 6.0);
        let tall = 5 + (part(k, 303) * 8.0) as i32;
        let skin = Skin::plain(mix(0x2f9d6b, 0xa0d860, (part(k, 304) * 200.0) as u32));
        for i in 0..tall {
            let sway = (t * 0.9 + k as f32 + i as f32 * 0.35).sin() * 0.03 * i as f32;
            let p = Place::new(V(0.0, 0.4 * (i % 2) as f32, 0.0), 1.0, V(x + sway, 0.50 * z - 0.28 * i as f32, z));
            s.cuboid(&p, V::default(), V(0.07, 0.17, 0.03), [&skin, &skin, &skin], 1.0);
        }
    }
    for k in 0..15u32 {
        let z = 3.6 + 8.0 * part(k, 311);
        let wide = z * 0.95 + 1.5;
        let go = 0.45 + 0.7 * part(k, 312);
        let run = part(k, 313) * 2.0 * wide + t * go;
        let x = run.rem_euclid(2.0 * wide) - wide;
        let right = part(k, 314) > 0.5;
        let y = (part(k, 315) - 0.5) * z * 0.62 + (t * 0.6 + k as f32).sin() * 0.2;
        let wag = (t * (5.0 + 4.0 * go) + k as f32).sin();
        let size = 0.45 + 0.35 * part(k, 316);
        let turn = if right { 0.0 } else { std::f32::consts::PI } + wag * 0.13;
        let p = Place::new(V(0.0, turn, 0.0), size, V(if right { x } else { -x }, y, z));
        let tint = [0xffa53c, 0xffd35c, 0xf06a8a, 0x6ad0ff, 0xb58cf0, 0xf4f4ff][k as usize % 6];
        let other = [0xffffff, 0x3f6fe0, 0xffe0a0, 0xffd35c, 0xffffff, 0xff7a59][k as usize % 6];
        s.ball(&p, V(1.0, 0.6, 0.32), 12, &|i, j| if (j == 2 || j == 4) ^ (i % 12 > 9 || i % 12 < 2) { other } else { tint }, 1.1);
        // the tail swings, the eyes look ahead
        let skin = Skin::plain(mix(tint, 0, 30));
        let bend = wag * 0.45;
        let tail = [V(-0.85, 0.0, 0.0), V(-1.6, -0.5, bend), V(-1.42, 0.0, bend * 0.8), V(-1.6, 0.5, bend)].map(|v| (p.put(v), 0.0, 0.0));
        s.face(&tail, &skin, true, 1.0);
        let fin = [V(-0.35, -0.5, 0.0), V(0.3, -0.5, 0.0), V(-0.25, -0.88, bend * 0.3)].map(|v| (p.put(v), 0.0, 0.0));
        s.face(&fin, &skin, true, 1.0);
        let (white, black) = (Skin::plain(0xffffff), Skin::plain(0x101018));
        for side in [-1.0, 1.0] {
            s.cuboid(&p, V(0.68, -0.12, side * 0.23), V(0.09, 0.09, 0.03), [&white, &white, &white], 1.2);
            s.cuboid(&p, V(0.71, -0.12, side * 0.27), V(0.045, 0.045, 0.02), [&black, &black, &black], 1.0);
        }
    }
    for k in 0..60u32 {
        let z = 3.0 + 7.0 * part(k, 321);
        let up = (part(k, 322) * 8.0 + t * (0.5 + part(k, 323))).rem_euclid(8.0);
        let v = V((part(k, 324) - 0.5) * z * 1.7 + (t * 2.0 + k as f32).sin() * 0.05, (4.0 - up) * z / 7.0, z);
        s.dot(v, 0.04 + 0.05 * part(k, 325), 0xd8fffa);
    }
}

fn balloons(s: &mut Scene, t: f32, l: &Look) {
    let h = s.h as f32;
    let w = s.w;
    s.level = 0.5;
    s.clear(|x, y| {
        let f = (y as f32 / h * 3.9).clamp(0.0, 3.99);
        let c = mix(l.sky[f as usize], l.sky[f as usize + 1], (f.fract() * 256.0) as u32);
        let u = x as f32 / w as f32;
        for k in 0..3 {
            let top = 0.84 + 0.05 * k as f32 + 0.035 * ((u + t * 0.003 * (k + 1) as f32) * (7.0 + 3.0 * k as f32) + 2.0 * k as f32).sin() + 0.012 * (u * 31.0 + k as f32).sin();
            if y as f32 / h > top && (k == 2 || (y as f32 / h) < 0.84 + 0.05 * (k + 1) as f32 + 0.035 * ((u + t * 0.003 * (k + 2) as f32) * (7.0 + 3.0 * (k + 1) as f32) + 2.0 * (k + 1) as f32).sin() + 0.012 * (u * 31.0 + (k + 1) as f32).sin()) {
                return mix(l.hills[k as usize], l.sky[3], 70 - 30 * k as u32);
            }
        }
        c
    });
    s.fog = (l.sky[3], 9.0, 34.0);
    let pairs = [(0xe0455a, 0xffffff), (l.accent, 0xfff3d8), (0x3f8fe0, 0xffd35c), (0x5cb85c, 0xfff0b0), (0x9b7bf0, 0xffc0dc), (0xf08a3c, 0x46c6d6), (0xffd35c, 0xe0609f)];
    for k in 0..12u32 {
        let z = 4.6 + 14.0 * part(k, 331);
        let wide = z * 1.05 + 1.6;
        let run = part(k, 332) * 2.0 * wide + t * (0.12 + 0.1 * part(k, 333));
        let x = run.rem_euclid(2.0 * wide) - wide;
        let y = (part(k, 334) - 0.62) * z * 0.62 + (t * 0.25 + k as f32).sin() * 0.25;
        let p = Place::new(V(0.03 * (t * 0.5 + k as f32).sin(), t * 0.15 + k as f32, 0.04 * (t * 0.4 + k as f32).cos()), 1.0, V(x, y, z));
        let (a, b) = pairs[k as usize % pairs.len()];
        let n = 16;
        // a ball that runs into a cone
        let shape = |j: usize| -> (f32, f32) {
            let f = j as f32 / 9.0;
            if f < 0.62 { let a = f / 0.62 * 1.92; (a.sin() * 0.95, -a.cos() * 0.95) } else { let u = (f - 0.62) / 0.38; (0.893 * (1.0 - u) + 0.16 * u, 0.325 + 0.92 * u) }
        };
        for j in 0..9 {
            let ((r0, y0), (r1, y1)) = (shape(j), shape(j + 1));
            for i in 0..n {
                let (p0, p1) = (i as f32 / n as f32 * std::f32::consts::TAU, (i + 1) as f32 / n as f32 * std::f32::consts::TAU);
                let c = [V(r0 * p0.cos(), y0, r0 * p0.sin()), V(r0 * p1.cos(), y0, r0 * p1.sin()), V(r1 * p1.cos(), y1, r1 * p1.sin()), V(r1 * p0.cos(), y1, r1 * p0.sin())].map(|v| p.put(v));
                let mid = c.iter().fold(V::default(), |a, b| a.add(*b)).times(0.25);
                let axis = p.put(V(0.0, (y0 + y1) / 2.0, 0.0));
                if mid.sub(axis).dot(mid) > 0.0 {
                    continue;
                }
                let skin = Skin::plain(if j == 4 { a } else if (i / 2) % 2 == 0 { a } else { b });
                s.face(&if j == 0 { vec![(c[0], 0.0, 0.0), (c[2], 0.0, 0.0), (c[3], 0.0, 0.0)] } else { c.map(|v| (v, 0.0, 0.0)).to_vec() }, &skin, true, 1.12);
            }
        }
        let (rope, basket) = (Skin::plain(0x5c4030), Skin::plain(0xa8683a));
        for (x, z) in [(-0.13, -0.13), (0.13, -0.13), (0.13, 0.13), (-0.13, 0.13)] {
            s.cuboid(&p, V(x, 1.42, z), V(0.012, 0.18, 0.012), [&rope, &rope, &rope], 1.0);
        }
        s.cuboid(&p, V(0.0, 1.7, 0.0), V(0.17, 0.13, 0.17), [&basket, &basket, &basket], 1.0);
        // the burner, now and then
        if (t * 0.7 + part(k, 335) * 9.0).rem_euclid(4.0) < 0.8 {
            let fire = Skin::plain(0xfff0a0);
            s.cuboid(&p, V(0.0, 1.3, 0.0), V(0.05, 0.13 + 0.04 * (t * 30.0).sin(), 0.05), [&fire, &fire, &fire], 3.0);
        }
    }
}

fn fireworks(s: &mut Scene, t: f32, l: &Look) {
    let (w, h) = (s.w, s.h);
    let low = mix(l.sky[1], 0, 90);
    // roofs of a town under it
    let roof = |x: i32| { let n = x * 46 / w.max(1); 0.86 + 0.09 * part(n as u32, 341) };
    s.clear(|x, y| {
        let f = y as f32 / h as f32;
        if f > roof(x) {
            let lit = hash(x * 230 / w.max(1), y * 130 / h.max(1)) % 23 == 0;
            return if lit { 0xffd98a } else { 0x0c0b16 };
        }
        let c = mix(0x04040c, low, (f * f * 256.0) as u32);
        if hash(x * 1280 / w.max(1), y * 1280 / w.max(1)) % 1700 == 0 { mix(c, 0xffffff, 120) } else { c }
    });
    s.fog = (0, 90.0, 99.0);
    let tints = [0xffd35c, 0xff5a7a, 0x6ad0ff, 0x8dff9a, 0xd89bff, 0xffa53c, 0xffffff, l.accent];
    for k in 0..7u32 {
        let every = 5.2;
        let run = t + k as f32 * every / 7.0;
        let (n, age) = ((run / every).floor() as u32, run.rem_euclid(every));
        let id = n * 7 + k;
        let (x, top, z) = ((part(id, 342) - 0.5) * 9.0, -1.0 - 2.1 * part(id, 343), 9.0 + 3.0 * part(id, 344));
        let tint = tints[hash(id as i32, 345) as usize % tints.len()];
        let rise = 1.35;
        if age < rise {
            let f = 1.0 - (1.0 - age / rise).powi(2);
            for i in 0..9 {
                let y = 3.6 + (top - 3.6) * (f - i as f32 * 0.012);
                s.dot(V(x + 0.05 * (i as f32 * 2.0 + t * 40.0).sin(), y, z), 0.05, mix(0xffe8b0, 0x04040c, i * 26));
            }
            continue;
        }
        let a = age - rise;
        let fade = (1.0 - a / 3.0).clamp(0.0, 1.0);
        let two = hash(id as i32, 346) % 3 == 0;
        let ring = hash(id as i32, 347) % 4 == 0;
        for i in 0..170u32 {
            let (u, v) = (part(i + id * 7, 348) * 2.0 - 1.0, part(i + id * 7, 349) * std::f32::consts::TAU);
            let r = (1.0 - u * u).sqrt();
            let d = if ring { V(v.cos(), v.sin() * 0.35, v.sin()) } else { V(r * v.cos(), u, r * v.sin()) };
            let far = (1.9 + 0.5 * part(i, 350)) * (1.0 - (-a * 1.9).exp());
            for tail in 0..4 {
                let k = far - tail as f32 * 0.07 * fade;
                let at = V(x + d.0 * k, top + d.1 * k + 0.32 * a * a, z + d.2 * k);
                let c = if two && i % 2 == 0 { 0xffffff } else { tint };
                let c = if a > 1.6 && hash(i as i32, (t * 14.0) as i32) % 3 == 0 { 0xffffff } else { c };
                let sky = mix(0x04040c, low, 60);
                s.dot(at, 0.075, mix(sky, c, (fade * (256.0 - 58.0 * tail as f32)) as u32));
            }
        }
        if a < 0.12 {
            s.dot(V(x, top, z), 0.7, 0xffffff);
        }
    }
}

fn tunnel(s: &mut Scene, t: f32, l: &Look) {
    s.clear(|_, _| 0x05040c);
    s.fog = (0x05040c, 4.0, 26.0);
    let bend = |z: f32| V((z * 0.13).sin() * 2.2 + (z * 0.057).sin() * 3.0, (z * 0.1).cos() * 1.8, 0.0);
    let go = t * 5.2;
    let eye = bend(go + 0.4);
    let n = 14;
    let first = go.floor() as i32;
    for ring in 0..28 {
        let (z0, z1) = ((first + ring) as f32, (first + ring + 1) as f32);
        for i in 0..n {
            let corner = |i: i32, z: f32| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU + z * 0.05;
                bend(z).sub(eye).add(V(a.cos() * 2.0, a.sin() * 2.0, z - go))
            };
            let c = [corner(i, z0), corner(i + 1, z0), corner(i + 1, z1), corner(i, z1)].map(|v| (v, 0.0, 0.0));
            let row = first + ring;
            let k = hash(i, row) % 9;
            let hue = ((row as f32 * 0.035 + i as f32 / n as f32 * 0.4) * 1536.0) as i32;
            let tint = if (i + row) % 2 == 0 { mix(field_colour(hue.rem_euclid(1536), 1536, 48, 100), l.accent, 70) } else { mix(l.sky[1], 0, 60) };
            let skin = Skin::plain(if k == 0 { 0xffffff } else { tint });
            s.face(&c, &skin, true, if k == 0 { 2.2 } else { 1.35 });
        }
    }
}

fn planets(s: &mut Scene, t: f32, l: &Look) {
    space(s, t * 0.3, l, false);
    s.fog = (0, 90.0, 99.0);
    let whole = Place::new(V(0.42 + 0.12 * (t * 0.11).sin(), t * 0.05, 0.1), 1.0, V(0.0, 0.0, 15.0));
    let sun = Place { rows: whole.rows, size: 1.5, at: whole.put(V::default()) };
    s.ball(&sun, V(1.0, 1.0, 1.0), 20, &|i, j| mix(0xffe27a, 0xff9a3c, (hash(i as i32, j as i32 + (t * 3.0) as i32) % 170) as u32), 2.4);
    // size, how far, how fast, two colours
    for (k, (size, far, fast, a, b)) in [(0.24, 2.5, 1.6, 0xb9a48c, 0x8f7a66), (0.38, 3.5, 1.15, 0xf0d29a, 0xd8a860), (0.42, 4.7, 0.9, 0x3f8fe0, 0x5cb85c), (0.32, 5.9, 0.7, 0xe0704a, 0xb8482c), (0.92, 8.0, 0.42, 0xe8c8a0, 0xb88058), (0.75, 10.6, 0.3, 0xf0dca0, 0xc8a868), (0.5, 12.8, 0.22, 0x9ae0e8, 0x6cb8d0)].into_iter().enumerate() {
        // its path, in dots
        for i in 0..110 {
            let a = i as f32 / 110.0 * std::f32::consts::TAU;
            s.dot(whole.put(V(a.cos() * far, 0.0, a.sin() * far)), 0.015, mix(l.sky[1], 0xffffff, 40));
        }
        let at = t * fast * 0.5 + k as f32 * 1.7;
        let mid = V(at.cos() * far, 0.0, at.sin() * far);
        let spin = Place::new(V(0.3, t * 0.8 + k as f32, 0.2), size, whole.put(mid));
        s.ball(&spin, V(1.0, 1.0, 1.0), 16, &|i, j| if k == 2 || k < 2 { if hash((i % 16) as i32 / 2, j as i32 / 2 + 7 * k as i32) % 3 == 0 { b } else { a } } else if j % 2 == 0 { a } else { b }, 1.2);
        if k == 2 {
            let m = t * 2.4;
            let moon = Place::new(V::default(), 0.11, whole.put(mid.add(V(m.cos() * 0.75, 0.1, m.sin() * 0.75))));
            s.ball(&moon, V(1.0, 1.0, 1.0), 8, &|_, _| 0xd8d8e0, 1.2);
        }
        if k == 5 {
            for (r0, r1, tint) in [(1.05, 1.35, 0xd8c090), (1.42, 1.62, 0xa89068)] {
                for i in 0..28 {
                    let p = |i: i32, r: f32| { let a = i as f32 / 28.0 * std::f32::consts::TAU; (whole.put(mid.add(V(a.cos() * r, a.cos() * r * 0.35, a.sin() * r))), 0.0, 0.0) };
                    s.face(&[p(i, r0), p(i + 1, r0), p(i + 1, r1), p(i, r1)], &Skin::plain(tint), true, 1.3);
                }
            }
        }
    }
}

fn clock(s: &mut Scene, t: f32, l: &Look) {
    space(s, t, l, false);
    s.fog = (mix(l.sky[0], 0, 150), 14.0, 34.0);
    let now = crate::sys::now();
    let hour = if crate::look::twelve() { (now.hour + 11) % 12 + 1 } else { now.hour };
    let text = format!("{:02}{}{:02}", hour, if now.sec % 2 == 0 { ":" } else { " " }, now.min);
    const DIGITS: [&str; 10] = ["###.#.##.##.###", ".#.##..#..#.###", "###..#####..###", "###..#.##..####", "#.##.####..#..#", "####..###..####", "####..####.####", "###..#..#.#..#.", "####.#####.####", "####.####..####"];
    let whole = Place::new(V(0.22 * (t * 0.43).sin(), 0.55 * (t * 0.31).sin(), 0.06 * (t * 0.5).sin()), 1.0, V(0.5 * (t * 0.19).sin(), 0.3 * (t * 0.23).sin(), 15.0));
    let (a, b) = (Skin::plain(l.accent), Skin::plain(l.glow));
    let mut x = -7.5;
    for (n, ch) in text.chars().enumerate() {
        let skin = if n < 2 { &a } else { &b };
        let cube = |s: &mut Scene, x: f32, y: f32| s.cuboid(&whole, V(x, y, 0.0), V(0.46, 0.46, 0.46), [skin, skin, skin], 1.08);
        if let Some(d) = ch.to_digit(10) {
            for (i, _) in DIGITS[d as usize].bytes().enumerate().filter(|(_, c)| *c == b'#') {
                cube(s, x + (i % 3) as f32, (i / 3) as f32 - 2.0);
            }
            x += 3.7;
        } else {
            if ch == ':' {
                cube(s, x - 0.1, -1.0);
                cube(s, x - 0.1, 1.0);
            }
            x += 1.5;
        }
    }
}

/// Through a town at night, between its towers.
fn city(s: &mut Scene, t: f32, l: &Look) {
    static WALLS: OnceLock<Vec<Skin>> = OnceLock::new();
    let walls = WALLS.get_or_init(|| {
        (0..6)
            .map(|k| {
                Skin::new(64, 128, |c| {
                    let wall = [0x23233a, 0x2b2440, 0x1d2a3c, 0x302a38, 0x232f36, 0x2a2232][k as usize];
                    c.fill(c.all(), wall);
                    for y in 0..16 {
                        for x in 0..8 {
                            let h = hash(x + k * 31, y + k * 17);
                            let on = h % 100 < 38;
                            let p = if on { [0xffd98a, 0xfff0c0, 0xffb765, 0xa8d8ff][(h >> 9) as usize % 4] } else { mix(wall, 0, 70) };
                            c.fill(Rect::new(x * 8 + 2, y * 8 + 2, 4, 5), p);
                        }
                    }
                })
            })
            .collect()
    });
    s.level = 0.42;
    let h = s.h as f32 * s.level;
    let (sky, glow) = (l.sky, mix(l.sky[2], l.sky[3], 110));
    let w = s.w;
    s.clear(|x, y| {
        let f = y as f32 / h;
        if f > 1.0 {
            return mix(0x14131f, glow, (120.0 / (1.0 + (f - 1.0) * 14.0)) as u32);
        }
        let c = if f < 0.6 { mix(mix(sky[0], 0, 110), mix(sky[1], 0, 60), (f / 0.6 * 256.0) as u32) } else { mix(mix(sky[1], 0, 60), glow, ((f - 0.6) / 0.4 * 256.0) as u32) };
        let star = hash(x * 1280 / w.max(1), y * 1280 / w.max(1));
        if f < 0.8 && star % 1400 == 0 { mix(c, 0xffffff, star >> 14 & 255) } else { c }
    });
    s.fog = (glow, 14.0, 46.0);
    let go = t * 3.4;
    let sway = (t * 0.23).sin() * 0.6;
    let high = 2.6 + (t * 0.17).sin() * 1.2;
    let (roof, lamp) = (Skin::plain(0x34324a), Skin::plain(0xffe9b0));
    let first = (go / 3.0).floor() as i32;
    for row in 0..17 {
        let z = (first + row) as f32 * 3.0 - go + 1.4;
        for col in -6i32..=6 {
            let i = hash(col, first + row);
            let mid = V(col as f32 * 3.0 + if col >= 0 { 2.5 } else { 0.5 } - sway, 0.0, z);
            // streets between the blocks, taller towers further out
            let tall = 1.0 + (i >> 4 & 255) as f32 / 255.0 * (2.4 + 0.5 * col.abs() as f32);
            let skin = &walls[i as usize % walls.len()];
            let at = V(mid.0, high - tall, mid.2);
            let still = Place::new(V::default(), 1.0, V::default());
            let k = [(-0.95, -0.95), (0.95, -0.95), (0.95, 0.95), (-0.95, 0.95)];
            let up = (tall / 3.6).min(1.0);
            for e in 0..4 {
                let ((ax, az), (bx, bz)) = (k[e], k[(e + 1) % 4]);
                let p = |x: f32, y: f32, z: f32| still.put(at.add(V(x, y, z)));
                s.face(&[(p(ax, -tall, az), 0.0, 0.0), (p(bx, -tall, bz), 1.0, 0.0), (p(bx, tall, bz), 1.0, up), (p(ax, tall, az), 0.0, up)], skin, false, 1.5);
            }
            let p = |x: f32, z: f32| at.add(V(x, -tall, z));
            s.face(&[(p(-0.95, 0.95), 0.0, 0.0), (p(0.95, 0.95), 1.0, 0.0), (p(0.95, -0.95), 1.0, 1.0), (p(-0.95, -0.95), 0.0, 1.0)], &roof, true, 1.0);
        }
        // lamps along the street
        for x in [-1.15, 1.15] {
            let p = Place::new(V::default(), 0.045, V(x - sway, high - 0.35, z + 1.5));
            s.cuboid(&p, V::default(), V(1.0, 1.0, 1.0), [&lamp, &lamp, &lamp], 2.4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::LOOKS;

    #[test]
    fn every_saver_moves() {
        for (name, _) in SAVERS[1..].iter().filter(|s| s.0 != "photos") {
            let mut s = Scene::new(200, 125);
            paint(&mut s, name, 3.0, &LOOKS[0]);
            let a = s.px.clone();
            paint(&mut s, name, 3.6, &LOOKS[0]);
            let new = a.iter().zip(&s.px).filter(|(a, b)| a != b).count();
            assert!(new > 200, "{}: {} pixels", name, new);
        }
    }

    #[test]
    fn a_box_is_seen_from_the_front() {
        let mut s = Scene::new(100, 100);
        s.clear(|_, _| 0);
        let (red, green, blue) = (Skin::plain(0xff0000), Skin::plain(0x00ff00), Skin::plain(0x0000ff));
        let p = Place::new(V::default(), 1.0, V(0.0, 0.0, 5.0));
        s.cuboid(&p, V::default(), V(1.0, 1.0, 1.0), [&red, &green, &blue], 1.0);
        let c = s.px[50 * 100 + 50];
        assert!(c >> 16 > 60 && c & 0xff00 == c >> 8 & 0xff00 || c & 0x00ff00 < c >> 8, "{:06x}", c);
        assert_eq!(s.px[0], 0);
        // half way round the back is seen
        s.clear(|_, _| 0);
        let p = Place::new(V(0.0, std::f32::consts::PI, 0.0), 1.0, V(0.0, 0.0, 5.0));
        s.cuboid(&p, V::default(), V(1.0, 1.0, 1.0), [&red, &green, &blue], 1.0);
        let c = s.px[50 * 100 + 50];
        assert!(c >> 8 & 255 > 60 && c >> 16 < 60, "{:06x}", c);
    }

    #[test]
    fn things_right_at_the_eye_do_no_harm() {
        let mut s = Scene::new(64, 40);
        for z in [-1.0, 0.0, 0.1, 0.3] {
            for what in [Thing::Floppy, Thing::Stick, Thing::Drive, Thing::Ssd, Thing::Disc] {
                thing(&mut s, what, 3, &Place::new(V(0.4, 1.2, 0.1), 1.0, V(0.1, 0.0, z)), 1.0);
            }
        }
    }
}
