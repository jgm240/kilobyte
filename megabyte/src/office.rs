//! The spreadsheet, the search for anything, fan control and the typing tutor.
use crate::apps::{answered, asking, draw_tools, tool_at, Asking};
use crate::edit::Field;
use crate::games::Dice;
use crate::gfx::{fit, mix, text_width, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym, ALT, CTRL, SHIFT};
use crate::look::{home, Look};
use crate::natives::{button, scroll_mark, well, Ask, Mouse, Native};
use crate::sys;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const LIB: &str = "/usr/lib/kilobyte";

// --- formulas ------------------------------------------------------------------------------
type At = (usize, usize);

#[derive(Clone, Debug, PartialEq)]
enum Ex {
    Num(f64),
    Text(String),
    Cell(At),
    Range(At, At),
    Call(String, Vec<Ex>),
    Op(&'static str, Box<Ex>, Box<Ex>),
    Neg(Box<Ex>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    None,
    Num(f64),
    Text(String),
    Bad(&'static str),
}

pub fn column(mut c: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            return s;
        }
        c = c / 26 - 1;
    }
}
/// "B12" is row 11, column 1.
fn cell_name(t: &str) -> Option<At> {
    let t = t.replace('$', "").to_uppercase();
    let n = t.find(|c: char| c.is_ascii_digit())?;
    let (a, b) = t.split_at(n);
    if a.is_empty() || a.len() > 2 || !a.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let c = a.bytes().fold(0, |c, b| c * 26 + (b - b'A') as usize + 1) - 1;
    b.parse::<usize>().ok().map(|r| (r, c))
}

struct Parse<'a> {
    t: std::iter::Peekable<std::str::Chars<'a>>,
    /// The first row's number: 1, or 0 in sc's files.
    first: usize,
}

impl Parse<'_> {
    fn space(&mut self) -> Option<char> {
        while self.t.next_if(|c| c.is_whitespace()).is_some() {}
        self.t.peek().copied()
    }
    fn eat(&mut self, c: char) -> bool {
        self.space();
        self.t.next_if_eq(&c).is_some()
    }
    /// A comparison, or sc's  a ? b : c
    fn all(&mut self) -> Option<Ex> {
        let mut a = self.sum()?;
        while let Some(c) = self.space().filter(|c| "=<>!".contains(*c)) {
            self.t.next();
            let op = match (c, self.t.peek().copied()) {
                ('<', Some('=')) => "<=",
                ('<', Some('>')) => "<>",
                ('>', Some('=')) => ">=",
                ('!', Some('=')) => "<>",
                ('<', _) => "<",
                ('>', _) => ">",
                ('=', _) => "=",
                _ => return None,
            };
            if op.len() == 2 {
                self.t.next();
            }
            a = Ex::Op(op, Box::new(a), Box::new(self.sum()?));
        }
        if self.eat('?') {
            let b = self.all()?;
            if !self.eat(':') {
                return None;
            }
            return Some(Ex::Call("IF".into(), vec![a, b, self.all()?]));
        }
        Some(a)
    }
    fn sum(&mut self) -> Option<Ex> {
        let mut a = self.product()?;
        while let Some(c) = self.space().filter(|c| "+-&#".contains(*c)) {
            self.t.next();
            let op = match c { '+' => "+", '-' => "-", _ => "&" };
            a = Ex::Op(op, Box::new(a), Box::new(self.product()?));
        }
        Some(a)
    }
    fn product(&mut self) -> Option<Ex> {
        let mut a = self.power()?;
        while let Some(c) = self.space().filter(|c| "*/%".contains(*c)) {
            self.t.next();
            a = if c == '%' { Ex::Op("/", Box::new(a), Box::new(Ex::Num(100.0))) } else { Ex::Op(if c == '*' { "*" } else { "/" }, Box::new(a), Box::new(self.power()?)) };
        }
        Some(a)
    }
    fn power(&mut self) -> Option<Ex> {
        if self.eat('-') {
            return Some(Ex::Neg(Box::new(self.power()?)));
        }
        self.eat('+');
        let a = self.atom()?;
        if self.eat('^') {
            return Some(Ex::Op("^", Box::new(a), Box::new(self.power()?)));
        }
        Some(a)
    }
    fn word(&mut self, ok: impl Fn(char) -> bool) -> String {
        std::iter::from_fn(|| self.t.next_if(|c| ok(*c))).collect()
    }
    fn atom(&mut self) -> Option<Ex> {
        match self.space()? {
            '(' => {
                self.t.next();
                let v = self.all()?;
                self.eat(')').then_some(v)
            }
            '"' => {
                self.t.next();
                let s = self.word(|c| c != '"');
                self.t.next().map(|_| Ex::Text(s))
            }
            c if c.is_ascii_digit() || c == '.' => self.word(|c| c.is_ascii_digit() || c == '.').parse().ok().map(Ex::Num),
            c if c.is_ascii_alphabetic() || c == '@' || c == '$' => {
                self.t.next_if_eq(&'@');
                let w = self.word(|c| c.is_ascii_alphanumeric() || c == '$' || c == '_');
                if self.eat('(') {
                    let mut v = vec![];
                    while !self.eat(')') {
                        v.push(self.all()?);
                        if !self.eat(',') && !self.eat(';') && self.space()? != ')' {
                            return None;
                        }
                    }
                    return Some(Ex::Call(w.to_uppercase(), v));
                }
                if w.eq_ignore_ascii_case("pi") {
                    return Some(Ex::Num(std::f64::consts::PI));
                }
                let first = self.first;
                let cell = |w: &str| cell_name(w).and_then(|(r, c)| Some((r.checked_sub(first)?, c)));
                let a = cell(&w)?;
                // (a range; but not the : of  x ? A0 : B0, which has spaces)
                if self.t.peek() == Some(&':') {
                    self.t.next();
                    let b = cell(&self.word(|c| c.is_ascii_alphanumeric() || c == '$'))?;
                    return Some(Ex::Range((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))));
                }
                Some(Ex::Cell(a))
            }
            _ => None,
        }
    }
}

fn parse(t: &str, first: usize) -> Option<Ex> {
    let mut p = Parse { t: t.chars().peekable(), first };
    let e = p.all()?;
    p.space().is_none().then_some(e)
}

/// How it is written; for sc: rows from 0, @names, a ? b : c.
fn write(e: &Ex, sc: bool) -> String {
    let name = |(r, c): &At| format!("{}{}", column(*c), r + !sc as usize);
    match e {
        Ex::Num(n) => format!("{}", n),
        Ex::Text(t) => format!("\"{}\"", t),
        Ex::Cell(a) => name(a),
        Ex::Range(a, b) => format!("{}:{}", name(a), name(b)),
        Ex::Neg(a) => format!("-({})", write(a, sc)),
        Ex::Op(o, a, b) => format!("({}{}{})", write(a, sc), match *o { "&" if sc => "#", "<>" if sc => "!=", o => o }, write(b, sc)),
        Ex::Call(f, v) if sc && f == "IF" && v.len() == 3 => format!("({} ? {} : {})", write(&v[0], sc), write(&v[1], sc), write(&v[2], sc)),
        Ex::Call(f, v) => format!("{}({})", if sc { format!("@{}", if f == "AVERAGE" { "avg".into() } else { f.to_lowercase() }) } else { f.clone() }, v.iter().map(|x| write(x, sc)).collect::<Vec<_>>().join(",")),
    }
}

type Cells = BTreeMap<At, String>;

/// What the cells are worth; each is worked out once.
struct Worth<'a> {
    cells: &'a Cells,
    known: RefCell<HashMap<At, Val>>,
}

fn typed(t: &str) -> Val {
    let t = t.trim();
    if t.is_empty() {
        return Val::None;
    }
    let n = t.replace(',', ".");
    match t.strip_suffix('%').and_then(|p| p.trim().replace(',', ".").parse::<f64>().ok()) {
        Some(p) => Val::Num(p / 100.0),
        None => match n.parse::<f64>() {
            Ok(v) if !t.contains(|c: char| c.is_alphabetic()) => Val::Num(v),
            _ => Val::Text(t.to_string()),
        },
    }
}

