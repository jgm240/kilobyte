//! Games: Mines, Solitaire, Reversi, Chess, Sudoku, Snake, Robots, Hangman,
//! Moon Buggy, and Rain and Worms to look at.
use crate::apps::{draw_tools, tool_at};
use crate::gfx::{corner, mix, text_width, Canvas, Color, Rect};
use crate::keys::{Key, Sym};
use crate::look::{home, Look};
use crate::natives::{Mouse, Native};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const TOP: i32 = 42;

/// Chance: xorshift, begun with the time.
pub struct Dice(u64);
impl Dice {
    pub fn new() -> Dice {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Dice(t | 1)
    }
    #[cfg(test)]
    pub fn with(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1)
    }
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.roll(i + 1));
        }
    }
}

/// `cols` x `rows` squares as large as fit under the buttons.
pub fn grid(r: Rect, cols: i32, rows: i32) -> (Rect, i32) {
    let n = ((r.w - 20) / cols).min((r.h - TOP - 34) / rows).max(4);
    (Rect::new(r.x + (r.w - n * cols) / 2, r.y + TOP + (r.h - TOP - 26 - n * rows) / 2, n * cols, n * rows), n)
}
pub fn square(r: Rect, cols: i32, rows: i32, x: i32, y: i32) -> Option<(usize, usize)> {
    let (g, n) = grid(r, cols, rows);
    g.contains(x, y).then(|| (((x - g.x) / n) as usize, ((y - g.y) / n) as usize))
}
pub fn says(c: &mut Canvas, r: Rect, t: &str, l: &Look) {
    c.text_center(Rect::new(r.x, r.bottom() - 25, r.w, 18), t, l.text);
}
fn picture(c: &mut Canvas, x: i32, y: i32, n: i32, art: &str, pick: impl Fn(char) -> Option<Color>) {
    for (j, row) in art.split('/').enumerate() {
        for (i, ch) in row.chars().enumerate() {
            if let Some(p) = pick(ch) {
                c.fill(Rect::new(x + i as i32 * n, y + j as i32 * n, n, n), p);
            }
        }
    }
}

// --- Mines ----------------------------------------------------------------------------
pub struct Mines {
    size: usize,
    w: usize,
    h: usize,
    mines: Vec<bool>,
    seen: Vec<bool>,
    flags: Vec<bool>,
    first: bool,
    over: Option<bool>,
    since: Option<Instant>,
    took: u64,
    cur: usize,
    dice: Dice,
}
const MINE_SIZES: [(usize, usize, usize); 3] = [(9, 9, 10), (16, 16, 40), (30, 16, 99)];
const MINE_TOOLS: [&str; 5] = ["New game", "", "Small", "Medium", "Large"];
const NUMBERS: [Color; 9] = [0, 0x5b9bff, 0x62c462, 0xff6b6b, 0xc08cff, 0xffa24a, 0x3cc9d0, 0xe8e8f0, 0xa0a0b0];

impl Mines {
    pub fn new(size: usize) -> Mines {
        let (w, h, _) = MINE_SIZES[size];
        let n = w * h;
        Mines { size, w, h, mines: vec![false; n], seen: vec![false; n], flags: vec![false; n], first: true, over: None, since: None, took: 0, cur: n / 2 + w / 2, dice: Dice::new() }
    }
    fn near(&self, i: usize) -> Vec<usize> {
        let (x, y) = ((i % self.w) as i32, (i / self.w) as i32);
        (-1..2).flat_map(|b| (-1..2).map(move |a| (x + a, y + b))).filter(|p| *p != (x, y) && p.0 >= 0 && p.1 >= 0 && p.0 < self.w as i32 && p.1 < self.h as i32).map(|(x, y)| y as usize * self.w + x as usize).collect()
    }
    fn count(&self, i: usize) -> usize {
        self.near(i).into_iter().filter(|k| self.mines[*k]).count()
    }
    fn open(&mut self, i: usize) {
        if self.over.is_some() || self.flags[i] {
            return;
        }
        if std::mem::take(&mut self.first) {
            // the first one is never a mine, nor next to one
            let mut free: Vec<usize> = (0..self.w * self.h).filter(|k| *k != i && !self.near(i).contains(k)).collect();
            self.dice.shuffle(&mut free);
            free.into_iter().take(MINE_SIZES[self.size].2).for_each(|k| self.mines[k] = true);
            self.since = Some(Instant::now());
        }
        // on an open number with all its flags: open the rest around it
        let todo = if self.seen[i] {
            let near = self.near(i);
            if near.iter().filter(|k| self.flags[**k]).count() != self.count(i) {
                return;
            }
            near.into_iter().filter(|k| !self.flags[*k] && !self.seen[*k]).collect()
        } else {
            vec![i]
        };
        let mut todo = todo;
        while let Some(i) = todo.pop() {
            if self.seen[i] {
                continue;
            }
            crate::tones::play("move");
            if self.mines[i] {
                self.cur = i;
                return self.end(false);
            }
            self.seen[i] = true;
            if self.count(i) == 0 {
                todo.extend(self.near(i).into_iter().filter(|k| !self.seen[*k] && !self.flags[*k]));
            }
        }
        if (0..self.mines.len()).all(|k| self.seen[k] != self.mines[k]) {
            self.end(true);
        }
    }
    fn end(&mut self, won: bool) {
        crate::tones::play(if won { "win" } else { "lose" });
        self.over = Some(won);
        self.took = self.since.map_or(0, |s| s.elapsed().as_secs());
    }
    fn flag(&mut self, i: usize) {
        if self.over.is_none() && !self.seen[i] {
            self.flags[i] = !self.flags[i];
        }
    }
}

