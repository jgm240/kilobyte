//! A terminal: turns what a text-mode program writes into rows of cells, the
//! way xterm does (TERM=xterm-256color), with the mouse, the alternate screen,
//! 24-bit colours and a scrollback.
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paint {
    Default,
    Index(u8),
    Rgb(u32),
}

pub const BOLD: u8 = 1;
pub const DIM: u8 = 2;
pub const UNDERLINE: u8 = 4;
pub const REVERSE: u8 = 8;
pub const HIDDEN: u8 = 16;
pub const STRIKE: u8 = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: Paint,
    pub bg: Paint,
    pub attr: u8,
}

pub const BLANK: Cell = Cell { ch: ' ', fg: Paint::Default, bg: Paint::Default, attr: 0 };
const SCROLLBACK: usize = 3000;

#[derive(Clone, Copy, Default)]
struct Cursor {
    x: usize,
    y: usize,
    graphics: [bool; 2],
    shifted: bool,
}

enum State {
    Ground,
    Esc,
    EscHash,
    Charset(usize),
    Csi,
    Osc,
    OscEsc,
    Str,
    StrEsc,
}

pub struct Term {
    pub cols: usize,
    pub rows: usize,
    lines: Vec<Vec<Cell>>,
    other: Vec<Vec<Cell>>,
    pub back: VecDeque<Vec<Cell>>,
    pub alt: bool,
    cur: Cursor,
    saved: (Cursor, Cell),
    saved_main: (Cursor, Cell),
    pen: Cell,
    top: usize,
    bottom: usize,
    wrap_next: bool,
    autowrap: bool,
    origin: bool,
    insert: bool,
    tabs: Vec<bool>,
    pub cursor_on: bool,
    pub app_keys: bool,
    pub paste_marks: bool,
    /// 0 none, 1000 clicks, 1002 drags too, 1003 every movement.
    pub mouse: u16,
    pub mouse_sgr: bool,
    pub title: String,
    pub bell: bool,
    /// Colours a program changed itself (the Linux console's ESC ] P).
    pub palette: Option<[u32; 16]>,
    /// Asks for the theme's colours to be forgotten (ESC ] R): true colours.
    pub true_colours: bool,
    /// What the program asked and is to be told (cursor position and so on).
    pub reply: Vec<u8>,
    pub clip: Option<String>,
    dirty: Vec<bool>,
    state: State,
    params: Vec<Vec<u16>>,
    mark: u8,
    inter: u8,
    text: Vec<u8>,
    utf: Vec<u8>,
    last: char,
}

