//! The two pixel fonts: Megabyte's own (proportional, for the desktop) and
//! Kilobyte's VGA font (8x16 cells, for the text-mode programs).
use std::collections::HashMap;
use std::sync::OnceLock;

/// Lines of the font are 16 pixels: accents 0-2, capitals 3-11, tails 12-14.
const TOP: usize = 3;

#[derive(Clone, Default, Debug)]
pub struct Glyph {
    pub w: i32,
    /// One number a row; bit 0 is the leftmost pixel.
    pub rows: [u16; 16],
}

pub struct Ui {
    glyphs: HashMap<char, Glyph>,
    missing: Glyph,
}

pub fn ui() -> &'static Ui {
    static F: OnceLock<Ui> = OnceLock::new();
    F.get_or_init(|| Ui::parse(include_str!("../font/megabyte.txt")))
}

/// Accented letters: the letter, then the mark over (or under) it.
const ACCENTS: &[(&str, &str)] = &[
    ("MACUTE", "ÁAÉEÍIÓOÚUÝYáaéeíıóoúuýyĆCćcŃNńnŚSśsŹZźzĹLĺlŔRŕr"),
    ("MGRAVE", "ÀAÈEÌIÒOÙUàaèeìıòoùu"),
    ("MCIRC", "ÂAÊEÎIÔOÛUâaêeîıôoûuŴWŵwŶYŷyĈCĉcĜGĝgĤHŜSŝsĴJ"),
    ("MUML", "ÄAËEÏIÖOÜUŸYäaëeïıöoüuÿy"),
    ("MTILDE", "ÃAÑNÕOãañnõoĨIĩıŨUũu"),
    ("MRING", "ÅAåaŮUůu"),
    ("MCARON", "ČCčcĎDĚEěeŇNňnŘRřrŠSšsŤTŽZžzǍAǎa"),
    ("MBREVE", "ĂAăaĞGğgŬUŭu"),
    ("MMACRON", "ĀAāaĒEēeĪIīıŌOōoŪUūu"),
    ("MDOT", "ĖEėeİIŻZżzĠGġgĊCċc"),
    ("MDACUTE", "ŐOőoŰUűu"),
    ("MCEDIL", "ÇCçcŞSşsŢTţtȘSșsȚTțtĢGĶKĻLŅN"),
    ("MOGON", "ĄAąaĘEęeĮIįiŲUųu"),
];

/// The letter `c` with the accent of a dead key.
pub fn accented(dead: char, c: char) -> Option<char> {
    let mark = match dead {
        '\'' | '´' => "MACUTE",
        '`' => "MGRAVE",
        '^' => "MCIRC",
        '"' | '¨' => "MUML",
        '~' => "MTILDE",
        '°' => "MRING",
        'ˇ' => "MCARON",
        ',' | '¸' => "MCEDIL",
        _ => return None,
    };
    // (written with an i without its dot)
    let c = if c == 'i' { 'ı' } else { c };
    let pairs: Vec<char> = ACCENTS.iter().find(|a| a.0 == mark)?.1.chars().collect();
    pairs.chunks(2).find(|p| p[1] == c).map(|p| p[0])
}

