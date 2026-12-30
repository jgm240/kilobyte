//! Everyday programs with real buttons: the editor, the calculator, the clock,
//! the calendar, the character map, sound and the music player.
use crate::edit::{Area, Field};
use crate::form::{days, month, weekday, Form};
use crate::gfx::{fit, mix, text_width, Canvas, Rect};
use crate::keys::{Extra, Key, Sym, ALT, CTRL};
use crate::look::{home, Look};
use crate::natives::{button, meter, scroll_mark, well, Ask, Mouse, Native, MONTHS};
use crate::sys;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// --- pieces they share -------------------------------------------------------------
/// A row of buttons as wide as their words; `None` leaves a gap.
pub fn tools(labels: &[&str], x: i32, y: i32) -> Vec<Rect> {
    let mut x = x;
    labels
        .iter()
        .map(|t| {
            let w = if t.is_empty() { 8 } else { text_width(t) + 20 };
            let r = Rect::new(x, y, w, 26);
            x += w + 4;
            r
        })
        .collect()
}
pub fn draw_tools(c: &mut Canvas, r: Rect, labels: &[&str], y: i32, l: &Look, on: impl Fn(usize) -> bool) {
    for (i, q) in tools(labels, 8, y).iter().enumerate().filter(|(i, _)| !labels[*i].is_empty()) {
        button(c, q.shift(r.x, r.y), labels[i], l, on(i));
    }
}
pub fn tool_at(labels: &[&str], y: i32, x: i32, my: i32) -> Option<usize> {
    // (a gap between them is no button)
    tools(labels, 8, y).iter().position(|q| q.contains(x, my)).filter(|i| !labels[*i].is_empty())
}

/// A question over a program: what it is about, and the form.
pub struct Asking {
    pub what: &'static str,
    pub form: Form,
}

pub fn asking(what: &'static str, args: &[&str]) -> Option<Asking> {
    let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    Form::parse(&v, &home()).map(|f| Asking { what, form: f.on_top() })
}

/// Keys and the mouse go to the question first. `Some` when it was answered:
/// what it was about, the button and the text.
pub fn answered(a: &mut Option<Asking>) -> Option<(&'static str, i32, String)> {
    let (code, text) = a.as_mut()?.form.answer()?;
    a.take().map(|a| (a.what, code, text))
}

// --- the editor -----------------------------------------------------------------------
pub struct Editor {
    area: Area,
    path: Option<PathBuf>,
    /// The end of its lines: DOS files keep theirs.
    dos: bool,
    ask: Option<Asking>,
    find: String,
    after: &'static str,
    drag: bool,
    asks: Vec<Ask>,
    error: String,
    inside: Rect,
}

const EDIT_TOOLS: [&str; 10] = ["New", "Open", "Save", "Save as", "", "Undo", "Redo", "", "Find", "Find next"];

impl Editor {
    pub fn new(path: Option<&Path>) -> Editor {
        let mut e = Editor { area: Area::new(""), path: None, dos: false, ask: None, find: String::new(), after: "", drag: false, asks: vec![], error: String::new(), inside: Rect::default() };
        if let Some(p) = path {
            e.load(p);
        }
        e
    }
    fn load(&mut self, p: &Path) {
        self.error.clear();
        self.path = Some(p.to_path_buf());
        self.area = Area::new("");
        match std::fs::read(p) {
            Ok(d) if d.len() > 8 << 20 => (self.error, self.path) = ("That file is too large for this editor.".into(), None),
            Ok(d) if d.contains(&0) => (self.error, self.path) = ("That is not a text file.".into(), None),
            Ok(d) => match String::from_utf8(d) {
                Ok(t) => {
                    self.dos = t.contains("\r\n");
                    self.area = Area::new(&t);
                }
                Err(e) => {
                    // An old file (Latin-1): it is saved as UTF-8.
                    let t: String = e.as_bytes().iter().map(|b| *b as char).collect();
                    self.dos = t.contains("\r\n");
                    self.area = Area::new(&t);
                    self.error = "This file was in an old character set; saving makes it UTF-8.".into();
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => (self.error, self.path) = (format!("It cannot be opened: {}", e), None),
        }
        if self.path.as_ref().is_some_and(|p| p.exists() && std::fs::OpenOptions::new().append(true).open(p).is_err()) {
            self.error = "You may read this file but not change it.".into();
        }
    }
    fn save(&mut self) {
        let Some(p) = &self.path else { return self.ask_name() };
        let mut t = self.area.text();
        // (a text file's last line ends, too; scripts skip one that does not)
        if !t.is_empty() && !t.ends_with('\n') {
            t.push('\n');
        }
        if self.dos {
            t = t.replace('\n', "\r\n");
        }
        // (written into the file itself: links and permissions stay)
        match p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(p, t)) {
            Ok(()) => {
                self.area.changed = false;
                self.error.clear();
                self.go_on();
            }
            Err(e) => self.error = format!("It could not be saved: {}", e),
        }
    }
    fn ask_name(&mut self) {
        let docs = home().join("Documents");
        let start = self.path.clone().unwrap_or_else(|| docs.join("Untitled.txt"));
        let _ = std::fs::create_dir_all(docs);
        self.ask = asking("save", &["--title", "Save as", "--ok-label", "Save", "--fselect", &start.display().to_string(), "0", "0"]);
        if let Some(a) = &mut self.ask {
            a.form.type_name();
        }
    }
    /// What was to be done once everything is saved.
    fn go_on(&mut self) {
        match std::mem::take(&mut self.after) {
            "close" => self.asks.push(Ask::Close),
            "new" => *self = Editor { inside: self.inside, ..Editor::new(None) },
            "open" => {
                let d = self.path.as_ref().and_then(|p| p.parent()).map_or(home().join("Documents"), Path::to_path_buf);
                self.ask = asking("open", &["--title", "Open", "--ok-label", "Open", "--fselect", &format!("{}/", d.display()), "0", "0"]);
            }
            _ => {}
        }
    }
    /// Do this, but first ask about changes that are not saved.
    fn first_save(&mut self, then: &'static str) {
        self.after = then;
        if !self.area.changed {
            return self.go_on();
        }
        self.ask = asking("changed", &["--title", "Not saved yet", "--yes-label", "Save", "--extra-button", "--extra-label", "Don't save", "--no-label", "Cancel", "--yesno", &format!("Save the changes to {}?", self.name()), "0", "0"]);
    }
    fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned())
    }
    fn next(&mut self) {
        if self.find.is_empty() {
            self.ask = asking("find", &["--title", "Find", "--ok-label", "Find", "--inputbox", "Words to look for:", "0", "0"]);
        } else if !self.area.find(&self.find.clone()) {
            self.error = format!("\"{}\" is not in here.", self.find);
        }
    }
    fn tool(&mut self, i: usize) {
        self.error.clear();
        match EDIT_TOOLS[i] {
            "New" => self.first_save("new"),
            "Open" => self.first_save("open"),
            "Save" => self.save(),
            "Save as" => self.ask_name(),
            "Undo" => self.area.undo(),
            "Redo" => self.area.redo(),
            "Find" => {
                self.find.clear();
                self.next();
            }
            "Find next" => self.next(),
            _ => {}
        }
    }
    fn answers(&mut self) {
        let Some((what, code, text)) = answered(&mut self.ask) else { return };
        match (what, code) {
            ("save", 0) => {
                let p = PathBuf::from(text);
                if p.exists() && self.path.as_ref() != Some(&p) {
                    self.ask = asking("over", &["--title", "It is there already", "--yes-label", "Replace", "--no-label", "Cancel", "--defaultno", "--yesno", &format!("Replace {}?", p.display()), "0", "0"]);
                    self.find = p.display().to_string();
                } else {
                    self.path = Some(p);
                    self.save();
                }
            }
            ("over", 0) => {
                self.path = Some(PathBuf::from(std::mem::take(&mut self.find)));
                self.save();
            }
            ("over", _) => self.find.clear(),
            ("open", 0) => self.load(&PathBuf::from(text)),
            ("changed", 0) => self.save(),
            ("changed", 3) => {
                self.area.changed = false;
                self.go_on();
            }
            ("find", 0) => {
                self.find = text;
                if !self.find.is_empty() {
                    self.next();
                }
            }
            _ => self.after = "",
        }
    }
}

