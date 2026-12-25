//! Shapes with smooth edges, and the pictures made of them that programs bring
//! as their icons: a reader for the part of SVG that icons use.
use crate::gfx::{mix, Canvas, Color, Rect};
use std::collections::HashMap;
use std::rc::Rc;

pub type P = (f32, f32);

/// A picture that can be seen through: 0xAARRGGBB, not multiplied.
#[derive(Clone, Debug, PartialEq)]
pub struct Img {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

/// `src` over `dst`, both with their own alpha.
pub fn over(dst: u32, src: u32) -> u32 {
    let (sa, da) = (src >> 24, dst >> 24);
    if sa == 0 {
        return dst;
    }
    if sa == 255 || da == 0 {
        return src;
    }
    let a = sa * 255 + da * (255 - sa); // of 255 * 255
    let ch = |s: u32| ((src >> s & 255) * sa * 255 + (dst >> s & 255) * da * (255 - sa) + a / 2) / a;
    (a / 255).min(255) << 24 | ch(16) << 16 | ch(8) << 8 | ch(0)
}

impl Img {
    pub fn new(w: i32, h: i32) -> Img {
        let (w, h) = (w.max(1), h.max(1));
        Img { w, h, px: vec![0; (w * h) as usize] }
    }
    /// Another size: the mean of what falls on a pixel, or a smooth way between them.
    pub fn sized(&self, w: i32, h: i32) -> Img {
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let mut out = Img::new(w, h);
        let (kx, ky) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        // (from..to in the old picture, at least one pixel wide)
        let span = |i: i32, k: f32, n: i32| {
            let (mid, half) = ((i as f32 + 0.5) * k, (k / 2.0).max(0.5));
            ((mid - half).max(0.0), (mid + half).min(n as f32))
        };
        for y in 0..out.h {
            let (y0, y1) = span(y, ky, self.h);
            for x in 0..out.w {
                let (x0, x1) = span(x, kx, self.w);
                let (mut a, mut c, mut all) = (0.0f32, [0.0f32; 3], 0.0f32);
                for j in y0 as i32..(y1.ceil() as i32).min(self.h) {
                    let wy = (y1.min(j as f32 + 1.0) - y0.max(j as f32)).max(0.0);
                    for i in x0 as i32..(x1.ceil() as i32).min(self.w) {
                        let t = wy * (x1.min(i as f32 + 1.0) - x0.max(i as f32)).max(0.0);
                        let p = self.px[(j * self.w + i) as usize];
                        let pa = (p >> 24) as f32 * t;
                        all += t;
                        a += pa;
                        for (k, v) in c.iter_mut().enumerate() {
                            *v += (p >> (16 - 8 * k) & 255) as f32 * pa;
                        }
                    }
                }
                if a > 0.0 && all > 0.0 {
                    let v = |k: usize| ((c[k] / a + 0.5) as u32).min(255);
                    out.px[(y * out.w + x) as usize] = ((a / all + 0.5) as u32).min(255) << 24 | v(0) << 16 | v(1) << 8 | v(2);
                }
            }
        }
        out
    }
    /// As large as fits a square of `n`, in the middle of it.
    pub fn square(&self, n: i32) -> Img {
        let most = self.w.max(self.h);
        let (w, h) = ((self.w * n / most).max(1), (self.h * n / most).max(1));
        let s = self.sized(w, h);
        if (w, h) == (n, n) {
            return s;
        }
        let mut out = Img::new(n, n);
        for y in 0..h {
            for x in 0..w {
                out.px[((y + (n - h) / 2) * n + x + (n - w) / 2) as usize] = s.px[(y * w + x) as usize];
            }
        }
        out
    }
    pub fn draw(&self, c: &mut Canvas, x: i32, y: i32) {
        let r = Rect::new(x, y, self.w, self.h).and(c.clip());
        for yy in r.y..r.bottom() {
            for xx in r.x..r.right() {
                let p = self.px[((yy - y) * self.w + xx - x) as usize];
                let i = (yy * c.w + xx) as usize;
                match p >> 24 {
                    0 => {}
                    255 => c.px[i] = p & 0xffffff,
                    a => c.px[i] = mix(c.px[i], p & 0xffffff, a + 1),
                }
            }
        }
    }
}

// --- filling ---------------------------------------------------------------------
const SUB: i32 = 5;

/// How much of every pixel the closed lines `polys` cover, 0 to 255.
pub fn coverage(polys: &[Vec<P>], w: i32, h: i32, evenodd: bool) -> Vec<u8> {
    let mut rows: Vec<Vec<(f32, i32)>> = vec![vec![]; (h * SUB) as usize];
    for poly in polys.iter().filter(|p| p.len() > 1) {
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if a.1 == b.1 || !(a.0 + a.1 + b.0 + b.1).is_finite() {
                continue;
            }
            let (t, u, dir) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) };
            let first = ((t.1 * SUB as f32 - 0.5).ceil().max(0.0)) as i32;
            let last = ((u.1 * SUB as f32 - 0.5).ceil().min((h * SUB) as f32)) as i32;
            let k = (u.0 - t.0) / (u.1 - t.1);
            for s in first..last {
                let y = (s as f32 + 0.5) / SUB as f32;
                rows[s as usize].push((t.0 + (y - t.1) * k, dir));
            }
        }
    }
    let mut out = vec![0u8; (w * h) as usize];
    let mut line = vec![0f32; w as usize];
    for y in 0..h {
        let mut any = false;
        for s in 0..SUB {
            let xs = &mut rows[(y * SUB + s) as usize];
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for i in 0..xs.len().saturating_sub(1) {
                wind += xs[i].1;
                if if evenodd { i % 2 == 0 } else { wind != 0 } {
                    let (a, b) = (xs[i].0.clamp(0.0, w as f32), xs[i + 1].0.clamp(0.0, w as f32));
                    if b > a {
                        any = true;
                        let (i, j) = (a as i32, (b as i32).min(w - 1));
                        if i == j {
                            line[i as usize] += b - a;
                        } else if i < w {
                            line[i as usize] += (i + 1) as f32 - a;
                            line[i as usize + 1..j as usize].iter_mut().for_each(|v| *v += 1.0);
                            line[j as usize] += b - j as f32;
                        }
                    }
                }
            }
        }
        if any {
            for (x, v) in line.iter_mut().enumerate() {
                out[y as usize * w as usize + x] = (*v * 255.0 / SUB as f32 + 0.5).min(255.0) as u8;
                *v = 0.0;
            }
        }
    }
    out
}