impl Worth<'_> {
    fn cell(&self, at: At) -> Val {
        if let Some(v) = self.known.borrow().get(&at) {
            return v.clone();
        }
        let Some(t) = self.cells.get(&at) else { return Val::None };
        // (until it is known it stands for a circle)
        self.known.borrow_mut().insert(at, Val::Bad("circle"));
        let v = match t.strip_prefix('=') {
            Some(f) => parse(f, 1).map_or(Val::Bad("formula?"), |e| self.of(&e)),
            None => typed(t),
        };
        self.known.borrow_mut().insert(at, v.clone());
        v
    }
    fn num(&self, e: &Ex) -> Result<f64, Val> {
        match self.of(e) {
            Val::Num(n) => Ok(n),
            Val::None => Ok(0.0),
            Val::Text(_) => Err(Val::Bad("text")),
            b => Err(b),
        }
    }
    /// All the values of the arguments, ranges one by one.
    fn list(&self, v: &[Ex]) -> Result<Vec<Val>, Val> {
        let mut out = vec![];
        for e in v {
            match e {
                Ex::Range(a, b) => {
                    for (at, _) in self.cells.range((a.0, 0)..=(b.0, usize::MAX)).filter(|(at, _)| (a.1..=b.1).contains(&at.1)) {
                        out.push(self.cell(*at));
                    }
                }
                e => out.push(self.of(e)),
            }
        }
        match out.iter().find(|v| matches!(v, Val::Bad(_))) {
            Some(b) => Err(b.clone()),
            None => Ok(out),
        }
    }
    fn of(&self, e: &Ex) -> Val {
        let done = |v: f64| if v.is_finite() { Val::Num(v) } else { Val::Bad("no number") };
        let run = || -> Result<Val, Val> {
            Ok(match e {
                Ex::Num(n) => Val::Num(*n),
                Ex::Text(t) => Val::Text(t.clone()),
                Ex::Cell(a) => self.cell(*a),
                Ex::Range(..) => Val::Bad("a range"),
                Ex::Neg(a) => Val::Num(-self.num(a)?),
                Ex::Op("&", a, b) => Val::Text(show(&self.of(a)) + &show(&self.of(b))),
                Ex::Op(o @ ("=" | "<>" | "<" | ">" | "<=" | ">="), a, b) => {
                    let (a, b) = (self.of(a), self.of(b));
                    if let Some(bad) = [&a, &b].into_iter().find(|v| matches!(v, Val::Bad(_))) {
                        return Err(bad.clone());
                    }
                    let n = |v: &Val| match v { Val::Num(n) => Some(*n), Val::None => Some(0.0), _ => None };
                    let c = match (n(&a), n(&b)) {
                        (Some(a), Some(b)) => a.total_cmp(&b),
                        _ => show(&a).to_lowercase().cmp(&show(&b).to_lowercase()),
                    };
                    Val::Num(match *o { "=" => c.is_eq(), "<>" => c.is_ne(), "<" => c.is_lt(), ">" => c.is_gt(), "<=" => c.is_le(), _ => c.is_ge() } as u8 as f64)
                }
                Ex::Op(o, a, b) => {
                    let (a, b) = (self.num(a)?, self.num(b)?);
                    done(match *o { "+" => a + b, "-" => a - b, "*" => a * b, "/" if b == 0.0 => return Err(Val::Bad("/ by 0")), "/" => a / b, _ => a.powf(b) })
                }
                Ex::Call(f, v) => {
                    let one = || v.first().map_or(Err(Val::Bad("formula?")), |a| self.num(a));
                    let two = |d: f64| v.get(1).map_or(Ok(d), |a| self.num(a));
                    let nums = || self.list(v).map(|l| l.into_iter().filter_map(|v| if let Val::Num(n) = v { Some(n) } else { None }).collect::<Vec<f64>>());
                    match f.as_str() {
                        "SUM" => done(nums()?.iter().sum()),
                        "AVG" | "AVERAGE" => {
                            let n = nums()?;
                            if n.is_empty() { Val::Bad("nothing") } else { done(n.iter().sum::<f64>() / n.len() as f64) }
                        }
                        "MIN" => done(nums()?.into_iter().reduce(f64::min).unwrap_or(0.0)),
                        "MAX" => done(nums()?.into_iter().reduce(f64::max).unwrap_or(0.0)),
                        "COUNT" => Val::Num(nums()?.len() as f64),
                        "PRODUCT" => done(nums()?.iter().product()),
                        "IF" => {
                            if v.len() < 2 {
                                return Err(Val::Bad("formula?"));
                            }
                            match (self.num(&v[0])? != 0.0, v.get(2)) {
                                (true, _) => self.of(&v[1]),
                                (_, Some(e)) => self.of(e),
                                _ => Val::Num(0.0),
                            }
                        }
                        "ROUND" => {
                            let k = 10f64.powf(two(0.0)?);
                            done((one()? * k).round() / k)
                        }
                        "ABS" => done(one()?.abs()),
                        "SQRT" => done(one()?.sqrt()),
                        "INT" | "FLOOR" => done(one()?.floor()),
                        "CEIL" => done(one()?.ceil()),
                        "MOD" => done(one()?.rem_euclid(two(1.0)?)),
                        "POW" | "POWER" => done(one()?.powf(two(1.0)?)),
                        "EXP" => done(one()?.exp()),
                        "LN" => done(one()?.ln()),
                        "LOG" => done(one()?.log10()),
                        "SIN" => done(one()?.sin()),
                        "COS" => done(one()?.cos()),
                        "TAN" => done(one()?.tan()),
                        "PI" => Val::Num(std::f64::consts::PI),
                        _ => Val::Bad("unknown name"),
                    }
                }
            })
        };
        run().unwrap_or_else(|b| b)
    }
}

pub fn show(v: &Val) -> String {
    match v {
        Val::None => String::new(),
        Val::Num(n) => crate::apps::number(*n),
        Val::Text(t) => t.clone(),
        Val::Bad(t) => format!("#{}", t),
    }
}

// --- its files -----------------------------------------------------------------------------
fn read_csv(t: &str, sep: char) -> Cells {
    let mut out = Cells::new();
    let (mut r, mut c, mut cell, mut quoted) = (0, 0, String::new(), false);
    let mut it = t.chars().peekable();
    let mut put = |r, c, s: &mut String| {
        let s = std::mem::take(s);
        if !s.is_empty() {
            out.insert((r, c), s);
        }
    };
    while let Some(ch) = it.next() {
        match ch {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                put(r, c, &mut cell);
                (r, c) = (r + 1, 0);
            }
            ch if ch == sep && !quoted => {
                put(r, c, &mut cell);
                c += 1;
            }
            ch => cell.push(ch),
        }
    }
    put(r, c, &mut cell);
    out
}
fn write_csv(cells: &Cells, sep: char) -> String {
    let rows = cells.keys().map(|k| k.0 + 1).max().unwrap_or(0);
    let mut out = String::new();
    for r in 0..rows {
        let last = cells.range((r, 0)..(r + 1, 0)).map(|(k, _)| k.1).max();
        for c in 0..=last.unwrap_or(0) {
            if c > 0 {
                out.push(sep);
            }
            if let Some(t) = cells.get(&(r, c)) {
                if t.contains([sep, '"', '\n']) { out += &format!("\"{}\"", t.replace('"', "\"\"")) } else { out += t }
            }
        }
        out.push('\n');
    }
    out
}
/// sc's files: what is not understood is kept as it is.
fn read_sc(t: &str) -> (Cells, Vec<String>) {
    let (mut cells, mut other) = (Cells::new(), vec![]);
    for l in t.lines() {
        let mut w = l.splitn(2, ' ');
        let (cmd, rest) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
        let at = rest.split_once('=').and_then(|(n, v)| cell_name(n.trim()).map(|a| (a, v.trim())));
        match (cmd, at) {
            ("let", Some((a, v))) => {
                let t = match (v.parse::<f64>(), parse(v, 0)) {
                    (Ok(_), _) => v.to_string(),
                    (_, Some(e)) => {
                        let t = write(&e, false);
                        format!("={}", t.strip_prefix('(').and_then(|x| x.strip_suffix(')')).filter(|x| parse(x, 1).is_some()).unwrap_or(&t))
                    }
                    _ => format!("={}", v),
                };
                cells.insert(a, t);
            }
            ("label" | "leftstring" | "rightstring", Some((a, v))) => {
                let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
                if !v.is_empty() {
                    cells.insert(a, v.replace("\\\"", "\""));
                }
            }
            _ if l.trim().is_empty() || l.starts_with('#') => {}
            _ => other.push(l.to_string()),
        }
    }
    (cells, other)
}
fn write_sc(cells: &Cells, other: &[String]) -> String {
    let mut out = String::from("# This data file was generated by the Spreadsheet Calculator Improvised (sc-im)\n# You almost certainly shouldn't edit it.\n\n");
    other.iter().for_each(|l| out += &format!("{}\n", l));
    for ((r, c), t) in cells {
        let at = format!("{}{}", column(*c), r);
        out += &match (t.strip_prefix('='), typed(t)) {
            (Some(f), _) => match parse(f, 1) {
                Some(e) => format!("let {} = {}\n", at, write(&e, true)),
                None => format!("leftstring {} = \"{}\"\n", at, t.replace('"', "\\\"")),
            },
            (None, Val::Num(n)) => format!("let {} = {}\n", at, n),
            _ => format!("leftstring {} = \"{}\"\n", at, t.replace('"', "\\\"")),
        };
    }
    out
}

