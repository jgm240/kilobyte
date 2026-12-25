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
        crate::tones::play("deal");
        if let [a, b] = self.open[..] {
            self.tries += 1;
            if self.cards[a] == self.cards[b] {
                (self.found[a], self.found[b]) = (true, true);
                crate::tones::play(if self.found.iter().all(|f| *f) { "win" } else { "point" });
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
        crate::tones::play(match self.won { Some(_) if me == 1 => "win", Some(_) => "lose", None => "move" });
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

// --- Picture Puzzle -----------------------------------------------------------------------------
/// A picture in pieces, one of them missing: slide the others.
pub struct Puzzle {
    n: usize,
    /// Which piece lies where; the last one is the hole.
    at: Vec<usize>,
    scene: usize,
    picture: Canvas,
    moves: u32,
    won: bool,
    look: &'static str,
}
const PUZZLE_TOOLS: [&str; 6] = ["New game", "Picture", "", "3 x 3", "4 x 4", "5 x 5"];
const SCENES: [&str; 8] = ["beach", "mountains", "space", "balloons", "underwater", "forest", "meadow", "gadgets"];

impl Puzzle {
    pub fn new(n: usize, scene: usize) -> Puzzle {
        let mut p = Puzzle { n, at: (0..n * n).collect(), scene: scene % SCENES.len(), picture: Canvas::new(1, 1), moves: 0, won: false, look: "" };
        let mut d = Dice::new();
        // (mixed by sliding, so it can always be solved)
        let mut last = usize::MAX;
        for _ in 0..n * n * 40 {
            let v: Vec<usize> = p.near(p.hole()).into_iter().filter(|i| *i != last).collect();
            last = p.hole();
            let i = v[d.roll(v.len())];
            p.at.swap(i, last);
        }
        p
    }
    fn hole(&self) -> usize {
        self.at.iter().position(|p| *p == self.n * self.n - 1).unwrap_or(0)
    }
    fn near(&self, i: usize) -> Vec<usize> {
        let (n, x, y) = (self.n, i % self.n, i / self.n);
        let mut v = vec![];
        if x > 0 { v.push(i - 1) }
        if x + 1 < n { v.push(i + 1) }
        if y > 0 { v.push(i - n) }
        if y + 1 < n { v.push(i + n) }
        v
    }
    /// Slide the piece here, and those between it and the hole.
    fn slide(&mut self, i: usize) {
        let h = self.hole();
        if self.won || i == h || (i % self.n != h % self.n && i / self.n != h / self.n) {
            return;
        }
        let step = if i / self.n == h / self.n { if i > h { 1 } else { -1 } } else if i > h { self.n as i32 } else { -(self.n as i32) };
        let mut k = h as i32;
        while k != i as i32 {
            self.at.swap(k as usize, (k + step) as usize);
            k += step;
        }
        self.moves += 1;
        self.won = self.at.iter().enumerate().all(|(a, b)| a == *b);
        crate::tones::play(if self.won { "win" } else { "move" });
    }
}

impl Native for Puzzle {
    fn title(&self) -> String {
        "Picture Puzzle".into()
    }
    fn size(&self) -> (i32, i32) {
        (470, 510)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &PUZZLE_TOOLS, 8, l, |i| i == self.n);
        let (g, n) = grid(r, self.n as i32, self.n as i32);
        if self.picture.w != g.w || self.look != l.id {
            self.look = l.id;
            self.picture = crate::fine::paint(SCENES[self.scene], l, g.w.max(1), g.h.max(1)).unwrap_or_else(|| Canvas::new(g.w.max(1), g.h.max(1)));
        }
        c.fill(g.inset(-4), l.line);
        let old = c.clip();
        for (i, p) in self.at.iter().enumerate() {
            let k = self.n as i32;
            let q = Rect::new(g.x + i as i32 % k * n, g.y + i as i32 / k * n, n, n);
            if *p == self.n * self.n - 1 && !self.won {
                continue;
            }
            c.set_clip(q.and(old));
            c.blit(&self.picture.px, self.picture.w, self.picture.h, q.x - *p as i32 % k * n, q.y - *p as i32 / k * n);
            if !self.won {
                c.shade(Rect::new(q.x, q.y, q.w, 2), 0xffffff, 110);
                c.shade(Rect::new(q.x, q.y, 2, q.h), 0xffffff, 80);
                c.shade(Rect::new(q.x, q.bottom() - 2, q.w, 2), 0, 130);
                c.shade(Rect::new(q.right() - 2, q.y, 2, q.h), 0, 110);
                c.fill(Rect::new(q.x + 5, q.y + 5, crate::gfx::text_width(&(p + 1).to_string()) + 8, 17), l.line);
                c.text(q.x + 9, q.y + 5, &(p + 1).to_string(), 0xffffff);
            }
            c.set_clip(old);
        }
        says(c, r, &if self.won { format!("There it is! {} moves", self.moves) } else { format!("{} moves. Click a piece beside the hole", self.moves) }, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let (h, n) = (self.hole(), self.n);
        match k.sym {
            Sym::Left if h % n + 1 < n => self.slide(h + 1),
            Sym::Right if h % n > 0 => self.slide(h - 1),
            Sym::Up if h + n < n * n => self.slide(h + n),
            Sym::Down if h >= n => self.slide(h - n),
            Sym::Left | Sym::Right | Sym::Up | Sym::Down => {}
            Sym::Char('n') => *self = Puzzle::new(n, self.scene + 1),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        match tool_at(&PUZZLE_TOOLS, 8, x, y) {
            Some(0) => *self = Puzzle::new(self.n, self.scene),
            Some(1) => *self = Puzzle::new(self.n, self.scene + 1),
            Some(i @ 3..=5) => *self = Puzzle::new(i, self.scene),
            _ => {
                if let Some((x, y)) = square(r, self.n as i32, self.n as i32, x, y) {
                    self.slide(y * self.n + x);
                }
            }
        }
        true
    }
}

// --- Merge -----------------------------------------------------------------------------------------
/// Push the numbers: two that are the same become one twice as large.
pub struct Merge {
    b: [u8; 16],
    points: u32,
    before: Option<([u8; 16], u32)>,
    dice: Dice,
    from: Option<(i32, i32)>,
    fresh: usize,
}
const MERGE_TOOLS: [&str; 2] = ["New game", "Take back"];
impl Merge {
    pub fn new() -> Merge {
        let mut m = Merge { b: [0; 16], points: 0, before: None, dice: Dice::new(), from: None, fresh: 99 };
        m.drop_one();
        m.drop_one();
        m
    }
    fn drop_one(&mut self) {
        let free: Vec<usize> = (0..16).filter(|i| self.b[*i] == 0).collect();
        if !free.is_empty() {
            self.fresh = free[self.dice.roll(free.len())];
            self.b[self.fresh] = if self.dice.roll(10) == 0 { 2 } else { 1 };
        }
    }
    /// The squares of a line, from the side things are pushed to.
    fn line(way: usize, k: usize) -> [usize; 4] {
        std::array::from_fn(|i| match way { 0 => k * 4 + i, 1 => k * 4 + 3 - i, 2 => i * 4 + k, _ => (3 - i) * 4 + k })
    }
    fn pushed(b: &[u8; 16], way: usize) -> ([u8; 16], u32) {
        let (mut out, mut points) = ([0; 16], 0);
        for k in 0..4 {
            let at = Merge::line(way, k);
            let v: Vec<u8> = at.iter().map(|i| b[*i]).filter(|n| *n > 0).collect();
            let (mut i, mut o) = (0, 0);
            while i < v.len() {
                if v.get(i + 1) == Some(&v[i]) {
                    out[at[o]] = v[i] + 1;
                    points += 2 << v[i];
                    i += 2;
                } else {
                    out[at[o]] = v[i];
                    i += 1;
                }
                o += 1;
            }
        }
        (out, points)
    }
    fn push(&mut self, way: usize) {
        let (b, p) = Merge::pushed(&self.b, way);
        if b != self.b {
            self.before = Some((self.b, self.points));
            (self.b, self.points) = (b, self.points + p);
            self.drop_one();
        }
    }
    fn stuck(&self) -> bool {
        (0..4).all(|w| Merge::pushed(&self.b, w).0 == self.b)
    }
}
impl Native for Merge {
    fn title(&self) -> String {
        "Merge".into()
    }
    fn size(&self) -> (i32, i32) {
        (430, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &MERGE_TOOLS, 8, l, |_| false);
        let t = format!("{} points", self.points);
        c.text(r.right() - crate::gfx::text_width(&t) - 14, r.y + 13, &t, l.accent);
        let (g, n) = grid(r, 4, 4);
        c.chip(g.inset(-4), l.well);
        const TINTS: [u32; 12] = [0xf4e7c8, 0xffd9a0, 0xffb765, 0xff9a4a, 0xff7a59, 0xe0455a, 0xe0609f, 0x9b7bf0, 0x4a86f0, 0x35b6c4, 0x3fb68b, 0xf5c542];
        for (i, v) in self.b.iter().enumerate() {
            let q = Rect::new(g.x + i as i32 % 4 * n, g.y + i as i32 / 4 * n, n, n).inset(3);
            if *v == 0 {
                c.chip(q, mix(l.well, l.text, 18));
                continue;
            }
            let tint = TINTS[(*v as usize - 1) % 12];
            c.chip(q, mix(tint, 0, 90));
            c.chip(Rect::new(q.x, q.y, q.w, q.h - 4), if i == self.fresh { mix(tint, 0xffffff, 90) } else { tint });
            let s = (1u32 << v).to_string();
            let k = if s.len() < 3 { 3 } else { 2 };
            let k = if crate::gfx::text_width(&s) * k > q.w - 4 { 1 } else { k };
            let ink = if crate::gfx::luma(tint) > 140 { 0x3a2418 } else { 0xffffff };
            c.text_big(q.x + (q.w - crate::gfx::text_width(&s) * k) / 2, q.y + (q.h - 4 - 16 * k) / 2, &s, ink, k);
        }
        says(c, r, if self.stuck() { "Nothing moves any more. Another game?" } else { "Arrow keys, or drag the mouse, push everything one way" }, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left => self.push(0),
            Sym::Right => self.push(1),
            Sym::Up => self.push(2),
            Sym::Down => self.push(3),
            Sym::Char('n') => *self = Merge::new(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        match m {
            Mouse::Down(1) => match tool_at(&MERGE_TOOLS, 8, x, y) {
                Some(0) => *self = Merge::new(),
                Some(_) => {
                    if let Some((b, p)) = self.before.take() {
                        (self.b, self.points) = (b, p);
                    }
                }
                None => self.from = Some((x, y)),
            },
            Mouse::Move => {
                let Some((a, b)) = self.from else { return false };
                let (dx, dy) = (x - a, y - b);
                if dx.abs().max(dy.abs()) < 40 {
                    return false;
                }
                self.from = None;
                self.push(if dx.abs() > dy.abs() { if dx < 0 { 0 } else { 1 } } else if dy < 0 { 2 } else { 3 });
            }
            Mouse::Up(_) => self.from = None,
            _ => return false,
        }
        true
    }
}

// --- Bricks -----------------------------------------------------------------------------------------
/// A ball, a bat and a wall. The field is 100 wide and 100 high.
pub struct Bricks {
    wall: Vec<u8>,
    bat: f32,
    ball: (f32, f32),
    way: (f32, f32),
    /// 0 waits on the bat, 1 flies, 2 paused, 3 it is over.
    state: u8,
    balls: u8,
    points: u32,
    level: u32,
    last: Instant,
    held: f32,
    held_at: Instant,
}
const COLS: usize = 10;
const BAT: f32 = 16.0;
impl Bricks {
    pub fn new() -> Bricks {
        let now = Instant::now();
        let mut b = Bricks { wall: vec![], bat: 50.0, ball: (50.0, 90.0), way: (0.0, 0.0), state: 0, balls: 3, points: 0, level: 1, last: now, held: 0.0, held_at: now };
        b.build();
        b
    }
    fn build(&mut self) {
        let l = self.level;
        self.wall = (0..COLS * 6).map(|i| {
            let (x, y) = (i % COLS, i / COLS);
            let there = match l % 4 { 1 => true, 2 => (x + y) % 2 == 0, 3 => x.abs_diff(4).min(x.abs_diff(5)) + 1 >= y / 2 + 1 && y != 3, _ => x != 2 && x != 7 };
            if there { y as u8 % 6 + 1 } else { 0 }
        }).collect();
        self.state = 0;
    }
    fn brick(i: usize) -> (f32, f32) {
        ((i % COLS) as f32 * 10.0, 10.0 + (i / COLS) as f32 * 5.0)
    }
    fn go(&mut self) {
        match self.state {
            0 => {
                let speed = 62.0 + 7.0 * self.level.min(8) as f32;
                self.way = (speed * 0.45 * if self.points % 20 == 0 { 1.0 } else { -1.0 }, -speed * 0.89);
                self.state = 1;
            }
            1 => self.state = 2,
            2 => self.state = 1,
            _ => *self = Bricks::new(),
        }
        self.last = Instant::now();
    }
    fn step(&mut self, dt: f32) {
        let (mut x, mut y) = self.ball;
        x += self.way.0 * dt;
        y += self.way.1 * dt;
        if x < 1.5 || x > 98.5 {
            self.way.0 = self.way.0.abs() * if x < 1.5 { 1.0 } else { -1.0 };
            x = x.clamp(1.5, 98.5);
        }
        if y < 1.5 {
            self.way.1 = self.way.1.abs();
            y = 1.5;
        }
        for i in 0..self.wall.len() {
            let (bx, by) = Bricks::brick(i);
            if self.wall[i] > 0 && x > bx - 1.2 && x < bx + 11.2 && y > by - 1.2 && y < by + 6.2 {
                self.wall[i] = 0;
                crate::tones::play("point");
                self.points += 5 + 5 * (5 - (i / COLS) as u32);
                // from which side did it come?
                let side = (x - bx - 5.0).abs() / 5.0 > (y - by - 2.5).abs() / 2.5;
                if side { self.way.0 = self.way.0.abs() * (x - bx - 5.0).signum() } else { self.way.1 = self.way.1.abs() * (y - by - 2.5).signum() }
                break;
            }
        }
        if y > 92.0 && y < 95.5 && self.way.1 > 0.0 && (x - self.bat).abs() < BAT / 2.0 + 1.5 {
            // where it meets the bat says where it goes
            let speed = (self.way.0.powi(2) + self.way.1.powi(2)).sqrt() * 1.012;
            let a = (x - self.bat) / (BAT / 2.0 + 1.5) * 1.05;
            self.way = (speed * a.sin(), -speed * a.cos());
            crate::tones::play("bump");
            y = 92.0;
        }
        self.ball = (x, y);
        if y > 102.0 {
            self.balls -= 1;
            self.state = if self.balls == 0 { 3 } else { 0 };
            crate::tones::play("lose");
        }
        if self.wall.iter().all(|w| *w == 0) {
            self.level += 1;
            crate::tones::play("win");
            self.points += 100;
            self.build();
        }
    }
    fn field(r: Rect) -> Rect {
        Rect::new(r.x + 10, r.y + 36, r.w - 20, r.h - 46)
    }
}
impl Native for Bricks {
    fn title(&self) -> String {
        "Bricks".into()
    }
    fn size(&self) -> (i32, i32) {
        (520, 480)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text(r.x + 14, r.y + 12, &format!("Level {}     {} points", self.level, self.points), l.text);
        for i in 0..self.balls as i32 {
            c.round(Rect::new(r.right() - 26 - i * 18, r.y + 13, 12, 12), 6, l.accent);
        }
        let f = Bricks::field(r);
        c.fill(f, mix(l.sky[0], 0, 60));
        let (sx, sy) = (f.w as f32 / 100.0, f.h as f32 / 100.0);
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(f.x + (x * sx) as i32, f.y + (y * sy) as i32, (w * sx) as i32, (h * sy) as i32);
        for (i, w) in self.wall.iter().enumerate().filter(|(_, w)| **w > 0) {
            let (x, y) = Bricks::brick(i);
            let q = at(x + 0.3, y + 0.4, 9.5, 4.3);
            let tint = [0xe0455a, 0xff7a59, 0xffd35c, 0x5cb85c, 0x4a86f0, 0x9b7bf0][*w as usize - 1];
            c.fill(q, mix(tint, 0, 80));
            c.fill(Rect::new(q.x, q.y, q.w - 2, q.h - 3), tint);
            c.fill(Rect::new(q.x, q.y, q.w - 2, 2), mix(tint, 0xffffff, 110));
        }
        let b = at(self.bat - BAT / 2.0, 93.5, BAT, 3.0);
        c.round(b, 4, l.accent);
        c.fill(Rect::new(b.x + 4, b.y + 1, b.w - 8, 2), mix(l.accent, 0xffffff, 110));
        let k = (1.6 * sx) as i32;
        let (x, y) = (f.x + (self.ball.0 * sx) as i32, f.y + (self.ball.1 * sy) as i32);
        c.round(Rect::new(x - k, y - k, 2 * k, 2 * k), k, 0xffffff);
        let t = match self.state { 0 => "Click, or press Space, to begin", 2 => "Paused", 3 => "It is over. Click for another game", _ => "" };
        if !t.is_empty() {
            c.text_center(Rect::new(f.x, f.y + f.h * 6 / 10, f.w, 18), t, 0xffffff);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left | Sym::Right => {
                self.held = if k.sym == Sym::Left { -1.0 } else { 1.0 };
                self.held_at = Instant::now();
                self.bat = (self.bat + self.held * 4.0).clamp(BAT / 2.0, 100.0 - BAT / 2.0);
            }
            Sym::Char(' ') | Sym::Enter | Sym::Char('p') => self.go(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, _: i32, r: Rect) -> bool {
        match m {
            Mouse::Move => {
                let f = Bricks::field(Rect::new(0, 0, r.w, r.h));
                self.bat = ((x - f.x) as f32 * 100.0 / f.w.max(1) as f32).clamp(BAT / 2.0, 100.0 - BAT / 2.0);
            }
            Mouse::Down(1) if self.state != 1 => self.go(),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        if self.state == 0 {
            self.ball = (self.bat, 91.5);
        }
        if self.state == 1 {
            // (in small steps, or it would fly through the bricks)
            let n = (dt / 0.008).ceil().max(1.0);
            for _ in 0..n as i32 {
                if self.state == 1 {
                    self.step(dt / n);
                }
            }
        }
        true
    }
    fn lively(&self) -> bool {
        self.state < 2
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
    fn puzzles_and_numbers() {
        for n in 3..6 {
            let mut p = Puzzle::new(n, 0);
            let before = p.at.clone();
            let i = p.near(p.hole())[0];
            let h = p.hole();
            p.slide(i);
            assert!(p.at != before && p.hole() == i);
            p.slide(h);
            assert_eq!(p.at, before);
        }
        let b = [1, 1, 2, 0, 1, 1, 1, 1, 0, 0, 0, 3, 0, 0, 0, 0];
        let (o, p) = Merge::pushed(&b, 0);
        assert_eq!((&o[..12], p), (&[2, 2, 0, 0, 2, 2, 0, 0, 3, 0, 0, 0][..], 12));
        assert_eq!(Merge::pushed(&b, 1).0[8..12], [0, 0, 0, 3]);
    }

    #[test]
    fn bricks_play_to_the_end() {
        let mut b = Bricks::new();
        for _ in 0..200_000 {
            if b.state == 0 {
                b.go();
            }
            // (one who never misses, for two levels; then nobody plays)
            if b.level < 3 {
                b.bat = (b.ball.0 + (b.points % 9) as f32 - 4.0).clamp(BAT / 2.0, 100.0 - BAT / 2.0);
            }
            b.step(0.008);
            if b.state == 3 {
                break;
            }
        }
        assert!(b.state == 3 && b.level >= 3, "level {} state {}", b.level, b.state);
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