impl Ui {
    fn parse(src: &str) -> Ui {
        let mut raw: HashMap<String, Glyph> = HashMap::new();
        let mut names: Vec<String> = vec![];
        let mut row = 0;
        for l in src.lines() {
            if let Some(head) = l.strip_prefix("@ ").and_then(|h| h.rsplit_once(" / ")).filter(|(_, r)| r.contains('-')) {
                names = head.0.split_whitespace().map(String::from).collect();
                row = head.1.split('-').next().and_then(|n| n.parse().ok()).unwrap_or(0);
                continue;
            }
            if l.is_empty() || names.is_empty() || !l.chars().all(|c| "#. ".contains(c)) {
                continue;
            }
            let base = if names[0].len() > 1 && names[0].starts_with('M') { 0 } else { TOP };
            for (name, art) in names.iter().zip(l.split_whitespace()) {
                let g = raw.entry(name.clone()).or_default();
                g.w = art.len() as i32;
                for (i, c) in art.chars().enumerate() {
                    if c == '#' {
                        g.rows[base + row] |= 1 << i;
                    }
                }
            }
            row += 1;
        }
        let mut glyphs: HashMap<char, Glyph> = HashMap::new();
        for (name, g) in &raw {
            let mut cs = name.chars();
            if let (Some(c), None) = (cs.next(), cs.next()) {
                glyphs.insert(c, g.clone());
            }
        }
        for (mark, pairs) in ACCENTS {
            let m = &raw[*mark];
            let cs: Vec<char> = pairs.chars().collect();
            for p in cs.chunks(2) {
                let g = place(&glyphs[&p[1]], m, mark, p[1]);
                glyphs.insert(p[0], g);
            }
        }
        glyphs.insert(' ', Glyph { w: 3, rows: [0; 16] });
        glyphs.insert('\u{a0}', Glyph { w: 3, rows: [0; 16] });
        // Signs it does not have come from the console's font.
        let vga = Vga::get();
        for (c, i) in vga.map.iter().filter(|(c, _)| !c.is_control() && !c.is_whitespace()) {
            let art = vga.glyphs[*i as usize];
            let used = art.iter().fold(0u8, |a, b| a | b);
            if used == 0 || glyphs.contains_key(c) {
                continue;
            }
            let (left, right) = (used.leading_zeros() as usize, 8 - used.trailing_zeros() as usize);
            let mut g = Glyph { w: (right - left) as i32, rows: [0; 16] };
            for (row, bits) in art.iter().enumerate() {
                (left..right).filter(|k| bits >> (7 - k) & 1 == 1).for_each(|k| g.rows[row] |= 1 << (k - left));
            }
            glyphs.insert(*c, g);
        }
        let mut missing = Glyph { w: 6, rows: [0; 16] };
        for r in TOP..TOP + 9 {
            missing.rows[r] = if r == TOP || r == TOP + 8 { 0b111111 } else { 0b100001 };
        }
        Ui { glyphs, missing }
    }

    pub fn has(&self, c: char) -> bool {
        self.glyphs.contains_key(&c)
    }
    pub fn glyph(&self, c: char) -> &Glyph {
        self.glyphs.get(&c).unwrap_or(&self.missing)
    }
}

/// The letter `g` with the mark `m` over it (cedilla and ogonek: under it).
fn place(g: &Glyph, m: &Glyph, name: &str, letter: char) -> Glyph {
    let under = name == "MCEDIL" || name == "MOGON";
    let w = g.w.max(m.w);
    let (gx, mx) = ((w - g.w) / 2, if name == "MOGON" { w - m.w } else { (w - m.w + 1) / 2 });
    let mut out = Glyph { w, rows: [0; 16] };
    for (r, b) in g.rows.iter().enumerate() {
        out.rows[r] = b << gx;
    }
    // small letters without a stem reaching up have their mark two rows lower
    let small = letter.is_lowercase() && !"lt".contains(letter);
    let y = if under { TOP + 9 } else if small { 2 } else { 0 };
    for r in 0..3 {
        // (a capital's mark must not touch it: its third row is dropped)
        if !under && !small && r == 2 && name != "MRING" {
            continue;
        }
        out.rows[y + r] |= m.rows[r] << mx;
    }
    out
}

/// Kilobyte's console font (PSF2, 8x16, with the DOS and Latin characters).
pub struct Vga {
    glyphs: Vec<[u8; 16]>,
    map: HashMap<char, u16>,
}