impl Native for Mines {
    fn title(&self) -> String {
        "Mines".into()
    }
    fn size(&self) -> (i32, i32) {
        (480, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &MINE_TOOLS, 8, l, |i| i == self.size + 2);
        let (g, n) = grid(r, self.w as i32, self.h as i32);
        c.fill(g.inset(-2), l.line);
        for i in 0..self.mines.len() {
            let q = Rect::new(g.x + (i % self.w) as i32 * n, g.y + (i / self.w) as i32 * n, n - 1, n - 1);
            let shown = self.seen[i];
            c.fill(q, if shown { l.well } else { l.idle });
            if !shown {
                c.fill(Rect::new(q.x, q.y, q.w, 2), mix(l.idle, 0xffffff, 60));
                c.fill(Rect::new(q.x, q.bottom() - 2, q.w, 2), mix(l.idle, l.line, 110));
            }
            let mine = self.mines[i] && self.over.is_some();
            let k = (n / 9).max(1);
            let (x, y) = (q.x + (q.w - 7 * k) / 2, q.y + (q.h - 7 * k) / 2);
            if self.flags[i] && !(mine && self.over == Some(false) && !self.mines[i]) {
                picture(c, x, y, k, "..rr.../..rrrr./..rr.../..w..../..w..../.www.../.......", |p| match p { 'r' => Some(0xe0455a), 'w' => Some(l.text), _ => None });
            } else if mine {
                if self.over == Some(false) && i == self.cur {
                    c.fill(q, 0xe0455a);
                }
                picture(c, x, y, k, "...k.../.kkkkk./.kwkkk./kkkkkkk/.kkkkk./.kkkkk./...k...", |p| match p { 'k' => Some(l.line), 'w' => Some(0xffffff), _ => None });
            } else if shown {
                let near = self.count(i);
                if near > 0 {
                    let t = near.to_string();
                    let big = if n >= 26 { 2 } else { 1 };
                    let ink = if crate::gfx::luma(l.well) > 128 { mix(NUMBERS[near], 0, 110) } else { NUMBERS[near] };
                    c.text_big(q.x + (q.w - text_width(&t) * big) / 2, q.y + (q.h - 15 * big) / 2, &t, ink, big);
                }
            }
            if i == self.cur && self.over.is_none() {
                c.frame(q, 1, l.accent);
            }
        }
        let left = MINE_SIZES[self.size].2 as i32 - self.flags.iter().filter(|f| **f).count() as i32;
        let t = if self.over.is_some() { self.took } else { self.since.map_or(0, |s| s.elapsed().as_secs()) };
        let t = match self.over {
            Some(true) => format!("Cleared in {} seconds!", t),
            Some(false) => "Boom. Try again?".into(),
            None => format!("{} mines left      {} s      Right click: flag", left, t),
        };
        says(c, r, &t, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let n = self.mines.len();
        match k.sym {
            Sym::Left if self.cur % self.w > 0 => self.cur -= 1,
            Sym::Right if self.cur % self.w + 1 < self.w => self.cur += 1,
            Sym::Up if self.cur >= self.w => self.cur -= self.w,
            Sym::Down if self.cur + self.w < n => self.cur += self.w,
            Sym::Char(' ') | Sym::Enter => self.open(self.cur),
            Sym::Char('f') => self.flag(self.cur),
            Sym::Char('n') => *self = Mines::new(self.size),
            Sym::Char(c @ '1'..='3') => *self = Mines::new(c as usize - '1' as usize),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let (Mouse::Down(b), b2) = (if m == Mouse::Double { Mouse::Down(1) } else { m }, 0) else { return false };
        let _ = b2;
        if let Some(i) = tool_at(&MINE_TOOLS, 8, x, y) {
            *self = Mines::new(if i == 0 { self.size } else { i - 2 });
        } else if let Some((x, y)) = square(r, self.w as i32, self.h as i32, x, y) {
            self.cur = y * self.w + x;
            if b == 3 { self.flag(self.cur) } else { self.open(self.cur) }
        }
        true
    }
    fn tick(&mut self) -> bool {
        self.over.is_none() && self.since.is_some_and(|s| s.elapsed().subsec_millis() < 200)
    }
}

// --- Solitaire ------------------------------------------------------------------------
/// 0 to 51: the suit (♠ ♥ ♣ ♦) times 13, and the rank.
type Card = u8;
#[derive(Clone, Default, PartialEq, Debug)]
struct Pile {
    cards: Vec<Card>,
    /// How many at the bottom lie face down.
    down: usize,
}
#[derive(Clone, PartialEq, Debug)]
struct Table {
    stock: Vec<Card>,
    waste: Vec<Card>,
    /// How many cards are on each of the four suits' piles.
    done: [u8; 4],
    piles: Vec<Pile>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Stock,
    Waste,
    Done(usize),
    /// The pile, and which card of it.
    Pile(usize, usize),
}
pub struct Solitaire {
    t: Table,
    undo: Vec<Table>,
    held: Option<(Place, Vec<Card>, i32, i32)>,
    at: (i32, i32),
    moved: bool,
    last: Rect,
}
const CARD: (i32, i32) = (66, 92);
const SUITS: [&str; 4] = [
    "...#.../..###../.#####./#######/#######/.#.#.#./..###..",
    ".##.##./#######/#######/#######/.#####./..###../...#...",
    "..###../..###../##.#.##/#######/##.#.##/...#.../..###..",
    "...#.../..###../.#####./#######/.#####./..###../...#...",
];
fn red(c: Card) -> bool {
    c / 13 % 2 == 1
}
fn rank(c: Card) -> u8 {
    c % 13
}
fn suit_colour(s: usize) -> Color {
    if s % 2 == 1 { 0xd0324a } else { 0x1b1726 }
}

impl Table {
    fn deal(d: &mut Dice) -> Table {
        let mut v: Vec<Card> = (0..52).collect();
        d.shuffle(&mut v);
        let piles = (0..7).map(|i| Pile { cards: v.split_off(v.len() - i - 1), down: i }).collect();
        Table { stock: v, waste: vec![], done: [0; 4], piles }
    }
    fn fits(&self, c: Card, pile: usize) -> bool {
        match self.piles[pile].cards.last() {
            None => rank(c) == 12,
            Some(t) => red(*t) != red(c) && rank(*t) == rank(c) + 1,
        }
    }
    fn goes_up(&self, c: Card) -> bool {
        self.done[(c / 13) as usize] == rank(c)
    }
    /// Take the cards from there on (nothing if that may not be).
    fn take(&mut self, p: Place) -> Vec<Card> {
        match p {
            Place::Waste => self.waste.pop().into_iter().collect(),
            Place::Done(s) if self.done[s] > 0 => {
                self.done[s] -= 1;
                vec![s as u8 * 13 + self.done[s]]
            }
            Place::Pile(p, i) if i >= self.piles[p].down && i < self.piles[p].cards.len() => self.piles[p].cards.split_off(i),
            _ => vec![],
        }
    }
    fn give(&mut self, p: Place, mut v: Vec<Card>) {
        match p {
            Place::Waste => self.waste.append(&mut v),
            Place::Done(s) => self.done[s] += v.len() as u8,
            Place::Pile(p, _) => self.piles[p].cards.append(&mut v),
            Place::Stock => {}
        }
    }
    /// The last card of a pile is turned over when it can be seen.
    fn turn(&mut self) {
        for p in &mut self.piles {
            if p.down >= p.cards.len() {
                p.down = p.cards.len().saturating_sub(1);
            }
        }
    }
    fn won(&self) -> bool {
        self.done == [13; 4]
    }
}

impl Solitaire {
    pub fn new() -> Solitaire {
        Solitaire { t: Table::deal(&mut Dice::new()), undo: vec![], held: None, at: (0, 0), moved: false, last: Rect::default() }
    }
    fn gap(r: Rect) -> i32 {
        ((r.w - 7 * CARD.0) / 8).clamp(2, 24)
    }
    fn column(r: Rect, i: usize) -> i32 {
        let g = Solitaire::gap(r);
        (r.w - 7 * CARD.0 - 6 * g) / 2 + i as i32 * (CARD.0 + g)
    }
    fn top_place(r: Rect, i: usize) -> Rect {
        Rect::new(Solitaire::column(r, i), TOP, CARD.0, CARD.1)
    }
    /// Where the cards of a pile lie: closer together when there are many.
    fn spread(&self, r: Rect, p: usize) -> Vec<Rect> {
        let q = &self.t.piles[p];
        let y0 = TOP + CARD.1 + 14;
        let room = r.h - y0 - CARD.1 - 8;
        let (n, d) = (q.cards.len() as i32, q.down as i32);
        let up = if n > 1 { ((room - d * 7) / (n - d).max(1)).clamp(10, 24) } else { 24 };
        (0..n).map(|i| Rect::new(Solitaire::column(r, p), y0 + i.min(d) * 7 + (i - d).max(0) * up, CARD.0, CARD.1)).collect()
    }
    fn place(&self, r: Rect, x: i32, y: i32) -> Option<Place> {
        for (i, p) in [(0, Place::Stock), (1, Place::Waste)] {
            if Solitaire::top_place(r, i).contains(x, y) {
                return Some(p);
            }
        }
        if let Some(s) = (0..4).find(|s| Solitaire::top_place(r, 3 + s).contains(x, y)) {
            return Some(Place::Done(s));
        }
        (0..7).find_map(|p| {
            let v = self.spread(r, p);
            let empty = Rect::new(Solitaire::column(r, p), TOP + CARD.1 + 14, CARD.0, CARD.1);
            if v.is_empty() && empty.contains(x, y) {
                return Some(Place::Pile(p, 0));
            }
            v.iter().rposition(|q| q.contains(x, y)).map(|i| Place::Pile(p, i))
        })
    }
    fn keep(&mut self, before: Table) {
        if before != self.t {
            self.undo.push(before);
            self.t.turn();
        }
    }
    fn draw_one(&mut self) {
        let before = self.t.clone();
        match self.t.stock.pop() {
            Some(c) => self.t.waste.push(c),
            None => {
                self.t.stock = std::mem::take(&mut self.t.waste);
                self.t.stock.reverse();
            }
        }
        self.keep(before);
    }
    fn drop_at(&mut self, to: Option<Place>) {
        let Some((from, v, ..)) = self.held.take() else { return };
        let mut before = self.t.clone();
        before.give(from, v.clone());
        let ok = match to {
            Some(Place::Done(_)) if v.len() == 1 && self.t.goes_up(v[0]) => {
                self.t.give(Place::Done((v[0] / 13) as usize), v);
                true
            }
            Some(Place::Pile(p, _)) if self.t.fits(v[0], p) => {
                self.t.give(Place::Pile(p, 0), v);
                true
            }
            _ => false,
        };
        if ok { self.keep(before) } else { self.t = before }
    }
    /// To its suit's pile, if it is its turn.
    fn send_up(&mut self, p: Place) -> bool {
        let before = self.t.clone();
        let v = self.t.take(p);
        if v.len() == 1 && self.t.goes_up(v[0]) {
            self.t.give(Place::Done((v[0] / 13) as usize), v);
            self.keep(before);
            return true;
        }
        self.t = before;
        false
    }
    fn all_up(&mut self) {
        loop {
            let ends: Vec<Place> = (0..7).map(|p| Place::Pile(p, self.t.piles[p].cards.len().saturating_sub(1))).chain([Place::Waste]).collect();
            if !ends.into_iter().any(|p| self.send_up(p)) {
                break;
            }
        }
    }
    fn tool(&mut self, i: usize) {
        match i {
            0 => *self = Solitaire { last: self.last, ..Solitaire::new() },
            1 => {
                if let Some(t) = self.undo.pop() {
                    self.t = t;
                }
            }
            _ => self.all_up(),
        }
    }
}
const CARD_TOOLS: [&str; 3] = ["New game", "Undo", "All up"];

fn draw_card(c: &mut Canvas, x: i32, y: i32, card: Card, l: &Look) {
    let r = Rect::new(x, y, CARD.0, CARD.1);
    let s = (card / 13) as usize;
    c.chip(r, l.line);
    c.chip_in(r, 1, 0xfbf6ea);
    let ink = suit_colour(s);
    let t = ["A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K"][rank(card) as usize];
    let pip = |c: &mut Canvas, x, y, n| picture(c, x, y, n, SUITS[s], |p| (p == '#').then_some(ink));
    c.text(x + 6 + corner(r) / 4, y + 5, t, ink);
    pip(c, x + 7 + corner(r) / 4, y + 22, 1);
    if rank(card) >= 10 {
        // a crowned head for each
        let hair = [0x7a4a2a, 0xe8b84a, 0x55505e][rank(card) as usize - 10];
        picture(c, x + 21, y + 34, 4, "y.y.y.y./yyyyyyy./.hsssh../.hksks../.hsssh../..sss.../.rrrrr../rrrwrrr.", |p| match p {
            'y' if rank(card) > 10 => Some(0xf0b33c),
            'y' => Some(hair),
            'h' => Some(hair),
            's' => Some(0xf2cda4),
            'k' => Some(0x1b1726),
            'r' => Some(ink),
            'w' => Some(0xf0b33c),
            _ => None,
        });
    } else {
        pip(c, x + (CARD.0 - 28) / 2 + 3, y + 40, 4);
    }
}
fn draw_back(c: &mut Canvas, x: i32, y: i32, l: &Look) {
    let r = Rect::new(x, y, CARD.0, CARD.1);
    c.chip(r, l.line);
    c.chip_in(r, 1, 0xfbf6ea);
    let i = r.inset(5);
    c.fill(i, l.accent);
    for y in (0..i.h).step_by(8) {
        for x in (0..i.w).step_by(8) {
            c.fill(Rect::new(i.x + x + if y % 16 == 0 { 0 } else { 4 }, i.y + y, 4, 4).and(i), mix(l.accent, l.line, 110));
        }
    }
}

impl Native for Solitaire {
    fn title(&self) -> String {
        "Solitaire".into()
    }
    fn size(&self) -> (i32, i32) {
        (600, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        // a table cloth
        let green = mix(0x2f7d4a, l.line, 70);
        c.fill(r, green);
        c.dither(r, mix(green, 0, 40), 3);
        draw_tools(c, r, &CARD_TOOLS, 8, l, |_| false);
        let me = Rect::new(0, 0, r.w, r.h);
        self.last = me;
        let empty = |c: &mut Canvas, q: Rect| {
            let q = q.shift(r.x, r.y);
            c.chip(q, mix(green, 0, 90));
            c.chip_in(q, 2, mix(green, 0, 30));
        };
        let at = |i| Solitaire::top_place(me, i);
        empty(c, at(0));
        if !self.t.stock.is_empty() {
            draw_back(c, r.x + at(0).x, r.y + at(0).y, l);
        }
        empty(c, at(1));
        if let Some(k) = self.t.waste.last() {
            draw_card(c, r.x + at(1).x, r.y + at(1).y, *k, l);
        }
        for s in 0..4 {
            let q = at(3 + s);
            empty(c, q);
            match self.t.done[s] {
                0 => picture(c, r.x + q.x + 19, r.y + q.y + 32, 4, SUITS[s], |p| (p == '#').then_some(mix(green, 0, 100))),
                n => draw_card(c, r.x + q.x, r.y + q.y, s as u8 * 13 + n - 1, l),
            }
        }
        for p in 0..7 {
            let v = self.spread(me, p);
            if v.is_empty() {
                empty(c, Rect::new(Solitaire::column(me, p), TOP + CARD.1 + 14, CARD.0, CARD.1));
            }
            for (i, q) in v.iter().enumerate() {
                if i < self.t.piles[p].down { draw_back(c, r.x + q.x, r.y + q.y, l) } else { draw_card(c, r.x + q.x, r.y + q.y, self.t.piles[p].cards[i], l) }
            }
        }
        if let Some((_, v, dx, dy)) = &self.held {
            for (i, k) in v.iter().enumerate() {
                draw_card(c, r.x + self.at.0 - dx, r.y + self.at.1 - dy + i as i32 * 24, *k, l);
            }
        }
        if self.t.won() {
            let q = Rect::new(r.x + r.w / 2 - 130, r.y + r.h / 2, 260, 60);
            c.chip_line(q, l.line, l.accent);
            c.text_big(q.x + (q.w - 2 * text_width("You won!")) / 2, q.y + 14, "You won!", l.on_accent, 2);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Char('d' | ' ') => self.draw_one(),
            Sym::Char('n') => self.tool(0),
            Sym::Char('u' | 'z') => self.tool(1),
            Sym::Char('a') => self.tool(2),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) => {
                self.moved = false;
                self.at = (x, y);
                if let Some(i) = tool_at(&CARD_TOOLS, 8, x, y) {
                    self.tool(i);
                    return true;
                }
                match self.place(r, x, y) {
                    Some(Place::Stock) => self.draw_one(),
                    Some(p) => {
                        let q = match p {
                            Place::Pile(n, i) => self.spread(r, n).get(i).copied().unwrap_or_default(),
                            Place::Waste => Solitaire::top_place(r, 1),
                            Place::Done(s) => Solitaire::top_place(r, 3 + s),
                            Place::Stock => Rect::default(),
                        };
                        let v = self.t.take(p);
                        if !v.is_empty() {
                            self.held = Some((p, v, x - q.x, y - q.y));
                        }
                    }
                    None => return false,
                }
            }
            Mouse::Move if self.held.is_some() => {
                self.at = (x, y);
                self.moved = true;
            }
            Mouse::Up(_) if self.held.is_some() => {
                // where most of the first card lies
                let to = self.held.as_ref().and_then(|h| self.place(r, x - h.2 + CARD.0 / 2, y - h.3 + CARD.1 / 2).or_else(|| self.place(r, x - h.2 + CARD.0 / 2, y - h.3 + 8)));
                self.drop_at(to);
            }
            Mouse::Double | Mouse::Down(3) => {
                self.drop_at(None);
                if let Some(p) = self.place(r, x, y) {
                    let last = match p { Place::Pile(n, i) => i + 1 == self.t.piles[n].cards.len(), Place::Waste => true, Place::Stock => { self.draw_one(); false } _ => false };
                    if last {
                        self.send_up(p);
                    }
                }
            }
            _ => return false,
        }
        true
    }
}

// --- Reversi --------------------------------------------------------------------------
type Board = [i8; 64];
pub struct Reversi {
    b: Board,
    turn: i8,
    level: usize,
    cur: usize,
    wait: Option<Instant>,
    last: Option<usize>,
    said: &'static str,
}
const REV_TOOLS: [&str; 5] = ["New game", "", "Easy", "Medium", "Hard"];

fn flips(b: &Board, at: usize, me: i8) -> Vec<usize> {
    let mut out = vec![];
    if b[at] != 0 {
        return out;
    }
    let (x, y) = ((at % 8) as i32, (at / 8) as i32);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
        let mut line = vec![];
        let (mut x, mut y) = (x + dx, y + dy);
        while (0..8).contains(&x) && (0..8).contains(&y) {
            let i = (y * 8 + x) as usize;
            match b[i] {
                0 => break,
                p if p == me => {
                    out.append(&mut line);
                    break;
                }
                _ => line.push(i),
            }
            x += dx;
            y += dy;
        }
    }
    out
}
fn put(b: &Board, at: usize, me: i8) -> Board {
    let mut n = *b;
    flips(b, at, me).into_iter().chain([at]).for_each(|i| n[i] = me);
    n
}
fn moves(b: &Board, me: i8) -> Vec<usize> {
    (0..64).filter(|i| !flips(b, *i, me).is_empty()).collect()
}
/// Corners are worth much, the squares next to them are a danger.
const WORTH: [i32; 16] = [100, -20, 10, 5, -20, -40, -2, -2, 10, -2, 3, 1, 5, -2, 1, 1];
fn worth(b: &Board, me: i8) -> i32 {
    let left = b.iter().filter(|p| **p == 0).count();
    if left == 0 {
        return b.iter().map(|p| *p as i32).sum::<i32>() * me as i32 * 100;
    }
    let place: i32 = (0..64).map(|i| {
        let (x, y) = (i % 8, i / 8);
        WORTH[y.min(7 - y) * 4 + x.min(7 - x)] * b[i] as i32
    }).sum();
    place * me as i32 + 5 * (moves(b, me).len() as i32 - moves(b, -me).len() as i32)
}
fn best(b: &Board, me: i8, deep: i32, mut a: i32, z: i32) -> i32 {
    if deep == 0 {
        return worth(b, me);
    }
    let v = moves(b, me);
    if v.is_empty() {
        if moves(b, -me).is_empty() {
            return b.iter().map(|p| *p as i32).sum::<i32>() * me as i32 * 100;
        }
        return -best(b, -me, deep - 1, -z, -a);
    }
    for m in v {
        a = a.max(-best(&put(b, m, me), -me, deep - 1, -z, -a));
        if a >= z {
            break;
        }
    }
    a
}

impl Reversi {
    pub fn new(level: usize) -> Reversi {
        let mut b = [0; 64];
        (b[27], b[36], b[28], b[35]) = (-1, -1, 1, 1);
        Reversi { b, turn: 1, level, cur: 19, wait: None, last: None, said: "Your turn: you have the light ones" }
    }
    fn play(&mut self, at: usize) {
        if flips(&self.b, at, self.turn).is_empty() {
            return;
        }
        self.b = put(&self.b, at, self.turn);
        self.last = Some(at);
        self.next();
        crate::tones::play(match self.said { "You won!" => "win", "The computer won" => "lose", _ => "move" });
    }
    fn next(&mut self) {
        self.turn = -self.turn;
        self.said = if self.turn == 1 { "Your turn" } else { "The computer thinks…" };
        if moves(&self.b, self.turn).is_empty() {
            self.turn = -self.turn;
            self.said = if self.turn == 1 { "The computer cannot move: your turn again" } else { "You cannot move: the computer goes on" };
            if moves(&self.b, self.turn).is_empty() {
                self.turn = 0;
                self.said = match self.b.iter().map(|p| *p as i32).sum::<i32>() { n if n > 0 => "You won!", 0 => "A draw", _ => "The computer won" };
            }
        }
        self.wait = (self.turn == -1).then(|| Instant::now() + Duration::from_millis(500));
    }
}

impl Native for Reversi {
    fn title(&self) -> String {
        "Reversi".into()
    }
    fn size(&self) -> (i32, i32) {
        (460, 490)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &REV_TOOLS, 8, l, |i| i == self.level + 2);
        let (g, n) = grid(r, 8, 8);
        c.fill(g.inset(-3), l.line);
        let green = mix(0x2f7d4a, l.line, 40);
        for i in 0..64 {
            let q = Rect::new(g.x + i as i32 % 8 * n, g.y + i as i32 / 8 * n, n - 1, n - 1);
            c.fill(q, if (i % 8 + i / 8) % 2 == 0 { green } else { mix(green, 0, 25) });
            let d = q.inset((n / 10).max(1));
            if self.b[i] != 0 {
                let (face, edge) = if self.b[i] > 0 { (0xf6ecd9, 0xc8b99a) } else { (0x2b2540, 0x120e1e) };
                c.round(d, d.w / 2, edge);
                c.round(Rect::new(d.x, d.y, d.w, d.h - 3), d.w / 2, face);
                if self.last == Some(i) {
                    c.fill(Rect::new(q.x + q.w / 2 - 3, q.y + q.h / 2 - 3, 6, 6), l.accent);
                }
            } else if self.turn == 1 && !flips(&self.b, i, 1).is_empty() {
                c.fill(Rect::new(q.x + q.w / 2 - 3, q.y + q.h / 2 - 3, 6, 6), mix(green, 0xffffff, 90));
            }
            if i == self.cur && self.turn == 1 {
                c.frame(q, 2, l.accent);
            }
        }
        let count = |s: i8| self.b.iter().filter(|p| **p == s).count();
        says(c, r, &format!("You {}  :  {} computer      {}", count(1), count(-1), self.said), l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left if self.cur % 8 > 0 => self.cur -= 1,
            Sym::Right if self.cur % 8 < 7 => self.cur += 1,
            Sym::Up if self.cur >= 8 => self.cur -= 8,
            Sym::Down if self.cur < 56 => self.cur += 8,
            Sym::Enter | Sym::Char(' ') if self.turn == 1 => self.play(self.cur),
            Sym::Char('n') => *self = Reversi::new(self.level),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if let Some(i) = tool_at(&REV_TOOLS, 8, x, y) {
            *self = Reversi::new(if i == 0 { self.level } else { i - 2 });
        } else if let Some((x, y)) = square(r, 8, 8, x, y).filter(|_| self.turn == 1) {
            self.cur = y * 8 + x;
            self.play(self.cur);
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.wait.is_none_or(|w| w > Instant::now()) {
            return false;
        }
        self.wait = None;
        let deep = [0, 2, 4][self.level];
        let v = moves(&self.b, -1);
        if let Some(m) = v.into_iter().max_by_key(|m| -best(&put(&self.b, *m, -1), 1, deep, -99999, 99999)) {
            self.play(m);
        }
        true
    }
}

// --- Chess ------------------------------------------------------------------------------
/// The board: 0 empty, 1 to 6 pawn, knight, bishop, rook, queen, king; the
/// computer's are negative. Square 0 is a8, 63 is h1.
#[derive(Clone, PartialEq, Debug)]
pub struct Position {
    b: Board,
    white: bool,
    /// May still castle: white short, long, black short, long.
    castle: [bool; 4],
    /// The square a pawn just jumped over.
    passed: Option<usize>,
    quiet: u32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Move {
    from: usize,
    to: usize,
    /// What a pawn becomes.
    into: i8,
}
const KNIGHT: [(i32, i32); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const LINES: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
const PIECE: [i32; 7] = [0, 100, 320, 330, 500, 900, 20000];

fn step(at: usize, d: (i32, i32)) -> Option<usize> {
    let (x, y) = (at as i32 % 8 + d.0, at as i32 / 8 + d.1);
    ((0..8).contains(&x) && (0..8).contains(&y)).then_some((y * 8 + x) as usize)
}

impl Position {
    pub fn start() -> Position {
        let row = [4, 2, 3, 5, 6, 3, 2, 4];
        let mut b = [0; 64];
        for x in 0..8 {
            (b[x], b[8 + x], b[48 + x], b[56 + x]) = (-row[x], -1, 1, row[x]);
        }
        Position { b, white: true, castle: [true; 4], passed: None, quiet: 0 }
    }
    fn me(&self) -> i8 {
        if self.white { 1 } else { -1 }
    }
    /// Is this square attacked by that side?
    fn hit(&self, at: usize, by: i8) -> bool {
        if KNIGHT.iter().any(|d| step(at, *d).is_some_and(|i| self.b[i] == 2 * by)) {
            return true;
        }
        // (a pawn of white comes from below)
        if [-1, 1].iter().any(|x| step(at, (*x, by as i32)).is_some_and(|i| self.b[i] == by)) {
            return true;
        }
        LINES.iter().enumerate().any(|(n, d)| {
            let mut far = 0;
            let mut i = at;
            while let Some(k) = step(i, *d) {
                far += 1;
                i = k;
                let p = self.b[i] * by;
                if p != 0 {
                    return p == 5 || (p == 6 && far == 1) || p == if n < 4 { 4 } else { 3 };
                }
            }
            false
        })
    }
    fn check(&self, side: i8) -> bool {
        self.b.iter().position(|p| *p == 6 * side).is_none_or(|k| self.hit(k, -side))
    }
    /// All moves of the pieces, also those that leave the king in check.
    fn loose(&self, only_takes: bool) -> Vec<Move> {
        let me = self.me();
        let mut v = Vec::with_capacity(48);
        for from in 0..64 {
            let p = self.b[from] * me;
            if p <= 0 {
                continue;
            }
            let mut add = |to: usize| v.push(Move { from, to, into: 0 });
            match p {
                1 => {
                    let up = -me as i32;
                    let mut pawn = |to: usize| {
                        if to / 8 == 0 || to / 8 == 7 {
                            [5, 2, 4, 3].iter().for_each(|i| v.push(Move { from, to, into: *i }));
                        } else {
                            v.push(Move { from, to, into: 0 });
                        }
                    };
                    for x in [-1, 1] {
                        if let Some(to) = step(from, (x, up)) {
                            if self.b[to] * me < 0 || self.passed == Some(to) {
                                pawn(to);
                            }
                        }
                    }
                    if !only_takes {
                        if let Some(to) = step(from, (0, up)).filter(|t| self.b[*t] == 0) {
                            pawn(to);
                            if from / 8 == if me > 0 { 6 } else { 1 } {
                                if let Some(to) = step(to, (0, up)).filter(|t| self.b[*t] == 0) {
                                    pawn(to);
                                }
                            }
                        }
                    }
                }
                2 | 6 => {
                    for d in if p == 2 { &KNIGHT } else { &LINES } {
                        if let Some(to) = step(from, *d) {
                            if self.b[to] * me < 0 || (self.b[to] == 0 && !only_takes) {
                                add(to);
                            }
                        }
                    }
                    if p == 6 && !only_takes {
                        let side = if me > 0 { 0 } else { 2 };
                        let free = |r: std::ops::Range<usize>| r.clone().all(|i| self.b[i] == 0);
                        if self.castle[side] && free(from + 1..from + 3) && !(0..3).any(|k| self.hit(from + k, -me)) {
                            add(from + 2);
                        }
                        if self.castle[side + 1] && free(from - 3..from) && !(0..3).any(|k| self.hit(from - k, -me)) {
                            add(from - 2);
                        }
                    }
                }
                _ => {
                    for d in match p { 3 => &LINES[4..], 4 => &LINES[..4], _ => &LINES[..] } {
                        let mut i = from;
                        while let Some(to) = step(i, *d) {
                            if self.b[to] == 0 {
                                if !only_takes {
                                    add(to);
                                }
                            } else {
                                if self.b[to] * me < 0 {
                                    add(to);
                                }
                                break;
                            }
                            i = to;
                        }
                    }
                }
            }
        }
        v
    }
    pub fn after(&self, m: Move) -> Position {
        let mut n = self.clone();
        let me = self.me();
        let p = self.b[m.from] * me;
        n.quiet = if p == 1 || self.b[m.to] != 0 { 0 } else { self.quiet + 1 };
        n.passed = None;
        n.b[m.to] = if m.into > 0 { m.into * me } else { self.b[m.from] };
        n.b[m.from] = 0;
        if p == 1 {
            if self.passed == Some(m.to) {
                n.b[(m.to as i32 + 8 * me as i32) as usize] = 0;
            }
            if m.from.abs_diff(m.to) == 16 {
                n.passed = Some((m.from + m.to) / 2);
            }
        }
        if p == 6 && m.from.abs_diff(m.to) == 2 {
            let (from, to) = if m.to > m.from { (m.from + 3, m.from + 1) } else { (m.from - 4, m.from - 1) };
            n.b[to] = n.b[from];
            n.b[from] = 0;
        }
        for i in [m.from, m.to] {
            match i {
                60 => (n.castle[0], n.castle[1]) = (false, false),
                4 => (n.castle[2], n.castle[3]) = (false, false),
                63 => n.castle[0] = false,
                56 => n.castle[1] = false,
                7 => n.castle[2] = false,
                0 => n.castle[3] = false,
                _ => {}
            }
        }
        n.white = !self.white;
        n
    }
    pub fn moves(&self) -> Vec<Move> {
        self.loose(false).into_iter().filter(|m| !self.after(*m).check(self.me())).collect()
    }
    /// For the side whose turn it is.
    fn worth(&self) -> i32 {
        let mut v = 0;
        let heavy: i32 = self.b.iter().map(|p| if matches!(p.abs(), 2..=5) { PIECE[p.unsigned_abs() as usize] } else { 0 }).sum();
        for (i, p) in self.b.iter().enumerate().filter(|(_, p)| **p != 0) {
            let s = p.signum() as i32;
            // seen from its own side: 0 is its back row
            let y = if s > 0 { 7 - i / 8 } else { i / 8 } as i32;
            let x = (i % 8) as i32;
            let mid = 3 - (2 * x - 7).abs() / 2;
            let rise = 3 - (2 * y - 7).abs() / 2;
            v += s * (PIECE[p.unsigned_abs() as usize]
                + match p.abs() {
                    1 => y * y + if y > 2 { mid * 5 } else { mid * y * 3 },
                    2 => (mid + rise) * 9 - 25,
                    3 => (mid + rise) * 5 - 8,
                    4 => if y == 6 { 20 } else { mid * 2 },
                    5 => (mid + rise) * 2,
                    // the king hides while there are many pieces, later it helps
                    _ => if heavy > 3000 { -y * 20 - mid * 10 + if mid == 1 && y == 0 { 25 } else { 0 } } else { (mid + rise) * 10 },
                });
        }
        v * self.me() as i32
    }
    fn gain(&self, m: &Move) -> i32 {
        let got = PIECE[self.b[m.to].unsigned_abs() as usize];
        if got > 0 { got * 10 - PIECE[self.b[m.from].unsigned_abs() as usize] / 10 } else { m.into as i32 * 100 }
    }
    fn search(&self, deep: i32, mut a: i32, z: i32, end: Instant, n: &mut u32) -> i32 {
        *n += 1;
        if *n & 1023 == 0 && Instant::now() > end {
            *n |= 1 << 31;
        }
        if *n >> 31 == 1 {
            return 0;
        }
        let me = self.me();
        let quiet = deep <= 0;
        if quiet {
            // exchanges are played to their end
            let w = self.worth();
            if w >= z || deep < -8 {
                return w;
            }
            a = a.max(w);
        }
        let mut v = self.loose(quiet);
        v.sort_by_key(|m| -self.gain(m));
        let mut any = false;
        for m in v {
            let p = self.after(m);
            if p.check(me) {
                continue;
            }
            any = true;
            a = a.max(-p.search(deep - 1, -z, -a, end, n));
            if a >= z {
                break;
            }
        }
        if !any && !quiet {
            return if self.check(me) { -30000 - deep } else { 0 };
        }
        a
    }
    /// The computer's move: deeper and deeper while there is time.
    fn think(&self, most: i32, time: Duration, d: &mut Dice) -> Option<Move> {
        let mut v = self.moves();
        d.shuffle(&mut v);
        v.sort_by_key(|m| -self.gain(m));
        let end = Instant::now() + time;
        let mut n = 0;
        for deep in 0..most {
            let mut a = -99999;
            let mut order: Vec<(i32, Move)> = vec![];
            for m in &v {
                let s = -self.after(*m).search(deep, -99999, -a, end, &mut n);
                if n >> 31 == 1 {
                    // (not finished: what the last round found stands)
                    return v.first().copied();
                }
                order.push((if s > a { s } else { -99999 }, *m));
                a = a.max(s);
            }
            order.sort_by_key(|o| -o.0);
            v = order.into_iter().map(|o| o.1).collect();
        }
        v.first().copied()
    }
}

pub struct Chess {
    p: Position,
    past: Vec<(Position, Option<Move>)>,
    sel: Option<usize>,
    cur: usize,
    level: usize,
    last: Option<Move>,
    thinking: Option<Receiver<Option<Move>>>,
    said: String,
    over: bool,
}
const CHESS_TOOLS: [&str; 6] = ["New game", "Undo", "", "Easy", "Medium", "Hard"];
/// 11 x 12 pixels: '#' the outline, '+' the piece.
const MEN: [&str; 7] = [
    "",
    ".........../.........../....###..../...#+++#.../...#+++#.../....###..../...#+++#.../...#+++#.../..#+++++#../.#+++++++#./.#+++++++#./.#########.",
    ".........../....#.#..../...#+#+#.../..#+++++#../.#+#++++#../#+++++++#../#++##+++#../.##.#+++#../...#++++#../..#++++++#./.#+++++++#./.#########.",
    ".....#...../....#+#..../...#+++#.../..#+++#+#../..#++#++#../..#+++++#../...#+++#.../....###..../...#+++#.../..#+++++#../.#+++++++#./.#########.",
    ".........../.##.###.##./.#+#+++#+#./.#+++++++#./..#######../...#+++#.../...#+++#.../...#+++#.../..#######../.#+++++++#./.#+++++++#./.#########.",
    ".....#...../.#..#+#..#./#+#.###.#+#/.#+#+++#+#./.#++#+#++#./.#+++++++#./..#+++++#../..#######../..#+++++#../.#+++++++#./.#+++++++#./.#########.",
    ".....#...../....###..../.....#...../.###.#.###./#+++###+++#/#++++#++++#/#++++#++++#/.#+++#+++#./..#######../.#+++++++#./.#+++++++#./.#########.",
];

impl Chess {
    pub fn new(level: usize) -> Chess {
        Chess { p: Position::start(), past: vec![], sel: None, cur: 52, level, last: None, thinking: None, said: "You have the light pieces".into(), over: false }
    }
    fn play(&mut self, m: Move) {
        self.past.push((self.p.clone(), self.last));
        self.p = self.p.after(m);
        self.last = Some(m);
        self.sel = None;
        let me = self.p.me();
        let check = self.p.check(me);
        let same = self.past.iter().filter(|(p, _)| (p.b, p.white, p.castle, p.passed) == (self.p.b, self.p.white, self.p.castle, self.p.passed)).count();
        self.over = true;
        self.said = if self.p.moves().is_empty() {
            match (check, me) { (true, 1) => "Checkmate: the computer won", (true, _) => "Checkmate: you won!", _ => "Stalemate: a draw" }.into()
        } else if same >= 2 || self.p.quiet >= 100 || self.p.b.iter().filter(|p| **p != 0).count() == 2 {
            "A draw".into()
        } else {
            self.over = false;
            if me < 0 { "The computer thinks…" } else if check { "Check!" } else { "Your turn" }.into()
        };
        crate::tones::play(if !self.over { if check { "bump" } else { "move" } } else if check { if me > 0 { "lose" } else { "win" } } else { "point" });
        if me < 0 && !self.over {
            let (tx, rx) = channel();
            let (p, level) = (self.p.clone(), self.level);
            self.thinking = Some(rx);
            std::thread::spawn(move || {
                let from = Instant::now();
                let m = p.think([1, 3, 12][level], Duration::from_millis([300, 1500, 3000][level]), &mut Dice::new());
                std::thread::sleep(Duration::from_millis(450).saturating_sub(from.elapsed()));
                tx.send(m)
            });
        }
    }
    fn choose(&mut self, i: usize) {
        self.cur = i;
        if !self.p.white || self.over {
            return;
        }
        // (a pawn at the end becomes a queen: the first of the four moves)
        let m = self.sel.and_then(|s| self.p.moves().into_iter().find(|m| m.from == s && m.to == i));
        match m {
            Some(m) => self.play(m),
            None => self.sel = (self.p.b[i] > 0 && self.sel != Some(i)).then_some(i),
        }
    }
    fn tool(&mut self, i: usize) {
        match i {
            0 => *self = Chess::new(self.level),
            1 if self.thinking.is_none() => {
                // back to where it was your turn
                while let Some((p, l)) = self.past.pop() {
                    (self.p, self.last, self.over, self.sel) = (p, l, false, None);
                    self.said = "Your turn".into();
                    if self.p.white {
                        break;
                    }
                }
            }
            1 => {}
            i => self.level = i - 3,
        }
    }
}

impl Native for Chess {
    fn title(&self) -> String {
        "Chess".into()
    }
    fn size(&self) -> (i32, i32) {
        (500, 530)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &CHESS_TOOLS, 8, l, |i| i == self.level + 3);
        let (g, n) = grid(r, 8, 8);
        c.fill(g.inset(-3), l.line);
        let to: Vec<usize> = self.sel.map_or(vec![], |s| self.p.moves().iter().filter(|m| m.from == s).map(|m| m.to).collect());
        for i in 0..64 {
            let q = Rect::new(g.x + i as i32 % 8 * n, g.y + i as i32 / 8 * n, n, n);
            let light = (i % 8 + i / 8) % 2 == 0;
            let mut col = if light { 0xe6d3b0 } else { 0x9a7454 };
            if self.last.is_some_and(|m| m.from == i || m.to == i) {
                col = mix(col, 0xf0c040, 110);
            }
            if self.sel == Some(i) {
                col = mix(col, l.accent, 170);
            }
            c.fill(q, col);
            let p = self.p.b[i];
            if p != 0 {
                let k = (n / 13).max(1);
                let (face, edge) = if p > 0 { (0xfffaf0, 0x3a2f2a) } else { (0x3b3450, 0x100c1a) };
                picture(c, q.x + (n - 11 * k) / 2, q.y + (n - 12 * k) / 2, k, MEN[p.unsigned_abs() as usize], |ch| match ch { '#' => Some(edge), '+' => Some(face), _ => None });
            }
            if to.contains(&i) {
                let d = n / 5;
                let m = Rect::new(q.x + (n - d) / 2, q.y + (n - d) / 2, d, d);
                if p != 0 { c.frame(q.inset(1), 3, l.accent) } else { c.fill(m, l.accent) }
            }
            if self.cur == i && self.p.white {
                c.frame(q, 2, mix(l.accent, l.line, 60));
            }
        }
        says(c, r, &self.said, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left if self.cur % 8 > 0 => self.cur -= 1,
            Sym::Right if self.cur % 8 < 7 => self.cur += 1,
            Sym::Up if self.cur >= 8 => self.cur -= 8,
            Sym::Down if self.cur < 56 => self.cur += 8,
            Sym::Enter | Sym::Char(' ') => self.choose(self.cur),
            Sym::Esc => self.sel = None,
            Sym::Char('u') => self.tool(1),
            Sym::Char('n') => self.tool(0),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double => {
                if let Some(i) = tool_at(&CHESS_TOOLS, 8, x, y) {
                    self.tool(i);
                } else if let Some((x, y)) = square(r, 8, 8, x, y) {
                    self.choose(y * 8 + x);
                }
            }
            // (or dragged to its place)
            Mouse::Up(1) => match (square(r, 8, 8, x, y), self.sel) {
                (Some((x, y)), Some(s)) if y * 8 + x != s => {
                    let to = y * 8 + x;
                    if self.p.moves().iter().any(|m| m.from == s && m.to == to) {
                        self.choose(to);
                    }
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let Some(m) = self.thinking.as_ref().and_then(|t| t.try_recv().ok()) else { return false };
        self.thinking = None;
        if let Some(m) = m.filter(|_| !self.p.white) {
            self.play(m);
        }
        true
    }
}

// --- Sudoku -----------------------------------------------------------------------------
pub struct Sudoku {
    given: [bool; 81],
    v: [u8; 81],
    right: [u8; 81],
    notes: [u16; 81],
    cur: usize,
    level: usize,
    noting: bool,
}
const SUDOKU_TOOLS: [&str; 7] = ["New game", "Notes", "Hint", "", "Easy", "Medium", "Hard"];

fn may(v: &[u8; 81], i: usize, n: u8) -> bool {
    let (x, y) = (i % 9, i / 9);
    (0..9).all(|k| v[y * 9 + k] != n && v[k * 9 + x] != n && v[(y / 3 * 3 + k / 3) * 9 + x / 3 * 3 + k % 3] != n)
}
/// How many ways there are to fill it, counting to `most`; the last one is left in `v`.
fn solve(v: &mut [u8; 81], d: &mut Dice, most: u32) -> u32 {
    // the square with the fewest choices first
    let next = (0..81).filter(|i| v[*i] == 0).map(|i| ((1..10).filter(|n| may(v, i, *n)).count(), i)).min();
    let Some((_, i)) = next else { return 1 };
    let mut order: Vec<u8> = (1..10).filter(|n| may(v, i, *n)).collect();
    d.shuffle(&mut order);
    let mut found = 0;
    for n in order {
        v[i] = n;
        found += solve(v, d, most - found);
        if found >= most {
            return found;
        }
    }
    v[i] = 0;
    found
}

impl Sudoku {
    pub fn new(level: usize) -> Sudoku {
        let mut d = Dice::new();
        let mut right = [0; 81];
        solve(&mut right, &mut d, 1);
        let mut v = right;
        let mut order: Vec<usize> = (0..81).collect();
        d.shuffle(&mut order);
        let keep = [40, 32, 26][level];
        for i in order {
            if v.iter().filter(|n| **n > 0).count() <= keep {
                break;
            }
            let old = std::mem::take(&mut v[i]);
            // only while there is one way to fill it
            if solve(&mut v.clone(), &mut d, 2) != 1 {
                v[i] = old;
            }
        }
        Sudoku { given: v.map(|n| n > 0), v, right, notes: [0; 81], cur: 40, level, noting: false }
    }
    fn write(&mut self, n: u8) {
        if self.given[self.cur] || self.done() {
            return;
        }
        if self.noting && n > 0 {
            self.notes[self.cur] ^= 1 << n;
            self.v[self.cur] = 0;
        } else {
            self.v[self.cur] = if self.v[self.cur] == n { 0 } else { n };
            self.notes[self.cur] = 0;
        }
    }
    fn done(&self) -> bool {
        self.v == self.right
    }
    fn wrong(&self, i: usize) -> bool {
        let n = self.v[i];
        let mut v = self.v;
        v[i] = 0;
        n > 0 && !may(&v, i, n)
    }
    fn tool(&mut self, i: usize) {
        match i {
            0 => *self = Sudoku::new(self.level),
            1 => self.noting = !self.noting,
            2 => {
                if !self.given[self.cur] {
                    (self.v[self.cur], self.notes[self.cur]) = (self.right[self.cur], 0);
                }
            }
            i => *self = Sudoku::new(i.saturating_sub(4)),
        }
    }
    fn digits(r: Rect) -> impl Iterator<Item = (Rect, u8)> {
        let w = ((r.w - 20) / 10).min(44);
        (0..10).map(move |i| (Rect::new((r.w - 10 * w) / 2 + i * w, r.h - 62, w - 4, 30), (i as u8 + 1) % 10))
    }
    fn board(r: Rect) -> Rect {
        Rect::new(r.x, r.y, r.w, r.h - 36)
    }
}

impl Native for Sudoku {
    fn title(&self) -> String {
        "Sudoku".into()
    }
    fn size(&self) -> (i32, i32) {
        (480, 540)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &SUDOKU_TOOLS, 8, l, |i| i == self.level + 4 || i == 1 && self.noting);
        let (g, n) = grid(Sudoku::board(r), 9, 9);
        c.fill(g.inset(-3), l.line);
        let (cx, cy, mine) = (self.cur % 9, self.cur / 9, self.v[self.cur]);
        for i in 0..81 {
            let (x, y) = (i % 9, i / 9);
            let q = Rect::new(g.x + x as i32 * n + (x % 3 == 0) as i32, g.y + y as i32 * n + (y % 3 == 0) as i32, n - 1 - (x % 3 == 0) as i32, n - 1 - (y % 3 == 0) as i32);
            let near = x == cx || y == cy || (x / 3, y / 3) == (cx / 3, cy / 3);
            let same = mine > 0 && self.v[i] == mine;
            c.fill(q, if i == self.cur { l.accent } else if same { mix(l.well, l.accent, 110) } else if near { mix(l.well, l.dim, 45) } else { l.well });
            let ink = if i == self.cur { l.on_accent } else if self.wrong(i) { 0xff5a6a } else if self.given[i] { l.text } else { mix(l.accent, l.text, 60) };
            if self.v[i] > 0 {
                let t = self.v[i].to_string();
                let k = if n >= 30 { 2 } else { 1 };
                c.text_big(q.x + (q.w - text_width(&t) * k) / 2, q.y + (q.h - 15 * k) / 2, &t, ink, k);
            } else {
                for k in (1..10).filter(|k| self.notes[i] >> k & 1 == 1) {
                    let (a, b) = ((k - 1) % 3, (k - 1) / 3);
                    c.text(q.x + 3 + a * (q.w - 3) / 3, q.y - 1 + b * (q.h - 3) / 3, &k.to_string(), if i == self.cur { ink } else { l.dim });
                }
            }
        }
        for (q, k) in Sudoku::digits(r) {
            crate::natives::button(c, q.shift(r.x, r.y), if k == 0 { "x".into() } else { k.to_string() }.as_str(), l, false);
        }
        let left = self.v.iter().filter(|n| **n == 0).count();
        let t = if self.done() { "Solved. Well done!".into() } else if left == 0 { "Something is not right yet".into() } else { format!("{} to go", left) };
        says(c, r, &t, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left => self.cur = self.cur / 9 * 9 + (self.cur + 8) % 9 % 9,
            Sym::Right => self.cur = self.cur / 9 * 9 + (self.cur % 9 + 1) % 9,
            Sym::Up => self.cur = (self.cur + 72) % 81,
            Sym::Down => self.cur = (self.cur + 9) % 81,
            Sym::Char(c @ '1'..='9') => self.write(c as u8 - b'0'),
            Sym::Char('0' | ' ') | Sym::Backspace | Sym::Delete => (self.noting, _) = (self.noting, if !self.given[self.cur] { (self.v[self.cur], self.notes[self.cur]) = (0, 0) }),
            Sym::Char('n') => self.noting = !self.noting,
            Sym::Char('h') => self.tool(2),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if let Some(i) = tool_at(&SUDOKU_TOOLS, 8, x, y) {
            self.tool(i);
        } else if let Some((_, n)) = Sudoku::digits(r).find(|(q, _)| q.contains(x, y)) {
            if n == 0 && !self.given[self.cur] {
                (self.v[self.cur], self.notes[self.cur]) = (0, 0);
            } else if n > 0 {
                self.write(n);
            }
        } else if let Some((x, y)) = square(Sudoku::board(r), 9, 9, x, y) {
            self.cur = y * 9 + x;
        }
        true
    }
}

// --- Snake --------------------------------------------------------------------------------
pub struct Snake {
    body: Vec<(i32, i32)>,
    dir: (i32, i32),
    turns: Vec<(i32, i32)>,
    food: (i32, i32),
    next: Instant,
    state: u8,
    best: usize,
    dice: Dice,
}
const PIT: (i32, i32) = (26, 18);

fn record(game: &str, new: Option<usize>) -> usize {
    let f = home().join(".local/share/megabyte").join(game);
    let old = std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    match new {
        Some(n) if n > old => {
            let _ = f.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(f, n.to_string());
            n
        }
        _ => old,
    }
}

impl Snake {
    pub fn new() -> Snake {
        let mut s = Snake { body: (0..4).map(|i| (9 - i, 9)).collect(), dir: (1, 0), turns: vec![], food: (18, 9), next: Instant::now(), state: 0, best: record("snake", None), dice: Dice::new() };
        s.feed();
        s
    }
    fn feed(&mut self) {
        let free: Vec<(i32, i32)> = (0..PIT.0 * PIT.1).map(|i| (i % PIT.0, i / PIT.0)).filter(|p| !self.body.contains(p)).collect();
        if !free.is_empty() {
            self.food = free[self.dice.roll(free.len())];
        }
    }
    fn go(&mut self) {
        if !self.turns.is_empty() {
            self.dir = self.turns.remove(0);
        }
        let n = (self.body[0].0 + self.dir.0, self.body[0].1 + self.dir.1);
        let ate = n == self.food;
        if !ate {
            self.body.pop();
        }
        if n.0 < 0 || n.1 < 0 || n.0 >= PIT.0 || n.1 >= PIT.1 || self.body.contains(&n) {
            self.state = 2;
            self.best = record("snake", Some(self.body.len()));
            return;
        }
        self.body.insert(0, n);
        if ate {
            self.feed();
        }
    }
}

impl Native for Snake {
    fn title(&self) -> String {
        "Snake".into()
    }
    fn size(&self) -> (i32, i32) {
        (560, 460)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text_big(r.x + 12, r.y + 6, &format!("{}", self.body.len()), l.text, 2);
        let t = format!("Best {}", self.best);
        c.text(r.right() - 14 - text_width(&t), r.y + 14, &t, l.dim);
        let (g, n) = grid(r, PIT.0, PIT.1);
        c.fill(g.inset(-3), l.line);
        for i in 0..PIT.0 * PIT.1 {
            let (x, y) = (i % PIT.0, i / PIT.0);
            c.fill(Rect::new(g.x + x * n, g.y + y * n, n, n), if (x + y) % 2 == 0 { l.well } else { mix(l.well, l.dim, 22) });
        }
        let at = |p: (i32, i32)| Rect::new(g.x + p.0 * n, g.y + p.1 * n, n, n);
        for (i, p) in self.body.iter().enumerate() {
            let col = if i == 0 { l.accent } else { mix(l.accent, l.glow, if i % 2 == 0 { 40 } else { 110 }) };
            c.fill(at(*p).inset(1), col);
        }
        let h = at(self.body[0]);
        let k = (n / 6).max(2);
        let eye = |c: &mut Canvas, s: i32| {
            let (dx, dy) = self.dir;
            c.fill(Rect::new(h.x + n / 2 - k / 2 + dx * k - dy * s * k, h.y + n / 2 - k / 2 + dy * k + dx * s * k, k, k), l.line);
        };
        eye(c, 1);
        eye(c, -1);
        let f = at(self.food).inset(2);
        c.round(f, f.w / 2, 0xe0455a);
        c.fill(Rect::new(f.x + f.w / 2, f.y - 1, 2, 4), 0x5cb85c);
        says(c, r, ["Arrow keys steer. Any of them starts.", "", "Ouch. An arrow key starts again."][self.state as usize], l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let d = match k.sym {
            Sym::Left | Sym::Char('h' | 'a') => (-1, 0),
            Sym::Right | Sym::Char('l' | 'd') => (1, 0),
            Sym::Up | Sym::Char('k' | 'w') => (0, -1),
            Sym::Down | Sym::Char('j' | 's') => (0, 1),
            Sym::Char(' ' | 'p') if self.state < 2 => {
                self.state ^= 1;
                return true;
            }
            _ => return false,
        };
        if self.state == 2 {
            *self = Snake::new();
        }
        self.state = 1;
        let now = *self.turns.last().unwrap_or(&self.dir);
        if (now.0 + d.0, now.1 + d.1) != (0, 0) && now != d && self.turns.len() < 3 {
            self.turns.push(d);
        }
        true
    }
    fn mouse(&mut self, _: Mouse, _: i32, _: i32, _: Rect) -> bool {
        false
    }
    fn tick(&mut self) -> bool {
        if self.state != 1 || Instant::now() < self.next {
            return false;
        }
        self.next = Instant::now() + Duration::from_millis(150u64.saturating_sub(self.body.len() as u64 * 2).max(65));
        self.go();
        true
    }
    fn lively(&self) -> bool {
        self.state == 1
    }
}

// --- Robots ----------------------------------------------------------------------------------
/// Every robot comes one step closer with each of yours; two that meet are scrap.
pub struct Robots {
    me: (i32, i32),
    robots: Vec<(i32, i32)>,
    scrap: Vec<(i32, i32)>,
    level: usize,
    score: usize,
    dead: bool,
    dice: Dice,
}
const HALL: (i32, i32) = (30, 18);
const ROBOT_TOOLS: [&str; 4] = ["New game", "", "Teleport", "Wait here"];

impl Robots {
    pub fn new() -> Robots {
        let mut r = Robots { me: (0, 0), robots: vec![], scrap: vec![], level: 1, score: 0, dead: false, dice: Dice::new() };
        r.fill();
        r
    }
    fn fill(&mut self) {
        let mut v: Vec<(i32, i32)> = (0..HALL.0 * HALL.1).map(|i| (i % HALL.0, i / HALL.0)).collect();
        self.dice.shuffle(&mut v);
        self.me = v.pop().unwrap_or_default();
        self.scrap.clear();
        self.robots = v.into_iter().take((self.level * 8).min(120)).collect();
    }
    fn go(&mut self, to: (i32, i32)) {
        if self.dead || to.0 < 0 || to.1 < 0 || to.0 >= HALL.0 || to.1 >= HALL.1 || self.scrap.contains(&to) {
            return;
        }
        self.me = to;
        let me = self.me;
        let v: Vec<(i32, i32)> = self.robots.iter().map(|r| (r.0 + (me.0 - r.0).signum(), r.1 + (me.1 - r.1).signum())).collect();
        self.dead = v.contains(&me) || self.robots.contains(&me);
        crate::tones::play(if self.dead { "lose" } else { "move" });
        let hit = |p: &(i32, i32)| self.scrap.contains(p) || v.iter().filter(|q| *q == p).count() > 1;
        let (gone, left): (Vec<_>, Vec<_>) = v.iter().copied().partition(hit);
        self.score += gone.len() * 10;
        self.robots = left;
        self.scrap.extend(gone);
        self.scrap.sort();
        self.scrap.dedup();
        if self.robots.is_empty() && !self.dead {
            self.level += 1;
            self.fill();
        }
        if self.dead {
            record("robots", Some(self.score));
        }
    }
    fn tool(&mut self, i: usize) {
        match i {
            0 => *self = Robots::new(),
            2 => {
                let p = (self.dice.roll(HALL.0 as usize) as i32, self.dice.roll(HALL.1 as usize) as i32);
                if !self.scrap.contains(&p) { self.go(p) } else { self.go(self.me) }
            }
            _ => self.go(self.me),
        }
    }
}

impl Native for Robots {
    fn title(&self) -> String {
        "Robots".into()
    }
    fn size(&self) -> (i32, i32) {
        (640, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &ROBOT_TOOLS, 8, l, |_| false);
        let (g, n) = grid(r, HALL.0, HALL.1);
        c.fill(g.inset(-3), l.line);
        for i in 0..HALL.0 * HALL.1 {
            let (x, y) = (i % HALL.0, i / HALL.0);
            c.fill(Rect::new(g.x + x * n, g.y + y * n, n, n), if (x + y) % 2 == 0 { l.well } else { mix(l.well, l.dim, 22) });
        }
        let k = (n / 9).max(1);
        let put = |c: &mut Canvas, p: (i32, i32), art: &str, col: Color| picture(c, g.x + p.0 * n + (n - 8 * k) / 2, g.y + p.1 * n + (n - 8 * k) / 2, k, art, |ch| match ch { '#' => Some(col), 'w' => Some(0xffffff), 'k' => Some(l.line), _ => None });
        for p in &self.scrap {
            put(c, *p, "......../......../...#..../.#.##.#./.######./###k###./#k####k#/########", 0x8a8496);
        }
        for p in &self.robots {
            put(c, *p, "...##.../.######./.#w##w#./.######./.#kkkk#./.######./..#..#../.##..##.", 0xe0455a);
        }
        put(c, self.me, "..####../.######./.#k##k#./.######./..####../.######./#.####.#/..#..#..", if self.dead { 0x8a8496 } else { 0x6fd06f });
        let t = if self.dead { format!("They got you. {} points, best {}", self.score, record("robots", None)) } else { format!("Level {}      {} points      Click where to go; diagonals too", self.level, self.score) };
        says(c, r, &t, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let d = match k.sym {
            Sym::Left | Sym::Char('h') => (-1, 0),
            Sym::Right | Sym::Char('l') => (1, 0),
            Sym::Up | Sym::Char('k') => (0, -1),
            Sym::Down | Sym::Char('j') => (0, 1),
            Sym::Char('y') | Sym::Home => (-1, -1),
            Sym::Char('u') | Sym::PageUp => (1, -1),
            Sym::Char('b') | Sym::End => (-1, 1),
            Sym::Char('n') | Sym::PageDown => (1, 1),
            Sym::Char(' ' | '.') => (0, 0),
            Sym::Char('t') => {
                self.tool(2);
                return true;
            }
            Sym::Enter if self.dead => {
                self.tool(0);
                return true;
            }
            _ => return false,
        };
        self.go((self.me.0 + d.0, self.me.1 + d.1));
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if let Some(i) = tool_at(&ROBOT_TOOLS, 8, x, y) {
            self.tool(i);
        } else if let Some((x, y)) = square(r, HALL.0, HALL.1, x, y) {
            let me = self.me;
            self.go((me.0 + (x as i32 - me.0).signum(), me.1 + (y as i32 - me.1).signum()));
        }
        true
    }
}

// --- Hangman ------------------------------------------------------------------------------------
pub struct Hangman {
    word: String,
    tried: Vec<char>,
    dice: Dice,
}
const WORDS: &str = "adventure airplane algorithm alphabet anchor apple avocado balcony balloon bamboo barrel battery beehive bicycle biscuit blanket blizzard bookshelf bridge broccoli bubble butterfly cabbage calendar camera candle canyon carpet castle caterpillar chimney chocolate cinnamon circus compass computer copper cottage cricket crystal cupboard cushion daffodil dentist desert detective diamond dinosaur dolphin dragonfly drawer earthquake eclipse electric elephant elevator emerald envelope escalator explorer feather festival firefly flamingo flashlight forest fountain fridge galaxy garlic giraffe glacier goldfish gondola grasshopper guitar hammock harbour hedgehog helicopter horizon hurricane iceberg island jacket jellyfish journey jungle kangaroo keyboard kingdom kitchen ladder lantern lavender lemonade library lighthouse lightning lizard lobster locomotive magazine magnet marathon marble meadow microscope midnight mirror monkey monsoon mosaic mountain mushroom mystery necklace notebook nutmeg octopus orchard orchestra origami ostrich oxygen paddle painter pancake parachute parrot passport peanut pebble penguin pepper pharaoh pillow pineapple pioneer planet platform porcelain postcard potato puzzle pyramid quartz rabbit raccoon railway rainbow raspberry reindeer rhythm river rocket saddle sailor sandwich satellite saxophone scarecrow scissors seahorse shadow shipwreck skeleton snowflake spaceship sparrow spider squirrel stadium submarine suitcase sunflower sunrise syrup telescope theatre thunder toaster tornado tractor treasure triangle trumpet tunnel turtle typewriter umbrella unicorn universe vacuum vampire vanilla village violin volcano waffle walnut waterfall weather whisper windmill window wizard xylophone yogurt zeppelin zipper";

impl Hangman {
    pub fn new() -> Hangman {
        let mut dice = Dice::new();
        let w: Vec<&str> = WORDS.split(' ').collect();
        Hangman { word: w[dice.roll(w.len())].to_uppercase(), tried: vec![], dice }
    }
    fn wrong(&self) -> usize {
        self.tried.iter().filter(|c| !self.word.contains(**c)).count()
    }
    fn won(&self) -> bool {
        self.word.chars().all(|c| self.tried.contains(&c))
    }
    fn over(&self) -> bool {
        self.wrong() >= 8 || self.won()
    }
    fn letter(&mut self, c: char) {
        let c = c.to_ascii_uppercase();
        if self.over() {
            *self = Hangman::new();
        } else if c.is_ascii_uppercase() && !self.tried.contains(&c) {
            self.tried.push(c);
        }
    }
    fn button(i: i32, r: Rect) -> Rect {
        Rect::new((r.w - 13 * 36) / 2 + i % 13 * 36, r.h - 108 + i / 13 * 38, 32, 32)
    }
}

impl Native for Hangman {
    fn title(&self) -> String {
        "Hangman".into()
    }
    fn size(&self) -> (i32, i32) {
        (520, 430)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let (n, x, y) = (self.wrong(), r.x + r.w / 2 - 90, r.y + 24);
        let mut part = |k: usize, q: Rect, col: Color| {
            if n >= k {
                c.fill(q, col);
            }
        };
        let wood = 0xa8683a;
        c_base(&mut part, x, y, wood);
        part(4, Rect::new(x + 118, y + 8, 4, 24), l.dim);
        let hurt = if self.wrong() >= 8 { 0xe0455a } else { l.text };
        part(5, Rect::new(x + 106, y + 32, 28, 28), hurt);
        part(5, Rect::new(x + 112, y + 40, 4, 4), l.panel);
        part(5, Rect::new(x + 124, y + 40, 4, 4), l.panel);
        part(5, Rect::new(x + 114, y + 51, 12, 3), l.panel);
        part(6, Rect::new(x + 116, y + 60, 8, 46), hurt);
        for i in 0..6 {
            part(7, Rect::new(x + 110 - i * 5, y + 68 + i * 5, 6, 6), hurt);
            part(7, Rect::new(x + 124 + i * 5, y + 68 + i * 5, 6, 6), hurt);
            part(8, Rect::new(x + 114 - i * 4, y + 106 + i * 6, 6, 7), hurt);
            part(8, Rect::new(x + 120 + i * 4, y + 106 + i * 6, 6, 7), hurt);
        }
        let k = self.word.len() as i32;
        let x0 = r.x + (r.w - k * 34 + 8) / 2;
        for (i, ch) in self.word.chars().enumerate() {
            let q = Rect::new(x0 + i as i32 * 34, r.y + r.h - 170, 26, 36);
            c.fill(Rect::new(q.x, q.bottom(), q.w, 3), l.dim);
            if self.tried.contains(&ch) || self.over() {
                let t = ch.to_string();
                c.text_big(q.x + (q.w - 2 * text_width(&t)) / 2, q.y + 3, &t, if self.tried.contains(&ch) { l.text } else { 0xe0455a }, 2);
            }
        }
        for i in 0..26 {
            let ch = (b'A' + i as u8) as char;
            let q = Hangman::button(i, r).shift(r.x, r.y);
            if self.tried.contains(&ch) {
                c.chip(q, mix(l.panel, l.line, 90));
                c.text_center(q, &ch.to_string(), if self.word.contains(ch) { l.accent } else { mix(l.dim, l.panel, 120) });
            } else {
                crate::natives::button(c, q, &ch.to_string(), l, false);
            }
        }
        let t = if self.won() { "You got it! Any letter starts a new word.".into() } else if self.over() { "That was it. Any letter starts a new word.".into() } else { format!("{} wrong guesses left", 8 - self.wrong()) };
        says(c, r, &t, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Char(c) if c.is_ascii_alphabetic() => self.letter(c),
            Sym::Enter if self.over() => self.letter('a'),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        match (0..26).find(|i| Hangman::button(*i, r).contains(x, y)) {
            Some(i) => self.letter((b'A' + i as u8) as char),
            None if self.over() => self.letter('a'),
            None => return false,
        }
        self.dice.roll(2);
        true
    }
}
/// The gallows' first three parts.
fn c_base(part: &mut impl FnMut(usize, Rect, Color), x: i32, y: i32, wood: Color) {
    part(1, Rect::new(x, y + 150, 110, 8), wood);
    part(2, Rect::new(x + 24, y, 8, 150), wood);
    part(3, Rect::new(x + 24, y, 100, 8), wood);
}

// --- Moon Buggy -----------------------------------------------------------------------------------
pub struct Buggy {
    /// The ground ahead: 0 flat, 1 to 3 a crater's parts, 4 a rock.
    ground: Vec<u8>,
    far: f32,
    y: f32,
    up: f32,
    shots: Vec<f32>,
    state: u8,
    score: usize,
    best: usize,
    before: Instant,
    dice: Dice,
}
const TILE: i32 = 16;

impl Buggy {
    pub fn new() -> Buggy {
        Buggy { ground: vec![0; 60], far: 0.0, y: 0.0, up: 0.0, shots: vec![], state: 0, score: 0, best: record("buggy", None), before: Instant::now(), dice: Dice::new() }
    }
    fn more(&mut self) {
        // there is always room to land between two of them
        while self.ground.len() < self.far as usize + 90 {
            let gap = 8 + self.dice.roll(12);
            self.ground.extend(std::iter::repeat_n(0, gap));
            match self.dice.roll(3) {
                0 => self.ground.push(4),
                _ => self.ground.extend(std::iter::repeat_n(1, 1 + self.dice.roll(3))),
            }
        }
    }
    fn jump(&mut self) {
        match self.state {
            1 if self.y == 0.0 => self.up = 11.5,
            1 => {}
            _ => *self = Buggy { state: 1, ..Buggy::new() },
        }
    }
    fn fire(&mut self) {
        if self.state == 1 && self.shots.len() < 3 {
            self.shots.push(self.far + 8.0);
        }
    }
    fn go(&mut self, dt: f32) {
        self.far += dt * (9.0 + self.far / 120.0).min(18.0);
        self.more();
        self.up -= dt * 27.0;
        self.y = (self.y + self.up * dt).max(0.0);
        if self.y == 0.0 {
            self.up = 0.0;
        }
        for s in &mut self.shots {
            *s += dt * 30.0;
            let i = *s as usize;
            if let Some(k) = (i.saturating_sub(1)..=i).find(|k| self.ground.get(*k) == Some(&4)) {
                self.ground[k] = 0;
                self.score += 20;
                *s = f32::MAX;
            }
        }
        let far = self.far;
        self.shots.retain(|s| *s < far + 80.0);
        // the wheels are 5 and 7 tiles from the left
        let on = [5.2, 7.2].iter().any(|w| self.ground.get((far + w) as usize).is_some_and(|g| *g > 0));
        if on && self.y < 0.35 {
            self.state = 2;
            self.best = record("buggy", Some(self.points()));
        }
    }
    fn points(&self) -> usize {
        self.score + self.far as usize / 4
    }
}

impl Native for Buggy {
    fn title(&self) -> String {
        "Moon Buggy".into()
    }
    fn size(&self) -> (i32, i32) {
        (720, 340)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.sky[0]);
        for i in 0..70 {
            let h = crate::look::hash(i, 5) as i32 & 0xffff;
            let x = (h * 7 - self.far as i32 / 2).rem_euclid(r.w.max(1));
            c.fill(Rect::new(r.x + x, r.y + (h >> 4) % (r.h * 6 / 10).max(1), 2, 2), if h % 3 == 0 { l.glow } else { 0x9a94b8 });
        }
        c.round(Rect::new(r.right() - 110, r.y + 30, 56, 56), 28, l.sky[3]);
        let floor = r.bottom() - 70;
        // hills far away go by more slowly
        for x in 0..r.w / 4 {
            let t = (x as f32 + self.far * 1.3) / 14.0;
            let h = ((t.sin() + (t * 0.37).sin() * 1.6 + 2.6) * 14.0) as i32 / 4 * 4;
            c.fill(Rect::new(r.x + x * 4, floor - h, 4, h), l.hills[1]);
        }
        let (moon, dark) = (mix(l.dim, 0xffffff, 60), mix(l.dim, 0, 110));
        c.fill(Rect::new(r.x, floor, r.w, 70), moon);
        let part = (self.far.fract() * TILE as f32) as i32;
        for i in 0..r.w / TILE + 2 {
            let k = self.far as usize + i as usize;
            let x = r.x + i * TILE - part;
            match self.ground.get(k) {
                Some(1..=3) => {
                    c.fill(Rect::new(x, floor, TILE, 26), l.sky[0]);
                    c.fill(Rect::new(x, floor + 26, TILE, 4), dark);
                }
                Some(4) => {
                    c.round(Rect::new(x - 2, floor - 14, 20, 16), 6, dark);
                    c.fill(Rect::new(x + 2, floor - 11, 6, 3), moon);
                }
                _ => {}
            }
            if crate::look::hash(k as i32, 9) % 4 == 0 {
                c.fill(Rect::new(x + 3, floor + 34 + (k as i32 * 7) % 24, 8, 3), mix(moon, dark, 90));
            }
        }
        let (x, y) = (r.x + 4 * TILE + 8, floor - 34 - (self.y * TILE as f32) as i32);
        picture(c, x, y, 4, ".......wwww..../......wllllw.../..rrrrrwllllrrg/.rrrrrrrrrrrrrr/.rrrrrrrrrrrrr./..kkk......kkk./.kkgkk....kkgkk/..kkk......kkk.", |p| match p {
            'w' => Some(0xffffff),
            'l' => Some(0x8fd6e8),
            'r' => Some(if self.state == 2 { 0x8a8496 } else { l.accent }),
            'k' => Some(0x1b1726),
            'g' => Some(0xc9c4d8),
            _ => None,
        });
        for s in &self.shots {
            c.fill(Rect::new(r.x + ((s - self.far) * TILE as f32) as i32, floor - 14, 10, 3), 0xffe37a);
        }
        c.text_big(r.x + 14, r.y + 10, &self.points().to_string(), 0xffffff, 2);
        c.text(r.x + 14, r.y + 44, &format!("Best {}", self.best), 0xb9b3d0);
        let t = ["Space jumps, A fires at rocks. Press Space!", "", "Crash! Space starts again."][self.state as usize];
        c.text_center(Rect::new(r.x, r.y + r.h / 3, r.w, 20), t, 0xffffff);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Char(' ') | Sym::Up | Sym::Enter if !k.repeat => self.jump(),
            Sym::Char('a') | Sym::Right => self.fire(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, _: i32, _: i32, _: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double => self.jump(),
            Mouse::Down(_) => self.fire(),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let dt = self.before.elapsed().as_secs_f32().min(0.06);
        self.before = Instant::now();
        if self.state != 1 {
            return false;
        }
        self.go(dt);
        true
    }
    fn lively(&self) -> bool {
        self.state == 1
    }
}

// --- Rain and Worms: only to look at -------------------------------------------------------------
pub struct Toy {
    worms: bool,
    drops: Vec<(f32, f32, f32)>,
    trail: Vec<Vec<(f32, f32)>>,
    dice: Dice,
    before: Instant,
}

impl Toy {
    pub fn new(worms: bool) -> Toy {
        let mut dice = Dice::new();
        let mut n = |k: usize| dice.roll(k) as f32 / k as f32;
        let drops = (0..if worms { 9 } else { 130 }).map(|_| (n(1000), n(1000), if worms { n(628) * 6.28 } else { 0.4 + n(100) })).collect();
        Toy { worms, drops, trail: vec![vec![]; if worms { 9 } else { 0 }], dice, before: Instant::now() }
    }
}

impl Native for Toy {
    fn title(&self) -> String {
        if self.worms { "Worms" } else { "Rain" }.into()
    }
    fn size(&self) -> (i32, i32) {
        (560, 380)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        for i in 0..5 {
            c.fill(Rect::new(r.x, r.y + r.h * i / 5, r.w, r.h / 5 + 1), mix(l.sky[0], l.sky[1], i as u32 * 50));
        }
        let at = |x: f32, y: f32| (r.x + (x * r.w as f32) as i32, r.y + (y * r.h as f32) as i32);
        for (i, t) in self.trail.iter().enumerate() {
            for (k, p) in t.iter().enumerate() {
                let (x, y) = at(p.0, p.1);
                let col = crate::look::ACCENTS[i % 12];
                c.round(Rect::new(x / 2 * 2 - 6, y / 2 * 2 - 6, 12, 12), 6, mix(l.sky[0], col, 80 + (k * 176 / t.len().max(1)) as u32));
            }
        }
        if !self.worms {
            let floor = r.bottom() - 26;
            c.fill(Rect::new(r.x, floor, r.w, 26), l.hills[2]);
            for (x, y, v) in &self.drops {
                let (px, py) = at(*x, *y);
                let col = mix(l.sky[1], 0x9fd0ff, (v * 180.0) as u32);
                if py > floor - 6 {
                    c.fill(Rect::new(px - 5, floor + 4 + (x * 90.0) as i32 % 14, 12, 2), col);
                } else {
                    c.fill(Rect::new(px, py, 2, (10.0 * v) as i32), col);
                }
            }
        }
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, _: Mouse, _: i32, _: i32, _: Rect) -> bool {
        false
    }
    fn tick(&mut self) -> bool {
        let dt = self.before.elapsed().as_secs_f32().min(0.1);
        self.before = Instant::now();
        for (i, d) in self.drops.iter_mut().enumerate() {
            if self.worms {
                d.2 += (self.dice.roll(100) as f32 - 49.5) * 0.012;
                d.0 = (d.0 + d.2.cos() * dt * 0.16).rem_euclid(1.0);
                d.1 = (d.1 + d.2.sin() * dt * 0.22).rem_euclid(1.0);
                self.trail[i].push((d.0, d.1));
                if self.trail[i].len() > 40 {
                    self.trail[i].remove(0);
                }
            } else {
                d.1 += dt * d.2 * 1.1;
                if d.1 > 1.0 {
                    (d.0, d.1) = (self.dice.roll(1000) as f32 / 1000.0, 0.0);
                }
            }
        }
        true
    }
    fn lively(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(p: &Position, deep: u32) -> u64 {
        if deep == 0 { 1 } else { p.moves().into_iter().map(|m| count(&p.after(m), deep - 1)).sum() }
    }
    fn fen(s: &str) -> Position {
        let f: Vec<&str> = s.split(' ').collect();
        let mut b = [0; 64];
        let mut i = 0;
        for c in f[0].chars() {
            match c {
                '/' => {}
                '1'..='8' => i += c as usize - '0' as usize,
                c => {
                    let p = "pnbrqk".find(c.to_ascii_lowercase()).unwrap() as i8 + 1;
                    b[i] = if c.is_uppercase() { p } else { -p };
                    i += 1;
                }
            }
        }
        let has = |c| f[2].contains(c);
        let passed = (f[3] != "-").then(|| f[3].as_bytes()[0] as usize - 97 + (56 - f[3].as_bytes()[1] as usize) * 8);
        Position { b, white: f[1] == "w", castle: [has('K'), has('Q'), has('k'), has('q')], passed, quiet: 0 }
    }

    #[test]
    fn chess_knows_every_move() {
        // well known counts of positions
        assert_eq!(count(&Position::start(), 3), 8902);
        assert_eq!(count(&fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq -"), 2), 2039);
        assert_eq!(count(&fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - -"), 4), 43238);
        assert_eq!(count(&fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq -"), 2), 264);
        assert_eq!(count(&fen("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ -"), 2), 1486);
    }

    #[test]
    fn chess_sees_mate_and_takes_what_is_free() {
        let p = fen("6k1/5ppp/8/8/8/8/8/K2R4 w - -");
        assert_eq!(p.think(3, Duration::from_secs(9), &mut Dice(5)).unwrap().to, 3);
        let p = fen("k7/8/8/3q4/4P3/8/8/K7 w - -");
        assert_eq!(p.think(2, Duration::from_secs(9), &mut Dice(5)).unwrap().to, 27);
        let mut c = Chess::new(0);
        let r = Rect::new(0, 0, 500, 530);
        let (g, n) = grid(r, 8, 8);
        for i in [52, 36] {
            c.mouse(Mouse::Down(1), g.x + i % 8 * n + 5, g.y + i / 8 * n + 5, r);
        }
        assert!(c.p.b[36] == 1 && c.thinking.is_some());
        let end = Instant::now() + Duration::from_secs(9);
        while !c.tick() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(c.p.white);
        c.tool(1);
        assert_eq!(c.p, Position::start());
    }

    #[test]
    fn mines_open_and_end() {
        for _ in 0..20 {
            let mut m = Mines::new(0);
            m.open(40);
            assert!(m.over.is_none() || m.over == Some(true));
            assert_eq!(m.mines.iter().filter(|x| **x).count(), 10);
            for i in 0..81 {
                if !m.mines[i] {
                    m.open(i);
                }
            }
            assert_eq!(m.over, Some(true));
        }
        let mut m = Mines::new(1);
        m.open(0);
        let k = m.mines.iter().position(|x| *x).unwrap();
        m.flag(k);
        m.open(k);
        assert!(m.over.is_none());
        m.flag(k);
        m.open(k);
        assert_eq!(m.over, Some(false));
    }

    #[test]
    fn solitaire_keeps_all_its_cards() {
        let all = |t: &Table| t.stock.len() + t.waste.len() + t.done.iter().sum::<u8>() as usize + t.piles.iter().map(|p| p.cards.len()).sum::<usize>();
        let mut d = Dice(77);
        let r = Rect::new(0, 0, 600, 470);
        for _ in 0..30 {
            let mut s = Solitaire::new();
            for _ in 0..400 {
                let p = |d: &mut Dice| (d.roll(600) as i32, d.roll(470) as i32);
                let ((x, y), (u, v)) = (p(&mut d), p(&mut d));
                if y < TOP {
                    continue;
                }
                s.mouse(Mouse::Down(1), x, y, r);
                s.mouse(Mouse::Move, u, v, r);
                s.mouse(Mouse::Up(1), u, v, r);
                assert_eq!(all(&s.t), 52);
                assert!(s.t.piles.iter().all(|p| p.cards.is_empty() || p.down < p.cards.len()));
            }
            let before = s.t.clone();
            s.draw_one();
            s.tool(1);
            assert_eq!(s.t, before);
        }
        let mut t = Table { stock: vec![], waste: vec![], done: [13, 13, 13, 12], piles: vec![Pile::default(); 7] };
        t.piles[3].cards.push(51);
        let mut s = Solitaire { t, ..Solitaire::new() };
        s.all_up();
        assert!(s.t.won());
    }

    #[test]
    fn reversi_plays_to_the_end() {
        let mut g = Reversi::new(0);
        for _ in 0..200 {
            match g.turn {
                1 => g.play(moves(&g.b, 1)[0]),
                -1 => {
                    g.wait = Some(Instant::now());
                    g.tick();
                }
                _ => break,
            }
        }
        assert_eq!(g.turn, 0);
        assert!(["You won!", "A draw", "The computer won"].contains(&g.said));
    }

    #[test]
    fn a_sudoku_has_one_answer() {
        let mut s = Sudoku::new(1);
        let mut v = s.v;
        assert_eq!(solve(&mut v, &mut Dice(3), 2), 1);
        for i in 0..81 {
            assert!(!s.wrong(i));
            s.cur = i;
            if !s.given[i] {
                s.write(s.right[i]);
            }
        }
        assert!(s.done());
    }

    #[test]
    fn the_others_run() {
        let mut s = Snake::new();
        s.food = (12, 9);
        (0..3).for_each(|_| s.go());
        assert_eq!((s.body.len(), s.state), (5, 0));
        (0..40).for_each(|_| if s.state != 2 { s.go() });
        assert_eq!(s.state, 2);
        let mut r = Robots::new();
        for i in 0..300 {
            r.tool(if i % 3 == 0 { 2 } else { 3 });
            if r.dead {
                r = Robots::new();
            }
        }
        let mut h = Hangman::new();
        h.word.clone().chars().for_each(|c| if !h.won() { h.letter(c) });
        assert!(h.won() && h.wrong() == 0);
        // without jumping it does not go far, jumping at every hole it does
        let mut b = Buggy::new();
        b.jump();
        (0..4000).for_each(|_| if b.state == 1 { b.go(0.02) });
        assert_eq!(b.state, 2);
        let mut b = Buggy::new();
        b.jump();
        for _ in 0..1500 {
            let hole = (6..11).any(|k| b.ground.get(b.far as usize + k).is_some_and(|g| *g > 0));
            if hole {
                b.jump();
            }
            b.go(0.02);
            if b.state != 1 {
                break;
            }
        }
        assert!(b.far > 60.0, "{}", b.far);
    }
}