impl Native for Editor {
    fn title(&self) -> String {
        format!("{}{}", self.name(), if self.area.changed { " *" } else { "" })
    }
    fn size(&self) -> (i32, i32) {
        (720, 500)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &EDIT_TOOLS, 6, l, |_| false);
        self.inside = Rect::new(0, 38, r.w, r.h - 38 - 22);
        let i = self.inside.shift(r.x, r.y);
        c.fill(i, l.well);
        self.area.draw(c, Rect::new(i.x + 4, i.y + 5, i.w - 6, i.h - 6), l, self.ask.is_none());
        c.fill(Rect::new(r.x, i.y, r.w, 1), l.line);
        c.fill(Rect::new(r.x, i.bottom(), r.w, 1), l.line);
        let y = r.bottom() - 19;
        let at = format!("Line {}, column {}", self.area.cur.0 + 1, self.area.cur.1 + 1);
        c.text(r.right() - text_width(&at) - 10, y, &at, l.dim);
        let (t, col) = if self.error.is_empty() {
            let w: usize = self.area.lines.iter().map(|l| l.split(|c| c.is_whitespace()).filter(|w| !w.is_empty()).count()).sum();
            (format!("{} words", w), l.dim)
        } else {
            (self.error.clone(), l.accent)
        };
        c.text_fit(r.x + 10, y, r.w - 200, &t, col);
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.answers();
            return used;
        }
        match k.sym {
            Sym::Char('s') if k.mods & CTRL != 0 => self.save(),
            Sym::Char('S') if k.mods & CTRL != 0 => self.ask_name(),
            Sym::Char('o') if k.mods & CTRL != 0 => self.first_save("open"),
            Sym::Char('n') if k.mods & CTRL != 0 => self.first_save("new"),
            Sym::Char('f') if k.mods & CTRL != 0 => self.tool(8),
            Sym::Char('g') if k.mods & CTRL != 0 => self.next(),
            Sym::F(3) => self.next(),
            Sym::F(2) => self.save(),
            Sym::F(10) => self.first_save("close"),
            _ => return self.area.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        let i = self.inside;
        match m {
            Mouse::Down(1) if y < i.y => {
                if let Some(t) = tool_at(&EDIT_TOOLS, 6, x, y) {
                    self.tool(t);
                }
            }
            Mouse::Down(3) if i.contains(x, y) => {
                self.asks.push(Ask::Menu(["Cut", "Copy", "Paste", "Mark all"].iter().map(|t| (t.to_string(), t.to_string())).collect()));
            }
            Mouse::Down(1) if i.contains(x, y) => {
                self.area.click(x - i.x - 8, y - i.y - 5, false);
                self.drag = true;
            }
            Mouse::Double if i.contains(x, y) => self.area.word(),
            Mouse::Move if self.drag => self.area.click(x - i.x - 8, y - i.y - 5, true),
            Mouse::Up(_) => self.drag = false,
            Mouse::Wheel(n) => self.area.scroll(n),
            _ => return false,
        }
        true
    }
    fn menu(&mut self, a: &str) {
        let key = |s: &str| Key::parse(s).unwrap_or(Key::plain(Sym::Esc));
        match a {
            "Copy" | "Cut" => {
                self.asks.extend(self.area.copy().map(Ask::Clip));
                if a == "Cut" && self.area.copy().is_some() {
                    self.area.key(&key("delete"));
                }
            }
            "Paste" => self.asks.push(Ask::Paste),
            _ => {
                self.area.key(&key("ctrl+a"));
            }
        }
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn shows(&self) -> Option<PathBuf> {
        self.path.clone()
    }
    fn closing(&mut self) -> bool {
        if !self.area.changed {
            return true;
        }
        if self.ask.is_none() {
            self.first_save("close");
        }
        false
    }
    fn paste(&mut self, t: &str) -> bool {
        match &mut self.ask {
            Some(a) => a.form.paste(t),
            None => {
                self.area.insert(t);
                true
            }
        }
    }
    fn copy(&self) -> Option<String> {
        self.area.copy().filter(|_| self.ask.is_none())
    }
    fn dump(&self) -> String {
        match &self.ask {
            Some(a) => a.form.dump(),
            None => format!("{}\n{}\n{}", self.title(), self.area.text(), self.error),
        }
    }
}

// --- the calculator ---------------------------------------------------------------------
struct Sum<'a> {
    s: std::iter::Peekable<std::str::Chars<'a>>,
    last: f64,
    degrees: bool,
}

impl Sum<'_> {
    fn space(&mut self) -> Option<char> {
        while self.s.peek().is_some_and(|c| c.is_whitespace()) {
            self.s.next();
        }
        self.s.peek().copied()
    }
    fn sum(&mut self) -> Option<f64> {
        let mut a = self.product()?;
        while let Some(c @ ('+' | '-' | '−')) = self.space() {
            self.s.next();
            let b = self.product()?;
            a = if c == '+' { a + b } else { a - b };
        }
        Some(a)
    }
    fn product(&mut self) -> Option<f64> {
        let mut a = self.sign()?;
        while let Some(c) = self.space() {
            match c {
                '*' | '×' | '·' => {
                    self.s.next();
                    a *= self.sign()?;
                }
                '/' | '÷' | ':' => {
                    self.s.next();
                    a /= self.sign()?;
                }
                // 2(3+4) and 2pi
                '(' | 'a'..='z' | 'A'..='Z' | 'π' | '√' => a *= self.power()?,
                _ => break,
            }
        }
        Some(a)
    }
    fn sign(&mut self) -> Option<f64> {
        match self.space()? {
            '-' | '−' => {
                self.s.next();
                self.sign().map(|v| -v)
            }
            '+' => {
                self.s.next();
                self.sign()
            }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Option<f64> {
        let mut a = self.atom()?;
        while let Some(c @ ('!' | '%' | '²')) = self.space() {
            self.s.next();
            a = match c {
                '%' => a / 100.0,
                '²' => a * a,
                _ if a < 0.0 || a.fract() != 0.0 || a > 170.0 => return None,
                _ => (1..=a as u32).map(f64::from).product(),
            };
        }
        if self.space() == Some('^') {
            self.s.next();
            // (to the right first: 2^3^2 is 512)
            let b = self.sign()?;
            a = a.powf(b);
        }
        Some(a)
    }
    fn atom(&mut self) -> Option<f64> {
        let c = self.space()?;
        if c == '(' {
            self.s.next();
            let v = self.sum()?;
            // (a bracket left open at the end is closed)
            if self.space() == Some(')') {
                self.s.next();
            }
            return Some(v);
        }
        if c == '√' {
            self.s.next();
            return self.atom().map(f64::sqrt);
        }
        let mut t = String::new();
        if c.is_ascii_digit() || c == '.' || c == ',' {
            while let Some(c) = self.s.peek().copied().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')) {
                t.push(if c == ',' { '.' } else { c });
                self.s.next();
            }
            // 1.5e3
            if self.s.peek() == Some(&'e') {
                let mut ahead = self.s.clone();
                ahead.next();
                let mut e = String::from("e");
                if let Some(c @ ('-' | '+')) = ahead.peek().copied() {
                    e.push(c);
                    ahead.next();
                }
                let n = e.len();
                while let Some(c) = ahead.peek().copied().filter(char::is_ascii_digit) {
                    e.push(c);
                    ahead.next();
                }
                if e.len() > n {
                    t += &e;
                    self.s = ahead;
                }
            }
            return t.parse().ok();
        }
        while let Some(c) = self.s.peek().copied().filter(|c| c.is_alphabetic()) {
            t.extend(c.to_lowercase());
            self.s.next();
        }
        let (into, out) = if self.degrees { (std::f64::consts::PI / 180.0, 180.0 / std::f64::consts::PI) } else { (1.0, 1.0) };
        Some(match t.as_str() {
            "pi" | "π" => std::f64::consts::PI,
            "e" => std::f64::consts::E,
            "ans" => self.last,
            f => {
                let v = self.atom()?;
                match f {
                    "sqrt" => v.sqrt(),
                    "sin" | "s" => (v * into).sin(),
                    "cos" | "c" => (v * into).cos(),
                    "tan" => (v * into).tan(),
                    "asin" => v.asin() * out,
                    "acos" => v.acos() * out,
                    "atan" | "a" => v.atan() * out,
                    "ln" | "l" => v.ln(),
                    "log" => v.log10(),
                    "exp" => v.exp(),
                    "abs" => v.abs(),
                    "round" => v.round(),
                    "int" => v.trunc(),
                    _ => return None,
                }
            }
        })
    }
}

pub fn calculate(t: &str, last: f64, degrees: bool) -> Option<f64> {
    let mut s = Sum { s: t.chars().peekable(), last, degrees };
    let v = s.sum()?;
    (s.space().is_none() && v.is_finite()).then_some(v)
}

/// At most 12 digits, no zeros at the end.
pub fn number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-9..1e15).contains(&a) {
        let t = format!("{:.9e}", v);
        let (m, e) = t.split_once('e').unwrap_or((&t, "0"));
        return format!("{}e{}", m.trim_end_matches('0').trim_end_matches('.'), e);
    }
    let after = (12 - 1 - a.log10().floor() as i32).clamp(0, 14) as usize;
    let t = format!("{:.*}", after, v);
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}

pub struct Calc {
    field: Field,
    tape: Vec<(String, String)>,
    last: f64,
    degrees: bool,
    fresh: bool,
    asks: Vec<Ask>,
    down: Option<usize>,
}

const PAD: [&str; 35] = [
    "sin", "cos", "tan", "(", ")", "C", "←", //
    "ln", "log", "√", "7", "8", "9", "÷", //
    "x²", "^", "π", "4", "5", "6", "×", //
    "x!", "%", "e", "1", "2", "3", "-", //
    "deg", "exp", "ans", "0", ".", "=", "+",
];

impl Calc {
    pub fn new() -> Calc {
        Calc { field: Field::default(), tape: vec![], last: 0.0, degrees: true, fresh: false, asks: vec![], down: None }
    }
    fn pad(i: i32, r: Rect) -> Rect {
        let (w, h) = ((r.w - 20 + 5) / 7, ((r.h - 176 + 5) / 5).clamp(24, 60));
        Rect::new(10 + i % 7 * w, r.h - 10 - 5 * h + 5 + i / 7 * h, w - 5, h - 5)
    }
    fn put(&mut self, t: &str) {
        // after an answer: an operator goes on with it, a number starts anew
        if std::mem::take(&mut self.fresh) {
            self.field = if t.starts_with(['+', '-', '×', '÷', '*', '/', '^', '%', '!', '²']) { Field::new("ans") } else { Field::default() };
            self.field.all = false;
        }
        self.field.insert(t);
    }
    fn result(&mut self) {
        let t = self.field.get();
        if t.trim().is_empty() || self.fresh {
            return;
        }
        match calculate(&t, self.last, self.degrees) {
            Some(v) => {
                self.last = v;
                self.tape.push((t, number(v)));
                self.field = Field::new(&number(v));
                self.fresh = true;
            }
            None => self.tape.push((t, "?".into())),
        }
        self.field.all = false;
        if self.tape.len() > 200 {
            self.tape.remove(0);
        }
    }
    fn press(&mut self, i: usize) {
        match PAD[i] {
            "C" => {
                if self.field.text.is_empty() {
                    self.tape.clear();
                }
                (self.field, self.fresh) = (Field::default(), false);
            }
            "←" => {
                self.fresh = false;
                self.field.key(&Key::plain(Sym::Backspace));
            }
            "=" => self.result(),
            "deg" => self.degrees = !self.degrees,
            "x²" => self.put("²"),
            "x!" => self.put("!"),
            "√" => self.put("√("),
            f @ ("sin" | "cos" | "tan" | "ln" | "log" | "exp") => self.put(&format!("{}(", f)),
            t => self.put(t),
        }
    }
}