/// A circle as a closed line.
pub fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Vec<P> {
    let n = (rx.max(ry) * 3.0).clamp(16.0, 90.0) as i32;
    (0..n).map(|i| (i as f32 * std::f32::consts::TAU / n as f32).sin_cos()).map(|(s, c)| (x + rx * c, y + ry * s)).collect()
}

/// The outline that a pen `w` wide leaves along these lines (each part its own).
fn stroked(polys: &[(Vec<P>, bool)], w: f32, round: bool) -> Vec<Vec<P>> {
    let r = w / 2.0;
    let mut out = vec![];
    for (p, closed) in polys {
        let n = p.len();
        if n == 1 && round {
            out.push(oval(p[0].0, p[0].1, r, r));
        }
        for i in 0..if *closed { n } else { n.saturating_sub(1) } {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-4 {
                continue;
            }
            let (nx, ny) = (-dy / len * r, dx / len * r);
            out.push(vec![(a.0 + nx, a.1 + ny), (a.0 - nx, a.1 - ny), (b.0 - nx, b.1 - ny), (b.0 + nx, b.1 + ny)]);
            // where two parts meet (at the ends only if they are round)
            if (*closed || i + 2 < n || round) && r > 0.3 {
                out.push(oval(b.0, b.1, r, r)); // (turns the same way as the four corners)
            }
            if i == 0 && !*closed && round && r > 0.3 {
                out.push(oval(a.0, a.1, r, r));
            }
        }
    }
    out
}

// --- how SVG says where things are ------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq)]
struct M([f32; 6]);
impl M {
    const ONE: M = M([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn on(&self, p: P) -> P {
        let m = &self.0;
        (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5])
    }
    /// First `o`, then this one.
    fn then(&self, o: &M) -> M {
        let (a, b) = (&self.0, &o.0);
        M([a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]])
    }
    fn back(&self) -> Option<M> {
        let m = &self.0;
        let d = m[0] * m[3] - m[1] * m[2];
        (d.abs() > 1e-9).then(|| M([m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d]))
    }
    fn size(&self) -> f32 {
        (self.0[0] * self.0[3] - self.0[1] * self.0[2]).abs().sqrt()
    }
}

/// The numbers in a text, however they are parted ("1-2.5.5e3").
fn numbers(s: &str) -> Vec<f32> {
    let b = s.as_bytes();
    let (mut v, mut i) = (vec![], 0);
    while i < b.len() {
        let from = i;
        if matches!(b[i], b'+' | b'-') {
            i += 1;
        }
        let (mut dot, mut digit) = (false, false);
        while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b'.' && !dot)) {
            dot |= b[i] == b'.';
            digit |= b[i] != b'.';
            i += 1;
        }
        if digit && i + 1 < b.len() && matches!(b[i], b'e' | b'E') && (b[i + 1].is_ascii_digit() || (matches!(b[i + 1], b'+' | b'-') && b.get(i + 2).is_some_and(|c| c.is_ascii_digit()))) {
            i += 2;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        }
        if digit {
            v.push(s[from..i].parse().unwrap_or(0.0));
        } else if i == from {
            i += 1;
        }
    }
    v
}