impl Vga {
    pub fn get() -> &'static Vga {
        static F: OnceLock<Vga> = OnceLock::new();
        F.get_or_init(|| Vga::parse(include_bytes!("../font/vga16.psf")))
    }

    fn parse(d: &[u8]) -> Vga {
        let n = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
        let (head, count, size) = (n(8), n(16), n(20));
        let glyphs = (0..count)
            .map(|i| {
                let mut g = [0; 16];
                g.copy_from_slice(&d[head + i * size..head + i * size + 16]);
                g
            })
            .collect();
        let mut map = HashMap::new();
        for (i, e) in d[head + count * size..].split(|b| *b == 0xff).enumerate().take(count) {
            let e = e.split(|b| *b == 0xfe).next().unwrap_or(&[]);
            for c in String::from_utf8_lossy(e).chars() {
                map.entry(c).or_insert(i as u16);
            }
        }
        Vga { glyphs, map }
    }

    #[cfg(test)]
    pub fn has(&self, c: char) -> bool {
        self.map.contains_key(&c)
    }

    pub fn glyph(&self, c: char) -> [u8; 16] {
        if let Some(i) = self.map.get(&c) {
            return self.glyphs[*i as usize];
        }
        let look = match c {
            '\u{0}' | '\u{a0}' | '\u{2002}'..='\u{200a}' => ' ',
            '‘' | '’' | '‚' | '′' => '\'',
            '“' | '”' | '„' | '″' => '"',
            '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' => '-',
            '●' | '⬤' | '◉' => '•',
            '✓' | '✔' => '√',
            '✗' | '✘' | '✕' | '✖' => 'x',
            '★' | '☆' | '✱' | '✳' => '*',
            '╭' => '┌',
            '╮' => '┐',
            '╰' => '└',
            '╯' => '┘',
            '┃' | '╽' | '╿' => '│',
            '━' | '╼' | '╾' => '─',
            '❯' | '➜' | '›' => '>',
            '❮' | '‹' => '<',
            _ => return blocks(c).unwrap_or_else(|| self.from_ui(c)),
        };
        self.map.get(&look).map_or_else(|| self.from_ui(c), |i| self.glyphs[*i as usize])
    }

    /// A character only the desktop's font has, squeezed into a cell; else a box.
    fn from_ui(&self, c: char) -> [u8; 16] {
        let mut g = [0u8; 16];
        let f = ui();
        if f.has(c) {
            for (y, bits) in f.glyph(c).rows.iter().enumerate() {
                for x in 0..8 {
                    if bits >> x & 1 == 1 {
                        g[y] |= 0x80 >> x;
                    }
                }
            }
            return g;
        }
        g[3..13].fill(0x42);
        g[3] = 0x7e;
        g[12] = 0x7e;
        g
    }
}

/// Block characters the console font has no room for: eighths and quarters.
fn blocks(c: char) -> Option<[u8; 16]> {
    let mut g = [0u8; 16];
    match c {
        '\u{2581}'..='\u{2587}' => {
            let n = (c as usize - 0x2580) * 2;
            g[16 - n..].fill(0xff);
        }
        '\u{2589}'..='\u{258f}' => g.fill(!(0xffu16 >> (0x2590 - c as u16)) as u8),
        '\u{2596}'..='\u{259f}' => {
            let q = [2, 1, 8, 11, 9, 14, 13, 4, 6, 7][c as usize - 0x2596]; // 8 4 over 2 1
            for (y, b) in g.iter_mut().enumerate() {
                let two = if y < 8 { q >> 2 } else { q & 3 };
                *b = if two & 2 != 0 { 0xf0 } else { 0 } | if two & 1 != 0 { 0x0f } else { 0 };
            }
        }
        '\u{2800}'..='\u{28ff}' => {
            let bits = c as u32 - 0x2800;
            for (i, (x, y)) in [(1, 1), (1, 5), (1, 9), (5, 1), (5, 5), (5, 9), (1, 13), (5, 13)].iter().enumerate() {
                if bits >> i & 1 == 1 {
                    g[*y] |= 0xc0 >> x;
                    g[*y + 1] |= 0xc0 >> x;
                }
            }
        }
        _ => return None,
    }
    Some(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ui_font_has_every_letter() {
        let f = ui();
        for c in (33u8..127).map(char::from).chain("äöüßéèçñåøæÅÄÖÜ€–…×←→↑↓▶■≡·«»".chars()) {
            assert!(f.has(c), "{} is missing", c);
            assert!(f.glyph(c).rows.iter().any(|r| *r != 0), "{} is empty", c);
        }
        assert_ne!(f.glyph('A').rows, f.glyph('Ä').rows);
        assert_eq!(f.glyph('A').rows[3], 0b011110);
    }

    #[test]
    fn the_vga_font_has_boxes_and_blocks() {
        let v = Vga::get();
        for c in "Aß║╔█▀▄░▒▓♥é≡".chars() {
            assert!(v.has(c), "{} is missing", c);
        }
        assert_eq!(v.glyph('█')[8], 0xff);
        assert_eq!(v.glyph('▁')[15], 0xff);
        assert_eq!(v.glyph('▁')[13], 0);
        assert_eq!(blocks('▏').unwrap()[0], 0x80);
        assert_eq!(blocks('▉').unwrap()[0], 0xfe);
        assert_eq!(blocks('▖').unwrap()[15], 0xf0);
    }
}