impl Native for Calc {
    fn title(&self) -> String {
        "Calculator".into()
    }
    fn size(&self) -> (i32, i32) {
        (374, 390)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let me = Rect::new(0, 0, r.w, r.h);
        let pad = Calc::pad(0, me).y;
        let v = Rect::new(r.x + 10, r.y + 10, r.w - 20, pad - 18);
        well(c, v, l);
        let old = c.push_clip(v.inset(4));
        // the sums so far, the newest at the bottom
        let mut y = v.bottom() - 68;
        for (t, a) in self.tape.iter().rev() {
            if y < v.y - 16 {
                break;
            }
            let a = format!("= {}", a);
            let w = text_width(&a);
            c.text(v.right() - 12 - w, y, &a, l.text);
            c.text_fit(v.x + 12, y, v.w - w - 36, t, l.dim);
            y -= 19;
        }
        c.fill(Rect::new(v.x + 8, v.bottom() - 47, v.w - 16, 1), mix(l.well, l.dim, 90));
        let t = self.field.get();
        let n = if text_width(&t) * 2 < v.w - 28 { 2 } else { 1 };
        let x = v.right() - 14 - text_width(&t) * n;
        let y = v.bottom() - 40 + (2 - n) * 8;
        c.text_big(x, y, &t, if self.fresh { l.accent } else { l.text }, n);
        if !self.fresh {
            let to: String = self.field.text[..self.field.cur].iter().collect();
            c.fill(Rect::new(x + text_width(&to) * n + 1, y, 2, 16 * n), l.accent);
        }
        c.set_clip(old);
        for (i, t) in PAD.iter().enumerate() {
            let q = Calc::pad(i as i32, me).shift(r.x, r.y);
            let t = if *t == "deg" && !self.degrees { "rad" } else { t };
            let digit = t.chars().all(|c| c.is_ascii_digit() || c == '.');
            let look = if digit { Look { panel: mix(l.panel, l.edge, 150), ..*l } } else { *l };
            button(c, q, t, &look, t == "=" || self.down == Some(i));
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter | Sym::Char('=') => self.result(),
            Sym::Esc => self.press(5),
            Sym::Char(ch) if k.mods & (CTRL | ALT) == 0 => self.put(&match ch { '*' => "×".into(), '/' => "÷".into(), ch => ch.to_string() }),
            Sym::Up => {
                if let Some((t, _)) = self.tape.last() {
                    self.field = Field::new(t);
                    (self.field.all, self.fresh) = (false, false);
                }
            }
            _ => {
                self.fresh = false;
                return self.field.key(k);
            }
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double => {
                self.down = (0..PAD.len()).find(|i| Calc::pad(*i as i32, r).contains(x, y));
                if let Some(i) = self.down {
                    self.press(i);
                }
            }
            Mouse::Up(_) => self.down = None,
            _ => return false,
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        self.put(t.trim());
        true
    }
    fn copy(&self) -> Option<String> {
        Some(self.field.get()).filter(|t| !t.is_empty())
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.tape.iter().map(|(a, b)| format!("{} = {}\n", a, b)).collect::<String>() + &self.field.get()
    }
}

// --- the clock ----------------------------------------------------------------------------
pub struct Clock {
    tab: usize,
    second: i32,
    /// The stopwatch: what it had, since when it runs, the rounds.
    had: Duration,
    since: Option<Instant>,
    rounds: Vec<Duration>,
    /// The timer: seconds set, when it is over, what was left when stopped.
    set: i32,
    over: Option<Instant>,
    left: Option<Duration>,
    asks: Vec<Ask>,
}

const CLOCK_TABS: [&str; 3] = ["Clock", "Stopwatch", "Timer"];

/// Two hands' ends, `a` sixtieths of a turn.
fn hand(cx: i32, cy: i32, len: f64, a: f64) -> (i32, i32) {
    let t = a * std::f64::consts::PI / 30.0;
    (cx + (t.sin() * len).round() as i32, cy - (t.cos() * len).round() as i32)
}
fn thick(c: &mut Canvas, a: (i32, i32), b: (i32, i32), n: i32, col: u32) {
    for (dx, dy) in (0..n).flat_map(|x| (0..n).map(move |y| (x - n / 2, y - n / 2))) {
        c.line(a.0 + dx, a.1 + dy, b.0 + dx, b.1 + dy, col);
    }
}

impl Clock {
    pub fn new() -> Clock {
        Clock { tab: 0, second: -1, had: Duration::ZERO, since: None, rounds: vec![], set: 300, over: None, left: None, asks: vec![] }
    }
    fn time(&self) -> Duration {
        self.had + self.since.map_or(Duration::ZERO, |s| s.elapsed())
    }
    fn remains(&self) -> Duration {
        self.over.map(|o| o.saturating_duration_since(Instant::now())).or(self.left).unwrap_or(Duration::from_secs(self.set as u64))
    }
    fn buttons(&self) -> Vec<&'static str> {
        match self.tab {
            1 if self.since.is_some() => vec!["Stop", "Round"],
            1 => vec!["Start", "Reset"],
            2 if self.over.is_some() => vec!["Stop", "Reset"],
            2 => vec!["Start", "Reset", "-1 min", "+1 min", "+10 min"],
            _ => vec![],
        }
    }
    fn button(i: i32, n: i32, r: Rect) -> Rect {
        let w = if n > 3 { 70 } else { 100 };
        Rect::new((r.w - n * (w + 6) + 6) / 2 + i * (w + 6), r.h - 44, w, 30)
    }
    fn press(&mut self, t: &str) {
        match (self.tab, t) {
            (1, "Start") => self.since = Some(Instant::now()),
            (1, "Stop") => (self.had, self.since) = (self.time(), None),
            (1, "Round") => self.rounds.push(self.time()),
            (1, _) => (self.had, self.rounds) = (Duration::ZERO, vec![]),
            (_, "Start") => {
                let r = self.remains();
                (self.over, self.left) = (Some(Instant::now() + r), None);
            }
            (_, "Stop") => (self.left, self.over) = (Some(self.remains()), None),
            (_, "Reset") => (self.over, self.left) = (None, None),
            (_, n) => {
                let by = match n { "-1 min" => -60, "+1 min" => 60, _ => 600 };
                self.left = None;
                self.set = (self.set + by).clamp(60, 24 * 3600);
            }
        }
    }
}