fn transform(s: &str) -> M {
    let mut m = M::ONE;
    for part in s.split(')') {
        let Some((name, n)) = part.split_once('(') else { continue };
        let n = numbers(n);
        let at = |i: usize, d: f32| n.get(i).copied().unwrap_or(d);
        let t = match name.trim_start_matches([',', ' ', '\n', '\t']).trim() {
            "matrix" if n.len() == 6 => M([n[0], n[1], n[2], n[3], n[4], n[5]]),
            "translate" => M([1.0, 0.0, 0.0, 1.0, at(0, 0.0), at(1, 0.0)]),
            "scale" => M([at(0, 1.0), 0.0, 0.0, at(1, at(0, 1.0)), 0.0, 0.0]),
            "rotate" => {
                let (s, c) = at(0, 0.0).to_radians().sin_cos();
                let (x, y) = (at(1, 0.0), at(2, 0.0));
                M([c, s, -s, c, x - c * x + s * y, y - s * x - c * y])
            }
            "skewX" => M([1.0, 0.0, at(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0]),
            "skewY" => M([1.0, at(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0]),
            _ => M::ONE,
        };
        m = m.then(&t);
    }
    m
}

/// The lines of a path ("M1 2l3 4z"), and whether each is closed.
pub fn path(d: &str) -> Vec<(Vec<P>, bool)> {
    let mut out: Vec<(Vec<P>, bool)> = vec![];
    let (mut at, mut start, mut ctrl, mut last) = ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0), ' ');
    let mut i = 0;
    let b = d.as_bytes();
    while i < b.len() {
        if !b[i].is_ascii_alphabetic() || matches!(b[i], b'e' | b'E') {
            i += 1;
            continue;
        }
        let op = b[i] as char;
        let end = b[i + 1..].iter().position(|c| c.is_ascii_alphabetic() && !matches!(c, b'e' | b'E')).map_or(b.len(), |k| i + 1 + k);
        let Some(text) = d.get(i + 1..end) else { return out };
        i = end;
        let (up, rel) = (op.to_ascii_uppercase(), op.is_ascii_lowercase());
        let n = if up == 'A' { arc_numbers(text) } else { numbers(text) };
        let step = match up { 'M' | 'L' | 'T' => 2, 'H' | 'V' => 1, 'C' => 6, 'S' | 'Q' => 4, 'A' => 7, 'Z' => 0, _ => continue };
        if step == 0 {
            if let Some(l) = out.last_mut() {
                l.1 = true;
            }
            at = start;
            last = 'Z';
            continue;
        }
        for (k, v) in n.chunks_exact(step).enumerate() {
            let o = if rel { at } else { (0.0, 0.0) };
            let p = |i: usize| (o.0 + v[i], o.1 + v[i + 1]);
            if up == 'M' && k == 0 {
                at = p(0);
                start = at;
                out.push((vec![at], false));
                last = 'M';
                continue;
            }
            if out.is_empty() || last == 'Z' {
                out.push((vec![at], false));
            }
            let line = &mut out.last_mut().unwrap().0;
            let mirror = |ok: bool| if ok { (2.0 * at.0 - ctrl.0, 2.0 * at.1 - ctrl.1) } else { at };
            match up {
                'M' | 'L' => at = p(0),
                'H' => at.0 = o.0 + v[0],
                'V' => at.1 = o.1 + v[0],
                'C' | 'S' => {
                    let (a, b, c) = if up == 'C' { (p(0), p(2), p(4)) } else { (mirror(matches!(last, 'C' | 'S')), p(0), p(2)) };
                    for i in 1..12 {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        let f = |s: f32, a: f32, b: f32, c: f32| u * u * u * s + 3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t * c;
                        line.push((f(at.0, a.0, b.0, c.0), f(at.1, a.1, b.1, c.1)));
                    }
                    ctrl = b;
                    at = c;
                }
                'Q' | 'T' => {
                    let (a, c) = if up == 'Q' { (p(0), p(2)) } else { (mirror(matches!(last, 'Q' | 'T')), p(0)) };
                    for i in 1..8 {
                        let t = i as f32 / 8.0;
                        let u = 1.0 - t;
                        line.push((u * u * at.0 + 2.0 * u * t * a.0 + t * t * c.0, u * u * at.1 + 2.0 * u * t * a.1 + t * t * c.1));
                    }
                    ctrl = a;
                    at = c;
                }
                _ => {
                    let to = p(5);
                    arc(line, at, to, v);
                    at = to;
                }
            }
            line.push(at);
            last = up;
        }
    }
    out
}

/// The two flags of an arc may stand without a space: "a1 1 0 011 1".
fn arc_numbers(s: &str) -> Vec<f32> {
    let mut v = vec![];
    let mut rest = s;
    loop {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        if rest.is_empty() {
            return v;
        }
        if matches!(v.len() % 7, 3 | 4) {
            v.push((rest.starts_with('1')) as i32 as f32);
            rest = rest.get(1..).unwrap_or("");
            continue;
        }
        let mut dot = false;
        let mut before = ' ';
        let n = rest.char_indices().find(|(i, c)| {
            let ok = c.is_ascii_digit() || (*c == '.' && !dot) || matches!(c, 'e' | 'E') || (matches!(c, '-' | '+') && (*i == 0 || matches!(before, 'e' | 'E')));
            dot |= *c == '.';
            before = *c;
            !ok
        }).map_or(rest.len(), |(i, _)| i);
        let Ok(x) = rest[..n].parse() else { return v };
        v.push(x);
        rest = &rest[n..];
    }
}

