//! How the desktop looks: its colours, its wallpapers and its settings
//! (~/.config/megabyte/settings, KEY=VALUE lines).
use crate::gfx::{luma, mix, Canvas, Color, Rect, BAYER};
use crate::term::VGA_COLOURS;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub id: &'static str,
    pub name: &'static str,
    /// Windows and menus.
    pub panel: Color,
    /// Fields, lists and what lies deeper.
    pub well: Color,
    /// The dark outline around everything.
    pub line: Color,
    /// The light edge at the top of raised things.
    pub edge: Color,
    pub text: Color,
    pub dim: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Title bars of windows that are not in use.
    pub idle: Color,
    /// The sky of the wallpapers, from the top down.
    pub sky: [Color; 5],
    pub hills: [Color; 3],
    pub glow: Color,
}

pub const LOOKS: [Look; 12] = [
    Look {
        id: "dusk", name: "Dusk", panel: 0x2d2a47, well: 0x201d35, line: 0x0f0d1c, edge: 0x4a4570, text: 0xf6ecd9, dim: 0xa79fc4,
        accent: 0xff7a59, on_accent: 0x2a0f14, idle: 0x423d66, sky: [0x1a1633, 0x3a2358, 0x7a3068, 0xd65a5e, 0xffb067], hills: [0x4b2a5e, 0x2c1f49, 0x171430], glow: 0xffe3a3,
    },
    Look {
        id: "paper", name: "Paper", panel: 0xf1e6cf, well: 0xfffaf0, line: 0x3a3042, edge: 0xffffff, text: 0x2c2436, dim: 0x857890,
        accent: 0x2f8f83, on_accent: 0xfffaf0, idle: 0xd5c6ab, sky: [0x8cc9cf, 0xa9d8d0, 0xcfe6cf, 0xf3ecc8, 0xfbe0ae], hills: [0x9dbb8a, 0x6f9b78, 0x477a69], glow: 0xfffbe8,
    },
    Look {
        id: "mint", name: "Mint", panel: 0x1f3a3c, well: 0x15292c, line: 0x081517, edge: 0x35605f, text: 0xe6f7ea, dim: 0x8fb8ae,
        accent: 0x5fe0a0, on_accent: 0x07261a, idle: 0x2f5654, sky: [0x0b1e2b, 0x10394a, 0x17605f, 0x3a9a7b, 0xb4e39a], hills: [0x1d5a55, 0x12403f, 0x0a2629], glow: 0xf2ffd0,
    },
    Look {
        id: "frost", name: "Frost", panel: 0xdfe8f2, well: 0xf8fbff, line: 0x27324a, edge: 0xffffff, text: 0x1d2740, dim: 0x6d7b98,
        accent: 0x4a63d8, on_accent: 0xffffff, idle: 0xb9c8dc, sky: [0x5a7fc4, 0x82a6dc, 0xaecbec, 0xd6e6f6, 0xf6f4f0], hills: [0xc4d6ea, 0x96b1d2, 0x6484b0], glow: 0xffffff,
    },
    Look {
        id: "amber", name: "Amber", panel: 0x221703, well: 0x150e01, line: 0x000000, edge: 0x4e360a, text: 0xffc04a, dim: 0xb07c1e,
        accent: 0xffb000, on_accent: 0x1a1000, idle: 0x3c2a08, sky: [0x080500, 0x150e01, 0x2c1d04, 0x5a3c08, 0xa06c10], hills: [0x3a2706, 0x231703, 0x0e0900], glow: 0xffd070,
    },
    Look {
        id: "ocean", name: "Ocean", panel: 0x16324f, well: 0x0e2339, line: 0x06121f, edge: 0x2d5a83, text: 0xe8f4ff, dim: 0x93b4d1,
        accent: 0x3fd0e0, on_accent: 0x04222b, idle: 0x24496c, sky: [0x081a33, 0x0f3560, 0x1d6590, 0x4fb0c4, 0xd8f0d0], hills: [0x1a5578, 0x10395a, 0x08203a], glow: 0xfff3c4,
    },
    Look {
        id: "candy", name: "Candy", panel: 0xffe3ee, well: 0xfff7fa, line: 0x4a2440, edge: 0xffffff, text: 0x43203a, dim: 0x9a6a88,
        accent: 0xd83a86, on_accent: 0xffffff, idle: 0xf2bfd4, sky: [0xb59af0, 0xd6a8ee, 0xf4b4dc, 0xffcbd6, 0xffeccf], hills: [0xf59ec4, 0xd97cb4, 0xa85c9c], glow: 0xfffbe0,
    },
    Look {
        id: "peach", name: "Peach", panel: 0xffe9d6, well: 0xfff9f2, line: 0x4a2c22, edge: 0xffffff, text: 0x45281f, dim: 0x9a7362,
        accent: 0xd9532f, on_accent: 0xffffff, idle: 0xf0c8ac, sky: [0x7fb4d8, 0xb9cfd8, 0xf2d6bc, 0xffc398, 0xffe6b8], hills: [0xe8a37c, 0xc77a62, 0x8f5450], glow: 0xfff8dc,
    },
    Look {
        id: "lilac", name: "Lilac", panel: 0xe9e2f8, well: 0xfaf7ff, line: 0x332a4a, edge: 0xffffff, text: 0x2d2542, dim: 0x7d7199,
        accent: 0x7447d0, on_accent: 0xffffff, idle: 0xcbbfe6, sky: [0x7f86d8, 0xa49be0, 0xc8b2e8, 0xe6ccec, 0xfbe6ea], hills: [0xb39ad8, 0x8a74bc, 0x5f5092], glow: 0xffffff,
    },
    Look {
        id: "cocoa", name: "Cocoa", panel: 0x3c2a24, well: 0x2a1c18, line: 0x140c0a, edge: 0x66493e, text: 0xfbeedd, dim: 0xc2a28e,
        accent: 0xf0b060, on_accent: 0x2c1804, idle: 0x56403a, sky: [0x24161a, 0x4a2a2c, 0x7d443a, 0xc07a4c, 0xf5cf8a], hills: [0x5c3a30, 0x3e2622, 0x211311], glow: 0xffe9b8,
    },
    Look {
        id: "slate", name: "Slate", panel: 0x2a2e36, well: 0x1d2026, line: 0x0b0d10, edge: 0x4b5260, text: 0xeef1f6, dim: 0x9ea7b6,
        accent: 0x6aa8ff, on_accent: 0x061a33, idle: 0x3d434e, sky: [0x12151c, 0x222a38, 0x3c4a60, 0x708098, 0xc8d2dc], hills: [0x3a4456, 0x262e3c, 0x141a24], glow: 0xf4f7ff,
    },
    // (for people who do not see well)
    Look {
        id: "contrast", name: "Contrast", panel: 0x000000, well: 0x000000, line: 0x6a6a6a, edge: 0xffffff, text: 0xffffff, dim: 0xd0d0d0,
        accent: 0xffe600, on_accent: 0x000000, idle: 0x303030, sky: [0x000000, 0x0a0a0a, 0x141414, 0x222222, 0x3a3a3a], hills: [0x262626, 0x161616, 0x080808], glow: 0xffffff,
    },
];

