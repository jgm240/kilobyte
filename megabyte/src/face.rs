//! A picture of oneself: ready-made ones, one drawn here, or a photo. It is
//! on the lock screen, in Programs and in the first look around, and in
//! ~/.face, where other desktops look for it.
use crate::apps::{answered, asking, Asking};
use crate::gfx::{mix, text_width, Canvas, Color, Rect};
use crate::keys::{Key, Sym, CTRL};
use crate::look::{home, Look, ACCENTS};
use crate::natives::{button, decode, Ask, Mouse, Native, Picture};
use crate::pets;
use crate::png;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;

const SIDE: i32 = 96;
/// The grid one draws on.
const GRID: i32 = 24;

fn file() -> PathBuf {
    home().join(".local/share/megabyte/face.ppm")
}

/// The picture as it is kept (read again when the file is a new one).
fn current() -> Option<Vec<Color>> {
    type Kept = Option<(std::time::SystemTime, Vec<Color>)>;
    static KEPT: Mutex<Kept> = Mutex::new(None);
    let when = std::fs::metadata(file()).and_then(|m| m.modified()).ok()?;
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if k.as_ref().map(|k| k.0) != Some(when) {
        *k = parse(&std::fs::read(file()).ok()?).map(|px| (when, px));
    }
    k.as_ref().map(|k| k.1.clone())
}

/// The dots of a picture that was kept.
pub fn parse(d: &[u8]) -> Option<Vec<Color>> {
    let (w, h, px) = crate::natives::ppm(d)?;
    (w == SIDE && h == SIDE && px.len() == (SIDE * SIDE) as usize).then_some(px)
}