fn arc(line: &mut Vec<P>, from: P, to: P, v: &[f32]) {
    let (mut rx, mut ry) = (v[0].abs(), v[1].abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        return;
    }
    let (s, c) = v[2].to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    let k = (x / rx).powi(2) + (y / ry).powi(2);
    if k > 1.0 {
        rx *= k.sqrt();
        ry *= k.sqrt();
    }
    let q = ((rx * ry).powi(2) - (rx * y).powi(2) - (ry * x).powi(2)) / ((rx * y).powi(2) + (ry * x).powi(2));
    let q = q.max(0.0).sqrt() * if (v[3] != 0.0) == (v[4] != 0.0) { -1.0 } else { 1.0 };
    let (cx, cy) = (q * rx * y / ry, -q * ry * x / rx);
    let mid = (c * cx - s * cy + (from.0 + to.0) / 2.0, s * cx + c * cy + (from.1 + to.1) / 2.0);
    let a = ((y - cy) / ry).atan2((x - cx) / rx);
    let b = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let mut d = b - a;
    if v[4] != 0.0 && d < 0.0 {
        d += std::f32::consts::TAU;
    } else if v[4] == 0.0 && d > 0.0 {
        d -= std::f32::consts::TAU;
    }
    let n = (d.abs() * 7.0).ceil().max(2.0) as i32;
    for i in 1..n {
        let (ts, tc) = (a + d * i as f32 / n as f32).sin_cos();
        line.push((mid.0 + c * rx * tc - s * ry * ts, mid.1 + s * rx * tc + c * ry * ts));
    }
}

// --- the file ------------------------------------------------------------------------------
#[derive(Default, Debug)]
struct Node {
    tag: String,
    attrs: Vec<(String, String)>,
    kids: Vec<Node>,
    text: String,
}

impl Node {
    /// An attribute; what `style` says comes first.
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    fn num(&self, k: &str, of: f32, d: f32) -> f32 {
        self.get(k).map_or(d, |v| length(v, of, d))
    }
}

fn length(v: &str, of: f32, d: f32) -> f32 {
    let Some(n) = numbers(v).first().copied() else { return d };
    if v.trim_end().ends_with('%') { n * of / 100.0 } else { n }
}

/// The tags as a tree. Forgiving: what it does not know, it leaves out.
fn tree(s: &str) -> Option<Node> {
    let mut open: Vec<Node> = vec![Node::default()];
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        if let Some(n) = open.last_mut().filter(|n| n.tag == "style") {
            n.text.push_str(&rest[..i]);
        }
        rest = &rest[i..];
        let skip = |r: &str, end: &str| r.find(end).map_or(r.len(), |k| k + end.len());
        if rest.starts_with("<!--") {
            rest = &rest[skip(rest, "-->")..];
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let n = skip(rest, "]]>");
            open.last_mut()?.text.push_str(rest[9..n].trim_end_matches("]]>"));
            rest = &rest[n..];
            continue;
        }
        if rest.starts_with("<!DOCTYPE") {
            let inner = rest.find('[').filter(|k| *k < rest.find('>').unwrap_or(0));
            rest = &rest[skip(rest, if inner.is_some() { "]>" } else { ">" })..];
            continue;
        }
        if rest.starts_with("<?") || rest.starts_with("<!") {
            rest = &rest[skip(rest, ">")..];
            continue;
        }
        // the end of the tag, not counting what is between quotes
        let mut quote = None;
        let end = rest.char_indices().find(|(_, c)| match quote {
            Some(q) => {
                if *c == q {
                    quote = None;
                }
                false
            }
            None if matches!(c, '"' | '\'') => {
                quote = Some(*c);
                false
            }
            None => *c == '>',
        })?.0;
        let inside = &rest[1..end];
        rest = &rest[end + 1..];
        let done = |open: &mut Vec<Node>| {
            if open.len() > 1 {
                let n = open.pop().unwrap();
                open.last_mut().unwrap().kids.push(n);
            }
        };
        if inside.starts_with('/') {
            done(&mut open);
            continue;
        }
        if open.len() > 200 {
            return None;
        }
        let alone = inside.ends_with('/');
        let inside = inside.trim_end_matches('/');
        let at = inside.find(char::is_whitespace).unwrap_or(inside.len());
        let mut node = Node { tag: inside[..at].rsplit(':').next()?.to_string(), ..Node::default() };
        let mut a = &inside[at..];
        while let Some(eq) = a.find('=') {
            let name = a[..eq].trim().to_string();
            let v = a[eq + 1..].trim_start();
            let Some(q) = v.chars().next().filter(|c| matches!(c, '"' | '\'')) else { break };
            let Some(n) = v[1..].find(q) else { break };
            let value = v[1..=n].replace("&quot;", "\"").replace("&amp;", "&").replace("&#10;", " ");
            node.attrs.push((name.strip_prefix("xlink:").unwrap_or(&name).to_string(), value));
            a = &v[n + 2..];
        }
        if let Some(st) = node.get("style").map(String::from) {
            let mut v: Vec<(String, String)> = st.split(';').filter_map(|p| p.split_once(':')).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).collect();
            v.append(&mut node.attrs);
            node.attrs = v;
        }
        open.push(node);
        if alone {
            done(&mut open);
        }
    }
    while open.len() > 1 {
        let n = open.pop()?;
        open.last_mut()?.kids.push(n);
    }
    open.pop()?.kids.into_iter().find(|n| n.tag == "svg")
}