pub fn look(id: &str) -> Look {
    *LOOKS.iter().find(|l| l.id == id).unwrap_or(&LOOKS[0])
}

/// Hue 0 to 360, saturation and lightness 0 to 1.
fn hsl(h: f32, s: f32, l: f32) -> Color {
    let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0 + 0.5) as u32
    };
    f(0.0) << 16 | f(8.0) << 8 | f(4.0)
}
fn to_hsl(c: Color) -> (f32, f32, f32) {
    let v = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32 / 255.0);
    let (hi, lo) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
    let (l, d) = ((hi + lo) / 2.0, hi - lo);
    if d < 0.002 {
        return (0.0, 0.0, l);
    }
    let h = if hi == v[0] { (v[1] - v[2]) / d } else if hi == v[1] { (v[2] - v[0]) / d + 2.0 } else { (v[0] - v[1]) / d + 4.0 };
    ((h * 60.0).rem_euclid(360.0), d / (1.0 - (2.0 * l - 1.0).abs()).max(0.01), l)
}

/// Dark windows with light writing?
pub fn is_dark(l: &Look) -> bool {
    luma(l.panel) < 128
}

/// The two colours of the sign on a window: the light one would not be seen on
/// a light window.
pub fn sign(l: &Look) -> [Color; 2] {
    [l.accent, if is_dark(l) { l.glow } else { mix(l.accent, l.line, 120) }]
}

