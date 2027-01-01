//! Typing text: a field of one line, and a text area that wraps.
use crate::gfx::{mix, text_width, Canvas, Rect};
use crate::keys::{Key, Sym, ALT, CTRL, SHIFT};
use crate::look::Look;

// --- one line ------------------------------------------------------------------------
#[derive(Clone, Default)]
pub struct Field {
    pub text: Vec<char>,
    pub cur: usize,
    /// Show dots (passwords).
    pub hidden: bool,
    /// All of it is marked: typing replaces it.
    pub all: bool,
}

impl Field {
    pub fn new(t: &str) -> Field {
        let text: Vec<char> = t.chars().filter(|c| !c.is_control()).collect();
        Field { cur: text.len(), all: !text.is_empty(), text, hidden: false }
    }
    pub fn get(&self) -> String {
        self.text.iter().collect()
    }
    pub fn insert(&mut self, t: &str) {
        if std::mem::take(&mut self.all) {
            self.text.clear();
            self.cur = 0;
        }
        for c in t.chars().filter(|c| !c.is_control()) {
            self.text.insert(self.cur, c);
            self.cur += 1;
        }
    }
    /// Whether it was a key for the field.
    pub fn key(&mut self, k: &Key) -> bool {
        let all = self.all;
        match k.sym {
            Sym::Char('a') if k.mods & CTRL != 0 => {
                self.all = !self.text.is_empty();
                return true;
            }
            Sym::Char('u') if k.mods & CTRL != 0 => {
                self.text.clear();
                self.cur = 0;
            }
            Sym::Char(c) if k.mods & (CTRL | ALT) == 0 => self.insert(&c.to_string()),
            Sym::Backspace | Sym::Delete if all => {
                self.text.clear();
                self.cur = 0;
            }
            Sym::Backspace => {
                if self.cur > 0 {
                    self.cur -= 1;
                    self.text.remove(self.cur);
                }
            }
            Sym::Delete => {
                if self.cur < self.text.len() {
                    self.text.remove(self.cur);
                }
            }
            Sym::Left => self.cur = self.cur.saturating_sub(1),
            Sym::Right => self.cur = (self.cur + 1).min(self.text.len()),
            Sym::Home => self.cur = 0,
            Sym::End => self.cur = self.text.len(),
            _ => return false,
        }
        self.all = false;
        true
    }
    fn shown(&self) -> Vec<char> {
        if self.hidden { vec!['•'; self.text.len()] } else { self.text.clone() }
    }
    fn first(&self, t: &[char], w: i32) -> usize {
        // as far left as it can be with the cursor still in sight
        let mut from = 0;
        while from < self.cur && text_width(&t[from..self.cur].iter().collect::<String>()) > w {
            from += 1;
        }
        from
    }
    /// (what was typed is drawn as it is: never translated)
    pub fn draw(&self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        crate::words::raw(|| self.draw_typed(c, r, l, active))
    }
    fn draw_typed(&self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        c.chip(r, if active { l.accent } else { mix(l.well, l.text, 60) });
        c.chip_in(r, if active { 2 } else { 1 }, l.well);
        let i = Rect::new(r.x + 8, r.y + 2, r.w - 16, r.h - 4);
        let old = c.push_clip(i);
        let t = self.shown();
        let from = self.first(&t, i.w - 4);
        let y = r.y + (r.h - 16) / 2;
        let s: String = t[from..].iter().collect();
        if self.all && active {
            c.fill(Rect::new(i.x - 1, y - 1, text_width(&s) + 2, 17), l.accent);
        }
        c.text(i.x, y, &s, if self.all && active { l.on_accent } else { l.text });
        if active && !self.all {
            let x = i.x + text_width(&t[from..self.cur].iter().collect::<String>());
            c.fill(Rect::new(x, y - 1, 2, 17), l.accent);
        }
        c.set_clip(old);
    }
    pub fn click(&mut self, x: i32, w: i32) {
        let t = self.shown();
        let from = self.first(&t, w - 20);
        self.all = false;
        self.cur = (from..t.len()).find(|i| text_width(&t[from..=*i].iter().collect::<String>()) > x - 6).unwrap_or(t.len());
    }
}