impl Term {
    pub fn new(cols: usize, rows: usize) -> Term {
        let (cols, rows) = (cols.max(2), rows.max(1));
        Term {
            cols,
            rows,
            lines: vec![vec![BLANK; cols]; rows],
            other: vec![vec![BLANK; cols]; rows],
            back: VecDeque::new(),
            alt: false,
            cur: Cursor::default(),
            saved: (Cursor::default(), BLANK),
            saved_main: (Cursor::default(), BLANK),
            pen: BLANK,
            top: 0,
            bottom: rows - 1,
            wrap_next: false,
            autowrap: true,
            origin: false,
            insert: false,
            tabs: (0..cols).map(|i| i % 8 == 0).collect(),
            cursor_on: true,
            app_keys: false,
            paste_marks: false,
            mouse: 0,
            mouse_sgr: false,
            title: String::new(),
            bell: false,
            palette: None,
            true_colours: false,
            reply: vec![],
            clip: None,
            dirty: vec![true; rows],
            state: State::Ground,
            params: vec![],
            mark: 0,
            inter: 0,
            text: vec![],
            utf: vec![],
            last: ' ',
        }
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.cur.x.min(self.cols - 1), self.cur.y)
    }

    /// A row as shown when scrolled `up` lines back.
    pub fn row(&self, y: usize, up: usize) -> &[Cell] {
        let up = up.min(self.back.len());
        if y < up { &self.back[self.back.len() - up + y] } else { &self.lines[y - up] }
    }

    /// The rows changed since the last call.
    /// Nothing at all is on it.
    pub fn blank(&self) -> bool {
        (0..self.rows).all(|y| self.row(y, 0).iter().all(|c| matches!(c.ch, ' ' | '\0')))
    }
    pub fn take_dirty(&mut self) -> Vec<usize> {
        let d = self.dirty.iter().enumerate().filter(|(_, d)| **d).map(|(i, _)| i).collect();
        self.dirty.fill(false);
        d
    }

    fn all_dirty(&mut self) {
        self.dirty.fill(true);
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        // The rows that no longer fit leave at the top, so the line being
        // typed on stays; new ones appear at the bottom.
        while self.lines.len() > rows {
            if self.cur.y >= rows {
                let l = self.lines.remove(0);
                self.cur.y -= 1;
                if !self.alt {
                    self.push_back(l);
                }
            } else {
                self.lines.pop();
            }
        }
        self.other.truncate(rows);
        for l in [&mut self.lines, &mut self.other] {
            l.resize(rows, vec![]);
            for r in l.iter_mut() {
                r.resize(cols, BLANK);
            }
        }
        self.cols = cols;
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        self.cur.x = self.cur.x.min(cols - 1);
        self.cur.y = self.cur.y.min(rows - 1);
        self.wrap_next = false;
        self.tabs = (0..cols).map(|i| i % 8 == 0).collect();
        self.dirty = vec![true; rows];
    }

    fn push_back(&mut self, l: Vec<Cell>) {
        self.back.push_back(l);
        if self.back.len() > SCROLLBACK {
            self.back.pop_front();
        }
    }

    pub fn feed(&mut self, data: &[u8]) {
        for b in data {
            self.byte(*b);
        }
    }

    fn byte(&mut self, b: u8) {
        match self.state {
            State::Osc => match b {
                7 => self.osc(),
                0x1b => self.state = State::OscEsc,
                b'R' if self.text.is_empty() => {
                    // The Linux console: forget every colour change.
                    self.palette = None;
                    self.true_colours = true;
                    self.all_dirty();
                    self.state = State::Ground;
                }
                _ => {
                    self.text.push(b);
                    if self.text[0] == b'P' && self.text.len() == 8 {
                        self.console_colour();
                        self.state = State::Ground;
                    } else if self.text.len() > 1 << 20 {
                        self.state = State::Ground;
                    }
                }
            },
            State::OscEsc => {
                self.osc();
                if b != b'\\' {
                    self.byte(0x1b);
                    self.byte(b);
                }
            }
            State::Str => {
                if b == 0x1b {
                    self.state = State::StrEsc;
                }
            }
            State::StrEsc => self.state = if b == b'\\' { State::Ground } else { State::Str },
            _ if b < 0x20 => self.control(b),
            State::Ground => self.ground(b),
            State::Esc => self.escape(b),
            State::EscHash => self.state = State::Ground,
            State::Charset(n) => {
                if n < 2 {
                    self.cur.graphics[n] = b == b'0';
                }
                self.state = State::Ground;
            }
            State::Csi => self.csi_byte(b),
        }
    }

    fn control(&mut self, b: u8) {
        match b {
            7 => self.bell = true,
            8 => {
                self.cur.x = self.cur.x.min(self.cols - 1).saturating_sub(1);
                self.touch();
            }
            9 => {
                let x = self.cur.x;
                self.cur.x = (x + 1..self.cols).find(|i| self.tabs[*i]).unwrap_or(self.cols - 1);
                self.touch();
            }
            10..=12 => self.line_feed(),
            13 => {
                self.cur.x = 0;
                self.touch();
            }
            14 => self.cur.shifted = true,
            15 => self.cur.shifted = false,
            0x18 | 0x1a => self.state = State::Ground,
            0x1b => {
                self.state = State::Esc;
                self.utf.clear();
            }
            _ => {}
        }
        if b != 0x1b {
            self.utf.clear();
        }
    }

    /// The cursor moved: its row is drawn again, and a pending wrap forgotten.
    fn touch(&mut self) {
        self.wrap_next = false;
        self.dirty[self.cur.y] = true;
    }

    fn ground(&mut self, b: u8) {
        if b < 0x80 {
            self.utf.clear();
            if b != 0x7f {
                self.print(b as char);
            }
            return;
        }
        if b >= 0xc0 {
            self.utf.clear();
        }
        self.utf.push(b);
        match std::str::from_utf8(&self.utf) {
            Ok(s) => {
                let c = s.chars().next().unwrap_or(' ');
                self.utf.clear();
                self.print(c);
            }
            Err(e) if e.error_len().is_some() || self.utf.len() >= 4 => {
                self.utf.clear();
                self.print('\u{fffd}');
            }
            Err(_) => {}
        }
    }

    fn print(&mut self, c: char) {
        let g = self.cur.graphics[self.cur.shifted as usize];
        let c = if g { line_drawing(c) } else { c };
        let w = width(c);
        if w == 0 {
            return;
        }
        if self.wrap_next && self.autowrap {
            self.cur.x = 0;
            self.dirty[self.cur.y] = true;
            self.line_feed();
        }
        self.wrap_next = false;
        if self.cur.x + w > self.cols {
            if !self.autowrap || w > self.cols {
                return;
            }
            self.cur.x = 0;
            self.line_feed();
        }
        let (x, y) = (self.cur.x, self.cur.y);
        if self.insert {
            let row = &mut self.lines[y];
            for _ in 0..w {
                row.insert(x, BLANK);
                row.pop();
            }
        }
        self.lines[y][x] = Cell { ch: c, ..self.pen };
        if w == 2 {
            self.lines[y][x + 1] = Cell { ch: '\0', ..self.pen };
        }
        self.dirty[y] = true;
        self.last = c;
        if x + w >= self.cols {
            self.cur.x = self.cols - 1;
            self.wrap_next = true;
        } else {
            self.cur.x = x + w;
        }
    }

    fn line_feed(&mut self) {
        self.touch();
        if self.cur.y == self.bottom {
            self.scroll_up(1);
        } else if self.cur.y + 1 < self.rows {
            self.cur.y += 1;
        }
        self.touch();
    }

    fn eraser(&self) -> Cell {
        Cell { bg: self.pen.bg, ..BLANK }
    }

    fn scroll_up(&mut self, n: usize) {
        for _ in 0..n.min(self.bottom - self.top + 1) {
            let l = self.lines.remove(self.top);
            if self.top == 0 && !self.alt {
                self.push_back(l);
            }
            self.lines.insert(self.bottom, vec![self.eraser(); self.cols]);
        }
        self.dirty[self.top..=self.bottom].fill(true);
    }

    fn scroll_down(&mut self, n: usize) {
        for _ in 0..n.min(self.bottom - self.top + 1) {
            self.lines.remove(self.bottom);
            self.lines.insert(self.top, vec![self.eraser(); self.cols]);
        }
        self.dirty[self.top..=self.bottom].fill(true);
    }

    fn escape(&mut self, b: u8) {
        self.state = State::Ground;
        match b {
            b'[' => {
                self.params = vec![vec![0]];
                self.mark = 0;
                self.inter = 0;
                self.state = State::Csi;
            }
            b']' => {
                self.text.clear();
                self.state = State::Osc;
            }
            b'P' | b'X' | b'^' | b'_' => self.state = State::Str,
            b'(' => self.state = State::Charset(0),
            b')' => self.state = State::Charset(1),
            b'*' | b'+' | b'%' | b' ' => self.state = State::Charset(2),
            b'#' => self.state = State::EscHash,
            b'7' => self.save(),
            b'8' => self.restore(),
            b'D' => self.line_feed(),
            b'E' => {
                self.cur.x = 0;
                self.line_feed();
            }
            b'M' => {
                self.touch();
                if self.cur.y == self.top {
                    self.scroll_down(1);
                } else {
                    self.cur.y = self.cur.y.saturating_sub(1);
                }
                self.touch();
            }
            b'H' => self.tabs[self.cur.x.min(self.cols - 1)] = true,
            b'Z' => self.reply.extend(b"\x1b[?62;22c"),
            b'c' => {
                let (c, r) = (self.cols, self.rows);
                let (back, title) = (std::mem::take(&mut self.back), std::mem::take(&mut self.title));
                *self = Term::new(c, r);
                self.back = back;
                self.title = title;
            }
            _ => {}
        }
    }

    fn save(&mut self) {
        self.saved = (self.cur, self.pen);
    }

    fn restore(&mut self) {
        self.touch();
        self.cur = self.saved.0;
        self.pen = self.saved.1;
        self.cur.x = self.cur.x.min(self.cols - 1);
        self.cur.y = self.cur.y.min(self.rows - 1);
        self.touch();
    }

    fn csi_byte(&mut self, b: u8) {
        match b {
            b'0'..=b'9' => {
                let v = self.params.last_mut().and_then(|p| p.last_mut());
                if let Some(v) = v {
                    *v = v.saturating_mul(10).saturating_add((b - b'0') as u16);
                }
            }
            b';' if self.params.len() < 32 => self.params.push(vec![0]),
            b':' => {
                if let Some(p) = self.params.last_mut().filter(|p| p.len() < 8) {
                    p.push(0);
                }
            }
            b'<'..=b'?' => self.mark = b,
            0x20..=0x2f => self.inter = b,
            0x40..=0x7e => {
                self.state = State::Ground;
                self.csi(b);
            }
            _ => {}
        }
    }

    fn arg(&self, i: usize, default: usize) -> usize {
        match self.params.get(i).map(|p| p[0]) {
            Some(0) | None => default,
            Some(n) => n as usize,
        }
    }

    fn go(&mut self, x: usize, y: usize) {
        self.touch();
        let (lo, hi) = if self.origin { (self.top, self.bottom) } else { (0, self.rows - 1) };
        self.cur.x = x.min(self.cols - 1);
        self.cur.y = (y + lo).min(hi);
        self.touch();
    }

    fn csi(&mut self, b: u8) {
        let n = self.arg(0, 1);
        if self.inter != 0 {
            if self.inter == b'!' && b == b'p' {
                self.top = 0;
                self.bottom = self.rows - 1;
                self.pen = BLANK;
                self.origin = false;
                self.insert = false;
                self.app_keys = false;
                self.cursor_on = true;
                self.autowrap = true;
            }
            return;
        }
        if self.mark == b'?' {
            if b == b'h' || b == b'l' {
                for i in 0..self.params.len() {
                    self.private_mode(self.params[i][0], b == b'h');
                }
            }
            return;
        }
        if self.mark != 0 {
            if self.mark == b'>' && b == b'c' {
                self.reply.extend(b"\x1b[>0;1;0c");
            }
            return;
        }
        let (x, y) = (self.cur.x, self.cur.y);
        match b {
            b'A' => {
                self.touch();
                self.cur.y = y.saturating_sub(n).max(if y >= self.top { self.top } else { 0 });
                self.touch();
            }
            b'B' | b'e' => {
                self.touch();
                self.cur.y = (y + n).min(if y <= self.bottom { self.bottom } else { self.rows - 1 });
                self.touch();
            }
            b'C' | b'a' => {
                self.cur.x = (x + n).min(self.cols - 1);
                self.touch();
            }
            b'D' => {
                self.cur.x = x.saturating_sub(n);
                self.touch();
            }
            b'E' | b'F' => {
                self.touch();
                self.cur.x = 0;
                self.cur.y = if b == b'E' { (y + n).min(self.rows - 1) } else { y.saturating_sub(n) };
                self.touch();
            }
            b'G' | b'`' => {
                self.cur.x = (n - 1).min(self.cols - 1);
                self.touch();
            }
            b'd' => self.go(x, n - 1),
            b'H' | b'f' => self.go(self.arg(1, 1) - 1, n - 1),
            b'I' => {
                for _ in 0..n.min(self.cols) {
                    self.control(9);
                }
            }
            b'Z' => {
                for _ in 0..n.min(self.cols) {
                    self.cur.x = (0..self.cur.x).rev().find(|i| self.tabs[*i]).unwrap_or(0);
                }
                self.touch();
            }
            b'J' => {
                let e = self.eraser();
                let (from, to) = match self.arg(0, 0) {
                    0 => {
                        self.lines[y][x..].fill(e);
                        (y + 1, self.rows)
                    }
                    1 => {
                        self.lines[y][..=x].fill(e);
                        (0, y)
                    }
                    3 => {
                        self.back.clear();
                        (0, 0)
                    }
                    _ => (0, self.rows),
                };
                for l in &mut self.lines[from.min(to)..to] {
                    l.fill(e);
                }
                self.wrap_next = false;
                self.all_dirty();
            }
            b'K' => {
                let e = self.eraser();
                let l = &mut self.lines[y];
                match self.params[0][0] {
                    0 => l[x..].fill(e),
                    1 => l[..=x].fill(e),
                    _ => l.fill(e),
                }
                self.touch();
            }
            b'X' => {
                let e = self.eraser();
                let to = (x + n).min(self.cols);
                self.lines[y][x..to].fill(e);
                self.touch();
            }
            b'P' => {
                let e = self.eraser();
                let l = &mut self.lines[y];
                for _ in 0..n.min(self.cols - x) {
                    l.remove(x);
                    l.push(e);
                }
                self.touch();
            }
            b'@' => {
                let e = self.eraser();
                let l = &mut self.lines[y];
                for _ in 0..n.min(self.cols - x) {
                    l.pop();
                    l.insert(x, e);
                }
                self.touch();
            }
            b'L' | b'M' if y >= self.top && y <= self.bottom => {
                let e = self.eraser();
                for _ in 0..n.min(self.bottom - y + 1) {
                    let (from, to) = if b == b'L' { (self.bottom, y) } else { (y, self.bottom) };
                    self.lines.remove(from);
                    self.lines.insert(to, vec![e; self.cols]);
                }
                self.dirty[y..=self.bottom].fill(true);
                self.cur.x = 0;
                self.wrap_next = false;
            }
            b'S' => self.scroll_up(n),
            b'T' => self.scroll_down(n),
            b'b' => {
                for _ in 0..n.min(self.cols * self.rows) {
                    let g = std::mem::take(&mut self.cur.graphics);
                    self.print(self.last);
                    self.cur.graphics = g;
                }
            }
            b'c' => self.reply.extend(b"\x1b[?62;22c"),
            b'g' => {
                if self.params[0][0] == 3 {
                    self.tabs.fill(false);
                } else {
                    self.tabs[x.min(self.cols - 1)] = false;
                }
            }
            b'h' | b'l' if self.params[0][0] == 4 => self.insert = b == b'h',
            b'm' => self.sgr(),
            b'n' => match self.params[0][0] {
                5 => self.reply.extend(b"\x1b[0n"),
                6 => {
                    let s = format!("\x1b[{};{}R", y + 1, x + 1);
                    self.reply.extend(s.bytes());
                }
                _ => {}
            },
            b'r' => {
                let (t, e) = (n - 1, self.arg(1, self.rows).min(self.rows) - 1);
                if t < e {
                    self.top = t;
                    self.bottom = e;
                    self.go(0, 0);
                }
            }
            b's' => self.save(),
            b'u' => self.restore(),
            b't' if self.params[0][0] == 18 => {
                let s = format!("\x1b[8;{};{}t", self.rows, self.cols);
                self.reply.extend(s.bytes());
            }
            b't' if self.params[0][0] == 14 => {
                let s = format!("\x1b[4;{};{}t", self.rows * 16, self.cols * 8);
                self.reply.extend(s.bytes());
            }
            _ => {}
        }
    }

    fn private_mode(&mut self, m: u16, on: bool) {
        match m {
            1 => self.app_keys = on,
            6 => {
                self.origin = on;
                self.go(0, 0);
            }
            7 => self.autowrap = on,
            25 => {
                self.cursor_on = on;
                self.dirty[self.cur.y] = true;
            }
            1000 | 1002 | 1003 => self.mouse = if on { m } else { 0 },
            1006 => self.mouse_sgr = on,
            2004 => self.paste_marks = on,
            47 | 1047 | 1049 => {
                if on == self.alt {
                    return;
                }
                if on && m == 1049 {
                    self.saved_main = (self.cur, self.pen);
                }
                std::mem::swap(&mut self.lines, &mut self.other);
                self.alt = on;
                if on {
                    for l in &mut self.lines {
                        l.fill(BLANK);
                    }
                } else if m == 1049 {
                    let keep = self.saved;
                    self.saved = self.saved_main;
                    self.restore();
                    self.saved = keep;
                }
                self.all_dirty();
            }
            _ => {}
        }
    }

    fn sgr(&mut self) {
        let ps = std::mem::take(&mut self.params);
        let mut i = 0;
        while i < ps.len() {
            let p = ps[i][0];
            match p {
                0 => self.pen = BLANK,
                1 => self.pen.attr |= BOLD,
                2 => self.pen.attr |= DIM,
                4 if ps[i].get(1) == Some(&0) => self.pen.attr &= !UNDERLINE,
                4 | 21 => self.pen.attr |= UNDERLINE,
                7 => self.pen.attr |= REVERSE,
                8 => self.pen.attr |= HIDDEN,
                9 => self.pen.attr |= STRIKE,
                22 => self.pen.attr &= !(BOLD | DIM),
                24 => self.pen.attr &= !UNDERLINE,
                27 => self.pen.attr &= !REVERSE,
                28 => self.pen.attr &= !HIDDEN,
                29 => self.pen.attr &= !STRIKE,
                30..=37 => self.pen.fg = Paint::Index(p as u8 - 30),
                40..=47 => self.pen.bg = Paint::Index(p as u8 - 40),
                90..=97 => self.pen.fg = Paint::Index(p as u8 - 82),
                100..=107 => self.pen.bg = Paint::Index(p as u8 - 92),
                39 => self.pen.fg = Paint::Default,
                49 => self.pen.bg = Paint::Default,
                38 | 48 => {
                    // 38;5;N and 38;2;R;G;B, also written with colons.
                    let colons = ps[i].len() > 1;
                    let rest: Vec<u16> = if colons { ps[i][1..].to_vec() } else { ps[i + 1..].iter().map(|p| p[0]).collect() };
                    let paint = match rest.first() {
                        Some(5) if rest.len() >= 2 => {
                            i += if colons { 0 } else { 2 };
                            Some(Paint::Index(rest[1] as u8))
                        }
                        Some(2) if rest.len() >= 4 => {
                            i += if colons { 0 } else { 4 };
                            let c = &rest[rest.len().min(if colons { 9 } else { 4 }) - 3..];
                            Some(Paint::Rgb((c[0] as u32 & 255) << 16 | (c[1] as u32 & 255) << 8 | (c[2] as u32 & 255)))
                        }
                        _ => None,
                    };
                    match paint {
                        Some(c) if p == 38 => self.pen.fg = c,
                        Some(c) => self.pen.bg = c,
                        None => break,
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn osc(&mut self) {
        self.state = State::Ground;
        let t = String::from_utf8_lossy(&self.text).into_owned();
        let (n, v) = t.split_once(';').unwrap_or((&t, ""));
        match n {
            "0" | "2" => self.title = v.chars().filter(|c| !c.is_control()).take(200).collect(),
            "52" => {
                if let Some((_, d)) = v.split_once(';').filter(|(_, d)| *d != "?") {
                    self.clip = unbase64(d).map(|b| String::from_utf8_lossy(&b).into_owned());
                }
            }
            _ => {}
        }
    }

    /// ESC ] P N RRGGBB: the Linux console's way to change one of 16 colours.
    fn console_colour(&mut self) {
        let s = String::from_utf8_lossy(&self.text).into_owned();
        if let (Ok(n), Ok(c)) = (usize::from_str_radix(&s[1..2], 16), u32::from_str_radix(&s[2..], 16)) {
            self.palette.get_or_insert(VGA_COLOURS)[n] = c;
            self.all_dirty();
        }
    }

    /// The text between two cells (row, column), for copying.
    pub fn text_between(&self, a: (usize, usize), b: (usize, usize), up: usize) -> String {
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let mut out = vec![];
        for y in a.0..=b.0.min(self.rows - 1) {
            let r = self.row(y, up);
            let from = if y == a.0 { a.1 } else { 0 };
            let to = if y == b.0 { b.1 + 1 } else { r.len() }.min(r.len());
            let s: String = r[from.min(to)..to].iter().map(|c| c.ch).filter(|c| *c != '\0').collect();
            out.push(s.trim_end().to_string());
        }
        out.join("\n")
    }

    /// What is on the screen, for tests.
    pub fn dump(&self) -> String {
        self.text_between((0, 0), (self.rows - 1, self.cols - 1), 0)
    }
}

/// The 16 colours of the PC's text mode, in the order programs number them.
pub const VGA_COLOURS: [u32; 16] = [
    0x000000, 0xaa0000, 0x00aa00, 0xaa5500, 0x0000aa, 0xaa00aa, 0x00aaaa, 0xaaaaaa, 0x555555, 0xff5555, 0x55ff55, 0xffff55,
    0x5555ff, 0xff55ff, 0x55ffff, 0xffffff,
];

/// Colours 16-255 of a 256-colour terminal.
pub fn index_colour(i: u8, first: &[u32; 16]) -> u32 {
    match i {
        0..=15 => first[i as usize],
        16..=231 => {
            let n = i as u32 - 16;
            let v = |k: u32| if k == 0 { 0 } else { 55 + 40 * k };
            v(n / 36) << 16 | v(n / 6 % 6) << 8 | v(n % 6)
        }
        _ => (8 + 10 * (i as u32 - 232)) * 0x010101,
    }
}

fn line_drawing(c: char) -> char {
    match c {
        '`' => '♦',
        'a' => '▒',
        'f' => '°',
        'g' => '±',
        'h' => '░',
        'i' => '¤',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' | 'p' | 'q' | 'r' | 's' => '─',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        '0' => '█',
        '+' => '→',
        ',' => '←',
        '-' => '↑',
        '.' => '↓',
        c => c,
    }
}

/// How many cells a character takes.
fn width(c: char) -> usize {
    match c as u32 {
        0x300..=0x36f | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x2064 | 0xfe00..=0xfe0f | 0xfeff | 0x1ab0..=0x1aff | 0x20d0..=0x20ff => 0,
        0x1100..=0x115f | 0x2e80..=0x303e | 0x3041..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60
        | 0xffe0..=0xffe6 | 0x1f300..=0x1f64f | 0x1f680..=0x1f6ff | 0x1f900..=0x1f9ff | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

fn unbase64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut n) = (vec![], 0u32, 0);
    for b in s.bytes().filter(|b| *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(cols: usize, rows: usize, s: &str) -> Term {
        let mut t = Term::new(cols, rows);
        t.feed(s.as_bytes());
        t
    }

    #[test]
    fn text_wraps_and_scrolls() {
        let x = t(5, 2, "hello");
        assert_eq!((x.dump().as_str(), x.cursor()), ("hello\n", (4, 0)));
        let x = t(5, 2, "helloworld!");
        assert_eq!(x.dump(), "world\n!");
        assert_eq!(x.back.len(), 1);
        assert_eq!(x.row(0, 1)[0].ch, 'h');
        assert_eq!(t(10, 3, "a\r\nb\r\nc\r\nd").dump(), "b\nc\nd");
    }

    #[test]
    fn moving_and_erasing() {
        assert_eq!(t(10, 3, "abcdef\x1b[1;3H\x1b[K").dump(), "ab\n\n");
        assert_eq!(t(10, 3, "abcdef\x1b[1;3H\x1b[2P").dump(), "abef\n\n");
        assert_eq!(t(10, 3, "abcdef\x1b[1;3H\x1b[2@").dump(), "ab  cdef\n\n");
        assert_eq!(t(10, 3, "a\r\nb\r\nc\x1b[1;1H\x1b[L").dump(), "\na\nb");
        assert_eq!(t(10, 3, "a\r\nb\r\nc\x1b[1;1H\x1b[M").dump(), "b\nc\n");
        assert_eq!(t(10, 4, "1\r\n2\r\n3\r\n4\x1b[2;3r\x1b[3;1H\n").dump(), "1\n3\n\n4");
        assert_eq!(t(10, 2, "x\x1b[4b").dump(), "xxxxx\n");
    }

    #[test]
    fn colours() {
        let x = t(10, 1, "\x1b[1;31;44ma\x1b[38;5;200mb\x1b[48;2;1;2;3mc\x1b[38:2::9:8:7md\x1b[0me");
        let r = x.row(0, 0);
        assert_eq!((r[0].fg, r[0].bg, r[0].attr), (Paint::Index(1), Paint::Index(4), BOLD));
        assert_eq!(r[1].fg, Paint::Index(200));
        assert_eq!(r[2].bg, Paint::Rgb(0x010203));
        assert_eq!(r[3].fg, Paint::Rgb(0x090807));
        assert_eq!(r[4], Cell { ch: 'e', ..BLANK });
        assert_eq!(index_colour(16, &VGA_COLOURS), 0);
        assert_eq!(index_colour(231, &VGA_COLOURS), 0xffffff);
    }

    #[test]
    fn the_alternate_screen_comes_and_goes() {
        let mut x = t(10, 2, "shell\x1b[?1049h\x1b[Hfull");
        assert_eq!(x.dump(), "full\n");
        x.feed(b"\x1b[?1049l$");
        assert_eq!(x.dump(), "shell$\n");
    }

    #[test]
    fn graphics_utf8_and_titles() {
        assert_eq!(t(10, 1, "\x1b(0lqk\x1b(Bq").dump(), "┌─┐q");
        assert_eq!(t(10, 1, "é█\u{301}漢!").dump(), "é█漢!");
        let x = t(10, 1, "\x1b]0;My title\x07ok\x1b]2;Two\x1b\\!");
        assert_eq!((x.title.as_str(), x.dump().as_str()), ("Two", "ok!"));
    }

    #[test]
    fn the_linux_consoles_palette() {
        let x = t(10, 1, "\x1b]P1ff8800a");
        assert_eq!(x.palette.unwrap()[1], 0xff8800);
        assert_eq!(x.dump(), "a");
        let x = t(10, 1, "\x1b]P1ff8800\x1b]Rb");
        assert!(x.palette.is_none() && x.true_colours);
        assert_eq!(x.dump(), "b");
    }

    #[test]
    fn questions_are_answered() {
        assert_eq!(t(10, 3, "ab\x1b[6n").reply, b"\x1b[1;3R");
        assert_eq!(t(10, 3, "\x1b]52;c;aGk=\x07").clip.unwrap(), "hi");
    }

    #[test]
    fn nothing_makes_it_panic() {
        let mut seed = 12345u32;
        let mut x = Term::new(7, 4);
        let bits = b"\x1b[]?0123456789;:ABCDEFGHJKLMPSTXZ@`abcdefghlmnrsu78PRM\r\n\t\x08\x07() \xc3\xa9\xe2\x96\x88\xff";
        for i in 0..400_000 {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let n = seed >> 16;
            x.feed(&[if n % 5 == 0 { 0x1b } else if n % 5 == 1 { b'[' } else { bits[(n / 5) as usize % bits.len()] }]);
            if i % 997 == 0 {
                x.resize(1 + (n % 30) as usize, (n / 7 % 12) as usize);
            }
        }
    }
}