impl Native for Clock {
    fn title(&self) -> String {
        "Clock".into()
    }
    fn size(&self) -> (i32, i32) {
        (400, 330)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &CLOCK_TABS, 8, l, |i| i == self.tab);
        let me = Rect::new(0, 0, r.w, r.h);
        let mid = r.x + r.w / 2;
        let big = |c: &mut Canvas, y: i32, t: &str, n: i32, col: u32| {
            c.text_big(mid - text_width(t) * n / 2, y, t, col, n);
        };
        match self.tab {
            0 => {
                let t = sys::now();
                let rad = ((r.h - 44 - 76) / 2).min(r.w / 2 - 20).max(20);
                let cy = r.y + 44 + rad;
                for y in -rad..=rad {
                    let w = ((rad * rad - y * y) as f64).sqrt() as i32;
                    c.fill(Rect::new(mid - w, cy + y, 2 * w, 1), l.line);
                    let i = rad - 3;
                    if y.abs() < i {
                        let w = ((i * i - y * y) as f64).sqrt() as i32;
                        c.fill(Rect::new(mid - w, cy + y, 2 * w, 1), l.well);
                    }
                }
                for i in 0..60 {
                    let (x, y) = hand(mid, cy, rad as f64 - 10.0, i as f64);
                    let n = if i % 15 == 0 { 6 } else if i % 5 == 0 { 4 } else { 0 };
                    c.fill(Rect::new(x - n / 2, y - n / 2, n, n), if i % 15 == 0 { l.text } else { l.dim });
                }
                let (h, m, s) = (t.hour as f64, t.min as f64, t.sec as f64);
                thick(c, (mid, cy), hand(mid, cy, rad as f64 * 0.5, h * 5.0 + m / 12.0), 5, l.text);
                thick(c, (mid, cy), hand(mid, cy, rad as f64 * 0.75, m + s / 60.0), 3, l.text);
                thick(c, (mid, cy), hand(mid, cy, rad as f64 * 0.8, s), 1, l.accent);
                c.fill(Rect::new(mid - 4, cy - 4, 8, 8), l.accent);
                big(c, r.bottom() - 66, &format!("{:02}:{:02}:{:02}", t.hour, t.min, t.sec), 2, l.text);
                big(c, r.bottom() - 26, &format!("{} {} {}", t.day, MONTHS[t.month.clamp(0, 11) as usize], t.year + 1900), 1, l.dim);
            }
            1 => {
                let t = self.time();
                let say = |t: Duration| format!("{:02}:{:02}.{:01}", t.as_secs() / 60, t.as_secs() % 60, t.subsec_millis() / 100);
                big(c, r.y + 60, &say(t), 4, l.text);
                let from = self.rounds.len().saturating_sub(((r.h - 200) / 18).max(0) as usize);
                for (i, d) in self.rounds.iter().enumerate().skip(from) {
                    let part = *d - if i > 0 { self.rounds[i - 1] } else { Duration::ZERO };
                    big(c, r.y + 140 + (i - from) as i32 * 18, &format!("Round {}   {}   {}", i + 1, say(part), say(*d)), 1, l.dim);
                }
            }
            _ => {
                let t = self.remains();
                let s = (t.as_millis() as u64).div_ceil(1000);
                let t = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) };
                big(c, r.y + 80, &t, 5, if s == 0 { l.accent } else { l.text });
                meter(c, Rect::new(r.x + 40, r.y + 190, r.w - 80, 20), s as i32, self.set.max(s as i32), l);
            }
        }
        let b = self.buttons();
        for (i, t) in b.iter().enumerate() {
            button(c, Clock::button(i as i32, b.len() as i32, me).shift(r.x, r.y), t, l, i == 0);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Tab | Sym::Right => self.tab = (self.tab + 1) % 3,
            Sym::Left => self.tab = (self.tab + 2) % 3,
            Sym::Char(' ') | Sym::Enter => {
                if let Some(t) = self.buttons().first() {
                    self.press(t);
                }
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if let Some(i) = tool_at(&CLOCK_TABS, 8, x, y) {
            self.tab = i;
        }
        let b = self.buttons();
        if let Some(i) = (0..b.len()).find(|i| Clock::button(*i as i32, b.len() as i32, r).contains(x, y)) {
            self.press(b[i]);
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.over.is_some_and(|o| o <= Instant::now()) {
            (self.over, self.left) = (None, Some(Duration::ZERO));
            self.asks.push(Ask::Note("Timer".into(), "The time is up!".into()));
            let _ = Command::new("aplay").args(["-q", "/usr/share/kilobyte/sounds/startup.wav"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|mut c| std::thread::spawn(move || c.wait()));
        }
        let s = sys::now().sec;
        let new = std::mem::replace(&mut self.second, s) != s;
        new || self.tab == 1 && self.since.is_some()
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("{} {:?} {:?}", CLOCK_TABS[self.tab], self.buttons(), self.remains())
    }
}

// --- the calendar --------------------------------------------------------------------------
/// It keeps its appointments where calcurse has them (the Agenda of the text
/// mode), so both show the same: DATE @ TIME -> DATE @ TIME |text, or
/// DATE [1] text for a whole day; to-dos are [priority] text, -n when done.
pub struct Calendar {
    y: i32,
    m: i32,
    d: i32,
    dir: PathBuf,
    apts: Vec<String>,
    todo: Vec<String>,
    seen: Option<std::time::SystemTime>,
    ask: Option<Asking>,
    time: String,
    sel: Option<(bool, usize)>,
}

const CAL_W: i32 = 300;

/// The date a line begins with.
fn date_of(line: &str) -> Option<(i32, i32, i32)> {
    let mut p = line.get(..10)?.split('/').map(|n| n.parse().ok());
    let (m, d, y) = (p.next()??, p.next()??, p.next()??);
    Some((y, m, d))
}
/// When and what, for the list of a day.
fn event(line: &str) -> (String, String) {
    let rest = line.get(10..).unwrap_or("").trim_start();
    let text = |s: &str| s.split_once(['|', '!']).map_or(s, |(_, t)| t).trim().to_string();
    match rest.strip_prefix('@') {
        Some(t) => (t.trim_start().get(..5).unwrap_or("").to_string(), text(t)),
        None => (String::new(), rest.split_once(']').map_or(rest, |(_, t)| t).trim().to_string()),
    }
}

/// The next appointment from now on, today or tomorrow: when (HH:MM, or
/// "tomorrow HH:MM"), and what (Extend Notch shows it).
pub fn next_appointment() -> Option<(String, String)> {
    let data = std::env::var_os("XDG_DATA_HOME").map_or(home().join(".local/share"), PathBuf::from).join("calcurse");
    let dir = if home().join(".calcurse").is_dir() { home().join(".calcurse") } else { data };
    let text = std::fs::read_to_string(dir.join("apts")).ok()?;
    let t = sys::now();
    let today = (t.year + 1900, t.month + 1, t.day);
    let now = format!("{:02}:{:02}", t.hour, t.min);
    let tomorrow = {
        let s = std::time::SystemTime::now() + std::time::Duration::from_secs(86400);
        let n = sys::at(s.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64));
        (n.year + 1900, n.month + 1, n.day)
    };
    let mut v: Vec<(u8, String, String)> = text
        .lines()
        .filter_map(|l| {
            let d = date_of(l)?;
            let (at, what) = event(l);
            // (whole days have no time: they are not "next")
            if at.is_empty() || what.is_empty() {
                return None;
            }
            if d == today && at >= now {
                Some((0, at, what))
            } else if d == tomorrow {
                Some((1, at, what))
            } else {
                None
            }
        })
        .collect();
    v.sort();
    v.into_iter().next().map(|(day, at, what)| (if day == 0 { at } else { format!("tomorrow {}", at) }, what))
}

impl Calendar {
    pub fn new() -> Calendar {
        let t = sys::now();
        let data = std::env::var_os("XDG_DATA_HOME").map_or(home().join(".local/share"), PathBuf::from).join("calcurse");
        let dir = if home().join(".calcurse").is_dir() { home().join(".calcurse") } else { data };
        let mut c = Calendar { y: t.year + 1900, m: t.month + 1, d: t.day, dir, apts: vec![], todo: vec![], seen: None, ask: None, time: String::new(), sel: None };
        c.read();
        c
    }
    fn stamp(&self) -> Option<std::time::SystemTime> {
        ["apts", "todo"].iter().filter_map(|f| std::fs::metadata(self.dir.join(f)).and_then(|m| m.modified()).ok()).max()
    }
    fn read(&mut self) {
        let lines = |f: &str| std::fs::read_to_string(self.dir.join(f)).map_or(vec![], |t| t.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect());
        (self.apts, self.todo) = (lines("apts"), lines("todo"));
        self.seen = self.stamp();
    }
    fn write(&mut self) {
        let _ = std::fs::create_dir_all(&self.dir);
        for (f, l) in [("apts", &self.apts), ("todo", &self.todo)] {
            let new = self.dir.join(format!("{}.new", f));
            let t: String = l.iter().map(|l| format!("{}\n", l)).collect();
            if std::fs::write(&new, t).is_ok() {
                let _ = std::fs::rename(new, self.dir.join(f));
            }
        }
        self.seen = self.stamp();
    }
    fn on_day(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.apts.len()).filter(|i| date_of(&self.apts[*i]) == Some((self.y, self.m, self.d))).collect();
        v.sort_by_key(|i| event(&self.apts[*i]).0);
        v
    }
    fn cell(r: Rect) -> (i32, i32) {
        (((r.w - CAL_W - 30) / 7).max(20), ((r.h - 80) / 6).max(18))
    }
    fn side(r: Rect) -> Rect {
        Rect::new(r.w - CAL_W - 8, 8, CAL_W, r.h - 16)
    }
    /// The lines at the side: rect, to-do?, which one.
    fn rows(&self, r: Rect) -> Vec<(Rect, bool, usize)> {
        let s = Calendar::side(r);
        let half = s.y + s.h * 55 / 100;
        let day = self.on_day().into_iter().enumerate().map(|(i, k)| (Rect::new(s.x + 6, s.y + 58 + i as i32 * 24, s.w - 12, 24), false, k)).filter(|q| q.0.bottom() < half);
        let todo = (0..self.todo.len()).map(|i| (Rect::new(s.x + 6, half + 38 + i as i32 * 24, s.w - 12, 24), true, i)).filter(|q| q.0.bottom() < s.bottom());
        day.chain(todo).collect()
    }
    fn plus(r: Rect) -> [Rect; 3] {
        let s = Calendar::side(r);
        let half = s.y + s.h * 55 / 100;
        [Rect::new(s.right() - 38, s.y + 6, 30, 24), Rect::new(s.right() - 38, half + 6, 30, 24), Rect::new(s.right() - 104, s.y + 6, 62, 24)]
    }
    fn ask_new(&mut self, todo: bool) {
        self.ask = if todo {
            asking("todo", &["--title", "To do", "--ok-label", "Add", "--inputbox", "What has to be done?", "0", "0"])
        } else {
            asking("time", &["--title", "New appointment", "--ok-label", "Next", "--inputbox", "When? For example 14:30, or 9:00-10:30.\\nLeave it empty for the whole day.", "0", "0"])
        };
    }
    fn answers(&mut self) {
        let Some((what, code, text)) = answered(&mut self.ask) else { return };
        let text = text.trim().to_string();
        if code != 0 {
            return;
        }
        match what {
            "time" => {
                let ok = text.is_empty() || times(&text).is_some();
                self.time = text;
                self.ask = if ok {
                    asking("what", &["--title", "New appointment", "--ok-label", "Add", "--inputbox", "What is it?", "0", "0"])
                } else {
                    asking("again", &["--title", "New appointment", "--msgbox", "That is not a time. Write it like 14:30.", "0", "0"])
                };
            }
            "again" => self.ask_new(false),
            "what" if !text.is_empty() => {
                self.read();
                let day = format!("{:02}/{:02}/{:04}", self.m, self.d, self.y);
                self.apts.push(match times(&self.time) {
                    Some((a, b)) => format!("{d} @ {:02}:{:02} -> {d} @ {:02}:{:02} |{}", a / 60, a % 60, b / 60, b % 60, text, d = day),
                    None => format!("{} [1] {}", day, text),
                });
                self.write();
            }
            "todo" if !text.is_empty() => {
                self.read();
                self.todo.push(format!("[5] {}", text));
                self.write();
            }
            _ => {}
        }
    }
    fn remove(&mut self) {
        if let Some((todo, i)) = self.sel.take() {
            let line = if todo { &self.todo } else { &self.apts }.get(i).cloned();
            self.read();
            let v = if todo { &mut self.todo } else { &mut self.apts };
            if let Some(i) = v.iter().position(|l| Some(l) == line.as_ref()) {
                v.remove(i);
                self.write();
            }
        }
    }
}

/// "9:00-10:30" in minutes; an hour when there is no end.
fn times(t: &str) -> Option<(i32, i32)> {
    let one = |s: &str| {
        let (h, m) = s.trim().split_once([':', '.']).unwrap_or((s.trim(), "0"));
        let (h, m): (i32, i32) = (h.parse().ok()?, m.parse().ok()?);
        ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
    };
    match t.split_once(['-', '–']) {
        Some((a, b)) => Some((one(a)?, one(b)?)).filter(|(a, b)| a <= b),
        None => one(t).map(|a| (a, (a + 60).min(24 * 60 - 1))),
    }
}