fn keep(px: &[Color]) -> bool {
    let mut d = format!("P6\n{} {}\n255\n", SIDE, SIDE).into_bytes();
    px.iter().for_each(|p| d.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    let f = file();
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = png::save(&home().join(".face"), px, SIDE, SIDE);
    let new = f.with_extension("new");
    std::fs::write(&new, d).is_ok() && std::fs::rename(&new, f).is_ok()
}

/// Round, in `r`: the picture, or the first letter of the name.
pub fn draw(c: &mut Canvas, r: Rect, name: &str, l: &Look) {
    let rad = r.w.min(r.h) / 2;
    c.round(r, rad, mix(l.panel, l.text, 110));
    round_picture(c, r.inset(2), current().as_deref(), name, l);
}
pub fn round_picture(c: &mut Canvas, r: Rect, px: Option<&[Color]>, name: &str, l: &Look) {
    let rad = r.w as f32 / 2.0;
    let old = c.clip();
    for y in 0..r.h {
        // (in steps of two pixels, like all round things here)
        let d = (y & !1) as f32 + 1.0 - rad;
        let half = ((rad * rad - d * d).max(0.0).sqrt() as i32) & !1;
        let row = Rect::new(r.x + r.w / 2 - half, r.y + y, 2 * half, 1);
        match px {
            Some(px) => {
                c.set_clip(row.and(old));
                c.stretch(px, SIDE, SIDE, r);
            }
            None => c.fill(row, l.accent),
        }
    }
    c.set_clip(old);
    if px.is_none() {
        let s: String = name.chars().next().map_or("?".into(), |c| c.to_uppercase().collect());
        // (the nearest size: a letter about half as high as the picture)
        let n = ((r.h + 12) / 24).max(1);
        c.text_big(r.x + (r.w - text_width(&s) * n) / 2, r.y + (r.h - 16 * n) / 2, &s, l.on_accent, n);
    }
}

// --- the ready-made ones ----------------------------------------------------------------------------------
const SKINS: [Color; 6] = [0xffe0c2, 0xf5c79a, 0xd99b6c, 0xb07648, 0x7f5233, 0x573722];
/// Hair and what is worn: skin, hair colour, style, shirt, glasses, beard.
const PEOPLE: [(usize, Color, u8, Color, bool, bool); 12] = [
    (0, 0xf0c050, 0, 0x4a86f0, false, false), (1, 0x5a3820, 1, 0xe0609f, false, false), (4, 0x1f1a22, 2, 0xf5c542, false, false), (0, 0xc8502c, 1, 0x3fb68b, true, false),
    (2, 0x2a2028, 0, 0xe0455a, false, true), (3, 0x241c22, 3, 0x7a6af5, false, false), (0, 0xb8b8c4, 4, 0x8f95b8, true, false), (1, 0xd8d8e0, 5, 0x2f8f83, true, true),
    (5, 0x18141a, 2, 0x35b6c4, true, false), (2, 0x4a2c1c, 3, 0xff7a59, false, false), (1, 0x6a4ad0, 0, 0x2a2e44, false, false), (3, 0xe860a8, 1, 0xffd35c, true, false),
];
const THINGS: usize = 6;

pub fn count() -> usize {
    PEOPLE.len() + pets::KINDS.len() + THINGS
}

/// The `i`th of them, before this colour.
pub fn preset(i: usize, back: Color) -> Vec<Color> {
    let mut c = Canvas::new(SIDE, SIDE);
    c.fill(c.all(), back);
    // a little light from above
    for y in 0..SIDE {
        c.shade(Rect::new(0, y, SIDE, 1), if y < 48 { 0xffffff } else { 0 }, ((y - 48).abs() as u32) / 2);
    }
    // (a grid of 24: every point is four pixels large)
    let mut f = |x: i32, y: i32, w: i32, h: i32, p: Color| c.fill(Rect::new(x * 4, y * 4, w * 4, h * 4), p);
    if let Some((skin, hair, style, shirt, glasses, beard)) = PEOPLE.get(i).copied() {
        let s = SKINS[skin];
        let (dark, low) = (mix(s, 0x5a2030, 60), mix(hair, 0, 50));
        // hair behind the head
        match style {
            1 => { f(5, 6, 14, 13, low); f(4, 9, 16, 9, low) }
            2 => { f(3, 4, 18, 11, low); f(5, 2, 14, 3, low); f(2, 6, 20, 7, low) }
            4 => { f(5, 6, 14, 9, low); f(9, 1, 6, 4, hair) }
            _ => {}
        }
        f(3, 20, 18, 4, shirt);
        f(5, 19, 14, 1, shirt);
        f(3, 20, 18, 1, mix(shirt, 0xffffff, 50));
        f(9, 16, 6, 4, dark);
        f(7, 5, 10, 12, s);
        f(6, 7, 12, 8, s);
        f(5, 10, 1, 3, s);
        f(18, 10, 1, 3, s);
        // hair in front
        match style {
            0 => { f(6, 4, 12, 3, hair); f(6, 5, 2, 5, hair); f(16, 5, 2, 4, hair); f(8, 3, 8, 1, hair); f(8, 7, 5, 1, hair) }
            1 => { f(6, 4, 12, 3, hair); f(5, 6, 2, 11, hair); f(17, 6, 2, 11, hair); f(8, 3, 8, 1, hair); f(12, 7, 4, 1, hair) }
            2 => { f(5, 3, 14, 4, hair); f(4, 5, 3, 6, hair); f(17, 5, 3, 6, hair); f(7, 2, 10, 1, hair) }
            3 => { f(6, 4, 12, 2, hair); f(6, 5, 1, 4, hair); f(17, 5, 1, 4, hair); f(7, 3, 10, 1, hair) }
            4 => { f(6, 4, 12, 3, hair); f(6, 6, 2, 3, hair); f(16, 6, 2, 3, hair) }
            _ => { f(5, 8, 2, 5, hair); f(17, 8, 2, 5, hair) }
        }
        for x in [8, 14] {
            f(x, 10, 2, 2, 0xffffff);
            f(x + 1, 10, 1, 2, 0x2a1d2e);
            f(x, 8, 2, 1, low);
        }
        f(11, 12, 2, 1, dark);
        if beard {
            f(7, 13, 10, 4, hair);
            f(8, 17, 8, 1, hair);
        }
        f(10, 14, 4, 1, 0xb8404a);
        f(9, 13, 1, 1, if beard { hair } else { dark });
        f(14, 13, 1, 1, if beard { hair } else { dark });
        if glasses {
            for x in [7, 13] {
                f(x, 9, 4, 1, 0x2a1d2e);
                f(x, 12, 4, 1, 0x2a1d2e);
                f(x, 9, 1, 4, 0x2a1d2e);
                f(x + 3, 9, 1, 4, 0x2a1d2e);
            }
            f(11, 10, 2, 1, 0x2a1d2e);
        }
    } else if let Some(k) = pets::KINDS.get(i.wrapping_sub(PEOPLE.len())) {
        pets::picture(&mut c, 8, 20, 5, k, 0, 0, true);
    } else {
        match i - PEOPLE.len() - pets::KINDS.len() {
            // a robot, a rocket, a flower, a cactus, a planet, a cupcake
            0 => {
                f(11, 2, 2, 3, 0x6c6880); f(10, 1, 4, 2, 0xe0455a); f(5, 5, 14, 12, 0xb9b6c6); f(4, 8, 1, 6, 0x6c6880); f(19, 8, 1, 6, 0x6c6880);
                f(7, 8, 4, 4, 0x1b1726); f(13, 8, 4, 4, 0x1b1726); f(8, 9, 2, 2, 0x46c6d6); f(14, 9, 2, 2, 0x46c6d6); f(8, 14, 8, 2, 0x1b1726); f(9, 14, 1, 2, 0xffd35c); f(11, 14, 1, 2, 0xffd35c); f(13, 14, 1, 2, 0xffd35c);
                f(7, 18, 10, 6, 0x9a97aa); f(10, 20, 4, 2, 0xe0455a);
            }
            1 => {
                f(11, 2, 2, 2, 0xe0455a); f(10, 4, 4, 3, 0xe0455a); f(9, 7, 6, 10, 0xf4f0ea); f(13, 7, 2, 10, 0xc8c4d0); f(10, 9, 4, 4, 0x2a1d2e); f(11, 10, 2, 2, 0x46c6d6);
                f(6, 13, 3, 6, 0xe0455a); f(15, 13, 3, 6, 0xb8303f); f(10, 17, 4, 2, 0x6c6880); f(10, 19, 4, 2, 0xffd35c); f(11, 21, 2, 2, 0xf08a3c);
            }
            2 => {
                f(11, 13, 2, 11, 0x3f8a3c); f(13, 17, 4, 2, 0x5cb85c); f(7, 19, 4, 2, 0x5cb85c);
                for (x, y) in [(9, 2), (9, 10), (5, 6), (13, 6), (6, 3), (12, 3), (6, 9), (12, 9)] { f(x, y, 5, 4, 0xf07aa8) }
                f(9, 6, 5, 4, 0xffd35c); f(10, 7, 1, 1, 0x2a1d2e); f(12, 7, 1, 1, 0x2a1d2e);
            }
            3 => {
                f(9, 3, 6, 15, 0x4a9a52); f(10, 2, 4, 1, 0x4a9a52); f(4, 7, 3, 6, 0x4a9a52); f(6, 11, 3, 2, 0x4a9a52); f(17, 5, 3, 6, 0x4a9a52); f(15, 9, 3, 2, 0x4a9a52);
                f(10, 4, 1, 12, 0x6cc070); f(10, 8, 1, 1, 0x2a1d2e); f(13, 8, 1, 1, 0x2a1d2e); f(11, 10, 2, 1, 0x2a1d2e); f(11, 1, 3, 2, 0xf07aa8); f(6, 17, 12, 2, 0xd07040); f(7, 19, 10, 5, 0xb85a30);
            }
            4 => {
                c.round(Rect::new(24, 24, 48, 48), 24, 0xf0a860);
                let mut f = |x: i32, y: i32, w: i32, h: i32, p: Color| c.fill(Rect::new(x * 4, y * 4, w * 4, h * 4), p);
                f(7, 9, 10, 1, 0xd8804a); f(6, 13, 12, 1, 0xd8804a); f(8, 16, 8, 1, 0xd8804a);
                f(1, 13, 5, 1, 0xf4e0b0); f(18, 10, 5, 1, 0xf4e0b0); f(2, 14, 8, 1, 0xf4e0b0); f(10, 13, 8, 1, 0xf4e0b0); f(16, 12, 5, 1, 0xf4e0b0);
                f(3, 3, 1, 1, 0xffffff); f(20, 5, 1, 1, 0xffffff); f(18, 20, 1, 1, 0xffffff); f(5, 20, 1, 1, 0xffffff);
            }
            _ => {
                f(6, 14, 12, 2, 0xf4c87a); f(7, 16, 10, 7, 0xe08a50); f(9, 16, 1, 7, 0xb86a38); f(12, 16, 1, 7, 0xb86a38); f(15, 16, 1, 7, 0xb86a38);
                f(5, 10, 14, 4, 0xff9ac0); f(7, 7, 10, 3, 0xffb4d0); f(9, 5, 6, 2, 0xffc8dc); f(11, 2, 3, 3, 0xe0455a); f(8, 9, 1, 1, 0xffffff); f(14, 8, 1, 1, 0x46c6d6); f(11, 11, 1, 1, 0xffd35c); f(16, 12, 1, 1, 0xffffff);
            }
        }
    }
    c.px
}

/// Make the `i`th one the picture of who is here.
pub fn use_preset(i: usize, back: Color) {
    keep(&preset(i, back));
}

// --- the page ---------------------------------------------------------------------------------------------------
const INKS: [Color; 24] = [
    0x1b1726, 0x6c6880, 0xb9b6c6, 0xffffff, 0x573722, 0xa8683a, 0xf5c79a, 0xffe0c2, 0xb8303f, 0xe0455a, 0xf08a3c, 0xffd35c, 0x2f7d4a, 0x5cb85c, 0xa8e070, 0x46c6d6, 0x2a4c80, 0x3f6fe0, 0x7ab8ff, 0x9b7bf0, 0x7a2c6a, 0xe0609f, 0xffb4d0, 0xf4e7c8,
];
const TABS: [&str; 3] = ["Choose one", "Draw one", "Use a photo"];
const TOOLS: [&str; 5] = ["Pen", "Fill", "Take back", "Mirror", "Empty"];

pub struct FacePage {
    tab: usize,
    back: usize,
    chosen: Option<usize>,
    grid: Vec<Color>,
    undo: Vec<Vec<Color>>,
    ink: usize,
    fill: bool,
    mirror: bool,
    drag: bool,
    photo: Option<Picture>,
    zoom: i32,
    /// Where the middle of the cut is, in thousandths.
    at: (i32, i32),
    from: Option<(i32, i32)>,
    news: Option<Receiver<Option<Picture>>>,
    said: String,
    ask: Option<Asking>,
    asks: Vec<Ask>,
    name: String,
}
const HEAD: i32 = 66;

impl FacePage {
    pub fn new() -> FacePage {
        // what one has now is there to go on with
        let grid = current().map_or(vec![0xffe0c2; (GRID * GRID) as usize], |p| (0..GRID * GRID).map(|i| p[((i / GRID * 4 + 2) * SIDE + i % GRID * 4 + 2) as usize]).collect());
        FacePage { tab: 0, back: 5, chosen: None, grid, undo: vec![], ink: 0, fill: false, mirror: false, drag: false, photo: None, zoom: 0, at: (500, 500), from: None, news: None, said: String::new(), ask: None, asks: vec![], name: crate::easy::first_name() }
    }
    fn save(&mut self, px: &[Color]) {
        if !keep(px) {
            self.said = "It could not be saved. Is the disk full?".into();
        }
        self.asks.push(Ask::Set("face", format!("{}", self.asks.len())));
    }
    fn tabs(i: i32) -> Rect {
        Rect::new(236 + i * 136, HEAD + 16, 130, 30)
    }
    fn one(i: i32) -> Rect {
        Rect::new(236 + i % 8 * 62, HEAD + 60 + i / 8 * 62, 56, 56)
    }
    fn back_box(i: i32) -> Rect {
        Rect::new(236 + i * 41, HEAD + 60 + 4 * 62 + 28, 36, 28)
    }
    const FIELD: Rect = Rect::new(236, HEAD + 60, 336, 336);
    fn tool(i: i32) -> Rect {
        Rect::new(590, HEAD + 60 + i * 36, 110, 30)
    }
    fn ink_box(i: i32) -> Rect {
        Rect::new(590 + i % 4 * 28, HEAD + 246 + i / 4 * 25, 25, 22)
    }
    fn drawn(&self) -> Vec<Color> {
        (0..SIDE * SIDE).map(|i| self.grid[(i / SIDE / 4 * GRID + i % SIDE / 4) as usize]).collect()
    }
    fn dot(&mut self, x: i32, y: i32) {
        let f = FacePage::FIELD;
        let (gx, gy) = ((x - f.x).div_euclid(14), (y - f.y).div_euclid(14));
        if !(0..GRID).contains(&gx) || !(0..GRID).contains(&gy) {
            return;
        }
        let ink = INKS[self.ink];
        if self.fill {
            let old = self.grid[(gy * GRID + gx) as usize];
            let mut todo = vec![(gx, gy)];
            while let Some((x, y)) = todo.pop() {
                if (0..GRID).contains(&x) && (0..GRID).contains(&y) && old != ink && self.grid[(y * GRID + x) as usize] == old {
                    self.grid[(y * GRID + x) as usize] = ink;
                    todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
                }
            }
            return;
        }
        self.grid[(gy * GRID + gx) as usize] = ink;
        if self.mirror {
            self.grid[(gy * GRID + GRID - 1 - gx) as usize] = ink;
        }
    }
    /// The chosen part of the photo.
    fn cut(&self) -> Option<Vec<Color>> {
        let (w, h, px) = self.photo.as_ref()?;
        let side = (*w).min(*h) * [100, 70, 45][self.zoom as usize] / 100;
        let (x0, y0) = ((w - side) * self.at.0 / 1000, (h - side) * self.at.1 / 1000);
        // each point the middle of a few of the photo's
        Some((0..SIDE * SIDE).map(|i| {
            let at = |dx: i32, dy: i32| {
                let x = x0 + ((i % SIDE * 2 + dx) * side / (2 * SIDE)).clamp(0, side - 1);
                let y = y0 + ((i / SIDE * 2 + dy) * side / (2 * SIDE)).clamp(0, side - 1);
                px[(y * w + x) as usize]
            };
            mix(mix(at(0, 0), at(1, 0), 128), mix(at(0, 1), at(1, 1), 128), 128)
        }).collect())
    }
    fn choose(&mut self) {
        let d = home().join("Pictures");
        let d = if d.is_dir() { d } else { home() };
        self.ask = asking("photo", &["--title", "Choose a photo", "--ok-label", "Use it", "--fselect", &format!("{}/", d.display()), "0", "0"]);
    }
    fn answers(&mut self) {
        let Some((_, code, path)) = answered(&mut self.ask) else { return };
        if code == 0 && !path.trim().is_empty() {
            let p = PathBuf::from(path.trim());
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(decode(&p, 1200, 1200)));
            (self.news, self.said) = (Some(rx), "One moment…".into());
        }
    }
}

