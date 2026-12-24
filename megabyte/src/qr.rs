//! QR codes: text as a pattern a phone's camera reads (bytes, versions 1 to 6,
//! correction level M: up to 106 characters).

/// For a version: codewords of data in all, correction codewords of a block, blocks.
const SIZES: [(usize, usize, usize); 6] = [(16, 10, 1), (28, 16, 1), (44, 26, 1), (64, 18, 2), (86, 24, 2), (108, 16, 4)];

fn times(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut out) = (a as u16, b, 0u16);
    while b > 0 {
        if b & 1 == 1 {
            out ^= a;
        }
        a <<= 1;
        if a & 0x100 != 0 {
            a ^= 0x11d;
        }
        b >>= 1;
    }
    out as u8
}
/// Reed and Solomon's remainder: what repairs the code where it cannot be read.
fn repair(data: &[u8], n: usize) -> Vec<u8> {
    let mut by = vec![1u8];
    let mut root = 1u8;
    for _ in 0..n {
        let mut next = vec![0u8; by.len() + 1];
        for (i, v) in by.iter().enumerate() {
            next[i] ^= v;
            next[i + 1] ^= times(*v, root);
        }
        by = next;
        root = times(root, 2);
    }
    let mut rest = vec![0u8; n];
    for d in data {
        let f = d ^ rest[0];
        rest.rotate_left(1);
        rest[n - 1] = 0;
        for (r, b) in rest.iter_mut().zip(&by[1..]) {
            *r ^= times(*b, f);
        }
    }
    rest
}