fn colour(s: &str, now: Color) -> Option<(Color, f32)> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return Some(match h.len() {
            3 | 4 => {
                let v = if h.len() == 3 { v << 4 | 15 } else { v };
                let d = |k: u32| (v >> k & 15) * 17;
                (d(12) << 16 | d(8) << 8 | d(4), d(0) as f32 / 255.0)
            }
            6 => (v, 1.0),
            8 => (v >> 8, (v & 255) as f32 / 255.0),
            _ => return None,
        });
    }
    if s.starts_with("rgb") {
        let pc = s.contains('%');
        let n = numbers(s);
        let c = |i: usize| (n.get(i).copied().unwrap_or(0.0) * if pc { 2.55 } else { 1.0 }).clamp(0.0, 255.0) as u32;
        return Some((c(0) << 16 | c(1) << 8 | c(2), n.get(3).copied().unwrap_or(1.0)));
    }
    Some((match s.to_ascii_lowercase().as_str() {
        "currentcolor" => now,
        "black" => 0,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "lime" => 0x00ff00,
        "blue" => 0x0000ff,
        "navy" => 0x000080,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "teal" => 0x008080,
        "cyan" | "aqua" => 0x00ffff,
        "magenta" | "fuchsia" => 0xff00ff,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "gray" | "grey" => 0x808080,
        "silver" | "lightgray" | "lightgrey" => 0xc8c8c8,
        "brown" => 0xa52a2a,
        "pink" => 0xffc0cb,
        "gold" => 0xffd700,
        "transparent" => return Some((0, 0.0)),
        _ => return None,
    }, 1.0))
}

#[derive(Clone)]
struct State {
    m: M,
    fill: String,
    stroke: String,
    width: f32,
    opacity: f32,
    fill_o: f32,
    stroke_o: f32,
    evenodd: bool,
    round: bool,
    colour: Color,
    clip: Option<Rc<Vec<u8>>>,
}

struct Svg<'a> {
    ids: HashMap<&'a str, &'a Node>,
    /// Rules of a <style>: ".name" and what it sets.
    rules: Vec<(String, Vec<(String, String)>)>,
    out: Img,
    /// Shapes drawn so far (a file must not keep us forever).
    drawn: usize,
}

fn find<'a>(n: &'a Node, ids: &mut HashMap<&'a str, &'a Node>, css: &mut String) {
    if let Some(i) = n.get("id") {
        ids.insert(i, n);
    }
    if n.tag == "style" {
        css.push_str(&n.text);
    }
    n.kids.iter().for_each(|k| find(k, ids, css));
}

/// "url(#name)" -> "name"
fn named(s: &str) -> Option<&str> {
    s.trim().strip_prefix("url(")?.split(')').next()?.trim_matches(['"', '\'', ' ']).strip_prefix('#')
}

impl<'a> Svg<'a> {
    fn property(&self, n: &'a Node, k: &str) -> Option<String> {
        // (style attribute, then the rules, then the attribute itself: near enough)
        if let Some(c) = n.get("class") {
            if let Some(v) = self.rules.iter().rev().find_map(|(name, v)| c.split_whitespace().any(|c| c == name).then(|| v.iter().find(|p| p.0 == k)).flatten()) {
                return Some(v.1.clone());
            }
        }
        n.get(k).filter(|v| *v != "inherit").map(String::from)
    }