/// The same look by day or by night: its own hues, the other way round.
pub fn in_mode(l: &Look, dark: bool) -> Look {
    if is_dark(l) == dark {
        return *l;
    }
    let mut n = *l;
    if l.id == "contrast" {
        // (only dark by itself)
        (n.panel, n.well, n.text, n.dim, n.edge, n.idle) = (0xffffff, 0xffffff, 0x000000, 0x2c2c2c, 0x000000, 0xd0d0d0);
        (n.accent, n.on_accent) = (0x0000b0, 0xffffff);
        return n;
    }
    let (h, s, _) = to_hsl(l.panel);
    let (ah, a_s, al) = to_hsl(l.accent);
    if dark {
        let s = s.min(0.45) * 0.6 + 0.04;
        (n.panel, n.well, n.line, n.edge) = (hsl(h, s, 0.19), hsl(h, s, 0.13), hsl(h, s, 0.05), hsl(h, s, 0.34));
        (n.text, n.dim, n.idle) = (hsl(h, 0.35, 0.94), hsl(h, 0.2, 0.71), hsl(h, s, 0.29));
        n.accent = hsl(ah, a_s, al.max(0.64));
    } else {
        let s = s.min(0.6) * 0.8 + 0.08;
        (n.panel, n.well, n.line, n.edge) = (hsl(h, s, 0.91), hsl(h, s, 0.98), hsl(h, 0.28, 0.2), 0xffffff);
        (n.text, n.dim, n.idle) = (hsl(h, 0.35, 0.14), hsl(h, 0.16, 0.45), hsl(h, s * 0.7, 0.8));
        n.accent = hsl(ah, a_s, al.min(0.42));
    }
    n.on_accent = if luma(n.accent) > 115 { 0x1b1726 } else { 0xffffff };
    n
}

/// The colours of the wallpapers come from the accent colour, lighter in a
/// light look.
pub fn painted(l: &Look) -> Look {
    let (h, s, _) = to_hsl(l.accent);
    let c = |d: f32, k: f32, v: f32| hsl(h + d, s * k, v);
    let mut n = *l;
    if is_dark(l) {
        n.sky = [c(-22.0, 0.55, 0.09), c(-15.0, 0.55, 0.19), c(-8.0, 0.58, 0.34), c(5.0, 0.75, 0.55), c(22.0, 0.9, 0.78)];
        n.hills = [c(-20.0, 0.45, 0.27), c(-24.0, 0.45, 0.17), c(-28.0, 0.45, 0.085)];
        n.glow = c(28.0, 1.0, 0.89);
    } else {
        n.sky = [c(-14.0, 0.62, 0.62), c(-9.0, 0.6, 0.71), c(-3.0, 0.6, 0.8), c(8.0, 0.65, 0.88), c(20.0, 0.75, 0.94)];
        n.hills = [c(-10.0, 0.4, 0.68), c(-14.0, 0.4, 0.53), c(-18.0, 0.42, 0.37)];
        n.glow = c(24.0, 0.8, 0.97);
    }
    n
}

/// One of the looks as it is shown now: by day or night if that was chosen.
pub fn shown(l: &Look, mode: &str) -> Look {
    painted(&match mode {
        "dark" => in_mode(l, true),
        "light" => in_mode(l, false),
        _ => *l,
    })
}

/// The look of the settings, with an accent colour of one's own.
pub fn chosen(s: &Settings) -> Look {
    let mut l = shown(&look(&s.get("look", "dusk")), &s.get("mode", ""));
    if let Ok(c) = u32::from_str_radix(&s.get("accent", ""), 16) {
        l.accent = c & 0xffffff;
        l.on_accent = if luma(l.accent) > 115 { 0x1b1726 } else { 0xffffff };
        l = painted(&l);
    }
    l
}