impl Native for Calendar {
    fn title(&self) -> String {
        "Calendar".into()
    }
    fn size(&self) -> (i32, i32) {
        (760, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let me = Rect::new(0, 0, r.w, r.h);
        let (cw, ch) = Calendar::cell(me);
        button(c, Rect::new(r.x + 10, r.y + 10, 34, 28), "<", l, false);
        button(c, Rect::new(r.x + 10 + 7 * cw - 34, r.y + 10, 34, 28), ">", l, false);
        let name = format!("{} {}", MONTHS[self.m as usize - 1], self.y);
        c.text_big(r.x + 10 + (7 * cw - text_width(&name) * 2) / 2, r.y + 8, &name, l.text, 2);
        let t = sys::now();
        for (i, n) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() {
            c.text_center(Rect::new(r.x + 10 + i as i32 * cw, r.y + 48, cw, 18), n, if i > 4 { l.accent } else { l.dim });
        }
        let first = weekday(self.y, self.m, 1);
        for d in 1..=days(self.y, self.m) {
            let i = first + d - 1;
            let q = Rect::new(r.x + 10 + i % 7 * cw, r.y + 70 + i / 7 * ch, cw - 3, ch - 3);
            let on = d == self.d;
            c.chip(q, if on { l.accent } else { l.line });
            c.chip_in(q, 1, if on { l.accent } else { l.well });
            let today = (self.y, self.m, d) == (t.year + 1900, t.month + 1, t.day);
            let ink = if on { l.on_accent } else if today { l.accent } else { l.text };
            let x = c.text(q.x + 7, q.y + 4, &d.to_string(), ink);
            if today {
                c.fill(Rect::new(q.x + 7, q.y + 20, x - q.x - 8, 2), ink);
            }
            let n = self.apts.iter().filter(|a| date_of(a) == Some((self.y, self.m, d))).count() as i32;
            for k in 0..n.min(4) {
                c.fill(Rect::new(q.right() - 11 - k * 8, q.bottom() - 11, 5, 5), if on { l.on_accent } else { l.accent });
            }
        }
        let s = Calendar::side(me).shift(r.x, r.y);
        well(c, s, l);
        let half = s.y + s.h * 55 / 100;
        c.fill(Rect::new(s.x + 8, half - 2, s.w - 16, 1), mix(l.well, l.dim, 90));
        c.text(s.x + 12, s.y + 9, &format!("{} {}", self.d, MONTHS[self.m as usize - 1]), l.text);
        c.text(s.x + 12, half + 9, "To do", l.text);
        for (q, t) in Calendar::plus(me).iter().zip(["+", "+", "Today"]) {
            button(c, q.shift(r.x, r.y), t, l, false);
        }
        if self.on_day().is_empty() {
            c.text(s.x + 12, s.y + 42, "Nothing planned", l.dim);
        }
        for (q, todo, i) in self.rows(me) {
            let q = q.shift(r.x, r.y);
            let on = self.sel == Some((todo, i));
            if on {
                c.chip(q, l.accent);
            }
            let ink = if on { l.on_accent } else { l.text };
            if todo {
                let (p, t) = self.todo[i].split_once(']').unwrap_or(("", &self.todo[i]));
                let done = p.starts_with("[-");
                let b = Rect::new(q.x + 6, q.y + 5, 14, 14);
                c.chip(b, if on { l.on_accent } else { l.dim });
                c.chip_in(b, 2, l.well);
                if done {
                    c.fill(b.inset(4), l.accent);
                }
                c.text_fit(q.x + 28, q.y + 4, q.w - 34, t.trim(), if done && !on { l.dim } else { ink });
            } else {
                let (at, t) = event(&self.apts[i]);
                c.text(q.x + 6, q.y + 4, if at.is_empty() { "All day" } else { &at }, if on { ink } else { l.dim });
                c.text_fit(q.x + 60, q.y + 4, q.w - 66, &t, ink);
            }
        }
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.answers();
            return used;
        }
        let mut by = 0;
        match k.sym {
            Sym::Left => by = -1,
            Sym::Right => by = 1,
            Sym::Up => by = -7,
            Sym::Down => by = 7,
            Sym::PageUp => month(&mut self.y, &mut self.m, &mut self.d, -1),
            Sym::PageDown => month(&mut self.y, &mut self.m, &mut self.d, 1),
            Sym::Enter | Sym::Char('+' | 'a') => self.ask_new(false),
            Sym::Char('t') => self.ask_new(true),
            Sym::Delete => self.remove(),
            _ => return false,
        }
        self.d += by;
        if self.d < 1 {
            let mut one = 1;
            month(&mut self.y, &mut self.m, &mut one, -1);
            self.d += days(self.y, self.m);
        } else if self.d > days(self.y, self.m) {
            self.d -= days(self.y, self.m);
            let mut one = 1;
            month(&mut self.y, &mut self.m, &mut one, 1);
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        if let Mouse::Wheel(n) = m {
            month(&mut self.y, &mut self.m, &mut self.d, n.signum());
            return true;
        }
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let (cw, ch) = Calendar::cell(r);
        match Calendar::plus(r).iter().position(|q| q.contains(x, y)) {
            Some(2) => {
                let t = sys::now();
                (self.y, self.m, self.d) = (t.year + 1900, t.month + 1, t.day);
                return true;
            }
            Some(i) => {
                self.ask_new(i == 1);
                return true;
            }
            None => {}
        }
        if let Some((q, todo, i)) = self.rows(r).into_iter().find(|q| q.0.contains(x, y)) {
            if todo && x < q.x + 26 {
                // done, or not after all: the priority's sign
                let t = &self.todo[i];
                self.todo[i] = if let Some(rest) = t.strip_prefix("[-") { format!("[{}", rest) } else { t.replacen('[', "[-", 1) };
                self.write();
            } else {
                self.sel = Some((todo, i));
            }
            return true;
        }
        self.sel = None;
        if y < 40 && x < 10 + 7 * cw {
            month(&mut self.y, &mut self.m, &mut self.d, if x < 48 { -1 } else if x > 7 * cw - 28 { 1 } else { 0 });
        } else if x >= 10 && x < 10 + 7 * cw && y >= 70 {
            let n = (y - 70) / ch * 7 + (x - 10) / cw - weekday(self.y, self.m, 1) + 1;
            if (1..=days(self.y, self.m)).contains(&n) {
                self.d = n;
                if m == Mouse::Double {
                    self.ask_new(false);
                }
            }
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.stamp() != self.seen && self.ask.is_none() {
            self.read();
            self.sel = None;
            return true;
        }
        false
    }
    fn paste(&mut self, t: &str) -> bool {
        self.ask.as_mut().is_some_and(|a| a.form.paste(t))
    }
    fn dump(&self) -> String {
        match &self.ask {
            Some(a) => a.form.dump(),
            None => format!("{}-{}-{}\n{}\n--\n{}", self.y, self.m, self.d, self.on_day().iter().map(|i| self.apts[*i].clone()).collect::<Vec<_>>().join("\n"), self.todo.join("\n")),
        }
    }
}

// --- the character map ------------------------------------------------------------------------
pub struct Chars {
    group: usize,
    sel: Option<char>,
    asks: Vec<Ask>,
}

const GROUPS: [(&str, &str); 6] = [
    ("Letters", "ÄÖÜäöüßÀÁÂÃÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕØÙÚÛÝÞàáâãåæçèéêëìíîïðñòóôõøùúûýþÿŁłŒœŠšŽžČčĆćĐđĘęĄąŃńŚśŹźŻżŘřŮůĚěŐőŰű"),
    ("Greek", "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρςστυφχψω"),
    ("Signs", "€£¥¢ƒ§¶©®™°ªº«»“”„‘’‚…–—•·†‡¿¡¹²³¼½¾"),
    ("Maths", "±×÷≈≠≡≤≥∞√∑∏∫∂∆∩∪∈¬∧∨⌂"),
    ("Pictures", "☺☻♥♦♣♠♪♫☼♂♀○●◘◙■□▪▫▲▼◄►◆↑↓←→↕↔"),
    ("Boxes", "─│┌┐└┘├┤┬┴┼═║╔╗╚╝╠╣╦╩╬╒╓╕╖╘╙╛╜╞╟╡╢╤╥╧╨╪╫▀▄█▌▐░▒▓"),
];

impl Chars {
    pub fn new() -> Chars {
        Chars { group: 0, sel: None, asks: vec![] }
    }
    fn place(i: i32, r: Rect) -> Rect {
        let n = ((r.w - 20) / 40).max(1);
        Rect::new((r.w - n * 40) / 2 + i % n * 40, 46 + i / n * 40, 37, 37)
    }
    fn all(group: usize) -> impl Iterator<Item = char> {
        GROUPS[group].1.chars().filter(|c| crate::font::ui().has(*c))
    }
    fn names() -> Vec<&'static str> {
        GROUPS.iter().map(|g| g.0).collect()
    }
}

impl Native for Chars {
    fn title(&self) -> String {
        "Character Map".into()
    }
    fn size(&self) -> (i32, i32) {
        (500, 460)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &Chars::names(), 8, l, |i| i == self.group);
        for (i, ch) in Chars::all(self.group).enumerate() {
            let q = Chars::place(i as i32, r).shift(r.x, r.y);
            let on = self.sel == Some(ch);
            c.chip(q, l.line);
            c.chip_in(q, 2, if on { l.accent } else { l.well });
            let t = ch.to_string();
            c.text_big(q.x + (q.w - 2 * text_width(&t)) / 2, q.y + 4, &t, if on { l.on_accent } else { l.text }, 2);
        }
        let t = match self.sel {
            Some(ch) => format!("{}  is copied: paste it anywhere with Ctrl+V (terminals: Ctrl+Shift+V).", ch),
            None => "Click a character to copy it.".into(),
        };
        c.text_fit(r.x + 12, r.bottom() - 24, r.w - 24, &t, l.dim);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Tab | Sym::Right => self.group = (self.group + 1) % GROUPS.len(),
            Sym::Left => self.group = (self.group + GROUPS.len() - 1) % GROUPS.len(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if m != Mouse::Down(1) {
            return false;
        }
        if let Some(i) = tool_at(&Chars::names(), 8, x, y) {
            self.group = i;
        } else if let Some((_, ch)) = Chars::all(self.group).enumerate().find(|(i, _)| Chars::place(*i as i32, r).contains(x, y)) {
            self.sel = Some(ch);
            self.asks.push(Ask::Clip(ch.to_string()));
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("{} {:?}", GROUPS[self.group].0, self.sel)
    }
}

// --- sound --------------------------------------------------------------------------------------
struct Control {
    name: String,
    /// Volume in percent, if it has one.
    level: Option<i32>,
    on: Option<bool>,
}

/// The mixer's controls, as `amixer scontents` lists them.
fn controls(text: &str) -> Vec<Control> {
    let mut v: Vec<Control> = vec![];
    for l in text.lines() {
        if let Some(n) = l.strip_prefix("Simple mixer control ") {
            v.push(Control { name: n.trim_matches(|c| c == '\'').replace("',", ","), level: None, on: None });
        } else if let Some(c) = v.last_mut() {
            for p in l.split('[').skip(1).filter_map(|p| p.split(']').next()) {
                match p {
                    "on" => c.on = Some(true),
                    "off" => c.on = c.on.or(Some(false)),
                    p => c.level = c.level.or(p.strip_suffix('%').and_then(|p| p.parse().ok())),
                }
            }
        }
    }
    v.retain(|c| c.level.is_some() || c.on.is_some());
    // what one looks for first
    v.sort_by_key(|c| ["Master", "PCM", "Speaker", "Headphone", "Mic", "Capture"].iter().position(|n| c.name.starts_with(n)).unwrap_or(9));
    v
}

pub struct Sound {
    list: Vec<Control>,
    looked: Instant,
    got: Option<Receiver<Vec<Control>>>,
    drag: Option<usize>,
    top: i32,
    asked: bool,
}

impl Sound {
    pub fn new() -> Sound {
        Sound { list: vec![], looked: Instant::now(), got: None, drag: None, top: 0, asked: false }
    }
    fn row(i: i32) -> Rect {
        Rect::new(12, 48 + i * 44, 0, 40)
    }
    fn set(&mut self, i: usize, v: &str) {
        // amixer wants 'Name',index
        let n = &self.list[i].name;
        let id = match n.rsplit_once(',') { Some((a, b)) if b.chars().all(|c| c.is_ascii_digit()) => format!("'{}',{}", a, b), _ => n.clone() };
        let _ = sys::quiet(&["amixer", "-q", "sset", &id, v], &[]);
        self.looked = Instant::now();
    }
    fn slide(&mut self, i: usize, x: i32, r: Rect) {
        let w = r.w - 150 - 120;
        let v = ((x - 150) * 100 / w.max(1)).clamp(0, 100);
        if self.list[i].level.is_some() && self.list[i].level != Some(v) {
            self.list[i].level = Some(v);
            self.set(i, &format!("{}%", v));
        }
    }
}

impl Native for Sound {
    fn title(&self) -> String {
        "Sound".into()
    }
    fn size(&self) -> (i32, i32) {
        (520, 330)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text_big(r.x + 12, r.y + 8, "Sound", l.text, 2);
        if self.list.is_empty() {
            c.text(r.x + 12, r.y + 54, if self.asked { "There is no sound card, or it has nothing to set." } else { "Looking…" }, l.dim);
        }
        let old = c.push_clip(Rect::new(r.x, r.y + 44, r.w, r.h - 44));
        for (i, k) in self.list.iter().enumerate() {
            let y = r.y + Sound::row(i as i32 - self.top).y;
            c.text_fit(r.x + 12, y + 10, 130, &k.name, l.text);
            if let Some(v) = k.level {
                let w = r.w - 150 - 120;
                let t = Rect::new(r.x + 150, y + 14, w, 8);
                c.chip(t, l.line);
                c.fill(Rect::new(t.x + 2, t.y + 2, (w - 4) * v / 100, 4), if k.on == Some(false) { l.dim } else { l.accent });
                let h = Rect::new(t.x + (w - 12) * v / 100, y + 7, 12, 22);
                c.chip(h, l.line);
                c.chip_in(h, 2, l.text);
                c.text(r.right() - 112, y + 10, &format!("{}%", v), l.dim);
            }
            if let Some(on) = k.on {
                button(c, Rect::new(r.right() - 66, y + 5, 54, 26), if on { "On" } else { "Off" }, l, on);
            }
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(r.right() - 6, r.y + 46, 5, r.h - 50), self.top, (r.h - 50) / 44, self.list.len() as i32, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let Some(v) = self.list.first().and_then(|c| c.level) else { return false };
        match k.sym {
            Sym::Left | Sym::Right => {
                let v = (v + if k.sym == Sym::Left { -5 } else { 5 }).clamp(0, 100);
                self.list[0].level = Some(v);
                self.set(0, &format!("{}%", v));
            }
            Sym::Char('m') => self.set(0, "toggle"),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double => {
                let i = ((y - 48).div_euclid(44) + self.top) as usize;
                if y < 48 || i >= self.list.len() {
                    return false;
                }
                if x > r.w - 70 {
                    if let Some(on) = self.list[i].on {
                        self.list[i].on = Some(!on);
                        self.set(i, "toggle");
                    }
                } else if x > 140 && x < r.w - 114 {
                    self.drag = Some(i);
                    self.slide(i, x, r);
                }
            }
            Mouse::Move if self.drag.is_some() => self.slide(self.drag.unwrap_or(0), x, r),
            Mouse::Up(_) => self.drag = None,
            Mouse::Wheel(n) => self.top = (self.top + n.signum()).clamp(0, (self.list.len() as i32 - (r.h - 50) / 44).max(0)),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if let Some(v) = self.got.as_ref().and_then(|g| g.try_recv().ok()) {
            self.got = None;
            self.asked = true;
            if self.drag.is_none() {
                self.list = v;
            }
            return true;
        }
        if self.got.is_none() && self.drag.is_none() && (!self.asked || self.looked.elapsed() > Duration::from_secs(2)) {
            self.looked = Instant::now();
            let (tx, rx) = channel();
            self.got = Some(rx);
            std::thread::spawn(move || {
                let o = Command::new("amixer").arg("scontents").stdin(Stdio::null()).stderr(Stdio::null()).output();
                tx.send(o.map_or(vec![], |o| controls(&String::from_utf8_lossy(&o.stdout))))
            });
        }
        false
    }
}

// --- music ----------------------------------------------------------------------------------------
const RATE: usize = 44100;
const BANDS: usize = 32;
const SONGS: [&str; 9] = ["mp3", "ogg", "oga", "flac", "wav", "m4a", "opus", "aac", "wma"];

/// One song being played: ffmpeg decodes it, aplay plays it, and the same
/// samples move the bars.
pub struct Playing {
    children: Vec<Child>,
    stop: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    /// (as wide as a pointer: the first Raspberry Pis have no 64-bit atomics)
    pub frames: Arc<AtomicUsize>,
    pub ended: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    offset: f64,
    /// 1.5: faster than it was spoken, in the same voice.
    speed: f64,
}

impl Playing {
    /// `part`: only this much, from there (a piece of music on a CD).
    fn start(path: &Path, at: f64, part: Option<(f64, f64)>) -> std::io::Result<Playing> {
        Playing::faster(path, at, part, 1.0)
    }
    pub fn faster(path: &Path, at: f64, part: Option<(f64, f64)>, speed: f64) -> std::io::Result<Playing> {
        let mut dec = Command::new("ffmpeg");
        dec.args(["-loglevel", "quiet"]);
        if let Some((from, long)) = part {
            // (as it comes: repairing scratches makes old drives stutter)
            dec.args(["-f", "libcdio", "-paranoia_mode", "disable", "-ss", &format!("{:.2}", from + at), "-t", &format!("{:.2}", (long - at).max(0.1))]);
        } else {
            dec.args(["-ss", &format!("{:.2}", at)]);
        }
        dec.arg("-i").arg(path);
        if speed != 1.0 {
            dec.args(["-af", &format!("atempo={:.2}", speed)]);
        }
        let mut dec = dec
            .args(["-vn", "-f", "s16le", "-ac", "2", "-ar", "44100", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut out = Command::new("aplay")
            .args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", "44100", "--buffer-time=250000", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .inspect_err(|_| {
                let _ = dec.kill();
                let _ = dec.wait();
            })?;
        let (Some(mut from), Some(mut to)) = (dec.stdout.take(), out.stdin.take()) else { return Err(std::io::ErrorKind::Other.into()) };
        let p = Playing {
            children: vec![dec, out],
            stop: Default::default(),
            pause: Default::default(),
            frames: Default::default(),
            ended: Default::default(),
            samples: Arc::new(Mutex::new(vec![0.0; 1024])),
            offset: at,
            speed,
        };
        let (stop, pause, frames, ended, samples) = (p.stop.clone(), p.pause.clone(), p.frames.clone(), p.ended.clone(), p.samples.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while !stop.load(Relaxed) {
                if pause.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
                let mut n = 0;
                while n < buf.len() {
                    match from.read(&mut buf[n..]) {
                        Ok(k) if k > 0 => n += k,
                        _ => break,
                    }
                }
                if n == 0 || to.write_all(&buf[..n]).is_err() {
                    break;
                }
                frames.fetch_add(n / 4, Relaxed);
                if let Ok(mut s) = samples.lock() {
                    let s16 = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]) as f32;
                    s.extend(buf[..n].chunks_exact(8).map(|f| (s16(f) + s16(&f[2..])) / 65536.0));
                    let cut = s.len() - 1024;
                    s.drain(..cut);
                }
            }
            drop(to);
            // what aplay still holds is heard first
            std::thread::sleep(Duration::from_millis(if stop.load(Relaxed) { 0 } else { 300 }));
            ended.store(true, Relaxed);
        });
        Ok(p)
    }
    pub fn time(&self) -> f64 {
        self.offset + self.frames.load(Relaxed) as f64 / RATE as f64 * self.speed
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        for c in &mut self.children {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// How loud each of the pitch ranges is (one tone at a time, after Goertzel).
fn spectrum(s: &[f32]) -> [f32; BANDS] {
    std::array::from_fn(|i| {
        let f = 60.0 * (150.0f32).powf(i as f32 / (BANDS - 1) as f32);
        let k = 2.0 * (2.0 * std::f32::consts::PI * f / (RATE as f32 / 2.0)).cos();
        let (mut a, mut b) = (0.0f32, 0.0f32);
        for x in s {
            (a, b) = (x + k * a - b, a);
        }
        // (treble is always quieter)
        ((a * a + b * b - k * a * b).max(0.0).sqrt() / s.len().max(1) as f32) * (1.0 + i as f32 * 0.25)
    })
}

struct Song {
    path: PathBuf,
    title: String,
    seconds: f64,
    /// Where it begins, if it is one of many on a CD.
    from: Option<f64>,
}

/// Its name and length, from ffprobe.
pub fn probe(p: &Path) -> (Option<String>, f64) {
    let o = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration:format_tags=title,artist", "-of", "default=noprint_wrappers=1"]).arg(p).stdin(Stdio::null()).stderr(Stdio::null()).output();
    let t = o.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
    let get = |k: &str| t.lines().filter_map(|l| l.split_once('=')).find(|(n, _)| n.trim_start_matches("TAG:").eq_ignore_ascii_case(k)).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty());
    let title = get("title").map(|t| get("artist").map_or(t.clone(), |a| format!("{} - {}", t, a)));
    (title, get("duration").and_then(|d| d.parse().ok()).unwrap_or(0.0))
}

fn songs(p: &Path, out: &mut Vec<PathBuf>) {
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase());
    if p.is_dir() {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
        v.sort();
        v.iter().for_each(|p| if out.len() < 5000 && (p.is_dir() || ext(p).is_some_and(|e| SONGS.contains(&e.as_str()))) { songs(p, out) });
    } else if ext(p).is_some_and(|e| e.starts_with("m3u")) {
        let t = std::fs::read(p).map_or(String::new(), |t| String::from_utf8_lossy(&t).into_owned());
        let dir = p.parent().unwrap_or(Path::new("/"));
        out.extend(t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| dir.join(l)).filter(|p| p.is_file()));
    } else if p.is_file() {
        out.push(p.to_path_buf());
    }
}

pub struct Music {
    list: Vec<Song>,
    news: Option<Receiver<(usize, Option<String>, f64)>>,
    playing: Option<Playing>,
    now: Option<usize>,
    sel: usize,
    top: usize,
    shuffle: bool,
    repeat: bool,
    bars: [f32; BANDS],
    peaks: [f32; BANDS],
    error: String,
    seed: u32,
    rows: usize,
    from: Option<PathBuf>,
    reading: Option<Receiver<Vec<(String, f64, f64)>>>,
}

impl Music {
    pub fn new(path: Option<&Path>) -> Music {
        if let Some(cd) = path.filter(|p| crate::drives::is_cd(p)) {
            return Music::cd(cd);
        }
        let mut v = vec![];
        songs(&path.map_or(home().join("Music"), Path::to_path_buf), &mut v);
        let (tx, rx) = channel();
        let jobs = v.clone();
        std::thread::spawn(move || {
            for (i, p) in jobs.iter().enumerate() {
                let (t, s) = probe(p);
                if tx.send((i, t, s)).is_err() {
                    break;
                }
            }
        });
        let list: Vec<Song> = v.into_iter().map(|p| Song { title: p.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned()), path: p, seconds: 0.0, from: None }).collect();
        let mut m = Music {
            list,
            news: Some(rx),
            playing: None,
            now: None,
            sel: 0,
            top: 0,
            shuffle: false,
            repeat: false,
            bars: [0.0; BANDS],
            peaks: [0.0; BANDS],
            error: String::new(),
            seed: sys::now().sec as u32 * 7919 + std::process::id(),
            rows: 1,
            from: path.map(Path::to_path_buf),
            reading: None,
        };
        if path.is_some_and(|p| !p.is_dir()) {
            m.play(0, 0.0);
        }
        m
    }
    /// The CD in the drive. (Reading what is on it takes some seconds.)
    fn cd(path: &Path) -> Music {
        let mut m = Music::new(Some(Path::new("/nonexistent")));
        (m.list, m.news, m.from) = (vec![], None, Some(path.to_path_buf()));
        m.error = "Reading the CD…".into();
        let (tx, rx) = channel();
        let p = path.to_path_buf();
        std::thread::spawn(move || tx.send(crate::drives::tracks(&p)));
        m.reading = Some(rx);
        m
    }
    fn play(&mut self, i: usize, at: f64) {
        self.playing = None;
        let Some(s) = self.list.get(i) else { return };
        self.error.clear();
        match Playing::start(&s.path, at, s.from.map(|f| (f, s.seconds))) {
            Ok(p) => {
                self.playing = Some(p);
                self.now = Some(i);
            }
            Err(_) => self.error = "Playing music needs ffmpeg and aplay.".into(),
        }
    }
    fn go(&mut self, by: i32) {
        let n = self.list.len() as i32;
        if n == 0 {
            return;
        }
        let i = self.now.map_or(self.sel as i32, |i| i as i32 + by);
        let i = if self.shuffle && by > 0 {
            self.seed = self.seed.wrapping_mul(1103515245).wrapping_add(12345);
            (self.seed >> 8) as i32 % n
        } else {
            i
        };
        if (0..n).contains(&i) || self.repeat {
            let i = i.rem_euclid(n) as usize;
            self.sel = i;
            self.see();
            self.play(i, 0.0);
        } else {
            self.playing = None;
        }
    }
    fn toggle(&mut self) {
        match &self.playing {
            Some(p) => {
                p.pause.fetch_xor(true, Relaxed);
            }
            None => self.play(self.sel, 0.0),
        }
    }
    fn seek(&mut self, to: f64) {
        if let Some(i) = self.now {
            let most = (self.list[i].seconds - 1.0).max(0.0);
            self.play(i, to.clamp(0.0, most));
        }
    }
    fn see(&mut self) {
        self.top = self.top.min(self.sel).max((self.sel + 1).saturating_sub(self.rows));
    }
    fn keys(r: Rect) -> [(Rect, &'static str); 5] {
        let y = r.h - 42;
        [(Rect::new(12, y, 44, 32), "|<"), (Rect::new(60, y, 70, 32), "Play"), (Rect::new(134, y, 44, 32), ">|"), (Rect::new(r.w - 172, y + 3, 80, 26), "Shuffle"), (Rect::new(r.w - 88, y + 3, 76, 26), "Repeat")]
    }
    fn line(r: Rect) -> Rect {
        Rect::new(12, r.h - 64, r.w - 24, 14)
    }
    fn body(r: Rect) -> Rect {
        Rect::new(12, 142, r.w - 24, r.h - 142 - 74)
    }
}

fn clock(s: f64) -> String {
    format!("{}:{:02}", s as i64 / 60, s as i64 % 60)
}

impl Native for Music {
    fn title(&self) -> String {
        match (self.now, &self.playing) {
            (Some(i), Some(_)) => self.list[i].title.clone(),
            _ => "Music".into(),
        }
    }
    fn plays(&self) -> Option<bool> {
        (!self.list.is_empty()).then(|| self.playing.as_ref().is_some_and(|p| !p.pause.load(Relaxed)))
    }
    fn media(&mut self, e: Extra) {
        match e {
            // (as on other players: first to its beginning)
            Extra::Before if self.playing.as_ref().is_some_and(|p| p.time() > 3.0) => self.seek(0.0),
            Extra::Before => self.go(-1),
            Extra::Next => self.go(1),
            _ => self.toggle(),
        }
    }
    fn size(&self) -> (i32, i32) {
        (560, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let me = Rect::new(0, 0, r.w, r.h);
        // the bars, of blocks
        let v = Rect::new(r.x + 12, r.y + 12, r.w - 24, 120);
        well(c, v, l);
        let i = v.inset(6);
        let step = i.w / BANDS as i32;
        for (k, (b, p)) in self.bars.iter().zip(&self.peaks).enumerate() {
            let x = i.x + (i.w - step * BANDS as i32) / 2 + k as i32 * step;
            let n = (b * 13.0) as i32;
            for y in 0..n {
                c.fill(Rect::new(x, i.bottom() - 6 - y * 8, step - 2, 6), mix(l.accent, l.glow, (y * 19) as u32));
            }
            let y = (p * 13.0) as i32;
            if y > 0 {
                c.fill(Rect::new(x, i.bottom() - 4 - y * 8, step - 2, 2), l.text);
            }
        }
        let name = if self.error.is_empty() { self.now.filter(|_| self.playing.is_some()).map_or("Choose a song".into(), |i| self.list[i].title.clone()) } else { self.error.clone() };
        let w = text_width(&fit(&name, i.w - 20)) + 16;
        c.chip(Rect::new(i.x + 4, i.y + 2, w, 22), l.line);
        c.text_fit(i.x + 12, i.y + 5, i.w - 20, &name, 0xffffff);

        let b = Music::body(me).shift(r.x, r.y);
        well(c, b, l);
        let b = b.inset(4);
        self.rows = (b.h / 24).max(1) as usize;
        self.top = self.top.min(self.list.len().saturating_sub(self.rows));
        let old = c.push_clip(b);
        for (n, k) in (self.top..self.list.len()).take(self.rows + 1).enumerate() {
            let q = Rect::new(b.x, b.y + n as i32 * 24, b.w - 9, 24);
            let on = k == self.sel;
            if on {
                c.chip(q, l.accent);
            }
            let ink = if on { l.on_accent } else if Some(k) == self.now { l.accent } else { l.text };
            if Some(k) == self.now {
                c.text(q.x + 6, q.y + 4, "♪", ink);
            }
            let s = &self.list[k];
            let t = if s.seconds > 0.0 { clock(s.seconds) } else { String::new() };
            c.text(q.right() - 8 - text_width(&t), q.y + 4, &t, if on { ink } else { l.dim });
            c.text_fit(q.x + 24, q.y + 4, q.w - 84, &s.title, ink);
        }
        if self.list.is_empty() {
            c.text_center(b, "Put songs into the Music folder in your home", l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 7, b.y, 7, b.h), self.top as i32, self.rows as i32, self.list.len() as i32, l);

        let t = Music::line(me).shift(r.x, r.y);
        let (at, all) = match (&self.playing, self.now) { (Some(p), Some(i)) => (p.time(), self.list[i].seconds), _ => (0.0, 0.0) };
        c.chip(t, l.line);
        c.chip_in(t, 2, l.well);
        if all > 0.0 {
            c.fill(Rect::new(t.x + 3, t.y + 3, ((t.w - 6) as f64 * (at / all).min(1.0)) as i32, t.h - 6), l.accent);
        }
        for (q, t) in Music::keys(me) {
            let runs = self.playing.as_ref().is_some_and(|p| !p.pause.load(Relaxed));
            let on = match t { "Play" => true, "Shuffle" => self.shuffle, "Repeat" => self.repeat, _ => false };
            button(c, q.shift(r.x, r.y), if t == "Play" && runs { "Pause" } else { t }, l, on);
        }
        if all > 0.0 {
            c.text(r.x + 192, r.bottom() - 33, &format!("{} / {}", clock(at.min(all)), clock(all)), l.dim);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        let n = self.list.len();
        let at = self.playing.as_ref().map_or(0.0, Playing::time);
        match k.sym {
            Sym::Up => self.sel = self.sel.saturating_sub(1),
            Sym::Down => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            Sym::PageUp => self.sel = self.sel.saturating_sub(self.rows),
            Sym::PageDown => self.sel = (self.sel + self.rows).min(n.saturating_sub(1)),
            Sym::Enter => self.play(self.sel, 0.0),
            Sym::Char(' ') => self.toggle(),
            Sym::Char('n') => self.go(1),
            Sym::Char('p') => self.go(-1),
            Sym::Char('s') => self.shuffle = !self.shuffle,
            Sym::Char('r') => self.repeat = !self.repeat,
            Sym::Left => self.seek(at - 10.0),
            Sym::Right => self.seek(at + 10.0),
            _ => return false,
        }
        self.see();
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top = (self.top as i32 + n).clamp(0, self.list.len().saturating_sub(self.rows) as i32) as usize,
            Mouse::Down(1) | Mouse::Double => {
                let (b, t) = (Music::body(r).inset(4), Music::line(r));
                if b.contains(x, y) {
                    let i = self.top + ((y - b.y) / 24) as usize;
                    if i < self.list.len() {
                        self.sel = i;
                        if m == Mouse::Double {
                            self.play(i, 0.0);
                        }
                    }
                } else if t.contains(x, y) {
                    if let Some(i) = self.now {
                        self.seek(self.list[i].seconds * (x - t.x) as f64 / t.w as f64);
                    }
                } else if let Some((_, k)) = Music::keys(r).into_iter().find(|(q, _)| q.contains(x, y)) {
                    match k {
                        "|<" => self.go(-1),
                        ">|" => self.go(1),
                        "Play" => self.toggle(),
                        "Shuffle" => self.shuffle = !self.shuffle,
                        _ => self.repeat = !self.repeat,
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn open(&mut self, p: &Path) -> bool {
        // (another song or CD, in the same window)
        *self = Music::new(Some(p));
        true
    }
    fn tick(&mut self) -> bool {
        let mut again = false;
        if let Some(v) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.reading = None;
            let path = self.from.clone().unwrap_or_default();
            self.list = v.into_iter().map(|(title, from, seconds)| Song { path: path.clone(), title, seconds, from: Some(from) }).collect();
            if self.list.is_empty() {
                self.error = "The CD could not be read.".into();
            } else {
                self.play(0, 0.0);
            }
            again = true;
        }
        while let Some((i, t, s)) = self.news.as_ref().and_then(|n| n.try_recv().ok()) {
            if let Some(t) = t {
                self.list[i].title = t;
            }
            self.list[i].seconds = s;
            again = true;
        }
        let over = self.playing.as_ref().is_some_and(|p| p.ended.load(Relaxed));
        if over {
            // (nothing at all was heard: no sound card; do not run through the list)
            if self.playing.as_ref().is_some_and(|p| p.frames.load(Relaxed) < RATE as usize) {
                self.error = "The sound could not be played (is there a sound card?)".into();
                self.playing = None;
            } else {
                self.go(1);
            }
            again = true;
        }
        let mut now = [0.0; BANDS];
        if let Some(p) = self.playing.as_ref().filter(|p| !p.pause.load(Relaxed)) {
            if let Ok(s) = p.samples.lock() {
                now = spectrum(&s[512..]);
            }
        }
        for i in 0..BANDS {
            let v = (now[i] * 9.0).sqrt().min(1.0);
            let old = self.bars[i];
            self.bars[i] = if v > old { v } else { (old - 0.07).max(v) };
            self.peaks[i] = (self.peaks[i] - 0.02).max(self.bars[i]);
            again |= old > 0.0 || self.bars[i] > 0.0 || self.peaks[i] > 0.01;
        }
        again
    }
    fn lively(&self) -> bool {
        self.playing.is_some() || self.reading.is_some()
    }
    fn shows(&self) -> Option<PathBuf> {
        self.from.clone()
    }
    fn dump(&self) -> String {
        format!("{}\n{}\n{}", self.title(), self.error, self.list.iter().map(|s| s.title.clone()).collect::<Vec<_>>().join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(n: &mut dyn Native, s: &str) {
        for k in s.split_whitespace() {
            n.key(&Key::parse(k).unwrap());
        }
    }

    #[test]
    fn sums() {
        for (t, v) in [
            ("1+2*3", "7"), ("(1+2)×3", "9"), ("2^3^2", "512"), ("-2^2", "-4"), ("10/4", "2.5"), ("0.1+0.2", "0.3"), ("2(3+4)", "14"), ("5!", "120"), ("50%", "0.5"), ("√(16", "4"), ("sin(30)", "0.5"),
            ("2pi", "6.28318530718"), ("1,5*2", "3"), ("ans+1", "8"), ("1/3", "0.333333333333"), ("1.5e3", "1500"), ("10^20", "1e20"), ("3²", "9"), ("100000*100000", "10000000000"), ("2^-1", "0.5"),
        ] {
            assert_eq!(calculate(t, 7.0, true).map(number).as_deref(), Some(v), "{}", t);
        }
        for t in ["1+", "1/0", "foo(1)", "(", "1 2", "", "3.5!"] {
            assert_eq!(calculate(t, 0.0, true), None, "{}", t);
        }
    }

    #[test]
    fn the_calculator_goes_on_with_its_answer() {
        let mut c = Calc::new();
        keys(&mut c, "6 * 7 enter + 1 enter");
        assert_eq!(c.tape, [("6×7".to_string(), "42".to_string()), ("ans+1".into(), "43".into())]);
        keys(&mut c, "5 enter");
        assert_eq!(c.last, 5.0);
        let r = Rect::new(0, 0, 374, 390);
        for b in ["9", "÷", "2", "="] {
            let q = Calc::pad(PAD.iter().position(|p| *p == b).unwrap() as i32, r);
            c.mouse(Mouse::Down(1), q.x + 3, q.y + 3, r);
        }
        assert_eq!(c.last, 4.5);
    }

    #[test]
    fn the_editor_saves_and_asks_first() {
        let d = std::env::temp_dir().join(format!("mb-edit-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.txt");
        std::fs::write(&f, "one\r\ntwo\r\n").unwrap();
        let mut e = Editor::new(Some(&f));
        assert!(e.closing());
        keys(&mut e, "end !");
        assert!(!e.closing() && e.ask.is_some());
        let mut c = Canvas::new(700, 400);
        e.draw(&mut c, Rect::new(0, 0, 700, 400), &crate::look::LOOKS[0]);
        keys(&mut e, "enter");
        assert_eq!(e.asks(), [Ask::Close]);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "one!\r\ntwo\r\n");
        // a new name, over one that exists
        std::fs::write(d.join("b.txt"), "old").unwrap();
        e.ask_name();
        keys(&mut e, "ctrl+a b . t x t enter");
        assert_eq!(e.ask.as_ref().map(|a| a.what), Some("over"));
        keys(&mut e, "left enter");
        assert!(std::fs::read_to_string(d.join("b.txt")).unwrap().starts_with("one!"), "{}", e.dump());
        std::fs::write(d.join("bin"), [0u8, 1, 2]).unwrap();
        assert!(Editor::new(Some(&d.join("bin"))).path.is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn appointments_as_calcurse_writes_them() {
        let d = std::env::temp_dir().join(format!("mb-cal-{}", std::process::id()));
        let mut k = Calendar { y: 2026, m: 12, d: 24, dir: d.clone(), apts: vec![], todo: vec![], seen: None, ask: None, time: String::new(), sel: None };
        keys(&mut k, "enter 9 - 1 0 : 3 0 enter G o enter");
        keys(&mut k, "enter enter E v e enter t B u y enter");
        assert_eq!(std::fs::read_to_string(d.join("apts")).unwrap(), "12/24/2026 @ 09:00 -> 12/24/2026 @ 10:30 |Go\n12/24/2026 [1] Eve\n");
        assert_eq!(std::fs::read_to_string(d.join("todo")).unwrap(), "[5] Buy\n");
        assert_eq!(event(&k.apts[0]), ("09:00".into(), "Go".into()));
        assert_eq!(event(&k.apts[1]), ("".into(), "Eve".into()));
        assert_eq!((times("25:00"), times("8"), times("23:30")), (None, Some((480, 540)), Some((1410, 1439))));
        k.sel = Some((false, 0));
        keys(&mut k, "delete down");
        assert_eq!((k.apts.len(), k.d, k.m), (1, 31, 12));
        keys(&mut k, "right");
        assert_eq!((k.y, k.m, k.d), (2027, 1, 1));
        keys(&mut k, "left");
        assert_eq!((k.y, k.m, k.d), (2026, 12, 31));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn mixer_controls() {
        let t = "Simple mixer control 'Capture',0\n  Capabilities: cvolume\n  Front Left: Capture 20 [50%] [10dB] [off]\nSimple mixer control 'Master',0\n  Mono: Playback 87 [100%] [0.00dB] [on]\nSimple mixer control 'Empty',0\n  Items: a\n";
        let v = controls(t);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].name.as_str(), v[0].level, v[0].on), ("Master,0", Some(100), Some(true)));
        assert_eq!((v[1].level, v[1].on), (Some(50), Some(false)));
    }

    #[test]
    fn a_tone_moves_its_bar() {
        let tone: Vec<f32> = (0..512).map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 22050.0).sin() * 0.5).collect();
        let s = spectrum(&tone);
        let best = (0..BANDS).max_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap();
        assert!((16..=19).contains(&best), "{} {:?}", best, s);
        assert!(spectrum(&[0.0; 512]).iter().all(|v| *v == 0.0));
    }
}