// --- the spreadsheet -----------------------------------------------------------------------
pub struct Sheet {
    cells: Cells,
    other: Vec<String>,
    wide: HashMap<usize, i32>,
    cur: At,
    end: At,
    top: At,
    edit: Option<Field>,
    path: Option<PathBuf>,
    changed: bool,
    undo: Vec<Cells>,
    redo: Vec<Cells>,
    ask: Option<Asking>,
    after: &'static str,
    said: String,
    drag: Option<Option<(usize, i32, i32)>>,
    asks: Vec<Ask>,
}
const SHEET_TOOLS: [&str; 9] = ["New", "Open", "Save", "Save as", "", "Undo", "Redo", "", "Sum"];
const CELL: (i32, i32) = (92, 22);
const HEAD: (i32, i32) = (40, 72);

impl Sheet {
    pub fn new(path: Option<&Path>) -> Sheet {
        let mut s = Sheet {
            cells: Cells::new(),
            other: vec![],
            wide: HashMap::new(),
            cur: (0, 0),
            end: (0, 0),
            top: (0, 0),
            edit: None,
            path: None,
            changed: false,
            undo: vec![],
            redo: vec![],
            ask: None,
            after: "",
            said: String::new(),
            drag: None,
            asks: vec![],
        };
        if let Some(p) = path {
            s.load(p);
        }
        s
    }
    fn office(args: &[&std::ffi::OsStr]) -> Result<(), String> {
        let o = Command::new(format!("{}/kb-office", LIB)).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().lines().last().unwrap_or("").to_string()) }
    }
    fn kind(p: &Path) -> String {
        p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
    }
    fn between() -> PathBuf {
        std::env::temp_dir().join(format!("megabyte-{}-{}.sc", sys::uid(), std::process::id()))
    }
    fn load(&mut self, p: &Path) {
        let asks = std::mem::take(&mut self.asks);
        *self = Sheet { asks, ..Sheet::new(None) };
        self.path = Some(p.to_path_buf());
        if !p.exists() {
            return;
        }
        let kind = Sheet::kind(p);
        let r = match kind.as_str() {
            "xlsx" | "ods" => {
                let t = Sheet::between();
                Sheet::office(&["sheet-to-sc".as_ref(), p.as_ref(), t.as_ref()]).and_then(|_| {
                    let r = std::fs::read(&t).map_err(|e| e.to_string());
                    let _ = std::fs::remove_file(&t);
                    r
                })
            }
            _ => std::fs::read(p).map_err(|e| e.to_string()),
        };
        match r {
            Ok(d) => {
                let t = String::from_utf8_lossy(&d);
                match kind.as_str() {
                    "csv" | "tsv" | "txt" => {
                        let first = t.lines().next().unwrap_or("");
                        let sep = if kind == "tsv" || first.contains('\t') { '\t' } else if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
                        self.cells = read_csv(&t, sep);
                        self.other = vec![sep.to_string()];
                    }
                    _ => (self.cells, self.other) = read_sc(&t),
                }
                if matches!(kind.as_str(), "xlsx" | "ods") {
                    self.said = "The first sheet. Colours and number formats are not kept when you save.".into();
                    self.other.clear();
                }
            }
            Err(e) => {
                self.said = format!("It cannot be opened: {}", e);
                self.path = None;
            }
        }
    }
    fn save(&mut self) {
        let Some(p) = self.path.clone() else { return self.ask_name() };
        let kind = Sheet::kind(&p);
        let r = match kind.as_str() {
            "csv" | "tsv" | "txt" => {
                let sep = self.other.first().and_then(|s| s.chars().next()).filter(|_| self.other.len() == 1 && self.other[0].len() == 1).unwrap_or(if kind == "csv" { ',' } else { '\t' });
                std::fs::write(&p, write_csv(&self.cells, sep)).map_err(|e| e.to_string())
            }
            "xlsx" | "ods" => {
                let t = Sheet::between();
                let old = PathBuf::from(format!("{}~", p.display()));
                if p.exists() {
                    let _ = std::fs::copy(&p, old);
                }
                let r = sys::private(|| std::fs::write(&t, write_sc(&self.cells, &[]))).map_err(|e| e.to_string()).and_then(|_| Sheet::office(&["sc-to-sheet".as_ref(), t.as_ref(), p.as_ref()]));
                let _ = std::fs::remove_file(&t);
                r
            }
            _ => std::fs::write(&p, write_sc(&self.cells, &self.other)).map_err(|e| e.to_string()),
        };
        match r {
            Ok(()) => {
                (self.changed, self.said) = (false, "Saved".into());
                self.go_on();
            }
            Err(e) => self.said = format!("It could not be saved: {}", e),
        }
    }
    fn ask_name(&mut self) {
        let docs = home().join("Documents");
        let _ = std::fs::create_dir_all(&docs);
        let p = self.path.clone().unwrap_or(docs.join("Untitled.csv"));
        self.ask = asking("save", &["--title", "Save as (.csv, .sc, .xlsx or .ods)", "--ok-label", "Save", "--fselect", &p.display().to_string(), "0", "0"]);
        if let Some(a) = &mut self.ask {
            a.form.type_name();
        }
    }
    fn go_on(&mut self) {
        match std::mem::take(&mut self.after) {
            "close" => self.asks.push(Ask::Close),
            "new" => *self = Sheet::new(None),
            "open" => {
                let d = self.path.as_ref().and_then(|p| p.parent()).map_or(home().join("Documents"), Path::to_path_buf);
                self.ask = asking("open", &["--title", "Open", "--ok-label", "Open", "--fselect", &format!("{}/", d.display()), "0", "0"]);
            }
            _ => {}
        }
    }
    fn first_save(&mut self, then: &'static str) {
        self.after = then;
        if !self.changed {
            return self.go_on();
        }
        self.ask = asking("changed", &["--title", "Not saved yet", "--yes-label", "Save", "--extra-button", "--extra-label", "Don't save", "--no-label", "Cancel", "--yesno", &format!("Save the changes to {}?", self.name()), "0", "0"]);
    }
    fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned())
    }
    fn change(&mut self, f: impl FnOnce(&mut Cells)) {
        let before = self.cells.clone();
        f(&mut self.cells);
        if before != self.cells {
            self.undo.push(before);
            self.redo.clear();
            self.changed = true;
            self.said.clear();
        }
    }
    fn marked(&self) -> (At, At) {
        let (a, b) = (self.cur, self.end);
        ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)))
    }
    fn done(&mut self) {
        if let Some(f) = self.edit.take() {
            let (at, t) = (self.cur, f.get().trim().to_string());
            self.change(|c| {
                if t.is_empty() { c.remove(&at); } else { c.insert(at, t); }
            });
        }
    }
    fn go(&mut self, to: (i32, i32), more: bool) {
        self.done();
        let p = if more { self.end } else { self.cur };
        let p = ((p.0 as i32 + to.0).clamp(0, 9998) as usize, (p.1 as i32 + to.1).clamp(0, 701) as usize);
        self.end = p;
        if !more {
            self.cur = p;
        }
    }
    fn w(&self, c: usize) -> i32 {
        self.wide.get(&c).copied().unwrap_or(CELL.0)
    }
    /// The columns in sight: which one, where, how wide.
    fn columns(&self, r: Rect) -> Vec<(usize, i32, i32)> {
        let mut x = HEAD.0;
        (self.top.1..702).map_while(|c| {
            let at = x;
            x += self.w(c);
            (at < r.w).then_some((c, at, self.w(c)))
        }).collect()
    }
    fn see(&mut self, r: Rect) {
        let p = self.end;
        let rows = ((r.h - HEAD.1 - 24) / CELL.1).max(1) as usize;
        self.top.0 = self.top.0.min(p.0).max((p.0 + 1).saturating_sub(rows));
        self.top.1 = self.top.1.min(p.1);
        while self.top.1 < p.1 && self.columns(r).iter().find(|c| c.0 == p.1).is_none_or(|c| c.1 + c.2 > r.w) {
            self.top.1 += 1;
        }
    }
    fn at(&self, r: Rect, x: i32, y: i32) -> At {
        let row = self.top.0 as i32 + (y - HEAD.1).div_euclid(CELL.1);
        let c = self.columns(r).into_iter().rev().find(|c| x >= c.1).map_or(self.top.1, |c| c.0);
        (row.clamp(0, 9998) as usize, c)
    }
    fn tool(&mut self, i: usize) {
        self.done();
        match SHEET_TOOLS[i] {
            "New" => self.first_save("new"),
            "Open" => self.first_save("open"),
            "Save" => self.save(),
            "Save as" => self.ask_name(),
            "Undo" => {
                if let Some(c) = self.undo.pop() {
                    self.redo.push(std::mem::replace(&mut self.cells, c));
                    self.changed = true;
                }
            }
            "Redo" => {
                if let Some(c) = self.redo.pop() {
                    self.undo.push(std::mem::replace(&mut self.cells, c));
                    self.changed = true;
                }
            }
            _ => {
                // the sum of what is marked goes below it; else of the numbers above
                let (a, b) = self.marked();
                let (from, to, at) = if a != b {
                    (a, b, (b.0 + 1, b.1))
                } else {
                    let up = (0..a.0).rev().take_while(|r| self.cells.contains_key(&(*r, a.1))).last();
                    let Some(up) = up else { return self.said = "Mark the numbers first, or stand below them.".into() };
                    ((up, a.1), (a.0 - 1, a.1), a)
                };
                let f = format!("=SUM({}{}:{}{})", column(from.1), from.0 + 1, column(to.1), to.0 + 1);
                self.change(|c| {
                    c.insert(at, f);
                });
                (self.cur, self.end) = (at, at);
            }
        }
    }
    fn answers(&mut self) {
        let Some((what, code, text)) = answered(&mut self.ask) else { return };
        match (what, code) {
            ("save", 0) => {
                let mut p = PathBuf::from(text);
                if p.extension().is_none() {
                    p.set_extension("csv");
                }
                self.path = Some(p);
                self.save();
            }
            ("open", 0) => self.load(&PathBuf::from(text)),
            ("changed", 0) => self.save(),
            ("changed", 3) => {
                self.changed = false;
                self.go_on();
            }
            _ => self.after = "",
        }
    }
}