/// Accent colours to choose from.
pub const ACCENTS: [Color; 12] = [0xff7a59, 0xf5c542, 0x8fcf4a, 0x3fb68b, 0x2fb3c9, 0x4a86f0, 0x7a6af5, 0xb56cf0, 0xe860a8, 0xe0455a, 0xa9744a, 0x9aa3b8];

/// The colour at a place of the colour field: hue across, light to dark down.
pub fn field_colour(x: i32, w: i32, y: i32, h: i32) -> Color {
    let hue = x * 1536 / w.max(1);
    let up = (hue % 256) as u32;
    let (r, g, b) = match hue / 256 {
        0 => (255, up, 0),
        1 => (255 - up, 255, 0),
        2 => (0, 255, up),
        3 => (0, 255 - up, 255),
        4 => (up, 0, 255),
        _ => (255, 0, 255 - up),
    };
    let c = r << 16 | g << 8 | b;
    let t = y * 400 / h.max(1);
    if t < 170 { mix(c, 0xffffff, (170 - t) as u32) } else { mix(c, 0, (t - 170) as u32 * 3 / 4) }
}

/// A program's colour, by its category in the Programs menu.
pub fn category_colour(cat: &str) -> Color {
    match cat {
        "main" => 0xff7a59,
        "internet" => 0x35b6c4,
        "media" => 0xe0609f,
        "accessories" => 0xf0b33c,
        "games" => 0x74bf4b,
        "system" => 0x8f95b8,
        "native" => 0x9b7bf0,
        _ => 0xb08968,
    }
}

pub const WALLPAPERS: [(&str, &str); 51] = [
    ("living", "Living valley"), ("hdd", "Open hard drive"),
        ("hills", "Hills"), ("mountains", "Mountains"), ("beach", "Beach"), ("forest", "Forest"), ("meadow", "Meadow"), ("desert", "Desert"),
    ("balloons", "Balloons"), ("sky", "Sky"), ("aurora", "Northern lights"), ("underwater", "Under water"), ("space", "Space"), ("city", "City at night"),
    ("gadgets", "Everything flies"), ("floppies", "Floppy disks"), ("sticks", "Flash drives"), ("drives", "Hard drives"), ("ssds", "SSDs"), ("discs", "Discs"),
    ("cassettes", "Cassettes"), ("circuit", "Circuit"), ("grid", "Neon grid"), ("blocks", "Blocks"), ("weave", "Weave"),
    ("lake", "Mountain lake"), ("canyon", "Canyon"), ("lavender", "Lavender"), ("volcano", "Volcano"), ("islands", "Islands"), ("lighthouse", "Lighthouse"),
    ("planet", "Planet"), ("galaxy", "Galaxy"), ("window", "Rain on the window"), ("lights", "Lights"), ("contours", "Contours"), ("hexagons", "Hexagons"),
    ("tools", "Tools"), ("toolroll", "Tool roll"), ("balls", "Sports balls"), ("soccer", "Soccer field"), ("gridiron", "Football field"), ("basketball", "Basketball court"),
    ("tennis", "Tennis court"), ("rink", "Ice rink"), ("swimming", "Swimming pool"), ("athletics", "Running track"), ("tabletennis", "Table tennis"),
    ("folds", "Folds"), ("terrazzo", "Terrazzo"), ("plain", "Plain"),
];

pub struct Settings {
    values: BTreeMap<String, String>,
    path: PathBuf,
}

pub fn config() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
}