    fn lines(&self, n: &Node) -> Vec<(Vec<P>, bool)> {
        let v = |k: &str| n.num(k, 0.0, 0.0);
        match n.tag.as_str() {
            "path" => path(n.get("d").unwrap_or("")),
            "circle" => vec![(oval(v("cx"), v("cy"), v("r"), v("r")), true)],
            "ellipse" => vec![(oval(v("cx"), v("cy"), v("rx"), v("ry")), true)],
            "line" => vec![(vec![(v("x1"), v("y1")), (v("x2"), v("y2"))], false)],
            "polygon" | "polyline" => vec![(numbers(n.get("points").unwrap_or("")).chunks_exact(2).map(|p| (p[0], p[1])).collect(), n.tag == "polygon")],
            "rect" => {
                let (x, y, w, h) = (v("x"), v("y"), v("width"), v("height"));
                let rx = n.num("rx", 0.0, v("ry")).min(w / 2.0);
                let ry = n.num("ry", 0.0, rx).min(h / 2.0);
                if w <= 0.0 || h <= 0.0 {
                    return vec![];
                }
                if rx <= 0.0 || ry <= 0.0 {
                    return vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)];
                }
                path(&format!("M{} {}H{}A{rx} {ry} 0 0 1 {} {}V{}A{rx} {ry} 0 0 1 {} {}H{}A{rx} {ry} 0 0 1 {} {}V{}A{rx} {ry} 0 0 1 {} {}z", x + rx, y, x + w - rx, x + w, y + ry, y + h - ry, x + w - rx, y + h, x + rx, x, y + h - ry, y + ry, x + rx, y))
            }
            _ => vec![],
        }
    }

    fn node(&mut self, n: &'a Node, s: &State, deep: usize) {
        if deep > 40 || self.drawn > 4000 || matches!(n.tag.as_str(), "defs" | "clipPath" | "mask" | "symbol" | "linearGradient" | "radialGradient" | "metadata" | "title" | "desc" | "style" | "filter" | "pattern" | "marker" | "text") {
            return;
        }
        if self.property(n, "display").as_deref() == Some("none") || self.property(n, "visibility").as_deref() == Some("hidden") {
            return;
        }
        let mut s = s.clone();
        if let Some(t) = n.get("transform") {
            s.m = s.m.then(&transform(t));
        }
        let share = |v: Option<String>| v.map(|v| length(&v, 1.0, 1.0).clamp(0.0, 1.0));
        s.opacity *= share(self.property(n, "opacity")).unwrap_or(1.0);
        if n.get("filter").is_some_and(|f| f != "none") {
            // (what is blurred is nearly always a shadow)
            s.opacity *= 0.3;
        }
        if let Some(v) = self.property(n, "color").and_then(|v| colour(&v, s.colour)) {
            s.colour = v.0;
        }
        if let Some(v) = self.property(n, "fill") {
            s.fill = v;
        }
        if let Some(v) = self.property(n, "stroke") {
            s.stroke = v;
        }
        if let Some(v) = self.property(n, "stroke-width") {
            s.width = length(&v, 0.0, 1.0);
        }
        s.fill_o = share(self.property(n, "fill-opacity")).unwrap_or(s.fill_o);
        s.stroke_o = share(self.property(n, "stroke-opacity")).unwrap_or(s.stroke_o);
        if let Some(v) = self.property(n, "fill-rule") {
            s.evenodd = v == "evenodd";
        }
        if let Some(v) = self.property(n, "stroke-linecap") {
            s.round = v == "round";
        }
        if let Some(k) = self.property(n, "clip-path").as_deref().and_then(named).and_then(|i| self.ids.get(i).copied()) {
            let own = k.get("transform").map_or(s.m, |t| s.m.then(&transform(t)));
            let mut polys = vec![];
            for q in &k.kids {
                let q = if q.tag == "use" { q.get("href").and_then(|h| self.ids.get(h.trim_start_matches('#')).copied()).unwrap_or(q) } else { q };
                let m = q.get("transform").map_or(own, |t| own.then(&transform(t)));
                polys.extend(self.lines(q).into_iter().map(|(p, _)| p.into_iter().map(|p| m.on(p)).collect::<Vec<P>>()));
            }
            let mut c = coverage(&polys, self.out.w, self.out.h, false);
            if let Some(old) = &s.clip {
                c.iter_mut().zip(old.iter()).for_each(|(a, b)| *a = (*a as u32 * *b as u32 / 255) as u8);
            }
            s.clip = Some(Rc::new(c));
        }
        if n.tag == "use" {
            if let Some(k) = n.get("href").and_then(|h| self.ids.get(h.trim_start_matches('#')).copied()) {
                s.m = s.m.then(&M([1.0, 0.0, 0.0, 1.0, n.num("x", 0.0, 0.0), n.num("y", 0.0, 0.0)]));
                if k.tag == "symbol" {
                    k.kids.iter().for_each(|k| self.node(k, &s, deep + 1));
                } else {
                    self.node(k, &s, deep + 1);
                }
            }
            return;
        }
        let lines = self.lines(n);
        if !lines.is_empty() {
            self.drawn += 1;
            let on: Vec<(Vec<P>, bool)> = lines.iter().map(|(p, c)| (p.iter().map(|p| s.m.on(*p)).collect(), *c)).collect();
            // the box around it, before it is moved (gradients are given in parts of it)
            let all = || lines.iter().flat_map(|(p, _)| p.iter());
            let (x0, y0) = all().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
            let (x1, y1) = all().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
            let bounds = [x0, y0, x1 - x0, y1 - y0];
            if s.fill != "none" && n.tag != "line" {
                let polys: Vec<Vec<P>> = on.iter().map(|(p, _)| p.clone()).collect();
                let c = coverage(&polys, self.out.w, self.out.h, s.evenodd);
                self.paint(&c, &s, &s.fill.clone(), s.fill_o, bounds);
            }
            if s.stroke != "none" && s.width > 0.0 {
                let w = (s.width * s.m.size()).max(0.35);
                let c = coverage(&stroked(&on, w, s.round), self.out.w, self.out.h, false);
                self.paint(&c, &s, &s.stroke.clone(), s.stroke_o, bounds);
            }
        }
        if n.tag == "svg" || n.tag == "g" || n.tag == "a" || n.tag == "switch" {
            n.kids.iter().for_each(|k| self.node(k, &s, deep + 1));
        }
    }

    /// The colours along a gradient: (where, colour, how solid).
    fn stops(&self, g: &'a Node, s: &State, deep: usize) -> Vec<(f32, Color, f32)> {
        let v: Vec<(f32, Color, f32)> = g.kids.iter().filter(|k| k.tag == "stop").map(|k| {
            let (c, a) = self.property(k, "stop-color").and_then(|v| colour(&v, s.colour)).unwrap_or((0, 1.0));
            (k.num("offset", 1.0, 0.0), c, a * self.property(k, "stop-opacity").map_or(1.0, |v| length(&v, 1.0, 1.0)))
        }).collect();
        if !v.is_empty() || deep > 8 {
            return v;
        }
        g.get("href").and_then(|h| self.ids.get(h.trim_start_matches('#')).copied()).map_or(vec![], |g| self.stops(g, s, deep + 1))
    }
    /// An attribute of a gradient, or of the one it is made from.
    fn from(&self, g: &'a Node, k: &str, deep: usize) -> Option<&'a str> {
        g.get(k).or_else(|| if deep > 8 { None } else { self.from(self.ids.get(g.get("href")?.trim_start_matches('#')).copied()?, k, deep + 1) })
    }

    fn paint(&mut self, cover: &[u8], s: &State, with: &str, opacity: f32, bounds: [f32; 4]) {
        let o = s.opacity * opacity;
        let clip = s.clip.clone();
        let fill = |out: &mut Img, colour_at: &mut dyn FnMut(i32, i32) -> (Color, f32)| {
            for (i, v) in cover.iter().enumerate().filter(|(_, v)| **v > 0) {
                let (c, a) = colour_at(i as i32 % out.w, i as i32 / out.w);
                let k = clip.as_ref().map_or(1.0, |c| c[i] as f32 / 255.0);
                let a = (*v as f32 * a * o * k + 0.5) as u32;
                out.px[i] = over(out.px[i], a.min(255) << 24 | c);
            }
        };
        let gradient = named(with).and_then(|i| self.ids.get(i).copied()).filter(|g| g.tag.ends_with("Gradient"));
        let Some(g) = gradient else {
            // (a gradient that is missing: what is said after it)
            let with = if with.trim().starts_with("url(") { with.split_once(')').map_or("none", |v| v.1) } else { with };
            if let Some((c, a)) = colour(with, s.colour) {
                fill(&mut self.out, &mut |_, _| (c, a));
            }
            return;
        };
        let stops = self.stops(g, s, 0);
        if stops.is_empty() {
            return;
        }
        let boxed = self.from(g, "gradientUnits", 0) != Some("userSpaceOnUse");
        let mut m = s.m;
        if boxed {
            m = m.then(&M([bounds[2].max(1e-3), 0.0, 0.0, bounds[3].max(1e-3), bounds[0], bounds[1]]));
        }
        if let Some(t) = self.from(g, "gradientTransform", 0) {
            m = m.then(&transform(t));
        }
        let Some(back) = m.back() else { return };
        let size = if boxed { 1.0 } else { self.out.w as f32 };
        let v = |k: &str, d: &str| length(self.from(g, k, 0).unwrap_or(d), size, 0.0);
        let round = g.tag == "radialGradient";
        let (a, b) = if round { ((v("cx", "50%"), v("cy", "50%")), (v("r", "50%"), 0.0)) } else { ((v("x1", "0"), v("y1", "0")), (v("x2", "100%"), v("y2", "0"))) };
        let spread = self.from(g, "spreadMethod", 0).unwrap_or("pad");
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let far = (dx * dx + dy * dy).max(1e-9);
        fill(&mut self.out, &mut |x, y| {
            let p = back.on((x as f32 + 0.5, y as f32 + 0.5));
            let t = if round { ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt() / b.0.max(1e-6) } else { ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / far };
            let t = match spread {
                "reflect" => 1.0 - (t.rem_euclid(2.0) - 1.0).abs(),
                "repeat" => t.rem_euclid(1.0),
                _ => t.clamp(0.0, 1.0),
            };
            let i = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len());
            let (p, q) = (&stops[i.saturating_sub(1)], &stops[i.min(stops.len() - 1)]);
            let k = if q.0 > p.0 { (t - p.0) / (q.0 - p.0) } else { 1.0 };
            (mix(p.1, q.1, (k * 256.0) as u32), p.2 + (q.2 - p.2) * k)
        });
    }
}