impl Native for Sheet {
    fn title(&self) -> String {
        format!("{}{}", self.name(), if self.changed { " *" } else { "" })
    }
    fn size(&self) -> (i32, i32) {
        (780, 500)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let me = Rect::new(0, 0, r.w, r.h);
        self.see(me);
        c.fill(r, l.panel);
        draw_tools(c, r, &SHEET_TOOLS, 6, l, |_| false);
        // the cell and what is in it
        let name = format!("{}{}", column(self.cur.1), self.cur.0 + 1);
        crate::words::raw(|| c.text(r.x + 400, r.y + 11, &name, l.accent));
        let f = Rect::new(r.x + 438, r.y + 6, r.w - 448, 26);
        let raw = self.cells.get(&self.cur).cloned().unwrap_or_default();
        match &self.edit {
            Some(e) => e.draw(c, f, l, self.ask.is_none()),
            None => {
                well(c, f, l);
                crate::words::raw(|| c.text_fit(f.x + 8, f.y + 5, f.w - 16, &raw, l.text));
            }
        }
        let worth = Worth { cells: &self.cells, known: RefCell::new(HashMap::new()) };
        let g = Rect::new(r.x, r.y + HEAD.1, r.w, r.h - HEAD.1 - 24);
        c.fill(g, l.well);
        let (a, b) = self.marked();
        let cols = self.columns(me);
        let old = c.push_clip(Rect::new(r.x, r.y + 40, r.w, r.h - 64));
        let line = mix(l.well, l.dim, 55);
        for (k, x, w) in &cols {
            let q = Rect::new(r.x + x, r.y + 48, *w, 24);
            let on = (a.1..=b.1).contains(k);
            c.fill(q, if on { mix(l.panel, l.accent, 90) } else { l.panel });
            c.text_center(q, &column(*k), if on { l.text } else { l.dim });
            c.fill(Rect::new(q.right() - 1, q.y, 1, r.h), line);
        }
        for i in 0..=g.h / CELL.1 {
            let row = self.top.0 + i as usize;
            let y = g.y + i * CELL.1;
            let on = (a.0..=b.0).contains(&row);
            c.fill(Rect::new(r.x, y, HEAD.0, CELL.1), if on { mix(l.panel, l.accent, 90) } else { l.panel });
            c.text_center(Rect::new(r.x, y, HEAD.0 - 2, CELL.1), &(row + 1).to_string(), if on { l.text } else { l.dim });
            c.fill(Rect::new(r.x + HEAD.0, y + CELL.1 - 1, r.w, 1), line);
            for (k, x, w) in &cols {
                let q = Rect::new(r.x + x, y, w - 1, CELL.1 - 1);
                let at = (row, *k);
                if on && (a.1..=b.1).contains(k) && a != b {
                    c.fill(q, mix(l.well, l.accent, 80));
                }
                let v = worth.cell(at);
                let t = fit(&show(&v), w - 9);
                let ink = if matches!(v, Val::Bad(_)) { 0xff6b7a } else { l.text };
                // (numbers to the right)
                let tx = if matches!(v, Val::Num(_)) { q.right() - 5 - text_width(&t) } else { q.x + 5 };
                crate::words::raw(|| c.text(tx, q.y + 3, &t, ink));
                if at == self.cur {
                    c.frame(Rect::new(q.x - 1, q.y - 1, q.w + 2, q.h + 2), 2, l.accent);
                }
            }
        }
        c.set_clip(old);
        let y = r.bottom() - 24;
        c.fill(Rect::new(r.x, y, r.w, 24), l.panel);
        c.fill(Rect::new(r.x, y, r.w, 1), l.line);
        // what is marked, summed up
        let n: Vec<f64> = self.cells.keys().filter(|k| (a.0..=b.0).contains(&k.0) && (a.1..=b.1).contains(&k.1)).filter_map(|k| if let Val::Num(n) = worth.cell(*k) { Some(n) } else { None }).collect();
        let t = if n.len() > 1 { format!("Sum {}    Average {}    Count {}", crate::apps::number(n.iter().sum()), crate::apps::number(n.iter().sum::<f64>() / n.len() as f64), n.len()) } else { String::new() };
        c.text(r.right() - 10 - text_width(&t), y + 5, &t, l.text);
        let s = if self.said.is_empty() { "Type a number, text or a formula: =A1*2, =SUM(A1:A9), =IF(B2>10,\"yes\",\"no\")" } else { &self.said };
        c.text_fit(r.x + 10, y + 5, r.w - 30 - text_width(&t), s, l.dim);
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
        let (ctrl, shift) = (k.mods & CTRL != 0, k.mods & SHIFT != 0);
        match k.sym {
            Sym::Enter if self.edit.is_some() || !shift => self.go((1, 0), false),
            Sym::Tab => self.go((0, if shift { -1 } else { 1 }), false),
            Sym::Up => self.go((-1, 0), shift),
            Sym::Down => self.go((1, 0), shift),
            Sym::PageUp => self.go((-15, 0), shift),
            Sym::PageDown => self.go((15, 0), shift),
            Sym::Esc if self.edit.is_some() => self.edit = None,
            Sym::Char('s') if ctrl => self.tool(2),
            Sym::Char('o') if ctrl => self.tool(1),
            Sym::Char('n') if ctrl => self.tool(0),
            Sym::Char('z') if ctrl => self.tool(5),
            Sym::Char('y') if ctrl => self.tool(6),
            _ if self.edit.is_some() => return self.edit.as_mut().is_some_and(|e| e.key(k)),
            Sym::Left => self.go((0, -1), shift),
            Sym::Right => self.go((0, 1), shift),
            Sym::Home => (self.cur, self.end) = if ctrl { ((0, 0), (0, 0)) } else { ((self.cur.0, 0), (self.cur.0, 0)) },
            Sym::Delete | Sym::Backspace => {
                let (a, b) = self.marked();
                self.change(|c| c.retain(|k, _| !((a.0..=b.0).contains(&k.0) && (a.1..=b.1).contains(&k.1))));
            }
            Sym::F(2) => {
                let mut f = Field::new(self.cells.get(&self.cur).map_or("", |s| s));
                f.all = false;
                self.edit = Some(f);
            }
            Sym::Char(c) if k.mods & (CTRL | ALT) == 0 => {
                let mut f = Field::default();
                f.insert(&c.to_string());
                self.edit = Some(f);
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        match m {
            Mouse::Wheel(n) => {
                self.top.0 = (self.top.0 as i32 + n).clamp(0, 9990) as usize;
                // (the chosen cell comes along, or the view would jump back)
                let rows = ((r.h - HEAD.1 - 24) / CELL.1).max(1) as usize;
                if self.edit.is_none() {
                    let row = self.end.0.clamp(self.top.0, self.top.0 + rows - 1);
                    if row != self.end.0 {
                        (self.cur, self.end) = ((row, self.end.1), (row, self.end.1));
                    }
                }
            }
            Mouse::Down(1) | Mouse::Double if y < 40 => {
                if let Some(i) = tool_at(&SHEET_TOOLS, 6, x, y) {
                    self.tool(i);
                } else if x > 438 {
                    self.key(&Key::plain(Sym::F(2)));
                }
            }
            Mouse::Down(1) if y < HEAD.1 => {
                // the edge of a column can be moved
                self.drag = self.columns(r).into_iter().find(|c| (c.1 + c.2 - x).abs() < 6).map(|c| Some((c.0, x, c.2)));
            }
            Mouse::Down(1) => {
                let at = self.at(r, x, y);
                // while a formula is written, a click puts the cell into it
                if let Some(f) = self.edit.as_mut().filter(|f| f.text.first() == Some(&'=') && f.text.last().is_some_and(|c| "=+-*/(,;:<>&^".contains(*c))) {
                    f.insert(&format!("{}{}", column(at.1), at.0 + 1));
                    return true;
                }
                self.done();
                (self.cur, self.end) = (at, at);
                self.drag = Some(None);
            }
            Mouse::Double => {
                self.key(&Key::plain(Sym::F(2)));
            }
            Mouse::Move => match self.drag {
                Some(None) => self.end = self.at(r, x, y),
                Some(Some((c, from, w))) => {
                    self.wide.insert(c, (w + x - from).clamp(24, 600));
                }
                None => return false,
            },
            Mouse::Up(_) => self.drag = None,
            _ => return false,
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn shows(&self) -> Option<PathBuf> {
        self.path.clone()
    }
    fn closing(&mut self) -> bool {
        self.done();
        if self.changed && self.ask.is_none() {
            self.first_save("close");
        }
        !self.changed
    }
    fn copy(&self) -> Option<String> {
        if let Some(f) = &self.edit {
            return Some(f.get());
        }
        let (a, b) = self.marked();
        Some((a.0..=b.0).map(|r| (a.1..=b.1).map(|c| self.cells.get(&(r, c)).cloned().unwrap_or_default()).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n"))
    }
    fn paste(&mut self, t: &str) -> bool {
        if let Some(a) = &mut self.ask {
            return a.form.paste(t);
        }
        if let Some(f) = &mut self.edit {
            f.insert(t);
            return true;
        }
        let at = self.cur;
        let new = read_csv(t, '\t');
        self.change(|c| c.extend(new.into_iter().map(|((r, k), v)| ((at.0 + r, at.1 + k), v))));
        true
    }
    fn dump(&self) -> String {
        match &self.ask {
            Some(a) => a.form.dump(),
            None => write_csv(&self.cells, ','),
        }
    }
}

// --- find anything ------------------------------------------------------------------------------
#[derive(Clone, Debug)]
struct Thing {
    icon: String,
    title: String,
    detail: String,
    act: Ask,
    words: String,
}
pub struct Find {
    field: Field,
    all: Vec<Thing>,
    news: Receiver<Vec<Thing>>,
    ready: bool,
    inside: Option<Receiver<Vec<Thing>>>,
    /// Files that have the words in them.
    more: Vec<Thing>,
    since: Option<Instant>,
    sel: usize,
    top: usize,
    rows: usize,
    asks: Vec<Ask>,
}

fn thing(icon: &str, title: &str, detail: &str, act: Ask, extra: &str) -> Thing {
    let w = format!("{} {} {}", title, detail, extra).to_lowercase();
    Thing { icon: icon.into(), title: title.into(), detail: detail.into(), act, words: format!("{} {}", w, w.replace('-', "")) }
}

fn walk(dir: &Path, deep: u32, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || ["node_modules", "__pycache__"].contains(&name.as_str()) || out.len() > 30000 {
            continue;
        }
        let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
        out.push(e.path());
        if is_dir && deep > 0 {
            walk(&e.path(), deep - 1, out);
        }
    }
}

fn everything() -> Vec<Thing> {
    let run = |cmd: &str, arg: &str| Command::new(cmd).arg(arg).env("KB_MEGABYTE", "1").stdin(Stdio::null()).stderr(Stdio::null()).output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
    let mut v = vec![];
    let table = run("/usr/bin/kilobyte", "--list-apps") + "\n" + crate::natives::TABLE;
    let own = crate::desk::read_table(crate::natives::TABLE);
    for mut a in crate::desk::read_table(&table) {
        if let Some(o) = crate::natives::instead(&a.id).and_then(|n| own.iter().find(|o| o.id == n)) {
            a.help = o.help.clone();
        }
        let new = !v.iter().any(|t: &Thing| t.title == a.name);
        if new && crate::natives::INSTEAD.iter().all(|(_, n)| *n != a.id) {
            v.push(thing(&a.id, &a.name, &a.help, Ask::Start(a.id.clone()), "program"));
        }
    }
    for l in run(&format!("{}/apps/settings", LIB), "--list").lines() {
        if let [page, name, help] = l.split('\t').collect::<Vec<_>>()[..] {
            let argv = vec!["/usr/bin/kilobyte".to_string(), "--app".into(), "Settings".into(), page.into()];
            v.push(thing("Settings", name, &format!("Settings: {}", help), Ask::Run("Settings".into(), name.into(), argv), page));
        }
    }
    let h = home();
    let mut files = vec![];
    walk(&h, 6, &mut files);
    for p in files {
        let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let at = p.parent().and_then(|d| d.strip_prefix(&h).ok()).map_or(String::new(), |d| format!("Home/{}", d.display()));
        v.push(thing(icons::file_kind(&name, p.is_dir()), &name, at.trim_end_matches('/'), Ask::Open(p, false), ""));
    }
    v
}

impl Find {
    pub fn new() -> Find {
        let (tx, news) = channel();
        std::thread::spawn(move || tx.send(everything()));
        Find { field: Field::default(), all: vec![], news, ready: false, inside: None, more: vec![], since: None, sel: 0, top: 0, rows: 1, asks: vec![] }
    }
    fn found(&self) -> Vec<&Thing> {
        let q = self.field.get().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() {
            return vec![];
        }
        let mut v: Vec<(i32, &Thing)> = self
            .all
            .iter()
            .filter(|t| words.iter().all(|w| t.words.contains(w)))
            .map(|t| {
                let n = t.title.to_lowercase();
                let place = if n == q { 0 } else if n.starts_with(words[0]) { 1 } else if n.split([' ', '-', '_', '.']).any(|p| p.starts_with(words[0])) { 2 } else if words.iter().all(|w| n.contains(w)) { 3 } else { 5 };
                (place * 2 + matches!(t.act, Ask::Open(..)) as i32, t)
            })
            .collect();
        v.sort_by_key(|(p, t)| (*p, t.title.len()));
        v.into_iter().map(|(_, t)| t).take(200).chain(&self.more).collect()
    }
    fn typed(&mut self) {
        (self.sel, self.top) = (0, 0);
        self.more.clear();
        self.inside = None;
        self.since = (self.field.text.len() > 2).then(Instant::now);
    }
    fn open(&mut self) {
        if let Some(a) = self.found().get(self.sel).map(|t| t.act.clone()) {
            self.asks.extend([a, Ask::Close]);
        }
    }
    fn step(&mut self, n: i32) {
        let all = self.found().len();
        self.sel = (self.sel as i32 + n).clamp(0, (all as i32 - 1).max(0)) as usize;
        self.top = self.top.min(self.sel).max((self.sel + 1).saturating_sub(self.rows));
    }
}

impl Native for Find {
    fn title(&self) -> String {
        "Find".into()
    }
    fn size(&self) -> (i32, i32) {
        (580, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        self.field.draw(c, Rect::new(r.x + 12, r.y + 12, r.w - 24, 32), l, true);
        if self.field.text.is_empty() {
            c.text(r.x + 28, r.y + 20, "Programs, settings, files and what is in them", l.dim);
        }
        let b = Rect::new(r.x + 12, r.y + 54, r.w - 24, r.h - 66);
        well(c, b, l);
        let b = b.inset(4);
        self.rows = (b.h / 38).max(1) as usize;
        let v = self.found();
        let old = c.push_clip(b);
        for (i, t) in v.iter().enumerate().skip(self.top).take(self.rows + 1) {
            let q = Rect::new(b.x, b.y + (i - self.top) as i32 * 38, b.w - 9, 38);
            let on = i == self.sel;
            if on {
                c.chip(q, l.accent);
            }
            icons::draw(c, q.x + 6, q.y + 3, 2, &t.icon, "··", "more");
            c.text_fit(q.x + 48, q.y + 3, q.w - 56, &t.title, if on { l.on_accent } else { l.text });
            c.text_fit(q.x + 48, q.y + 20, q.w - 56, &t.detail, if on { mix(l.on_accent, l.accent, 50) } else { l.dim });
        }
        if v.is_empty() {
            c.text_center(b, if !self.ready { "Looking around…" } else if self.field.text.is_empty() { "Type what you look for" } else { "Nothing found" }, l.dim);
        }
        let n = v.len() as i32;
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 7, b.y, 7, b.h), self.top as i32, self.rows as i32, n, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Up => self.step(-1),
            Sym::Down | Sym::Tab => self.step(1),
            Sym::PageUp => self.step(-(self.rows as i32)),
            Sym::PageDown => self.step(self.rows as i32),
            Sym::Enter => self.open(),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => {
                let used = self.field.key(k);
                if used && matches!(k.sym, Sym::Char(_) | Sym::Backspace | Sym::Delete) {
                    self.typed();
                }
                return used;
            }
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top = (self.top as i32 + n.signum()).clamp(0, self.found().len().saturating_sub(self.rows) as i32) as usize,
            Mouse::Down(1) if y > 58 => {
                let i = self.top + ((y - 58) / 38) as usize;
                if i < self.found().len() {
                    self.sel = i;
                    self.open();
                }
            }
            Mouse::Down(1) => self.field.click(x - 12, r.w - 24),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if let Ok(v) = self.news.try_recv() {
            (self.all, self.ready) = (v, true);
            return true;
        }
        if let Some(v) = self.inside.as_ref().and_then(|i| i.try_recv().ok()) {
            (self.more, self.inside) = (v, None);
            return true;
        }
        // a moment after the last letter: look into the files, too
        if self.ready && self.since.is_some_and(|s| s.elapsed() > Duration::from_millis(400)) {
            self.since = None;
            let (tx, rx) = channel();
            self.inside = Some(rx);
            let q = self.field.get().to_lowercase();
            let had: Vec<PathBuf> = self.found().iter().filter_map(|t| if let Ask::Open(p, _) = &t.act { Some(p.clone()) } else { None }).collect();
            let files: Vec<Thing> = self.all.iter().filter(|t| matches!(&t.act, Ask::Open(p, _) if !had.contains(p) && matches!(p.extension().and_then(|e| e.to_str()), Some("txt" | "md" | "csv" | "sc" | "html" | "conf" | "sh" | "py" | "log" | "note")))).cloned().collect();
            std::thread::spawn(move || {
                let mut out = vec![];
                for mut t in files {
                    let Ask::Open(p, _) = &t.act else { continue };
                    if std::fs::metadata(p).map_or(true, |m| m.len() > 1 << 20) {
                        continue;
                    }
                    let text = std::fs::read(p).map_or(String::new(), |d| String::from_utf8_lossy(&d).into_owned());
                    if let Some(l) = text.lines().find(|l| l.to_lowercase().contains(&q)) {
                        t.detail = format!("{}: {}", t.detail, l.trim());
                        out.push(t);
                    }
                    if out.len() >= 50 {
                        break;
                    }
                }
                tx.send(out)
            });
        }
        false
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        self.field.insert(t);
        self.typed();
        true
    }
    fn dump(&self) -> String {
        format!("{} {}\n{}", self.field.get(), self.ready, self.found().iter().map(|t| format!("{} | {}", t.title, t.detail)).collect::<Vec<_>>().join("\n"))
    }
}

// --- fan control ---------------------------------------------------------------------------------
#[derive(Default)]
struct Cooling {
    mode: String,
    temps: Vec<(String, f32, bool)>,
    fans: Vec<(String, String, i32, bool)>,
}
/// What `fan.py status` and `fan.py mode` say.
fn cooling(t: &str, mode: &str) -> Cooling {
    let mut c = Cooling { mode: mode.trim().into(), ..Default::default() };
    for l in t.lines().skip(1) {
        let Some((name, rest)) = l.trim().rsplit_once("   ").map(|(a, b)| (a.trim(), b.trim())).or_else(|| l.char_indices().nth(43).map(|(i, _)| (l[..i].trim(), l[i..].trim()))) else { continue };
        if let Some((n, _)) = rest.split_once(" °C") {
            c.temps.push((name.into(), n.trim().parse().unwrap_or(0.0), rest.contains("processor")));
        } else if rest.contains("rpm") || rest.contains('%') || rest.starts_with('-') {
            let pct = rest.split_whitespace().find_map(|w| w.strip_suffix('%')).and_then(|p| p.parse().ok()).unwrap_or(-1);
            let rpm = rest.split_once(" rpm").map_or("-".into(), |(n, _)| format!("{} rpm", n));
            c.fans.push((name.into(), rpm, pct, !rest.contains("cannot be set")));
        }
    }
    c
}
pub struct Fans {
    now: Cooling,
    got: Option<Receiver<Cooling>>,
    next: Instant,
    past: Vec<f32>,
    said: String,
    done: Option<Receiver<String>>,
    turn: f32,
    asked: bool,
}
const MODES: [(&str, &str); 5] = [("auto", "Automatic"), ("quiet", "Quiet"), ("normal", "Normal"), ("cool", "Cool"), ("full", "Full")];

impl Fans {
    pub fn new() -> Fans {
        Fans { now: Cooling::default(), got: None, next: Instant::now(), past: vec![], said: String::new(), done: None, turn: 0.0, asked: false }
    }
    fn set(&mut self, m: String) {
        self.now.mode = m.clone();
        let (tx, rx) = channel();
        self.done = Some(rx);
        std::thread::spawn(move || {
            let o = Command::new("sudo").args(["-n", &format!("{}/kb-root", LIB), "fan", &m]).stdin(Stdio::null()).output();
            tx.send(match o {
                Ok(o) if o.status.success() => String::new(),
                Ok(o) => format!("It could not be set: {}", String::from_utf8_lossy(&o.stderr).trim().lines().last().unwrap_or("")),
                Err(e) => e.to_string(),
            })
        });
        self.next = Instant::now() + Duration::from_secs(1);
    }
    fn search(r: Rect) -> Rect {
        Rect::new(r.x + r.w / 2 + 6, r.y + 240, 180, 28)
    }
    fn line(r: Rect) -> Rect {
        Rect::new(110, 58, r.w - 190, 20)
    }
}

impl Native for Fans {
    fn title(&self) -> String {
        "Fan Control".into()
    }
    fn size(&self) -> (i32, i32) {
        (560, 420)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let names: Vec<&str> = MODES.iter().map(|m| m.1).collect();
        draw_tools(c, r, &names, 10, l, |i| MODES[i].0 == self.now.mode);
        let fixed = self.now.mode.parse::<i32>().ok();
        c.text(r.x + 12, r.y + 60, "Always at", l.text);
        let t = Fans::line(r).shift(r.x, r.y);
        crate::natives::meter(c, t, fixed.unwrap_or(0), 100, l);
        c.text(t.right() + 10, t.y + 3, &fixed.map_or("off".into(), |f| format!("{}%", f)), l.dim);
        // the temperature of the last minutes
        let g = Rect::new(r.x + 12, r.y + 94, r.w - 24, 110);
        well(c, g, l);
        let i = g.inset(4);
        for k in [40, 60, 80] {
            let y = i.bottom() - (k - 20) * i.h / 80;
            c.dither(Rect::new(i.x, y, i.w, 1), l.dim, 8);
            c.text(i.right() - 24, y - 14, &k.to_string(), l.dim);
        }
        for (k, v) in self.past.iter().rev().enumerate().take((i.w / 6) as usize) {
            let h = ((*v as i32 - 20) * i.h / 80).clamp(2, i.h);
            let hot = ((*v - 45.0) * 7.0).clamp(0.0, 255.0) as u32;
            c.fill(Rect::new(i.right() - 6 - k as i32 * 6, i.bottom() - h, 4, h), mix(l.accent, 0xff4050, hot));
        }
        let mut y = g.bottom() + 12;
        for (n, v, cpu) in &self.now.temps {
            if y > r.bottom() - 40 {
                break;
            }
            c.text_fit(r.x + 14, y, r.w / 2 - 80, n, if *cpu { l.text } else { l.dim });
            let t = format!("{:.0} °C", v);
            c.text(r.x + r.w / 2 - 20 - text_width(&t), y, &t, if *v > 80.0 { 0xff5a6a } else { l.text });
            y += 20;
        }
        let mut y = g.bottom() + 12;
        let x = r.x + r.w / 2 + 6;
        for (n, rpm, pct, can) in &self.now.fans {
            // a fan that turns
            let (cx, cy) = (x + 14, y + 14);
            c.round(Rect::new(x, y, 28, 28), 14, l.line);
            for k in 0..3 {
                let a = self.turn + k as f32 * 2.094;
                for d in 3..12 {
                    c.fill(Rect::new(cx + (a.cos() * d as f32) as i32 - 2, cy + (a.sin() * d as f32) as i32 - 2, 4, 4), l.accent);
                }
            }
            c.text_fit(x + 38, y - 1, r.right() - x - 48, n, l.text);
            let t = format!("{}{}{}", rpm, if *pct >= 0 { format!("   {}%", pct) } else { String::new() }, if *can { "" } else { "   (cannot be set)" });
            c.text_fit(x + 38, y + 14, r.right() - x - 48, &t, l.dim);
            y += 36;
        }
        if self.now.fans.is_empty() {
            c.text(x, y, if self.asked { "No fans were found." } else { "Looking…" }, l.dim);
            if self.asked {
                button(c, Fans::search(r), "Look for the fan chips", l, false);
            }
        }
        c.text_fit(r.x + 12, r.bottom() - 22, r.w - 24, &self.said, l.accent);
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let names: Vec<&str> = MODES.iter().map(|m| m.1).collect();
        let t = Fans::line(r);
        if let Some(i) = tool_at(&names, 10, x, y) {
            self.set(MODES[i].0.into());
        } else if self.asked && self.now.fans.is_empty() && Fans::search(r).contains(x, y) {
            self.said = "Looking for fan chips…".into();
            let mode = self.now.mode.clone();
            self.set("detect".into());
            self.now.mode = mode;
        } else if t.contains(x, y) {
            self.set((((x - t.x) * 100 / t.w + 2) / 5 * 5).clamp(10, 100).to_string());
        }
        true
    }
    fn tick(&mut self) -> bool {
        if let Some(e) = self.done.as_ref().and_then(|d| d.try_recv().ok()) {
            let looked = self.said.starts_with("Looking");
            self.done = None;
            self.said = if e.is_empty() && looked { "If the computer has a fan chip that Linux can use, its fans are in the list now.".into() } else { e };
        }
        if let Some(n) = self.got.as_ref().and_then(|g| g.try_recv().ok()) {
            self.got = None;
            self.asked = true;
            let t = n.temps.iter().find(|t| t.2).or(n.temps.first()).map(|t| t.1);
            self.past.extend(t);
            if self.past.len() > 400 {
                self.past.remove(0);
            }
            self.now = n;
        }
        if self.got.is_none() && Instant::now() >= self.next {
            self.next = Instant::now() + Duration::from_secs(2);
            let (tx, rx) = channel();
            self.got = Some(rx);
            std::thread::spawn(move || {
                let py = |a: &str| Command::new("python3").args([&format!("{}/py/fan.py", LIB), a]).stdin(Stdio::null()).stderr(Stdio::null()).output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
                tx.send(cooling(&py("status"), &py("mode")))
            });
        }
        if self.now.fans.iter().any(|f| f.1 != "0 rpm") {
            self.turn += 0.9;
        }
        true
    }
    fn dump(&self) -> String {
        format!("{} {} fans, {} temperatures. {}", self.now.mode, self.now.fans.len(), self.now.temps.len(), self.said)
    }
}

// --- the typing tutor --------------------------------------------------------------------------
pub struct Typing {
    lesson: usize,
    text: Vec<char>,
    typed: Vec<char>,
    wrong: usize,
    since: Option<Instant>,
    took: Option<Duration>,
    dice: Dice,
    asks: Vec<Ask>,
    lines: usize,
}
const LESSONS: [(&str, &str); 8] = [
    ("Home row", "asdfjkl"),
    ("+ E I", "asdfjklei"),
    ("+ R U T Y", "asdfjkleirutygh"),
    ("Top row", "qwertyuiopasdfghjkl"),
    ("Bottom row", "asdfghjklzxcvbnm"),
    ("Words", ""),
    ("Sentences", ""),
    ("Numbers", "1234567890"),
];
const COMMON: &str = "the of and to in is you that it he was for on are as with his they at be this have from or one had by word but not what all were we when your can said there use an each which she do how their if will up other about out many then them these so some her would make like him into time has look two more write go see number no way could people my than first water been call who oil its now find long down day did get come made may part over new sound take only little work know place year live me back give most very after thing our just name good man think say great where help through much before line right too mean old any same tell boy follow came want show also around form three small set put end does another well large must big even such because turn here why ask went men read need land different home us move try kind hand picture again change off play spell air away animal house point page letter mother answer found study still learn should world high";
const SENTENCES: [&str; 10] = [
    "The quick brown fox jumps over the lazy dog.",
    "Pack my box with five dozen large jugs.",
    "A small computer can still do a great many things.",
    "Rain fell all night, and in the morning the street was a river.",
    "Every good story begins with somebody who wants something.",
    "She put the kettle on, sat down and opened the old book.",
    "Six bright windows faced the quiet garden behind the house.",
    "Type slowly at first; speed comes by itself.",
    "He wrote the letter twice and never sent it.",
    "The last train leaves at midnight, so do not be late.",
];
const KEYS: [&str; 4] = ["1234567890-", "qwertyuiop", "asdfghjkl;", "zxcvbnm,."];
/// Which finger has a key, by its column.
const FINGER: [u32; 11] = [0xe0609f, 0xf08a3c, 0xffd35c, 0x5cb85c, 0x5cb85c, 0x46c6d6, 0x46c6d6, 0x3f6fe0, 0x9b7bf0, 0xe0455a, 0xe0455a];

impl Typing {
    pub fn new() -> Typing {
        let mut t = Typing { lesson: 0, text: vec![], typed: vec![], wrong: 0, since: None, took: None, dice: Dice::new(), asks: vec![], lines: 1 };
        t.begin(0);
        t
    }
    fn begin(&mut self, n: usize) {
        self.lesson = n;
        let letters: Vec<char> = LESSONS[n].1.chars().collect();
        let common: Vec<&str> = COMMON.split(' ').collect();
        let d = &mut self.dice;
        let text = match n {
            5 => (0..24).map(|_| common[d.roll(common.len())].to_string()).collect::<Vec<_>>().join(" "),
            6 => {
                let a = d.roll(10);
                (0..3).map(|k| SENTENCES[(a + k * 3) % 10]).collect::<Vec<_>>().join(" ")
            }
            _ => {
                // real words of these letters where there are enough of them
                let own: Vec<&&str> = common.iter().filter(|w| w.len() > 1 && w.chars().all(|c| letters.contains(&c))).collect();
                (0..22).map(|i| {
                    if own.len() > 5 && i % 2 == 0 { own[d.roll(own.len())].to_string() } else { (0..2 + d.roll(4)).map(|_| letters[d.roll(letters.len())]).collect() }
                }).collect::<Vec<_>>().join(" ")
            }
        };
        self.text = text.chars().collect();
        (self.typed, self.wrong, self.since, self.took) = (vec![], 0, None, None);
    }
    fn speed(&self) -> usize {
        let t = self.took.or(self.since.map(|s| s.elapsed())).map_or(0.0, |t| t.as_secs_f64());
        if t < 1.0 { 0 } else { (self.typed.len() as f64 / 5.0 / (t / 60.0)) as usize }
    }
}

impl Native for Typing {
    fn title(&self) -> String {
        "Typing Tutor".into()
    }
    fn size(&self) -> (i32, i32) {
        (720, 460)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let names: Vec<&str> = LESSONS.iter().map(|l| l.0).collect();
        draw_tools(c, r, &names, 8, l, |i| i == self.lesson);
        let v = Rect::new(r.x + 12, r.y + 46, r.w - 24, 150);
        well(c, v, l);
        // the text in large letters, what was typed over it
        let i = v.inset(12);
        let cols = (i.w / 16).max(10) as usize;
        let mut lines: Vec<(usize, usize)> = vec![];
        let mut from = 0;
        while from < self.text.len() {
            let to = (from + cols).min(self.text.len());
            let cut = if to == self.text.len() { to } else { (from + 1..to).rev().find(|k| self.text[*k - 1] == ' ').unwrap_or(to) };
            lines.push((from, cut));
            from = cut;
        }
        let at = lines.iter().position(|q| self.typed.len() < q.1).unwrap_or(lines.len().saturating_sub(1));
        self.lines = lines.len();
        let first = at.saturating_sub(1);
        for (n, (a, b)) in lines.iter().enumerate().skip(first).take(3) {
            for k in *a..*b {
                let q = Rect::new(i.x + (k - a) as i32 * 16, i.y + (n - first) as i32 * 42, 16, 36);
                let ch = self.text[k];
                let ink = match self.typed.get(k) {
                    Some(t) if *t == ch => mix(l.dim, l.well, 90),
                    Some(_) => {
                        c.fill(Rect::new(q.x, q.y, 15, 34), 0xc03a4e);
                        0xffffff
                    }
                    None => l.text,
                };
                if k == self.typed.len() {
                    c.fill(Rect::new(q.x, q.y + 33, 15, 3), l.accent);
                }
                let t = ch.to_string();
                c.text_big(q.x + (15 - 2 * text_width(&t)) / 2, q.y, &t, ink, 2);
            }
        }
        // the keyboard; the next key is lit
        let next = self.text.get(self.typed.len()).copied().unwrap_or('\0');
        let n = ((r.w - 60) / 12).min((r.h - 270) / 5).clamp(16, 44);
        let x0 = r.x + (r.w - 12 * n) / 2;
        let y0 = r.y + 208;
        for (j, row) in KEYS.iter().enumerate() {
            for (k, ch) in row.chars().enumerate() {
                let q = Rect::new(x0 + [0, n / 2, n * 3 / 4, n * 5 / 4][j] + k as i32 * n, y0 + j as i32 * n, n - 3, n - 3);
                let on = ch == next.to_ascii_lowercase();
                c.chip(q, l.line);
                c.chip_in(q, 2, if on { l.accent } else { mix(l.panel, FINGER[k], 50) });
                c.text_center(q, &ch.to_uppercase().to_string(), if on { l.on_accent } else { l.text });
            }
        }
        let q = Rect::new(x0 + 3 * n, y0 + 4 * n, 6 * n, n - 3);
        c.chip(q, l.line);
        c.chip_in(q, 2, if next == ' ' { l.accent } else { l.panel });
        let right = if self.typed.is_empty() { 100 } else { 100 - (self.wrong * 100 / self.typed.len().max(1)).min(100) };
        let t = if self.took.is_some() { format!("Done: {} words a minute, {}% right.  Enter: once more", self.speed(), right) } else { format!("{} words a minute     {}% right", self.speed(), right) };
        c.text(r.x + 14, r.bottom() - 28, &t, if self.took.is_some() { l.accent } else { l.text });
        button(c, Rect::new(r.right() - 152, r.bottom() - 36, 140, 28), "More courses…", l, false);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter | Sym::Char(' ') if self.took.is_some() => self.begin(self.lesson),
            Sym::Esc => self.begin(self.lesson),
            Sym::Backspace => {
                self.typed.pop();
            }
            Sym::Char(ch) if k.mods & (CTRL | ALT) == 0 && self.took.is_none() => {
                let since = *self.since.get_or_insert_with(Instant::now);
                if self.text.get(self.typed.len()) != Some(&ch) {
                    self.wrong += 1;
                }
                self.typed.push(ch);
                if self.typed.len() >= self.text.len() {
                    self.took = Some(since.elapsed());
                }
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if m != Mouse::Down(1) {
            return false;
        }
        let names: Vec<&str> = LESSONS.iter().map(|l| l.0).collect();
        if let Some(i) = tool_at(&names, 8, x, y) {
            self.begin(i);
        } else if x > r.w - 152 && y > r.h - 36 {
            // the text-mode courses, in many languages
            self.asks.push(Ask::Run("Typing".into(), "Typing courses".into(), vec![format!("{}/apps/typing", LIB)]));
        }
        true
    }
    fn tick(&mut self) -> bool {
        self.since.is_some() && self.took.is_none()
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worth(v: &[(&str, &str)], at: &str) -> String {
        let cells: Cells = v.iter().map(|(n, t)| ((cell_name(n).unwrap().0 - 1, cell_name(n).unwrap().1), t.to_string())).collect();
        let w = Worth { cells: &cells, known: RefCell::new(HashMap::new()) };
        let (r, c) = cell_name(at).unwrap();
        show(&w.cell((r - 1, c)))
    }

    #[test]
    fn formulas() {
        let v = [
            ("A1", "2"), ("A2", "3,5"), ("A3", "text"), ("A4", "10%"), ("B1", "=A1*(A2+1)^2"), ("B2", "=SUM(A1:A4)"), ("B3", "=IF(A1>1;\"big\";\"small\")"), ("B4", "=B5"), ("B5", "=B4+1"), ("B6", "=A1/0"),
            ("C1", "=AVERAGE($A$1:A2)"), ("C2", "=A3&\"!\""), ("C3", "=ROUND(10/3,2)"), ("C4", "=-A1^2"), ("C5", "=COUNT(A1:A9)"), ("C6", "=A3+1"), ("C7", "=max(A1:A2)-min(A1:A2)"), ("C8", "=FOO(1)"), ("C9", "=1+"),
        ];
        for (at, r) in [("B1", "40.5"), ("B2", "5.6"), ("B3", "big"), ("B4", "#circle"), ("B6", "#/ by 0"), ("C1", "2.75"), ("C2", "text!"), ("C3", "3.33"), ("C4", "-4"), ("C5", "3"), ("C6", "#text"), ("C7", "1.5"), ("C8", "#unknown name"), ("C9", "#formula?"), ("D9", "")] {
            assert_eq!(worth(&v, at), r, "{}", at);
        }
        assert_eq!((column(0), column(25), column(26), column(701)), ("A".into(), "Z".into(), "AA".into(), "ZZ".into()));
        assert_eq!(cell_name("aa10"), Some((10, 26)));
    }

    #[test]
    fn files_go_there_and_back() {
        let t = "a,\"b, c\",\"say \"\"hi\"\"\"\n1,,=A2*2\n\n5\n";
        let c = read_csv(t, ',');
        assert_eq!(c[&(0, 1)], "b, c");
        assert_eq!(c[&(0, 2)], "say \"hi\"");
        assert_eq!(write_csv(&c, ','), t);
        let sc = "# comment\nformat A 12 2 0\nlet A0 = 5\nlet A1 = @sum(A0:A0)+B2*2\nleftstring B2 = \"Total \\\"x\\\"\"\nlet C0 = A0>3?1:A1\n";
        let (c, other) = read_sc(sc);
        assert_eq!(other, ["format A 12 2 0"]);
        assert_eq!((c[&(0, 0)].as_str(), c[&(1, 0)].as_str(), c[&(2, 1)].as_str()), ("5", "=SUM(A1:A1)+(B3*2)", "Total \"x\""));
        assert_eq!(c[&(0, 2)], "=IF((A1>3),1,A2)");
        let (again, o) = read_sc(&write_sc(&c, &other));
        assert_eq!((again, o), (c, other));
    }

    #[test]
    fn a_sheet_is_filled_and_saved() {
        let d = std::env::temp_dir().join(format!("mb-sheet-{}.csv", std::process::id()));
        let mut s = Sheet::new(Some(&d));
        let mut c = Canvas::new(700, 400);
        for k in "4 enter 5 enter".split(' ') {
            s.key(&Key::parse(k).unwrap());
        }
        s.draw(&mut c, Rect::new(0, 0, 700, 400), &crate::look::LOOKS[0]);
        s.tool(8);
        assert_eq!(s.cells[&(2, 0)], "=SUM(A1:A2)");
        s.key(&Key::parse("ctrl+s").unwrap());
        assert_eq!(std::fs::read_to_string(&d).unwrap(), "4\n5\n=SUM(A1:A2)\n");
        assert!(s.closing());
        for k in "up x enter ctrl+z".split(' ') {
            s.key(&Key::parse(k).unwrap());
        }
        assert_eq!(s.cells[&(1, 0)], "5");
        s.paste("1\t2\n3\t4");
        assert_eq!(s.cells[&(3, 1)], "4");
        std::fs::remove_file(d).unwrap();
    }

    #[test]
    fn what_the_fans_say() {
        let t = "Mode: Automatic\n  CPU                                       54.0 °C  (processor)\n  Board                                     38.5 °C\n  Fan 1                                    1200 rpm  40%\n  Laptop fan                               900 rpm  (cannot be set)\n";
        let c = cooling(t, "auto\n");
        assert_eq!(c.temps, [("CPU".to_string(), 54.0, true), ("Board".into(), 38.5, false)]);
        assert_eq!(c.fans, [("Fan 1".to_string(), "1200 rpm".to_string(), 40, true), ("Laptop fan".into(), "900 rpm".into(), -1, false)]);
        assert!(cooling("Mode: Automatic\n  No fans found.\n", "auto").fans.is_empty());
    }

    #[test]
    fn typing_is_counted() {
        let mut t = Typing::new();
        for i in 0..8 {
            t.begin(i);
            t.draw(&mut Canvas::new(700, 460), Rect::new(0, 0, 700, 460), &crate::look::LOOKS[1]);
            for (k, ch) in t.text.clone().into_iter().enumerate() {
                t.key(&Key::plain(Sym::Char(if k == 3 { '~' } else { ch })));
            }
            assert!(t.took.is_some() && t.wrong == 1, "{}", i);
        }
    }
}
