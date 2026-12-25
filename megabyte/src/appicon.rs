//! The icons that installed programs bring along: where they are (the icon
//! folders of the freedesktop rules), and readers for PNG and XPM. (SVG:
//! vector.rs.)
use crate::look::home;
use crate::vector::{svg, Img};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The largest icon that is read, in pixels a side.
const MOST: usize = 1024;

// --- PNG --------------------------------------------------------------------------
struct In<'a> {
    d: &'a [u8],
    at: usize,
    acc: u32,
    n: u32,
}
impl In<'_> {
    fn bits(&mut self, n: u32) -> Option<u32> {
        while self.n < n {
            self.acc |= (*self.d.get(self.at)? as u32) << self.n;
            self.at += 1;
            self.n += 8;
        }
        let v = self.acc & ((1u32 << n) - 1);
        self.acc >>= n;
        self.n -= n;
        Some(v)
    }
}

/// A Huffman code: how many codes of each length, and the symbols in order.
struct Code {
    count: [u16; 16],
    symbols: Vec<u16>,
}
impl Code {
    fn new(lens: &[u8]) -> Code {
        let mut count = [0u16; 16];
        lens.iter().for_each(|l| count[*l as usize] += 1);
        count[0] = 0;
        let mut at = [0u16; 16];
        for i in 1..16 {
            at[i] = at[i - 1] + count[i - 1];
        }
        let mut symbols = vec![0; lens.len()];
        for (s, l) in lens.iter().enumerate().filter(|(_, l)| **l > 0) {
            symbols[at[*l as usize] as usize] = s as u16;
            at[*l as usize] += 1;
        }
        Code { count, symbols }
    }
    fn next(&self, i: &mut In) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= i.bits(1)? as i32;
            let n = self.count[len] as i32;
            if code - n < first {
                return self.symbols.get((index + code - first) as usize).copied();
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

/// Unpack a zlib stream, at most `most` bytes.
pub fn inflate(d: &[u8], most: usize) -> Option<Vec<u8>> {
    const LEN: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEN_X: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const FAR: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    let mut i = In { d: d.get(2..)?, at: 0, acc: 0, n: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = i.bits(1)?;
        let (lit, far) = match i.bits(2)? {
            0 => {
                (i.acc, i.n) = (0, 0);
                let n = u16::from_le_bytes([*i.d.get(i.at)?, *i.d.get(i.at + 1)?]) as usize;
                out.extend_from_slice(i.d.get(i.at + 4..i.at + 4 + n)?);
                i.at += 4 + n;
                if last == 1 || out.len() > most {
                    return Some(out);
                }
                continue;
            }
            1 => {
                let l: Vec<u8> = (0..288).map(|k| match k { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect();
                (Code::new(&l), Code::new(&[5; 30]))
            }
            2 => {
                let (a, b, c) = (i.bits(5)? as usize + 257, i.bits(5)? as usize + 1, i.bits(4)? as usize + 4);
                let mut l = [0u8; 19];
                for k in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(c) {
                    l[k] = i.bits(3)? as u8;
                }
                let how = Code::new(&l);
                let mut l: Vec<u8> = vec![];
                while l.len() < a + b {
                    match how.next(&mut i)? {
                        s @ 0..=15 => l.push(s as u8),
                        16 => {
                            let (p, n) = (*l.last()?, 3 + i.bits(2)?);
                            (0..n).for_each(|_| l.push(p));
                        }
                        17 => l.resize(l.len() + 3 + i.bits(3)? as usize, 0),
                        _ => l.resize(l.len() + 11 + i.bits(7)? as usize, 0),
                    }
                }
                (Code::new(&l[..a]), Code::new(&l[a..a + b]))
            }
            _ => return None,
        };
        loop {
            match lit.next(&mut i)? as usize {
                s @ 0..=255 => out.push(s as u8),
                256 => break,
                s => {
                    let s = s - 257;
                    let n = *LEN.get(s)? as usize + i.bits(LEN_X[s] as u32)? as usize;
                    let f = far.next(&mut i)? as usize;
                    let back = *FAR.get(f)? as usize + i.bits((f as u32 / 2).saturating_sub(1))? as usize;
                    let from = out.len().checked_sub(back)?;
                    (0..n).for_each(|k| out.push(out[from + k]));
                }
            }
            if out.len() > most {
                return Some(out);
            }
        }
        if last == 1 {
            return Some(out);
        }
    }
}

pub fn png(d: &[u8]) -> Option<Img> {
    if !d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let n = |i: usize| Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
    let (mut at, mut data, mut colours, mut clear) = (8, vec![], vec![], vec![]);
    let (w, h, depth, kind, woven) = (n(16)?, n(20)?, *d.get(24)? as usize, *d.get(25)?, *d.get(28)?);
    if w == 0 || h == 0 || w > MOST || h > MOST || !matches!(depth, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    while let (Some(len), Some(name)) = (n(at), d.get(at + 4..at + 8)) {
        let Some(body) = d.get(at + 8..at + 8 + len) else { break };
        match name {
            b"PLTE" => colours = body.to_vec(),
            b"tRNS" => clear = body.to_vec(),
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += len + 12;
    }
    let parts = match kind { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
    let bpp = (parts * depth).div_ceil(8);
    // (interlaced files are seven smaller pictures, one after the other)
    let passes: Vec<[usize; 4]> = if woven == 1 { vec![[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] } else { vec![[0, 0, 1, 1]] };
    let raw = inflate(&data, (w * parts * depth / 8 + 16) * h * 2 + 1000)?;
    let mut out = Img::new(w as i32, h as i32);
    let mut at = 0;
    for [x0, y0, sx, sy] in passes {
        let (pw, ph) = ((w + sx).saturating_sub(1 + x0) / sx, (h + sy).saturating_sub(1 + y0) / sy);
        if pw == 0 || ph == 0 {
            continue;
        }
        let row = (pw * parts * depth).div_ceil(8);
        let mut old = vec![0u8; row];
        for y in 0..ph {
            let how = *raw.get(at)?;
            let mut line = raw.get(at + 1..at + 1 + row)?.to_vec();
            at += row + 1;
            for i in 0..row {
                let (a, b, c) = (if i >= bpp { line[i - bpp] } else { 0 }, old[i], if i >= bpp { old[i - bpp] } else { 0 });
                line[i] = line[i].wrapping_add(match how {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => ((a as u16 + b as u16) / 2) as u8,
                    _ => {
                        let p = a as i32 + b as i32 - c as i32;
                        let (pa, pb, pc) = ((p - a as i32).abs(), (p - b as i32).abs(), (p - c as i32).abs());
                        if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                    }
                });
            }
            for x in 0..pw {
                // one part of a pixel, as it is and as 0..255
                let v = |k: usize| match depth {
                    8 => line[x * parts + k] as u32,
                    16 => line[(x * parts + k) * 2] as u32,
                    _ => line[x * depth / 8] as u32 >> (8 - depth - x * depth % 8) & ((1 << depth) - 1),
                };
                let full = |k: usize| if depth < 8 { v(k) * 255 / ((1 << depth) - 1) } else { v(k) };
                let hole = |k: usize| clear.get(k * 2..k * 2 + 2).is_some_and(|t| if depth == 16 { t[0] as u32 == v(k) } else { t[1] as u32 == v(k) });
                let (r, g, b, a) = match kind {
                    0 => (full(0), full(0), full(0), if hole(0) { 0 } else { 255 }),
                    2 => (v(0), v(1), v(2), if hole(0) && hole(1) && hole(2) { 0 } else { 255 }),
                    3 => {
                        let i = v(0) as usize;
                        let p = colours.get(i * 3..i * 3 + 3).unwrap_or(&[0, 0, 0]);
                        (p[0] as u32, p[1] as u32, p[2] as u32, clear.get(i).copied().unwrap_or(255) as u32)
                    }
                    4 => (v(0), v(0), v(0), v(1)),
                    _ => (v(0), v(1), v(2), v(3)),
                };
                out.px[(y0 + y * sy) * w + x0 + x * sx] = if a == 0 { 0 } else { a << 24 | r << 16 | g << 8 | b };
            }
            old = line;
        }
    }
    Some(out)
}

// --- XPM: a picture as C source text ---------------------------------------------------
pub fn xpm(t: &str) -> Option<Img> {
    let mut v = t.split('"').skip(1).step_by(2);
    let head: Vec<usize> = v.next()?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    let [w, h, colours, each, ..] = head[..] else { return None };
    if w == 0 || h == 0 || w > MOST || h > MOST || each == 0 || each > 4 || colours > 5000 {
        return None;
    }
    let mut map: HashMap<Vec<u8>, u32> = HashMap::new();
    for _ in 0..colours {
        let l = v.next()?.as_bytes();
        let key = l.get(..each)?.to_vec();
        let rest = String::from_utf8_lossy(&l[each..]).into_owned();
        let words: Vec<&str> = rest.split_whitespace().collect();
        let c = words.iter().position(|w| *w == "c").and_then(|i| words.get(i + 1)).copied().unwrap_or("None");
        let c = match c.strip_prefix('#') {
            Some(x) if x.len() == 12 => u32::from_str_radix(&format!("{}{}{}", x.get(..2)?, x.get(4..6)?, x.get(8..10)?), 16).ok().map(|c| c | 0xff000000),
            Some(x) => u32::from_str_radix(x, 16).ok().map(|c| c | 0xff000000),
            None => match c.to_lowercase().as_str() {
                "none" => Some(0),
                "white" => Some(0xffffffff),
                "black" => Some(0xff000000),
                g if g.starts_with("gray") || g.starts_with("grey") => g[4..].parse::<u32>().ok().map(|n| 0xff000000 | (n.min(100) * 255 / 100) * 0x10101),
                _ => Some(0xff808080),
            },
        };
        map.insert(key, c.unwrap_or(0));
    }
    let mut out = Img::new(w as i32, h as i32);
    for y in 0..h {
        let l = v.next()?.as_bytes();
        for (x, k) in l.chunks_exact(each).take(w).enumerate() {
            out.px[y * w + x] = map.get(k).copied().unwrap_or(0);
        }
    }
    Some(out)
}

/// A picture file, about `n` pixels a side (only SVG is drawn at that size).
pub fn read(p: &Path, n: i32) -> Option<Img> {
    if std::fs::metadata(p).ok()?.len() > 4_000_000 {
        return None;
    }
    let d = std::fs::read(p).ok()?;
    match p.extension()?.to_str()?.to_lowercase().as_str() {
        "png" => png(&d),
        "xpm" => xpm(&String::from_utf8_lossy(&d)),
        "svg" => svg(&String::from_utf8_lossy(&d), n),
        _ => None,
    }
}

// --- where they are --------------------------------------------------------------------------
/// The folders with "applications" and "icons" in them: one's own first.
fn shares() -> Vec<PathBuf> {
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"));
    let more = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut v = vec![own.clone(), own.join("flatpak/exports/share")];
    v.extend(more.split(':').map(PathBuf::from));
    v.push("/var/lib/flatpak/exports/share".into());
    v
}

/// The sizes in the order that suits `n` pixels: large enough, not much larger.
fn sizes(n: i32) -> Vec<String> {
    let mut v = [16, 22, 24, 32, 36, 48, 64, 72, 96, 128, 192, 256, 512];
    v.sort_by_key(|s| if *s >= n { *s - n } else { 1000 + n - *s });
    let mut v: Vec<String> = v.iter().map(|s| format!("{0}x{0}", s)).collect();
    v.insert(if n <= 48 { 1 } else { 0 }, "scalable".into());
    v
}

/// The file of an icon by its name, as in "Icon=" of a .desktop file.
pub fn find(name: &str, n: i32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.exists());
    }
    if name.is_empty() || name.contains('/') {
        return None;
    }
    // ("name.png" is not right, but often written)
    let name = ["png", "svg", "xpm"].iter().find_map(|e| name.strip_suffix(&format!(".{}", e))).unwrap_or(name);
    let shares = shares();
    for theme in ["hicolor", "Adwaita", "gnome", "breeze", "oxygen"] {
        for s in &shares {
            let dir = s.join("icons").join(theme);
            if !dir.is_dir() {
                continue;
            }
            for size in sizes(n) {
                for e in ["png", "svg", "xpm"] {
                    let p = dir.join(&size).join("apps").join(format!("{}.{}", name, e));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
            // (Breeze has them the other way round: apps/48)
            for size in ["48", "64", "32"] {
                let p = dir.join("apps").join(size).join(format!("{}.svg", name));
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    let shares = shares.iter().flat_map(|s| [s.join("pixmaps"), s.join("icons")]);
    shares.flat_map(|d| ["png", "svg", "xpm"].map(|e| d.join(format!("{}.{}", name, e)))).find(|p| p.exists())
}

/// The "[Desktop Entry]" of a program: a key's value.
pub fn entry(text: &str, key: &str) -> Option<String> {
    let body = text.split_once("[Desktop Entry]")?.1;
    body.lines().take_while(|l| !l.starts_with('[')).find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key)).map(|(_, v)| v.trim().to_string())
}

/// The .desktop file with this name (without ".desktop").
pub fn desktop_file(id: &str) -> Option<String> {
    if id.contains('/') || id.is_empty() {
        return None;
    }
    shares().iter().find_map(|s| std::fs::read_to_string(s.join("applications").join(format!("{}.desktop", id))).ok())
}

type Known = HashMap<(String, i32), Option<Rc<Img>>>;
thread_local!(static KNOWN: RefCell<Known> = RefCell::new(HashMap::new()));

/// Look again for all of them: something was installed or removed.
pub fn forget() {
    KNOWN.with(|k| k.borrow_mut().clear());
}

/// An installed program's icon, `n` x `n` pixels: `id` is "Apt:NAME" for
/// NAME.desktop, or "icon:NAME" for the icon itself.
pub fn of(id: &str, n: i32) -> Option<Rc<Img>> {
    let key = (id.to_string(), n);
    if let Some(v) = KNOWN.with(|k| k.borrow().get(&key).cloned()) {
        return v;
    }
    let name = match id.split_once(':')? {
        ("Apt", d) => desktop_file(d).and_then(|t| entry(&t, "Icon")),
        ("icon", i) => Some(i.to_string()),
        _ => return None,
    };
    let v = name.and_then(|i| find(&i, n)).and_then(|p| read(&p, n)).map(|i| Rc::new(i.square(n)));
    KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        if k.len() > 600 {
            k.clear();
        }
        k.insert(key, v.clone());
    });
    v
}

/// What a window says about its own icon (_NET_WM_ICON: width, height, the
/// pixels; often several sizes): the one that suits `n` pixels.
pub fn from_window(v: &[u32], n: i32) -> Option<Img> {
    let (mut at, mut best): (usize, Option<(i32, usize, usize, usize)>) = (0, None);
    while let [w, h, ..] = v[at.min(v.len())..] {
        let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 || w > MOST || h > MOST || at + 2 + w * h > v.len() {
            break;
        }
        let far = if w as i32 >= n { w as i32 - n } else { 1000 + n - w as i32 };
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, at + 2, w, h));
        }
        at += 2 + w * h;
    }
    let (_, at, w, h) = best?;
    let i = Img { w: w as i32, h: h as i32, px: v[at..at + w * h].iter().map(|p| if p >> 24 == 0 { 0 } else { *p }).collect() };
    i.px.iter().any(|p| *p != 0).then(|| i.square(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_we_write_can_be_read() {
        let px: Vec<u32> = (0..40 * 30).map(|i| 0xff000000 | (i % 7) * 0x203040 | i / 40).collect();
        let d = crate::png::encode(&px, 40, 30, true);
        assert_eq!(png(&d).unwrap().px, px);
        for i in (0..d.len()).step_by(7) {
            png(&d[..i]);
            let mut e = d.clone();
            e[i] ^= 0x55;
            png(&e);
        }
    }

    #[test]
    fn png_with_a_palette_packed_by_others() {
        // 2x2, 1 bit a pixel, two colours, the second half clear; deflate with fixed codes (zlib)
        let mut f = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |n: &[u8], d: &[u8]| {
            f.extend((d.len() as u32).to_be_bytes());
            f.extend(n);
            f.extend(d);
            f.extend([0; 4]);
        };
        chunk(b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 2, 1, 3, 0, 0, 0]);
        chunk(b"PLTE", &[255, 0, 0, 0, 0, 255]);
        chunk(b"tRNS", &[255, 128]);
        chunk(b"IDAT", &[0x78, 0x9c, 0x01, 4, 0, 0xfb, 0xff, 0, 0x40, 0, 0x80, 0, 0, 0, 0]);
        chunk(b"IEND", &[]);
        assert_eq!(png(&f).unwrap().px, [0xffff0000, 0x800000ff, 0x800000ff, 0xffff0000]);
        // as zlib writes it
        assert_eq!(inflate(&[0x78, 0x9c, 0x4b, 0x4c, 0x84, 0x1, 0x0, 0x14, 0xe1, 0x3, 0xcb], 99).unwrap(), b"aaaaaaaaaa");
        // (one with codes of its own)
        let long = "the cat and the hat and the cat and the bat ".repeat(30);
        assert_eq!(inflate(&[120, 218, 43, 201, 72, 85, 72, 78, 44, 81, 72, 204, 75, 81, 40, 1, 178, 51, 144, 216, 200, 226, 73, 64, 118, 201, 168, 218, 81, 181, 163, 106, 71, 213, 142, 64, 181, 0, 138, 120, 190, 110], 9999).unwrap(), long.as_bytes());
        assert!(inflate(&[0x78, 0x9c, 0x07], 99).is_none());
    }

    #[test]
    fn xpm_and_window_icons() {
        let x = xpm("/* XPM */ static char *a[] = {\"2 2 2 1\", \". c None\", \"# c #FF8000\", \"#.\", \".#\"};").unwrap();
        assert_eq!(x.px, [0xffff8000, 0, 0, 0xffff8000]);
        assert!(xpm("\"9999999 1 1 1\"").is_none() && xpm("").is_none());
        let mut v = vec![1, 1, 0xff0000ff, 2, 2];
        v.extend([0xff00ff00; 4]);
        assert_eq!(from_window(&v, 2).unwrap().px, [0xff00ff00; 4]);
        assert_eq!(from_window(&v, 1).unwrap().px, [0xff0000ff]);
        assert!(from_window(&[5, 5, 1], 16).is_none() && from_window(&[], 16).is_none());
    }

    #[test]
    fn a_program_and_its_icon() {
        let _home = crate::natives::tests_home();
        let share = home().join(".local/share");
        let _ = std::fs::create_dir_all(share.join("applications"));
        let _ = std::fs::create_dir_all(share.join("icons/hicolor/scalable/apps"));
        std::fs::write(share.join("applications/kb-test.desktop"), "[Desktop Entry]\nName=Test\nIcon=kb-test.svg\n[Desktop Action x]\nIcon=other\n").unwrap();
        std::fs::write(share.join("icons/hicolor/scalable/apps/kb-test.svg"), "<svg viewBox='0 0 4 4'><rect width='4' height='4' fill='#0a0'/></svg>").unwrap();
        forget();
        assert_eq!(of("Apt:kb-test", 24).unwrap().px[100], 0xff00aa00);
        assert_eq!(of("icon:kb-test", 32).unwrap().w, 32);
        assert!(of("Apt:../x", 24).is_none() && of("Apt:none", 24).is_none() && of("Files", 24).is_none());
        let _ = std::fs::remove_file(share.join("applications/kb-test.desktop"));
    }
}