impl Native for FacePage {
    fn title(&self) -> String {
        "Your picture".into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 520)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let left = Rect::new(r.x, r.y + HEAD, 212, (r.h - HEAD).max(0));
        c.fill(left, mix(l.panel, l.line, 60));
        draw(c, Rect::new(r.x + 32, r.y + HEAD + 26, 148, 148), &self.name, l);
        crate::words::raw(|| c.text_center(Rect::new(left.x, r.y + HEAD + 186, left.w, 18), &self.name, l.text));
        c.text_center(Rect::new(left.x, r.y + HEAD + 208, left.w, 18), "This is how you look", l.dim);
        button(c, Rect::new(r.x + 36, r.y + HEAD + 240, 140, 30), "Only my letter", l, false);
        for (i, t) in TABS.iter().enumerate() {
            button(c, FacePage::tabs(i as i32).shift(r.x, r.y), t, l, i == self.tab);
        }
        match self.tab {
            0 => {
                let back = ACCENTS[self.back];
                for i in 0..count() {
                    let q = FacePage::one(i as i32).shift(r.x, r.y);
                    let on = self.chosen == Some(i);
                    c.round(q, 28, if on { l.accent } else { mix(l.panel, l.text, 70) });
                    round_picture(c, q.inset(if on { 3 } else { 1 }), Some(&preset(i, back)), "", l);
                }
                c.text(r.x + 236, r.y + HEAD + 60 + 4 * 62 + 6, "Behind it", l.text);
                for (i, a) in ACCENTS.iter().enumerate() {
                    let q = FacePage::back_box(i as i32).shift(r.x, r.y);
                    c.chip(q, if i == self.back { l.text } else { mix(l.panel, l.text, 60) });
                    c.chip_in(q, if i == self.back { 3 } else { 1 }, *a);
                }
            }
            1 => {
                let f = FacePage::FIELD.shift(r.x, r.y);
                c.fill(f.inset(-1), mix(l.panel, l.text, 90));
                for (i, p) in self.grid.iter().enumerate() {
                    let i = i as i32;
                    c.fill(Rect::new(f.x + i % GRID * 14, f.y + i / GRID * 14, 14, 14), *p);
                    c.shade(Rect::new(f.x + i % GRID * 14, f.y + i / GRID * 14, 14, 1), 0x808080, 40);
                    c.shade(Rect::new(f.x + i % GRID * 14, f.y + i / GRID * 14, 1, 14), 0x808080, 40);
                }
                if self.mirror {
                    c.shade(Rect::new(f.x + f.w / 2 - 1, f.y, 2, f.h), l.accent, 150);
                }
                for (i, t) in TOOLS.iter().enumerate() {
                    button(c, FacePage::tool(i as i32).shift(r.x, r.y), t, l, match i { 0 => !self.fill, 1 => self.fill, 3 => self.mirror, _ => false });
                }
                for (i, p) in INKS.iter().enumerate() {
                    let q = FacePage::ink_box(i as i32).shift(r.x, r.y);
                    c.chip(q, if i == self.ink { l.text } else { mix(l.panel, l.text, 60) });
                    c.chip_in(q, if i == self.ink { 3 } else { 1 }, *p);
                }
            }
            _ => {
                button(c, Rect::new(r.x + 236, r.y + HEAD + 62, 180, 32), "Choose a photo…", l, self.photo.is_none());
                let f = Rect::new(r.x + 236, r.y + HEAD + 108, 288, 288);
                c.fill(f.inset(-1), mix(l.panel, l.text, 90));
                match self.cut() {
                    Some(px) => {
                        c.stretch(&px, SIDE, SIDE, f);
                        for (i, t) in ["All of it", "Closer", "Closest"].iter().enumerate() {
                            button(c, Rect::new(r.x + 540, r.y + HEAD + 108 + i as i32 * 38, 110, 32), t, l, self.zoom == i as i32);
                        }
                        c.text(r.x + 540, r.y + HEAD + 234, "Drag the photo to", l.dim);
                        c.text(r.x + 540, r.y + HEAD + 252, "move it.", l.dim);
                    }
                    None => {
                        c.fill(f, l.well);
                        c.text_center(f, if self.said.is_empty() { "Any picture from your computer" } else { &self.said }, l.dim);
                    }
                }
            }
        }
        crate::tune::head(c, r, l, "Settings:Face", "Your picture", "On the lock screen and in Programs");
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.answers();
            return used;
        }
        match k.sym {
            Sym::Char('z') if k.mods & CTRL != 0 && self.tab == 1 => {
                if let Some(g) = self.undo.pop() {
                    self.grid = g;
                    let px = self.drawn();
                    self.save(&px);
                }
            }
            Sym::Tab => self.tab = (self.tab + 1) % 3,
            Sym::Enter if self.tab == 2 => self.choose(),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        match m {
            Mouse::Move if self.drag => {
                self.dot(x, y);
                return true;
            }
            Mouse::Move => {
                let Some((a, b)) = self.from else { return false };
                self.at = ((self.at.0 - (x - a) * 3).clamp(0, 1000), (self.at.1 - (y - b) * 3).clamp(0, 1000));
                self.from = Some((x, y));
                return true;
            }
            Mouse::Up(_) => {
                if std::mem::take(&mut self.drag) {
                    let px = self.drawn();
                    self.save(&px);
                } else if self.from.take().is_some() {
                    if let Some(px) = self.cut() {
                        self.save(&px);
                    }
                } else {
                    return false;
                }
                return true;
            }
            Mouse::Down(1) | Mouse::Double => {}
            _ => return false,
        }
        if y < HEAD {
            if x < 56 {
                self.asks.push(Ask::Close);
            }
            return true;
        }
        if Rect::new(36, HEAD + 240, 140, 30).contains(x, y) {
            let _ = std::fs::remove_file(file());
            let _ = std::fs::remove_file(home().join(".face"));
            self.chosen = None;
            return true;
        }
        if let Some(i) = (0..3).find(|i| FacePage::tabs(*i).contains(x, y)) {
            self.tab = i as usize;
            return true;
        }
        match self.tab {
            0 => {
                let new = (0..count()).find(|i| FacePage::one(*i as i32).contains(x, y));
                let back = (0..ACCENTS.len()).find(|i| FacePage::back_box(*i as i32).contains(x, y));
                self.chosen = new.or(self.chosen);
                self.back = back.unwrap_or(self.back);
                if let Some(i) = self.chosen.filter(|_| new.is_some() || back.is_some()) {
                    let px = preset(i, ACCENTS[self.back]);
                    self.grid = (0..GRID * GRID).map(|i| px[((i / GRID * 4 + 2) * SIDE + i % GRID * 4 + 2) as usize]).collect();
                    self.save(&px);
                }
            }
            1 => {
                if FacePage::FIELD.contains(x, y) {
                    self.undo.push(self.grid.clone());
                    if self.undo.len() > 60 {
                        self.undo.remove(0);
                    }
                    self.drag = true;
                    self.dot(x, y);
                } else if let Some(i) = (0..INKS.len()).find(|i| FacePage::ink_box(*i as i32).contains(x, y)) {
                    self.ink = i;
                } else if let Some(i) = (0..TOOLS.len()).find(|i| FacePage::tool(*i as i32).contains(x, y)) {
                    match i {
                        0 | 1 => self.fill = i == 1,
                        3 => self.mirror = !self.mirror,
                        _ => {
                            if i == 2 {
                                if let Some(g) = self.undo.pop() {
                                    self.grid = g;
                                }
                            } else {
                                self.undo.push(self.grid.clone());
                                self.grid = vec![INKS[self.ink]; (GRID * GRID) as usize];
                            }
                            let px = self.drawn();
                            self.save(&px);
                        }
                    }
                }
            }
            _ => {
                if Rect::new(236, HEAD + 62, 180, 32).contains(x, y) {
                    self.choose();
                } else if self.photo.is_some() {
                    if let Some(i) = (0..3).find(|i| Rect::new(540, HEAD + 108 + i * 38, 110, 32).contains(x, y)) {
                        self.zoom = i;
                        if let Some(px) = self.cut() {
                            self.save(&px);
                        }
                    } else if Rect::new(236, HEAD + 108, 288, 288).contains(x, y) {
                        self.from = Some((x, y));
                    }
                }
            }
        }
        true
    }
    fn tick(&mut self) -> bool {
        let Some(p) = self.news.as_ref().and_then(|n| n.try_recv().ok()) else { return false };
        self.news = None;
        self.said = if p.is_none() { "That is not a picture I can read.".into() } else { String::new() };
        if p.is_some() {
            (self.photo, self.zoom, self.at) = (p, 0, (500, 500));
            if let Some(px) = self.cut() {
                self.save(&px);
            }
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        self.ask.as_mut().is_some_and(|a| a.form.paste(t))
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, _: &Path) -> bool {
        true
    }
    fn dump(&self) -> String {
        format!("{} {:?} {}", TABS[self.tab], self.chosen, self.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_the_ready_made_ones_differ() {
        let v: Vec<Vec<Color>> = (0..count()).map(|i| preset(i, 0x336699)).collect();
        for (i, a) in v.iter().enumerate() {
            assert!(a.len() == (SIDE * SIDE) as usize && v[..i].iter().all(|b| a != b), "{}", i);
        }
    }

    #[test]
    fn drawing_and_photos() {
        let mut p = FacePage::new();
        p.grid = vec![0; (GRID * GRID) as usize];
        (p.ink, p.mirror) = (3, true);
        let f = FacePage::FIELD;
        p.dot(f.x + 2, f.y + 2);
        assert!(p.grid[0] == 0xffffff && p.grid[GRID as usize - 1] == 0xffffff && p.grid[1] == 0);
        (p.ink, p.fill) = (9, true);
        p.dot(f.x + 100, f.y + 100);
        assert_eq!(p.grid.iter().filter(|c| **c == INKS[9]).count(), (GRID * GRID) as usize - 2);
        // a wide photo: the middle of it, then its left end
        let (w, h) = (300, 100);
        p.photo = Some((w, h, (0..w * h).map(|i| (i % w) as u32).collect()));
        let c = p.cut().unwrap();
        assert!((98..=102).contains(&c[0]) && (196..=200).contains(&c[SIDE as usize - 1]), "{} {}", c[0], c[SIDE as usize - 1]);
        p.at = (0, 0);
        assert!(p.cut().unwrap()[0] < 3);
    }
}
