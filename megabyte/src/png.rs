//! Writes PNG pictures (screenshots, Pixel Paint). Rows of one colour or with
//! repeats are packed with a small run-length deflate, which suits pixel art.
use std::io;
use std::path::Path;

struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.acc |= v << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// Huffman codes go in with their highest bit first.
    fn code(&mut self, v: u32, n: u32) {
        self.put(v.reverse_bits() >> (32 - n), n);
    }
    fn symbol(&mut self, s: u32) {
        match s {
            0..=143 => self.code(0x30 + s, 8),
            144..=255 => self.code(0x190 + s - 144, 9),
            256..=279 => self.code(s - 256, 7),
            _ => self.code(0xc0 + s - 280, 8),
        }
    }
    fn matched(&mut self, len: usize, dist: usize) {
        // lengths 3-258
        const BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
        const EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
        let i = BASE.iter().rposition(|b| *b as usize <= len).unwrap();
        self.symbol(257 + i as u32);
        self.put((len - BASE[i] as usize) as u32, EXTRA[i] as u32);
        let (mut code, mut base) = (0u32, 1usize);
        let extra = |c: u32| if c < 4 { 0 } else { c / 2 - 1 };
        while base + (1 << extra(code)) <= dist {
            base += 1 << extra(code);
            code += 1;
        }
        self.code(code, 5);
        self.put((dist - base) as u32, extra(code));
    }
}

fn deflate(d: &[u8], near: &[usize]) -> Vec<u8> {
    let mut b = Bits { out: vec![0x78, 1], acc: 0, n: 0 };
    b.put(3, 3); // the only block, fixed codes
    let mut i = 0;
    while i < d.len() {
        let mut best = (0, 0);
        for &k in near {
            if k <= i && k <= 32768 {
                let n = (0..258.min(d.len() - i)).take_while(|j| d[i + j] == d[i + j - k]).count();
                if n > best.0 {
                    best = (n, k);
                }
            }
        }
        if best.0 >= 3 {
            b.matched(best.0, best.1);
            i += best.0;
        } else {
            b.symbol(d[i] as u32);
            i += 1;
        }
    }
    b.symbol(256);
    b.put(0, 7);
    let (mut a, mut c) = (1u32, 0u32);
    for x in d {
        a = (a + *x as u32) % 65521;
        c = (c + a) % 65521;
    }
    b.out.extend((c << 16 | a).to_be_bytes());
    b.out
}

fn crc(d: &[u8]) -> u32 {
    !d.iter().fold(!0u32, |mut c, b| {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { c >> 1 ^ 0xedb88320 } else { c >> 1 };
        }
        c
    })
}

/// `px`: 0x00RRGGBB, or with `alpha` 0xAARRGGBB.
pub fn encode(px: &[u32], w: i32, h: i32, alpha: bool) -> Vec<u8> {
    let n = if alpha { 4 } else { 3 };
    let mut raw = Vec::with_capacity((w * n + 1) as usize * h as usize);
    for row in px.chunks(w as usize).take(h as usize) {
        raw.push(0);
        for p in row {
            raw.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
            if alpha {
                raw.push((p >> 24) as u8);
            }
        }
    }
    let row = (w * n + 1) as usize;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], d: &[u8]| {
        out.extend((d.len() as u32).to_be_bytes());
        let all = [kind, d].concat();
        out.extend(&all);
        out.extend(crc(&all).to_be_bytes());
    };
    let mut head = vec![];
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, if alpha { 6 } else { 2 }, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &deflate(&raw, &[n as usize, 2 * n as usize, 4 * n as usize, row, 2 * row, 4 * row]));
    chunk(b"IEND", &[]);
    out
}

pub fn save(path: &Path, px: &[u32], w: i32, h: i32) -> io::Result<()> {
    std::fs::write(path, encode(px, w, h, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums() {
        assert_eq!(crc(b"IEND"), 0xae426082);
        let z = deflate(b"aaaaaaaaaa", &[1]);
        assert_eq!(z[z.len() - 4..], [0x14, 0xe1, 0x03, 0xcb]);
        assert!(z.len() < 12);
    }
}