/// Clocks show 1 to 12 instead of 0 to 23 (Settings > Clock).
pub static TWELVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn twelve() -> bool {
    TWELVE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

/// A file of Kilobyte's settings (~/.config/kilobyte/NAME), trimmed.
pub fn kilobyte_setting(name: &str) -> Option<String> {
    std::fs::read_to_string(config().join("kilobyte").join(name)).ok().map(|s| s.trim().to_string())
}

/// The noX edition: its desktop is only for the computer's own screen, never on
/// an X server. (X programs open in windows there as well.)
pub fn no_x() -> bool {
    std::path::Path::new("/etc/kilobyte/nox").exists()
}

/// The light edition (the first Raspberry Pis): lighter settings until
/// somebody changes them (tune.rs), and larger pixels (console.rs).
pub fn light() -> bool {
    static LIGHT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LIGHT.get_or_init(|| std::path::Path::new("/etc/kilobyte/light").exists())
}

impl Settings {
    pub fn load() -> Settings {
        let path = config().join("megabyte/settings");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let values = text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
        Settings { values, path }
    }
    pub fn get(&self, k: &str, default: &str) -> String {
        self.values.get(k).cloned().unwrap_or_else(|| default.to_string())
    }
    /// As if it had never been set.
    pub fn unset(&mut self, k: &str) {
        if self.values.remove(k).is_some() {
            self.write();
        }
    }
    /// All but these.
    pub fn clear(&mut self, keep: &[&str]) {
        self.values.retain(|k, _| keep.contains(&k.as_str()));
        self.write();
    }
    pub fn int(&self, k: &str, default: i32) -> i32 {
        self.values.get(k).and_then(|v| v.parse().ok()).unwrap_or(default)
    }
    pub fn set(&mut self, k: &str, v: &str) {
        self.values.insert(k.into(), v.replace('\n', " "));
        self.write();
    }
    fn write(&self) {
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let text: String = self.values.iter().map(|(k, v)| format!("{}={}\n", k, v)).collect();
        let new = self.path.with_extension("new");
        if std::fs::write(&new, text).is_ok() {
            let _ = std::fs::rename(&new, &self.path);
        }
    }
}

/// The 16 colours of the text windows: the usual ones, a little softer, on the
/// look's own dark ground.
pub fn text_colours(l: &Look) -> [u32; 16] {
    let dark = luma(l.well) < 110;
    let ground = if dark { l.well } else { mix(l.line, 0x000000, 90) };
    let ink = if dark { mix(l.text, 0xffffff, 60) } else { 0xeae6f0 };
    let mut out = VGA_COLOURS;
    if l.id == "contrast" {
        return out;
    }
    for (i, o) in out.iter_mut().enumerate() {
        *o = match i {
            0 => ground,
            7 => mix(ink, ground, 34),
            8 => mix(ink, ground, 140),
            15 => mix(ink, 0xffffff, 150),
            1 => mix(0x3f5fd0, ground, 40),
            9 => 0x7d9bff,
            _ => mix(*o, ink, if i < 8 { 45 } else { 30 }),
        };
    }
    out
}

// --- wallpapers -----------------------------------------------------------------
/// A small number that is always the same for the same place.
pub fn hash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e3779b1) ^ (y as u32).wrapping_mul(0x85ebca77);
    h ^= h >> 15;
    h = h.wrapping_mul(0xc2b2ae3d);
    h ^ h >> 13
}

/// Whole numbers in, a hilly line out (0..1024), without floating point noise.
pub fn ridge(x: i32, step: i32, seed: i32) -> i32 {
    let step = step.max(1);
    let (i, f) = (x.div_euclid(step), x.rem_euclid(step));
    let v = |i: i32| (hash(i, seed) & 1023) as i32;
    let t = f * 1024 / step;
    let s = t * t / 1024 * (3 * 1024 - 2 * t) / 1024;
    v(i) + (v(i + 1) - v(i)) * s / 1024
}

fn sky(c: &mut Canvas, l: &Look, to: i32) {
    let n = l.sky.len() as i32 - 1;
    for y in 0..c.h {
        let t = (y * n * 256 / to.max(1)).min(n * 256 - 1);
        let (i, f) = ((t / 256) as usize, (t % 256) as u32);
        // Bands with dithered edges, like a picture with few colours.
        let steps = 4;
        let (level, part) = (f * steps / 256, f * steps % 256);
        for x in 0..c.w {
            let up = (part / 16 > BAYER[(y & 3) as usize][(x & 3) as usize]) as u32;
            let p = mix(l.sky[i], l.sky[i + 1], (level + up) * 256 / steps);
            c.px[(y * c.w + x) as usize] = p;
        }
    }
}

