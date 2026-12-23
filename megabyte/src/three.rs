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
}

const NEAR: f32 = 0.12;
const LIGHT: V = V(-0.45, -0.62, -0.64);

impl Scene {
    pub fn new(w: i32, h: i32) -> Scene {
        let (w, h) = (w.max(1), h.max(1));
        Scene { w, h, px: vec![0; (w * h) as usize], depth: vec![0.0; (w * h) as usize], fog: (0, 1e6, 2e6), zoom: h.max(w * 5 / 8) as f32, level: 0.5 }
    }
    pub fn clear(&mut self, back: impl Fn(i32, i32) -> Color) {
        self.depth.fill(0.0);
        for y in 0..self.h {
            for x in 0..self.w {
                self.px[(y * self.w + x) as usize] = back(x, y);
            }
        }
    }
    fn seen(&self, v: V) -> (f32, f32) {
        (self.w as f32 / 2.0 + v.0 * self.zoom / v.2, self.h as f32 * self.level + v.1 * self.zoom / v.2)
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
                let col = px[(((v * *th as f32) as i32).clamp(0, th - 1) * tw + ((u * *tw as f32) as i32).clamp(0, tw - 1)) as usize];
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
        Skins { floppy, stick, plug, drive, ssd, card, chip, disc }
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
        "gadgets" => &[Floppy, Stick, Drive, Ssd, Disc],
        _ => return None,
    })
}

/// A picture of them for the desktop: spread evenly, large and small. Fine
/// ones are drawn twice as large and made smaller, for smooth edges.
pub fn still(name: &str, back: &Canvas, l: &Look, smooth: bool) -> Option<Canvas> {
    let what = kinds(name)?;
    let k = if smooth { 2 } else { 1 };
    let mut s = Scene::new(back.w * k, back.h * k);
    s.fog = (mix(l.sky[0], l.sky[1], 128), 5.0, 17.0);
    s.clear(|x, y| back.px[(y / k * back.w + x / k) as usize]);
    let (cols, rows) = (6, 4);
    let half = V(s.w as f32 / s.zoom / 2.0, s.h as f32 / s.zoom / 2.0, 0.0);
    for i in 0..cols * rows {
        let far = 4.2 + 8.5 * part(i, 61).powi(2);
        let x = ((i % cols) as f32 + 0.15 + 0.7 * part(i, 62)) / cols as f32 * 2.0 - 1.0;
        let y = ((i / cols) as f32 + 0.15 + 0.7 * part(i, 63)) / rows as f32 * 2.0 - 1.0;
        let turn = V(-0.7 + 1.4 * part(i, 64), -0.8 + 1.6 * part(i, 65), -0.9 + 1.8 * part(i, 66));
        let p = Place::new(turn, 1.0, V(x * half.0 * far, y * half.1 * far, far));
        thing(&mut s, what[i as usize % what.len()], hash(i as i32, 67), &p, 1.0);
    }
    let mut out = Canvas::new(back.w, back.h);
    for y in 0..back.h {
        for x in 0..back.w {
            let at = |a: i32, b: i32| s.px[((y * k + b) * s.w + x * k + a) as usize];
            out.px[(y * back.w + x) as usize] = if smooth { mix(mix(at(0, 0), at(1, 0), 128), mix(at(0, 1), at(1, 1), 128), 128) } else { at(0, 0) };
        }
    }
    Some(out)
}

// --- the screen savers ----------------------------------------------------------------
pub const SAVERS: [(&str, &str); 11] = [
    ("random", "Surprise me"),
    ("gadgets", "Everything flies"),
    ("floppies", "Floppy disks"),
    ("sticks", "Flash drives"),
    ("drives", "Hard drives"),
    ("ssds", "SSDs"),
    ("discs", "Discs"),
    ("city", "Night flight"),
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
}

impl Saver {
    pub fn new(name: &str, l: &Look) -> Saver {
        let mut name = SAVERS.iter().find(|s| s.0 == name).map_or("gadgets", |s| s.0);
        if name == "random" {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() / 1000);
            name = SAVERS[1 + t as usize % (SAVERS.len() - 1)].0;
        }
        Saver { name, since: Instant::now(), look: *l, scene: Scene::new(1, 1), grain: 1, slow: 0, next: Instant::now() }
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

fn space(s: &mut Scene, t: f32, l: &Look, streaks: bool) {
    let (top, low) = (mix(l.sky[0], 0, 150), mix(l.sky[1], 0, 120));
    let h = s.h;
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
    match name {
        "starfield" => space(s, t, l, true),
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
        for (name, _) in &SAVERS[1..] {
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