// --- many lines ------------------------------------------------------------------------
const CW: i32 = 8;
const CH: i32 = 16;

type At = (usize, usize);

/// A text area in the console's font: every line wraps at the edge.
pub struct Area {
    /// Never empty; each line as characters.
    pub lines: Vec<Vec<char>>,
    pub cur: At,
    /// The other end of what is marked.
    mark: Option<At>,
    pub top: usize,
    cols: usize,
    rows: usize,
    /// Rows on the screen: line and the first character.
    wrapped: Vec<At>,
    undo: Vec<(Vec<Vec<char>>, At)>,
    redo: Vec<(Vec<Vec<char>>, At)>,
    typing: bool,
    pub changed: bool,
    /// The column wanted when going up and down.
    want: Option<usize>,
    pub read_only: bool,
}

impl Area {
    pub fn new(t: &str) -> Area {
        let mut a = Area {
            lines: vec![],
            cur: (0, 0),
            mark: None,
            top: 0,
            cols: 80,
            rows: 20,
            wrapped: vec![],
            undo: vec![],
            redo: vec![],
            typing: false,
            changed: false,
            want: None,
            read_only: false,
        };
        a.lines = Area::split(t);
        a.wrap();
        a
    }
    fn split(t: &str) -> Vec<Vec<char>> {
        t.split('\n').map(|l| l.trim_end_matches('\r').chars().collect()).collect()
    }
    pub fn text(&self) -> String {
        self.lines.iter().map(|l| l.iter().collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    fn wrap(&mut self) {
        self.wrapped.clear();
        let w = self.cols.max(4);
        for (n, l) in self.lines.iter().enumerate() {
            let mut from = 0;
            loop {
                self.wrapped.push((n, from));
                if width(&l[from..]) <= w {
                    break;
                }
                // as much as fits, up to the last space
                let mut end = from;
                let mut x = 0;
                while end < l.len() && x + wide(l[end], x) <= w {
                    x += wide(l[end], x);
                    end += 1;
                }
                let end = end.max(from + 1);
                from = (from + 1..=end).rev().find(|i| l[*i - 1] == ' ').unwrap_or(end);
            }
        }
    }
    fn row_of(&self, at: At) -> usize {
        self.wrapped.partition_point(|r| *r <= at).saturating_sub(1)
    }
    fn row_end(&self, row: usize) -> usize {
        let (n, _) = self.wrapped[row];
        match self.wrapped.get(row + 1) {
            Some((m, e)) if *m == n => *e,
            _ => self.lines[n].len(),
        }
    }
    fn show(&mut self) {
        let r = self.row_of(self.cur);
        self.top = self.top.min(r).max((r + 1).saturating_sub(self.rows));
    }
    pub fn scroll(&mut self, n: i32) {
        let most = self.wrapped.len().saturating_sub(self.rows.min(self.wrapped.len()));
        self.top = (self.top as i32 + n).clamp(0, most as i32) as usize;
    }

    fn marked(&self) -> Option<(At, At)> {
        self.mark.filter(|m| *m != self.cur).map(|m| (m.min(self.cur), m.max(self.cur)))
    }
    pub fn copy(&self) -> Option<String> {
        let (a, b) = self.marked()?;
        let mut out = vec![];
        for n in a.0..=b.0 {
            let l = &self.lines[n];
            let (f, t) = (if n == a.0 { a.1 } else { 0 }, if n == b.0 { b.1 } else { l.len() });
            out.push(l[f..t].iter().collect::<String>());
        }
        Some(out.join("\n"))
    }

    fn remember(&mut self, typing: bool) {
        // (letters typed one after the other are taken back together)
        if !(typing && self.typing) {
            self.undo.push((self.lines.clone(), self.cur));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.typing = typing;
        self.changed = true;
    }
    fn cut(&mut self) -> bool {
        let Some((a, b)) = self.marked() else { return false };
        let rest = self.lines[b.0][b.1..].to_vec();
        self.lines[a.0].truncate(a.1);
        self.lines[a.0].extend(rest);
        self.lines.drain(a.0 + 1..=b.0);
        self.cur = a;
        self.mark = None;
        true
    }
    pub fn insert(&mut self, t: &str) {
        if self.read_only || t.is_empty() {
            return;
        }
        self.remember(t.chars().count() == 1 && t != "\n" && t != " " && self.marked().is_none());
        self.cut();
        self.mark = None;
        let mut parts = Area::split(t);
        let (n, x) = self.cur;
        let rest = self.lines[n].split_off(x);
        let last = parts.pop().unwrap_or_default();
        if parts.is_empty() {
            self.cur.1 += last.len();
            self.lines[n].extend(last);
            self.lines[n].extend(rest);
        } else {
            let mut parts = parts.into_iter();
            self.lines[n].extend(parts.next().unwrap_or_default());
            let more: Vec<_> = parts.collect();
            self.cur = (n + more.len() + 1, last.len());
            let end: Vec<char> = last.into_iter().chain(rest).collect();
            self.lines.splice(n + 1..n + 1, more.into_iter().chain([end]));
        }
        self.wrap();
        self.show();
    }
    fn back(&mut self, undo: bool) {
        let from = if undo { &mut self.undo } else { &mut self.redo };
        if let Some((l, c)) = from.pop() {
            let now = (std::mem::replace(&mut self.lines, l), std::mem::replace(&mut self.cur, c));
            if undo { &mut self.redo } else { &mut self.undo }.push(now);
            self.mark = None;
            self.typing = false;
            self.changed = true;
            self.wrap();
            self.show();
        }
    }
    pub fn undo(&mut self) {
        self.back(true)
    }
    pub fn redo(&mut self) {
        self.back(false)
    }

    /// Go to the next place with this text; false when there is none.
    pub fn find(&mut self, what: &str) -> bool {
        let q: Vec<char> = what.to_lowercase().chars().collect();
        if q.is_empty() {
            return false;
        }
        let n = self.lines.len();
        for k in 0..=n {
            let i = (self.cur.0 + k) % n;
            let l: Vec<char> = self.lines[i].iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
            let from = if k == 0 { self.cur.1 } else { 0 };
            if let Some(x) = (from..(l.len() + 1).saturating_sub(q.len())).find(|x| l[*x..*x + q.len()] == q[..]) {
                self.mark = Some((i, x));
                self.cur = (i, x + q.len());
                self.show();
                return true;
            }
        }
        false
    }

    pub fn key(&mut self, k: &Key) -> bool {
        let shift = k.mods & SHIFT != 0;
        let ctrl = k.mods & CTRL != 0;
        let (n, x) = self.cur;
        let row = self.row_of(self.cur);
        let mut want = None;
        let to = match k.sym {
            Sym::Char('a') if ctrl => {
                self.mark = Some((0, 0));
                self.cur = (self.lines.len() - 1, self.lines.last().map_or(0, Vec::len));
                return true;
            }
            Sym::Char('z') if ctrl => {
                self.undo();
                return true;
            }
            Sym::Char('y') if ctrl => {
                self.redo();
                return true;
            }
            Sym::Char(c) if k.mods & (CTRL | ALT) == 0 => {
                self.insert(&c.to_string());
                return true;
            }
            Sym::Enter if k.mods & (CTRL | ALT) == 0 => {
                // the next line begins where this one does
                let lead: String = self.lines[n].iter().take(x).take_while(|c| **c == ' ' || **c == '\t').collect();
                self.insert(&format!("\n{}", lead));
                return true;
            }
            Sym::Tab if k.mods == 0 => {
                self.insert("    ");
                return true;
            }
            Sym::Backspace | Sym::Delete if !self.read_only => {
                if self.marked().is_none() {
                    let to = if k.sym == Sym::Delete { self.after(ctrl) } else { self.before(ctrl) };
                    if to == self.cur {
                        return true;
                    }
                    self.remember(k.repeat);
                    self.mark = Some(to);
                } else {
                    self.remember(false);
                }
                self.cut();
                self.wrap();
                self.show();
                return true;
            }
            Sym::Left => self.before(ctrl),
            Sym::Right => self.after(ctrl),
            Sym::Home if ctrl => (0, 0),
            Sym::End if ctrl => (self.lines.len() - 1, self.lines.last().map_or(0, Vec::len)),
            Sym::Home => self.wrapped[row],
            Sym::End => (n, self.row_end(row).saturating_sub((self.row_end(row) < self.lines[n].len()) as usize)),
            Sym::Up | Sym::Down | Sym::PageUp | Sym::PageDown => {
                let by = match k.sym { Sym::Up => -1, Sym::Down => 1, Sym::PageUp => 1 - self.rows as i32, _ => self.rows as i32 - 1 };
                let col = self.want.unwrap_or_else(|| width(&self.lines[n][self.wrapped[row].1..x]));
                want = Some(col);
                let r = row as i32 + by;
                if r < 0 {
                    (0, 0)
                } else if r as usize >= self.wrapped.len() {
                    (self.lines.len() - 1, self.lines.last().map_or(0, Vec::len))
                } else {
                    self.at_col(r as usize, col)
                }
            }
            _ => return false,
        };
        self.mark = if shift { self.mark.or(Some(self.cur)) } else { None };
        self.cur = to;
        self.want = want;
        self.typing = false;
        self.show();
        true
    }
    fn before(&self, word: bool) -> At {
        let (n, x) = self.cur;
        if x == 0 {
            return if n == 0 { (0, 0) } else { (n - 1, self.lines[n - 1].len()) };
        }
        let l = &self.lines[n];
        let mut i = x - 1;
        while word && i > 0 && !(l[i - 1] == ' ' && l[i] != ' ') {
            i -= 1;
        }
        (n, i)
    }
    fn after(&self, word: bool) -> At {
        let (n, x) = self.cur;
        let l = &self.lines[n];
        if x == l.len() {
            return if n + 1 == self.lines.len() { (n, x) } else { (n + 1, 0) };
        }
        let mut i = x + 1;
        while word && i < l.len() && !(l[i - 1] == ' ' && l[i] != ' ') {
            i += 1;
        }
        (n, i)
    }
    fn at_col(&self, row: usize, col: usize) -> At {
        let (n, from) = self.wrapped[row];
        let end = self.row_end(row);
        let mut x = 0;
        let mut i = from;
        while i < end {
            let w = wide(self.lines[n][i], x);
            if x + w > col {
                break;
            }
            x += w;
            i += 1;
        }
        // (the end of a wrapped row is the start of the next one)
        if i == end && end < self.lines[n].len() { (n, i.saturating_sub(1).max(from)) } else { (n, i) }
    }

    pub fn click(&mut self, x: i32, y: i32, more: bool) {
        let row = (self.top as i32 + y.div_euclid(CH)).clamp(0, self.wrapped.len() as i32 - 1) as usize;
        let to = self.at_col(row, ((x + CW / 2) / CW).max(0) as usize);
        self.mark = if more { self.mark.or(Some(self.cur)) } else { None };
        self.cur = to;
        self.want = None;
        self.typing = false;
        if more {
            self.show();
        }
    }
    pub fn word(&mut self) {
        let (n, x) = self.cur;
        let l = &self.lines[n];
        let ok = |i: usize| l.get(i).is_some_and(|c| c.is_alphanumeric() || *c == '_');
        let a = (0..x).rev().take_while(|i| ok(*i)).last().unwrap_or(x);
        let b = (x..l.len()).take_while(|i| ok(*i)).last().map_or(x, |i| i + 1);
        self.mark = Some((n, a));
        self.cur = (n, b);
    }

    /// (what was typed is drawn as it is: never translated)
    pub fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        crate::words::raw(|| self.draw_typed(c, r, l, active))
    }
    fn draw_typed(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        c.fill(r, l.well);
        let (cols, rows) = (((r.w - 14) / CW).max(4) as usize, (r.h / CH).max(1) as usize);
        if (cols, rows) != (self.cols, self.rows) {
            (self.cols, self.rows) = (cols, rows);
            self.wrap();
            self.show();
        }
        self.top = self.top.min(self.wrapped.len() - 1);
        let marked = self.marked();
        let old = c.push_clip(r);
        for (y, row) in (self.top..self.wrapped.len()).take(rows + 1).enumerate() {
            let (n, from) = self.wrapped[row];
            let end = self.row_end(row);
            let py = r.y + y as i32 * CH;
            let mut x = 0;
            for i in from..=end {
                let ch = self.lines[n].get(i).copied().filter(|_| i < end);
                let px = r.x + 4 + x as i32 * CW;
                let w = ch.map_or(1, |ch| wide(ch, x));
                let on = marked.is_some_and(|(a, b)| a <= (n, i) && (n, i) < b);
                if on {
                    c.fill(Rect::new(px, py, w as i32 * CW, CH), l.accent);
                }
                if let Some(ch) = ch.filter(|c| *c != ' ' && *c != '\t') {
                    c.cell(px, py, ch, if on { l.on_accent } else { l.text }, None, false);
                }
                if active && !self.read_only && (n, i) == self.cur && (i < end || end == self.lines[n].len()) {
                    c.fill(Rect::new(px - 1, py, 2, CH), l.accent);
                }
                x += w;
            }
        }
        let all = self.wrapped.len() as i32;
        if all > rows as i32 {
            let h = (r.h * rows as i32 / all).max(10);
            let b = Rect::new(r.right() - 6, r.y, 6, r.h);
            c.fill(b, mix(l.well, l.dim, 40));
            c.fill(Rect::new(b.x, b.y + (b.h - h) * self.top as i32 / (all - rows as i32).max(1), 6, h), l.dim);
        }
        c.set_clip(old);
    }
}

fn wide(c: char, x: usize) -> usize {
    if c == '\t' { 4 - x % 4 } else { 1 }
}
fn width(l: &[char]) -> usize {
    l.iter().fold(0, |x, c| x + wide(*c, x))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(a: &mut Area, s: &str) {
        for k in s.split_whitespace() {
            a.key(&Key::parse(k).unwrap());
        }
    }

    #[test]
    fn writing_marking_and_taking_back() {
        let mut a = Area::new("one two\nthree");
        keys(&mut a, "end ! enter x");
        assert_eq!(a.text(), "one two!\nx\nthree");
        keys(&mut a, "backspace backspace down");
        assert_eq!(a.text(), "one two!\nthree");
        assert_eq!(a.cur, (1, 5));
        keys(&mut a, "ctrl+home shift+down");
        assert_eq!(a.copy().unwrap(), "one two!\n");
        keys(&mut a, "delete");
        assert_eq!(a.text(), "three");
        keys(&mut a, "ctrl+z");
        assert_eq!(a.text(), "one two!\nthree");
        keys(&mut a, "ctrl+z ctrl+z ctrl+z ctrl+z ctrl+z");
        assert_eq!(a.text(), "one two\nthree");
        a.insert("p\nq\nr");
        assert_eq!(a.cur.1, 1);
        keys(&mut a, "ctrl+z ctrl+y");
        assert!(a.text().contains("p\nq\nr"));
    }

    #[test]
    fn long_lines_wrap_at_spaces_and_the_cursor_follows() {
        let mut a = Area::new(&"word ".repeat(40));
        let mut c = Canvas::new(20 * 8 + 14, 80);
        a.draw(&mut c, Rect::new(0, 0, 20 * 8 + 14, 80), &crate::look::LOOKS[0], true);
        assert_eq!(a.wrapped.len(), 10, "{:?}", a.wrapped);
        keys(&mut a, "down down down right");
        assert_eq!(a.cur, (0, 61));
        keys(&mut a, "pagedown pagedown pagedown pagedown");
        assert_eq!(a.cur, (0, 200));
        assert!(a.top > 0);
        a.click(8, 0, false);
        assert_eq!(a.cur, a.at_col(a.top, 1));
    }

    #[test]
    fn finding() {
        let mut a = Area::new("Apple\npear apple\nplum");
        assert!(a.find("apple"));
        assert_eq!(a.cur, (0, 5));
        assert!(a.find("apple"));
        assert_eq!(a.cur, (1, 10));
        assert!(a.find("apple"));
        assert_eq!(a.cur, (0, 5));
        assert!(!a.find("cherry") && !a.find(""));
    }

    #[test]
    fn a_field() {
        let mut f = Field::new("old");
        for k in ["n", "e", "w", "home", "a", "delete", "end", "backspace"] {
            assert!(f.key(&Key::parse(k).unwrap()));
        }
        assert_eq!(f.get(), "ae");
        f.insert("ü\nx");
        assert_eq!(f.get(), "aeüx");
    }
}
