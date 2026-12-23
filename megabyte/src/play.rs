//! Two more games that everybody knows: Pairs and Four in a Row.
use crate::apps::{draw_tools, tool_at};
use crate::games::{grid, says, square, Dice};
use crate::gfx::{corner, mix, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::Look;
use crate::natives::{Mouse, Native};
use std::time::{Duration, Instant};

// --- Pairs ------------------------------------------------------------------------------
const FACES: [&str; 18] = [
    "Files", "Web", "Mail", "Music", "Paint", "Camera", "Mines", "Solitaire", "Chess", "Snake", "Robots", "Rain", "Disc", "Clock", "USB", "Saver", "Lock", "Dictionary",
];
const PAIR_TOOLS: [&str; 5] = ["New game", "", "Small", "Medium", "Large"];
const PAIR_SIZES: [(usize, usize); 3] = [(4, 3), (5, 4), (6, 6)];

pub struct Pairs {
    size: usize,
    cards: Vec<usize>,
    found: Vec<bool>,
    open: Vec<usize>,
    /// Two that do not match are turned back then.
    back: Option<Instant>,
    tries: u32,
    cur: usize,
}

impl Pairs {
    pub fn new(size: usize) -> Pairs {
        let mut d = Dice::new();
        let (w, h) = PAIR_SIZES[size];
        let mut faces: Vec<usize> = (0..FACES.len()).collect();
        d.shuffle(&mut faces);
        let mut cards: Vec<usize> = faces[..w * h / 2].iter().flat_map(|f| [*f, *f]).collect();
        d.shuffle(&mut cards);
        Pairs { size, found: vec![false; cards.len()], cards, open: vec![], back: None, tries: 0, cur: 0 }
    }
    fn turn(&mut self, i: usize) {
        if self.back.take().is_some() {
            self.open.clear();
        }
        if self.found[i] || self.open.contains(&i) {
            return;
        }
        self.open.push(i);
        if let [a, b] = self.open[..] {
            self.tries += 1;
            if self.cards[a] == self.cards[b] {
                (self.found[a], self.found[b]) = (true, true);
                self.open.clear();
            } else {
                self.back = Some(Instant::now() + Duration::from_millis(1300));
            }
        }
    }
}

impl Native for Pairs {
    fn title(&self) -> String {
        "Pairs".into()
    }
    fn size(&self) -> (i32, i32) {
        (470, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &PAIR_TOOLS, 8, l, |i| i == self.size + 2);
        let (w, h) = PAIR_SIZES[self.size];
        let (g, n) = grid(r, w as i32, h as i32);
        for i in 0..self.cards.len() {
            let q = Rect::new(g.x + (i % w) as i32 * n, g.y + (i / w) as i32 * n, n - 5, n - 5);
            c.chip(q, if i == self.cur { l.accent } else { l.line });
            let up = self.found[i] || self.open.contains(&i);
            if up {
                c.chip_in(q, 2, if self.found[i] { mix(l.well, 0x5cb85c, 90) } else { 0xf4e7c8 });
                let k = (q.w.min(q.h) * 7 / 10 / 16).max(1);
                icons::draw(c, q.x + (q.w - 16 * k) / 2, q.y + (q.h - 16 * k) / 2, k, FACES[self.cards[i]], "", "");
            } else {
                c.chip_in(q, 2, l.idle);
                let m = q.inset(7);
                if m.w > 6 {
                    c.dither(m, mix(l.idle, l.accent, 90), 6);
                }
                let k = (q.w / 16).max(1);
                icons::logo(c, q.x + (q.w - 7 * k) / 2, q.y + (q.h - 6 * k) / 2, k, [l.accent, l.glow]);
            }
        }
        let left = self.found.iter().filter(|f| !**f).count() / 2;
        let t = if left == 0 { format!("All found, with {} tries!", self.tries) } else { format!("{} pairs to find, {} tries", left, self.tries) };
        says(c, r, &t, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let (w, n) = (PAIR_SIZES[self.size].0, self.cards.len());
        match k.sym {
            Sym::Left if self.cur % w > 0 => self.cur -= 1,
            Sym::Right if self.cur % w + 1 < w => self.cur += 1,
            Sym::Up if self.cur >= w => self.cur -= w,
            Sym::Down if self.cur + w < n => self.cur += w,
            Sym::Enter | Sym::Char(' ') => self.turn(self.cur),
            Sym::Char('n') => *self = Pairs::new(self.size),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let (w, h) = PAIR_SIZES[self.size];
        if let Some(i) = tool_at(&PAIR_TOOLS, 8, x, y) {
            *self = Pairs::new(if i < 2 { self.size } else { i - 2 });
        } else if let Some((x, y)) = square(r, w as i32, h as i32, x, y) {
            self.cur = y * w + x;
            self.turn(self.cur);
        }
        true
    }
    fn tick(&mut self) -> bool {
        let over = self.back.is_some_and(|b| b <= Instant::now());
        if over {
            self.back = None;
            self.open.clear();
        }
        over
    }
    fn dump(&self) -> String {
        format!("{:?} {:?}", self.cards, self.found)
    }
}

// --- Four in a Row -------------------------------------------------------------------------
type Field = [i8; 42];
const FOUR_TOOLS: [&str; 5] = ["New game", "", "Easy", "Medium", "Hard"];

pub struct Four {
    b: Field,
    level: usize,
    cur: usize,
    /// 1 you, -1 the computer, 0 it is over.
    turn: i8,
    wait: Option<Instant>,
    /// The piece that falls: where to, and since when.
    fall: Option<(usize, Instant)>,
    won: Option<[usize; 4]>,
    said: &'static str,
}

fn drop_in(b: &Field, col: usize) -> Option<usize> {
    (0..6).rev().map(|row| row * 7 + col).find(|i| b[*i] == 0)
}
/// Every line of four squares.
fn lines() -> &'static [[usize; 4]] {
    static ALL: std::sync::OnceLock<Vec<[usize; 4]>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = vec![];
        for y in 0..6i32 {
            for x in 0..7i32 {
                for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                    let (ex, ey) = (x + 3 * dx, y + 3 * dy);
                    if (0..7).contains(&ex) && (0..6).contains(&ey) {
                        v.push(std::array::from_fn(|k| ((y + dy * k as i32) * 7 + x + dx * k as i32) as usize));
                    }
                }
            }
        }
        v
    })
}
fn four(b: &Field, me: i8) -> Option<[usize; 4]> {
    lines().iter().find(|l| l.iter().all(|i| b[*i] == me)).copied()
}
fn worth(b: &Field, me: i8) -> i32 {
    let mut sum = (0..6).map(|y| b[y * 7 + 3] as i32 * 4).sum::<i32>() * me as i32;
    for l in lines() {
        let (mine, theirs) = l.iter().fold((0, 0), |(m, t), i| (m + (b[*i] == me) as i32, t + (b[*i] == -me) as i32));
        sum += match (mine, theirs) {
            (3, 0) => 30,
            (2, 0) => 5,
            (0, 3) => -30,
            (0, 2) => -5,
            _ => 0,
        };
    }
    sum
}
fn best(b: &mut Field, me: i8, deep: i32, mut a: i32, z: i32) -> i32 {
    if four(b, -me).is_some() {
        return -10_000 - deep;
    }
    if deep == 0 {
        return worth(b, me);
    }
    let mut any = false;
    for col in [3, 2, 4, 1, 5, 0, 6] {
        let Some(i) = drop_in(b, col) else { continue };
        any = true;
        b[i] = me;
        let v = -best(b, -me, deep - 1, -z, -a);
        b[i] = 0;
        a = a.max(v);
        if a >= z {
            break;
        }
    }
    if any { a } else { 0 }
}
fn choose(b: &Field, level: usize) -> Option<usize> {
    let mut b = *b;
    let deep = [1, 4, 7][level];
    let mut top = (i32::MIN, None);
    for col in [3, 2, 4, 1, 5, 0, 6] {
        let Some(i) = drop_in(&b, col) else { continue };
        b[i] = -1;
        let v = -best(&mut b, 1, deep, -99_999, 99_999);
        b[i] = 0;
        if v > top.0 {
            top = (v, Some(col));
        }
    }
    top.1
}