/// An SVG file as a picture of `n` x `n` pixels.
pub fn svg(text: &str, n: i32) -> Option<Img> {
    let root = tree(text)?;
    let (mut ids, mut css) = (HashMap::new(), String::new());
    find(&root, &mut ids, &mut css);
    let rules = css.split('}').filter_map(|r| r.split_once('{')).flat_map(|(names, b)| {
        let v: Vec<(String, String)> = b.split(';').filter_map(|p| p.split_once(':')).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).collect();
        names.split(',').filter_map(|n| n.trim().strip_prefix('.').map(String::from)).map(|n| (n, v.clone())).collect::<Vec<_>>()
    }).collect();
    let (w, h) = (root.num("width", 100.0, 100.0), root.num("height", 100.0, 100.0));
    let b = root.get("viewBox").map(numbers).filter(|b| b.len() == 4 && b[2] > 0.0 && b[3] > 0.0).unwrap_or_else(|| vec![0.0, 0.0, w.max(1.0), h.max(1.0)]);
    let k = n as f32 / b[2].max(b[3]);
    let m = M([k, 0.0, 0.0, k, (n as f32 - b[2] * k) / 2.0 - b[0] * k, (n as f32 - b[3] * k) / 2.0 - b[1] * k]);
    let mut s = Svg { ids, rules, out: Img::new(n, n), drawn: 0 };
    let state = State { m, fill: "black".into(), stroke: "none".into(), width: 1.0, opacity: 1.0, fill_o: 1.0, stroke_o: 1.0, evenodd: false, round: false, colour: 0x232629, clip: None };
    s.node(&root, &state, 0);
    s.out.px.iter().any(|p| p >> 24 > 0).then_some(s.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_pixel_is_half_covered() {
        let c = coverage(&[vec![(1.0, 1.0), (3.5, 1.0), (3.5, 3.0), (1.0, 3.0)]], 5, 4, false);
        assert_eq!(c[5..10], [0, 255, 255, 128, 0]);
        assert_eq!(c[0..5], [0; 5]);
        // a hole: turned the other way, or with the other rule
        let (a, b) = (vec![(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)], vec![(1.0, 1.0), (4.0, 1.0), (4.0, 4.0), (1.0, 4.0)]);
        assert_eq!(coverage(&[a.clone(), b.clone()], 5, 5, false)[12], 255);
        assert_eq!(coverage(&[a.clone(), b.clone()], 5, 5, true)[12], 0);
        assert_eq!(coverage(&[a, b.into_iter().rev().collect()], 5, 5, false)[12], 0);
    }

    #[test]
    fn paths_are_read_however_they_are_written() {
        assert_eq!(numbers("1-2.5.5e1,+3"), [1.0, -2.5, 5.0, 3.0]);
        assert_eq!(path("M1 1h2v2H1z"), [(vec![(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)], true)]);
        assert_eq!(path("m1 1 2 0zl0 5").len(), 2);
        let a = path("M0 5a5 5 0 1110 0A5 5 0 010 5z");
        assert!(a[0].0.len() > 20 && a[0].0.iter().all(|p| ((p.0 - 5.0).powi(2) + (p.1 - 5.0).powi(2)).sqrt() < 5.1), "{:?}", a);
        for d in ["", "M", "z", "L1", "M1 1C", "a1 1 0 1", "M0 0A0 0 0 0 0 1 1", "Mé 1"] {
            path(d);
        }
    }

    #[test]
    fn an_icon_with_all_kinds_of_things() {
        let s = r##"<?xml version="1.0"?><!-- <x> --><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><style>.a{fill:#00ff00}</style>
          <defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" style="stop-color:#00f"/></linearGradient><linearGradient id="h" xlink:href="#g" x1="0" x2="1"/><clipPath id="c"><rect width="16" height="4"/></clipPath></defs>
          <rect width="16" height="4" fill="url(#h)"/><path class="a" d="M0 4h8v4H0z"/><g transform="translate(8 4)"><rect width="8" height="4" style="fill:white;opacity:.5"/></g>
          <circle cx="4" cy="12" r="3" fill="none" stroke="#123456" stroke-width="2"/><rect y="0" x="12" width="4" height="16" fill="#ffff00" clip-path="url(#c)"/></svg>"##;
        let i = svg(s, 16).unwrap();
        let at = |x: usize, y: usize| i.px[y * 16 + x];
        assert!(at(0, 1) >> 16 & 255 > 230 && at(11, 1) & 255 > 150, "{:x} {:x}", at(0, 1), at(11, 1));
        assert_eq!((at(3, 6), at(13, 2), at(13, 12)), (0xff00ff00, 0xffffff00, 0));
        assert_eq!(at(10, 6) >> 24, 128);
        assert_eq!((at(4, 12), at(4, 9)), (0, 0xff123456));
    }

    #[test]
    fn broken_files_do_no_harm() {
        let good = r##"<svg viewBox="0 0 9 9"><defs><g id="a"><use href="#a"/></g></defs><use href="#a"/><path d="M1 1L8 8 1 8z" fill="#fff" stroke="red"/></svg>"##;
        assert!(svg(good, 20).is_some());
        for i in 0..good.len() {
            svg(&good[..i], 9);
            svg(&good[i..], 9);
        }
        assert!(svg("", 9).is_none() && svg("<svg/>", 9).is_none() && svg("<svg><g>", 9).is_none());
    }

    #[test]
    fn pictures_get_smaller_and_larger() {
        let mut i = Img::new(4, 2);
        i.px = vec![0xffff0000, 0xffff0000, 0, 0, 0xffff0000, 0xffff0000, 0, 0];
        assert_eq!(i.sized(2, 1).px, [0xffff0000, 0]);
        let s = i.square(8);
        assert_eq!((s.w, s.h, s.px[0], s.px[8 * 4]), (8, 8, 0, 0xffff0000));
        assert_eq!(over(0xff000000, 0x80ffffff), 0xff808080);
        assert_eq!(over(0, 0x40123456), 0x40123456);
    }
}