/// The pattern, row by row; true is dark. None: too long.
pub fn code(text: &str) -> Option<Vec<Vec<bool>>> {
    let b = text.as_bytes();
    let v = SIZES.iter().position(|s| b.len() + 2 <= s.0)?;
    let (room, fix, blocks) = SIZES[v];
    let mut bits: Vec<bool> = vec![];
    let mut push = |v: usize, n: usize| (0..n).rev().for_each(|i| bits.push(v >> i & 1 == 1));
    push(4, 4);
    push(b.len(), 8);
    b.iter().for_each(|x| push(*x as usize, 8));
    push(0, 4.min(room * 8 - 12 - b.len() * 8));
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut data: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0, |a, b| a << 1 | *b as u8)).collect();
    for i in 0..room - data.len() {
        data.push([0xec, 0x11][i % 2]);
    }
    // in blocks (some versions: the last ones a byte longer), woven together
    let short = room / blocks;
    let longer = room % blocks;
    let mut parts: Vec<&[u8]> = vec![];
    let mut at = 0;
    for i in 0..blocks {
        let n = short + (i >= blocks - longer) as usize;
        parts.push(&data[at..at + n]);
        at += n;
    }
    let fixes: Vec<Vec<u8>> = parts.iter().map(|p| repair(p, fix)).collect();
    let mut all: Vec<u8> = (0..=short).flat_map(|i| parts.iter().filter_map(move |p| p.get(i).copied())).collect();
    all.extend((0..fix).flat_map(|i| fixes.iter().map(move |f| f[i])));
    let mut stream: Vec<bool> = all.iter().flat_map(|x| (0..8).rev().map(move |i| x >> i & 1 == 1)).collect();
    stream.extend([false; 7]);

    let n = 21 + 4 * v;
    let mut m: Vec<Vec<Option<bool>>> = vec![vec![None; n]; n];
    // the three eyes
    for (ex, ey) in [(0i32, 0i32), (n as i32 - 7, 0), (0, n as i32 - 7)] {
        for y in -1..8i32 {
            for x in -1..8i32 {
                let (px, py) = (ex + x, ey + y);
                if px >= 0 && py >= 0 && px < n as i32 && py < n as i32 {
                    let d = (x - 3).abs().max((y - 3).abs());
                    m[py as usize][px as usize] = Some(d != 2 && d < 4);
                }
            }
        }
    }
    for i in 8..n - 8 {
        m[6][i] = Some(i % 2 == 0);
        m[i][6] = Some(i % 2 == 0);
    }
    if v > 0 {
        let c = n as i32 - 7;
        for y in -2..=2i32 {
            for x in -2..=2i32 {
                m[(c + y) as usize][(c + x) as usize] = Some(x.abs().max(y.abs()) != 1);
            }
        }
    }
    m[n - 8][8] = Some(true);
    let form: Vec<((usize, usize), (usize, usize))> = (0..15).map(|i| {
        let a = match i { 0..=5 => (8, i), 6 => (8, 7), 7 => (8, 8), 8 => (7, 8), _ => (14 - i, 8) };
        let b = if i < 8 { (n - 1 - i, 8) } else { (8, n - 15 + i) };
        (a, b)
    }).collect();
    for ((ax, ay), (bx, by)) in &form {
        m[*ay][*ax] = Some(false);
        m[*by][*bx] = Some(false);
    }
    m[n - 8][8] = Some(true);
    // the data: up and down in pairs of columns, from the right
    let fixed: Vec<Vec<bool>> = m.iter().map(|r| r.iter().map(|c| c.is_some()).collect()).collect();
    let mut next = stream.into_iter();
    let mut x = n as i32 - 1;
    let mut up = true;
    while x > 0 {
        if x == 6 {
            x -= 1;
        }
        for k in 0..n {
            let y = if up { n - 1 - k } else { k };
            for px in [x as usize, x as usize - 1] {
                if m[y][px].is_none() {
                    m[y][px] = Some(next.next().unwrap_or(false));
                }
            }
        }
        up = !up;
        x -= 2;
    }
    // of the eight masks the one that looks least like something else
    (0..8usize).map(|mask| {
        let mut out: Vec<Vec<bool>> = m.iter().enumerate().map(|(y, r)| r.iter().enumerate().map(|(x, c)| {
            let flip = match mask {
                0 => (x + y) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (x + y) % 3 == 0,
                4 => (y / 2 + x / 3) % 2 == 0,
                5 => x * y % 2 + x * y % 3 == 0,
                6 => (x * y % 2 + x * y % 3) % 2 == 0,
                _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
            };
            c.unwrap_or(false) ^ (flip && !fixed[y][x])
        }).collect()).collect();
        // which mask it is, and the correction level (M is 0)
        let mut rest = mask << 10;
        for i in (10..15).rev() {
            if rest >> i & 1 == 1 {
                rest ^= 0x537 << (i - 10);
            }
        }
        let f = (mask << 10 | rest) ^ 0x5412;
        for (i, ((ax, ay), (bx, by))) in form.iter().enumerate() {
            let on = f >> i & 1 == 1;
            out[*ay][*ax] = on;
            out[*by][*bx] = on;
        }
        out[n - 8][8] = true;
        (ugly(&out), out)
    }).min_by_key(|(u, _)| *u).map(|(_, m)| m)
}
fn ugly(m: &[Vec<bool>]) -> usize {
    let n = m.len();
    let mut u = 0;
    let turned: Vec<Vec<bool>> = (0..n).map(|x| (0..n).map(|y| m[y][x]).collect()).collect();
    for r in m.iter().chain(&turned) {
        for g in r.chunk_by(|a, b| a == b) {
            u += if g.len() >= 5 { g.len() - 2 } else { 0 };
        }
        for w in r.windows(11) {
            let eye = [true, false, true, true, true, false, true];
            u += 40 * ((w[..7] == eye && !w[7..].contains(&true)) as usize + (w[4..] == eye && !w[..4].contains(&true)) as usize);
        }
    }
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            u += 3 * (m[y][x] == m[y][x + 1] && m[y][x] == m[y + 1][x] && m[y][x] == m[y + 1][x + 1]) as usize;
        }
    }
    let dark = m.iter().flatten().filter(|d| **d).count() * 100 / (n * n);
    u + dark.abs_diff(50) / 5 * 10
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a phone does: read it again.
    fn read(m: &[Vec<bool>]) -> String {
        let n = m.len();
        let v = (n - 21) / 4;
        let bit = |x: usize, y: usize| m[y][x] as usize;
        let f = (0..15).map(|i| {
            let (x, y) = match i { 0..=5 => (8, i), 6 => (8, 7), 7 => (8, 8), 8 => (7, 8), _ => (14 - i, 8) };
            bit(x, y) << i
        }).sum::<usize>() ^ 0x5412;
        let mask = f >> 10 & 7;
        assert_eq!(f >> 13, 0);
        let eye = |x: usize, y: usize| x < 9 && y < 9 || x >= n - 8 && y < 9 || x < 9 && y >= n - 8;
        let line = |x: usize, y: usize| x == 6 || y == 6;
        let small = |x: usize, y: usize| v > 0 && (n - 9..=n - 5).contains(&x) && (n - 9..=n - 5).contains(&y);
        let mut bits = vec![];
        let (mut x, mut up) = (n as i32 - 1, true);
        while x > 0 {
            if x == 6 { x -= 1; }
            for k in 0..n {
                let y = if up { n - 1 - k } else { k };
                for px in [x as usize, x as usize - 1] {
                    if !eye(px, y) && !line(px, y) && !small(px, y) {
                        let flip = match mask { 0 => (px + y) % 2 == 0, 1 => y % 2 == 0, 2 => px % 3 == 0, 3 => (px + y) % 3 == 0, 4 => (y / 2 + px / 3) % 2 == 0, 5 => px * y % 2 + px * y % 3 == 0, 6 => (px * y % 2 + px * y % 3) % 2 == 0, _ => ((px + y) % 2 + px * y % 3) % 2 == 0 };
                        bits.push(m[y][px] ^ flip);
                    }
                }
            }
            up = !up;
            x -= 2;
        }
        let words: Vec<u8> = bits.chunks_exact(8).map(|c| c.iter().fold(0, |a, b| a << 1 | *b as u8)).collect();
        let (room, fix, blocks) = SIZES[v];
        let (short, longer) = (room / blocks, room % blocks);
        let mut parts = vec![vec![]; blocks];
        let mut it = words.iter();
        for i in 0..=short {
            for (k, p) in parts.iter_mut().enumerate() {
                if i < short || k >= blocks - longer {
                    p.push(*it.next().unwrap());
                }
            }
        }
        for i in 0..fix {
            for p in &parts {
                let k = parts.iter().position(|q| std::ptr::eq(p, q)).unwrap();
                assert_eq!(repair(p, fix)[i], words[room + i * blocks + k]);
            }
        }
        let d: Vec<u8> = parts.concat();
        assert_eq!(d[0] >> 4, 4);
        let len = ((d[0] & 15) << 4 | d[1] >> 4) as usize;
        String::from_utf8((0..len).map(|i| d[i + 1] << 4 | d[i + 2] >> 4).collect()).unwrap()
    }

    #[test]
    fn codes_can_be_read_again() {
        for t in ["a", "Hello, phone!", "http://192.168.178.123:45678/k7m2x9qa/", &"x".repeat(60), &"Tea ".repeat(20), &"z".repeat(106)] {
            assert_eq!(read(&code(t).unwrap()), t);
        }
        assert!(code(&"z".repeat(107)).is_none());
    }

    #[test]
    fn the_repair_words_are_right() {
        // (the example every description of QR codes has: HELLO WORLD, version 1-M)
        let d = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(repair(&d, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }
}