impl Four {
    pub fn new(level: usize) -> Four {
        Four { b: [0; 42], level, cur: 3, turn: 1, wait: None, fall: None, won: None, said: "Click a column: four in a row win" }
    }
    fn play(&mut self, col: usize) {
        let Some(i) = drop_in(&self.b, col).filter(|_| self.turn != 0) else { return };
        let me = self.turn;
        self.b[i] = me;
        self.fall = Some((i, Instant::now()));
        self.won = four(&self.b, me);
        self.turn = -me;
        self.said = if me == 1 { "The computer thinks…" } else { "Your turn" };
        if self.won.is_some() {
            self.turn = 0;
            self.said = if me == 1 { "You won!" } else { "The computer won. Another one?" };
        } else if self.b.iter().all(|p| *p != 0) {
            self.turn = 0;
            self.said = "Nobody won";
        }
        self.wait = (self.turn == -1).then(|| Instant::now() + Duration::from_millis(650));
    }
}

impl Native for Four {
    fn title(&self) -> String {
        "Four in a Row".into()
    }
    fn size(&self) -> (i32, i32) {
        (480, 480)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &FOUR_TOOLS, 8, l, |i| i == self.level + 2);
        let (g, n) = grid(r, 7, 6);
        c.chip(g.inset(-6), l.line);
        c.fill(g.inset(-3), 0x3f6fe0);
        for i in 0..42 {
            let (x, y) = ((i % 7) as i32, (i / 7) as i32);
            let q = Rect::new(g.x + x * n, g.y + y * n, n, n).inset((n / 9).max(1));
            let hole = mix(0x3f6fe0, 0x0f0d1c, 170);
            c.round(q, q.w / 2, hole);
            // the one that falls passes the holes above its own
            let shown = match self.fall {
                Some((to, since)) if to % 7 == i % 7 && i <= to => {
                    let at = (since.elapsed().as_millis() / 45) as usize;
                    if at * 7 + to % 7 >= to { self.b[i] } else if at * 7 + to % 7 == i { self.b[to] } else { 0 }
                }
                _ => self.b[i],
            };
            if shown != 0 {
                let face = if shown > 0 { 0xffd35c } else { 0xe0455a };
                c.round(q, q.w / 2, mix(face, 0, 80));
                c.round(Rect::new(q.x, q.y, q.w, q.h - 3), q.w / 2, face);
                c.round(q.inset(q.w / 5), q.w * 3 / 10, mix(face, 0, 28));
            }
            if self.won.is_some_and(|w| w.contains(&i)) {
                c.round(q.inset(q.w / 3), q.w / 6, 0xffffff);
            }
        }
        if self.turn == 1 {
            let q = Rect::new(g.x + self.cur as i32 * n, g.y - 6, n, 3);
            c.fill(q.shift(0, 0), 0xffd35c);
            c.frame(Rect::new(q.x, g.y, n, g.h), 1, mix(0x3f6fe0, 0xffffff, 120));
        }
        says(c, r, self.said, l);
        let _ = corner(r);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left if self.cur > 0 => self.cur -= 1,
            Sym::Right if self.cur < 6 => self.cur += 1,
            Sym::Enter | Sym::Char(' ') | Sym::Down if self.turn == 1 => self.play(self.cur),
            Sym::Char('n') => *self = Four::new(self.level),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let at = square(r, 7, 6, x, y).map(|p| p.0);
        match m {
            Mouse::Move => match at {
                Some(c) if c != self.cur => self.cur = c,
                _ => return false,
            },
            Mouse::Down(1) | Mouse::Double => {
                if let Some(i) = tool_at(&FOUR_TOOLS, 8, x, y) {
                    *self = Four::new(if i < 2 { self.level } else { i - 2 });
                } else if let Some(c) = at.filter(|_| self.turn == 1) {
                    self.cur = c;
                    self.play(c);
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.wait.is_some_and(|w| w <= Instant::now()) {
            self.wait = None;
            if let Some(c) = choose(&self.b, self.level) {
                self.play(c);
            }
            return true;
        }
        let falls = self.fall.is_some();
        if self.fall.is_some_and(|(_, s)| s.elapsed() > Duration::from_millis(400)) {
            self.fall = None;
        }
        falls
    }
    fn lively(&self) -> bool {
        self.fall.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_are_found_and_others_turned_back() {
        for size in 0..3 {
            let mut p = Pairs::new(size);
            for i in 0..p.cards.len() {
                let j = p.cards.iter().rposition(|c| *c == p.cards[i]).unwrap();
                if i != j {
                    p.turn(i);
                    assert_eq!(p.open, [i]);
                    p.turn(j);
                }
            }
            assert!(p.found.iter().all(|f| *f));
        }
        let mut p = Pairs::new(0);
        let j = (1..12).find(|j| p.cards[*j] != p.cards[0]).unwrap();
        p.turn(0);
        p.turn(j);
        assert!(p.back.is_some());
        p.back = Some(Instant::now());
        assert!(p.tick() && p.open.is_empty() && !p.found[0]);
    }

    #[test]
    fn four_in_a_row_wins_and_is_stopped() {
        assert_eq!(lines().len(), 69);
        let mut b = [0; 42];
        for i in [35, 36, 37] {
            b[i] = 1;
        }
        assert_eq!(choose(&b, 0), Some(3));
        for i in [28, 29, 30] {
            b[i] = -1;
        }
        // (it wins rather than stops the other, when it can)
        b[38] = 1;
        assert!(four(&b, 1).is_some() && four(&b, -1).is_none());
        b[38] = -1;
        assert_eq!(choose(&b, 1), Some(3));
        let mut f = Four::new(0);
        for _ in 0..6 {
            f.turn = 1;
            f.play(0);
        }
        assert!(f.won.is_some());
    }
}