fn stars(c: &mut Canvas, l: &Look, to: i32) {
    for y in 0..to {
        for x in 0..c.w {
            let h = hash(x, y);
            if h % 1500 < 2 && (h >> 12) as i32 % to > y {
                let i = (y * c.w + x) as usize;
                c.px[i] = mix(c.px[i], l.glow, if h % 1500 == 0 { 230 } else { 120 });
            }
        }
    }
}

fn hill(c: &mut Canvas, base: i32, high: i32, step: i32, seed: i32, col: Color, rim: Color) {
    for x in 0..c.w {
        let top = base - (ridge(x, step, seed) * 3 + ridge(x, step / 3, seed + 9)) * high / 4096;
        for y in top.max(0)..c.h {
            let d = y - top;
            let p = if d < 2 || (d < 14 && BAYER[(y & 3) as usize][(x & 3) as usize] as i32 > d + 1) { rim } else { col };
            c.px[(y * c.w + x) as usize] = p;
        }
    }
}

/// The wallpaper `name`, drawn with pixels twice as large.
pub fn wallpaper(name: &str, l: &Look, w: i32, h: i32) -> Canvas {
    if name == "living" {
        return crate::living::now(w, h, "");
    }
    if name == "hdd" {
        return crate::hdd::Hdd::new(w, h, 1, l).picture();
    }
    if !matches!(name, "hills" | "city" | "sky" | "blocks" | "weave" | "plain") {
        if let Some(c) = crate::fine::pixels(name, l, w, h) {
            return c;
        }
    }
    let n = 2;
    let mut c = Canvas::new((w + n - 1) / n, (h + n - 1) / n);
    let (cw, ch) = (c.w, c.h);
    match name {
        "plain" => c.fill(c.all(), l.hills[1]),
        "weave" => {
            for y in 0..ch {
                for x in 0..cw {
                    let (a, b) = (x.rem_euclid(16), y.rem_euclid(16));
                    let p = match ((x / 16 + y / 16) & 1 == 0, a.min(15 - a) < 2, b.min(15 - b) < 2) {
                        (true, _, false) => mix(l.hills[1], l.hills[0], 128),
                        (false, false, _) => l.hills[1],
                        _ => l.hills[2],
                    };
                    c.px[(y * cw + x) as usize] = p;
                }
            }
        }
        "blocks" => {
            sky(&mut c, l, ch);
            let s = 20;
            for x in 0..=cw / s {
                let up = ch / s * (ridge(x * 64, 300, 5) / 2 + 200) / 1024;
                for k in 0..up {
                    let shade = [l.hills[0], l.hills[1], l.hills[2], l.sky[2]][(hash(x, k) % 4) as usize];
                    let r = Rect::new(x * s, ch - (k + 1) * s, s, s);
                    c.fill(r, shade);
                    c.fill(Rect::new(r.x, r.y, s, 1), mix(shade, l.glow, 70));
                    c.fill(Rect::new(r.x, r.y, 1, s), mix(shade, l.glow, 40));
                    c.fill(Rect::new(r.x, r.bottom() - 1, s, 1), mix(shade, 0, 110));
                    c.fill(Rect::new(r.right() - 1, r.y, 1, s), mix(shade, 0, 90));
                }
            }
        }
        "city" => {
            sky(&mut c, l, ch);
            stars(&mut c, l, ch * 2 / 3);
            for (k, (col, unit, high)) in [(l.hills[0], 22, 60), (l.hills[1], 30, 46), (l.hills[2], 40, 30)].iter().enumerate() {
                let mut x = -7 * k as i32;
                let mut i = 0;
                while x < cw {
                    let r = hash(i, k as i32 + 40);
                    let bw = unit / 2 + (r % *unit as u32) as i32;
                    let bh = ch * (high / 2 + (r >> 8) as i32 % high) / 100;
                    c.fill(Rect::new(x, ch - bh, bw, bh), *col);
                    if r >> 20 & 3 == 0 {
                        c.fill(Rect::new(x + bw / 2, ch - bh - 9, 1, 9), *col);
                    }
                    for wy in (ch - bh + 4..ch).step_by(6) {
                        for wx in (x + 3..x + bw - 3).step_by(5) {
                            if hash(wx, wy) % 5 == 0 {
                                c.fill(Rect::new(wx, wy, 2, 3), mix(*col, l.glow, [90, 140, 220][k]));
                            }
                        }
                    }
                    x += bw + (r >> 16 & 3) as i32;
                    i += 1;
                }
            }
        }
        _ => {
            let land = name != "sky";
            sky(&mut c, l, if land { ch * 3 / 4 } else { ch });
            stars(&mut c, l, ch / 2);
            // the sun (or moon), in slices towards the bottom
            let (sx, sy, r) = (cw * 11 / 16, ch * if land { 45 } else { 40 } / 100, ch / 7);
            for y in -r..=r {
                let half = (((r * r - y * y) as f32).sqrt()) as i32;
                let cut = y > r / 5 && (y - r / 5) % (r / 5).max(3) < 1 + (y - r / 5) / 9;
                if !cut {
                    c.fill(Rect::new(sx - half, sy + y, 2 * half, 1), l.glow);
                }
            }
            for k in 0..5 {
                let (h1, h2) = (hash(k, 77), hash(k, 78));
                let (x, y, len) = ((h1 % cw as u32) as i32, ch / 8 + (h2 % (ch as u32 / 3).max(1)) as i32, 24 + (h1 >> 16) as i32 % 40);
                for (dy, a, b) in [(0, 6, len - 12), (1, 2, len - 4), (2, 0, len), (3, 4, len - 14)] {
                    c.shade(Rect::new(x + a, y + dy, b, 1), l.sky[4], 110);
                }
            }
            if land {
                let rim = |a: Color| mix(a, l.sky[3], 90);
                hill(&mut c, ch * 78 / 100, ch / 3, cw / 4, 3, l.hills[0], rim(l.hills[0]));
                hill(&mut c, ch * 88 / 100, ch / 4, cw / 5, 14, l.hills[1], rim(l.hills[1]));
                hill(&mut c, ch * 98 / 100, ch / 6, cw / 3, 21, l.hills[2], rim(l.hills[2]));
            }
        }
    }
    let mut out = Canvas::new(w, h);
    out.stretch(&c.px, cw, ch, Rect::new(0, 0, cw * n, ch * n));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::luma;

    #[test]
    fn text_can_be_read_in_every_look() {
        for l in LOOKS.into_iter().chain(LOOKS.map(|l| shown(&l, "dark"))).chain(LOOKS.map(|l| shown(&l, "light"))) {
            for (a, b) in [(l.text, l.panel), (l.text, l.well), (l.on_accent, l.accent)] {
                assert!(luma(a).abs_diff(luma(b)) > 90, "{}", l.name);
            }
            assert!(luma(l.dim).abs_diff(luma(l.panel)) > 55, "{}", l.name);
        }
    }

    #[test]
    fn colours_there_and_back() {
        for c in [0xff7a59, 0x000000, 0xffffff, 0x123456, 0x40e0a0, 0x808080] {
            let (h, s, l) = to_hsl(c);
            let d = hsl(h, s, l);
            assert!([16, 8, 0].iter().all(|k| (c >> k & 255).abs_diff(d >> k & 255) < 3), "{:x} {:x}", c, d);
        }
        for l in LOOKS {
            assert!(is_dark(&in_mode(&l, true)) && !is_dark(&in_mode(&l, false)), "{}", l.id);
        }
        // another accent: other skies, whatever the look is
        let (a, b) = (painted(&LOOKS[0]), painted(&Look { accent: 0x3fd0e0, ..LOOKS[0] }));
        assert!(a.sky[3] != b.sky[3] && a.panel == b.panel);
    }

    #[test]
    fn wallpapers_of_any_size() {
        for (id, _) in WALLPAPERS {
            for (w, h) in [(640, 400), (33, 21), (1, 1)] {
                let c = wallpaper(id, &LOOKS[0], w, h);
                assert_eq!((c.w, c.h), (w, h), "{}", id);
                let c = crate::fine::paint(id, &LOOKS[0], w, h).unwrap();
                assert_eq!((c.w, c.h, c.px.len()), (w, h, (w * h) as usize), "{}", id);
            }
        }
    }
}
