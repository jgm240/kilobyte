//! The questions Kilobyte's programs ask with dialog(1), as real forms: lists,
//! fields, buttons, a file picker. `megabyte --dialog ...` takes dialog's
//! arguments, the desktop shows the form in the program's window.
use crate::edit::{Area, Field};
use crate::gfx::{corner, fit, luma, mix, text_width, Canvas, Color, Rect};
use crate::icons;
use crate::json::Json;
use crate::keys::{Key, Sym, ALT, CTRL, SHIFT};
use crate::look::{home, Look};
use crate::natives::{button, meter, scroll_mark, size_text, well, Mouse, Native};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ROW: i32 = 30;
const BTN: i32 = 30;

// --- text with dialog's colours --------------------------------------------------------
/// Bits 0-3: a colour (8 is the usual one); 16 bold, 32 underlined.
type Style = u8;
const PLAIN: Style = 8;

#[derive(Clone, Default)]
pub struct Rich {
    lines: Vec<Vec<(char, Style)>>,
    /// Drawings and tables keep the console's font.
    mono: bool,
}

impl Rich {
    pub fn new(t: &str) -> Rich {
        let mut lines = vec![vec![]];
        let mut style = PLAIN;
        let mut it = t.chars().peekable();
        while let Some(c) = it.next() {
            match (c, it.peek().copied()) {
                ('\\', Some('n')) => {
                    it.next();
                    lines.push(vec![]);
                }
                ('\\', Some('Z')) => {
                    it.next();
                    match it.next() {
                        Some(d @ '0'..='7') => style = style & 0xf0 | (d as u8 - b'0'),
                        Some('b') => style |= 16,
                        Some('B') => style &= !16,
                        Some('u') => style |= 32,
                        Some('U') => style &= !32,
                        Some('n') => style = PLAIN,
                        _ => {}
                    }
                }
                ('\n', _) => lines.push(vec![]),
                ('\t', _) => lines.last_mut().unwrap().extend([(' ', style); 4]),
                (c, _) if c.is_control() => {}
                (c, _) => lines.last_mut().unwrap().push((c, style)),
            }
        }
        while lines.len() > 1 && lines.last().is_some_and(|l| l.iter().all(|c| c.0 == ' ')) {
            lines.pop();
        }
        while lines.len() > 1 && lines[0].iter().all(|c| c.0 == ' ') {
            lines.remove(0);
        }
        let mono = lines.iter().any(|l| {
            let s: String = l.iter().map(|c| c.0).collect();
            s.trim_start().trim_end().contains("  ") || s.chars().any(|c| ('\u{2500}'..'\u{25a0}').contains(&c))
        });
        Rich { lines, mono }
    }
    pub fn plain(&self) -> String {
        self.lines.iter().map(|l| l.iter().map(|c| c.0).collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    fn empty(&self) -> bool {
        self.lines.iter().all(Vec::is_empty)
    }
    fn width(&self, l: &[(char, Style)]) -> i32 {
        if self.mono { l.len() as i32 * 8 } else { text_width(&l.iter().map(|c| c.0).collect::<String>()) }
    }
    pub fn widest(&self) -> i32 {
        self.lines.iter().map(|l| self.width(l)).max().unwrap_or(0)
    }
    fn wrapped(&self, w: i32) -> Vec<&[(char, Style)]> {
        let mut out = vec![];
        for l in &self.lines {
            let mut rest = &l[..];
            while self.width(rest) > w && rest.len() > 1 {
                let most = (1..rest.len()).take_while(|n| self.width(&rest[..*n]) <= w).last().unwrap_or(1);
                let cut = (1..=most).rev().find(|i| rest[*i].0 == ' ').unwrap_or(most);
                out.push(&rest[..cut]);
                rest = &rest[cut..];
                while rest.first().is_some_and(|c| c.0 == ' ') {
                    rest = &rest[1..];
                }
            }
            out.push(rest);
        }
        out
    }
    pub fn height(&self, w: i32) -> i32 {
        if self.empty() { 0 } else { self.wrapped(w).len() as i32 * 17 }
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect, l: &Look) {
        for (i, line) in self.wrapped(r.w).into_iter().enumerate() {
            let y = r.y + i as i32 * 17;
            if y + 17 > r.bottom() + 4 {
                break;
            }
            self.line(c, r.x, y, line, l, None);
        }
    }
    fn line(&self, c: &mut Canvas, x: i32, y: i32, line: &[(char, Style)], l: &Look, ink: Option<Color>) {
        let mut x = x;
        for (ch, s) in line {
            let col = ink.unwrap_or_else(|| colour(*s, l));
            let from = x;
            if self.mono {
                c.cell(x, y, *ch, col, None, false);
                x += 8;
            } else {
                x = c.text(x, y, &ch.to_string(), col);
            }
            if s & 32 != 0 {
                c.fill(Rect::new(from, y + 15, x - from, 1), col);
            }
        }
    }
}

fn colour(s: Style, l: &Look) -> Color {
    let base = match s & 15 {
        1 => 0xe0455a,
        2 => 0x4caf50,
        3 => 0xe0a020,
        4 => 0x4f7ff0,
        5 => 0xd055a0,
        6 => 0x2fb0c0,
        8 if s & 16 != 0 => return l.text,
        _ => return mix(l.text, l.panel, 45),
    };
    if luma(l.panel) > 128 { mix(base, 0, 60) } else { mix(base, 0xffffff, 70) }
}

// --- the kinds -------------------------------------------------------------------------
#[derive(Clone, Default)]
struct Item {
    tag: String,
    text: Rich,
    help: String,
    on: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Marks {
    None,
    Many,
    One,
}

struct Entry {
    name: String,
    dir: bool,
    size: u64,
}

enum Kind {
    Message,
    Info,
    Gauge(i32),
    Input(Field),
    List { items: Vec<Item>, marks: Marks },
    Text { area: Area, edit: bool },
    Range { min: i32, max: i32, val: i32 },
    Date { y: i32, m: i32, d: i32, format: String },
    Time { v: [i32; 3], at: usize, format: String },
    Pick { dir: PathBuf, name: Field, list: Vec<Entry>, folders: bool, typing: bool },
}

struct Button {
    label: String,
    code: i32,
    rect: Rect,
}

pub struct Form {
    title: String,
    text: Rich,
    kind: Kind,
    buttons: Vec<Button>,
    btn: usize,
    no_tags: bool,
    item_help: bool,
    separate: bool,
    timeout: Option<(Instant, Duration)>,
    /// The chosen row of a list, and the first one in sight.
    cur: usize,
    top: usize,
    rows: usize,
    body: Rect,
    /// A small box over what the program showed before.
    card: bool,
    /// Over what is drawn already.
    glass: bool,
    under: Option<Box<Form>>,
    answer: Option<(i32, String)>,
    /// Answered: the program is at work.
    waiting: Option<Instant>,
    spin: u32,
    typed: (String, Instant),
    drag: bool,
    /// Whose form it is: the program, its two letters, its category.
    pub icon: (String, String, String),
    /// Cards beside each other, and where they were drawn.
    cols: usize,
    spots: Vec<(usize, Rect)>,
    /// Bring the chosen one into sight when it is drawn.
    follow: bool,
    prose: Option<(i32, Vec<(char, String)>)>,
}

fn unquote_title(t: &str) -> String {
    Rich::new(t).plain().trim().to_string()
}

impl Form {
    /// From dialog's arguments; None: that needs the real one.
    pub fn parse(args: &[String], cwd: &Path) -> Option<Form> {
        let mut it = args.iter();
        let mut o = std::collections::HashMap::new();
        let mut flags = vec![];
        let (kind, rest): (&str, Vec<&str>) = loop {
            let a = it.next()?.strip_prefix("--")?;
            match a {
                "title" | "backtitle" | "ok-label" | "cancel-label" | "yes-label" | "no-label" | "extra-label" | "exit-label" | "help-label" | "default-item" | "default-button" | "timeout" | "date-format"
                | "time-format" | "max-input" | "hline" | "aspect" | "tab-len" => {
                    o.insert(a, it.next()?.as_str());
                }
                "begin" => {
                    it.next()?;
                    it.next()?;
                }
                "colors" | "cr-wrap" | "no-tags" | "item-help" | "extra-button" | "help-button" | "defaultno" | "no-cancel" | "nocancel" | "separate-output" | "insecure" | "no-collapse" | "no-shadow" | "trim"
                | "scrollbar" | "no-mouse" | "keep-window" | "no-lines" | "ascii-lines" => flags.push(a),
                "menu" | "msgbox" | "yesno" | "infobox" | "inputbox" | "passwordbox" | "checklist" | "radiolist" | "gauge" | "textbox" | "editbox" | "rangebox" | "calendar" | "timebox" | "fselect" | "dselect" => {
                    break (a, it.map(String::as_str).collect());
                }
                _ => return None,
            }
        };
        let has = |f: &str| flags.contains(&f);
        let arg = |i: usize| rest.get(i).copied().unwrap_or("");
        let num = |i: usize| arg(i).trim().parse::<i32>().ok();
        let first = arg(0);
        let file = |p: &str| cwd.join(p);
        let mut text = Rich::new(&ours(first));
        let now = crate::sys::now();
        let mut cur = 0;
        let kind = match kind {
            "msgbox" | "yesno" => Kind::Message,
            "infobox" => Kind::Info,
            "gauge" => Kind::Gauge(num(3).unwrap_or(0)),
            "inputbox" | "passwordbox" => {
                let mut f = Field::new(arg(3));
                f.hidden = kind == "passwordbox";
                Kind::Input(f)
            }
            "menu" | "checklist" | "radiolist" => {
                let marks = match kind { "menu" => Marks::None, "radiolist" => Marks::One, _ => Marks::Many };
                let n = 2 + (marks != Marks::None) as usize + has("item-help") as usize;
                let mut items = vec![];
                for i in rest.get(4..)?.chunks_exact(n) {
                    let on = marks != Marks::None && matches!(i[2].to_lowercase().as_str(), "on" | "yes" | "true" | "1");
                    items.push(Item { tag: i[0].into(), text: Rich::new(&if i[0].chars().all(|c| c.is_ascii_alphabetic() || c == '-') { ours(i[1]) } else { i[1].to_string() }), help: if has("item-help") { ours(&unquote_title(i[n - 1])) } else { String::new() }, on });
                }
                let d = o.get("default-item").copied();
                cur = items.iter().position(|i| Some(i.tag.as_str()) == d).or_else(|| items.iter().position(|i| i.on && marks == Marks::One)).unwrap_or(0);
                Kind::List { items, marks }
            }
            "textbox" | "editbox" => {
                text = Rich::default();
                let edit = kind == "editbox";
                let t = std::fs::read(file(first)).map_or(String::new(), |d| String::from_utf8_lossy(&d).into_owned());
                let mut area = Area::new(t.trim_end_matches('\n'));
                area.read_only = !edit;
                Kind::Text { area, edit }
            }
            "rangebox" => {
                let (min, max) = (num(3)?, num(4)?);
                Kind::Range { min, max: max.max(min), val: num(5).unwrap_or(min).clamp(min, max.max(min)) }
            }
            "calendar" => Kind::Date {
                d: num(3).filter(|v| *v > 0).unwrap_or(now.day),
                m: num(4).filter(|v| *v > 0).unwrap_or(now.month + 1).clamp(1, 12),
                y: num(5).filter(|v| *v > 0).unwrap_or(now.year + 1900),
                format: o.get("date-format").copied().unwrap_or("%d/%m/%Y").into(),
            },
            "timebox" => Kind::Time { v: [num(3).unwrap_or(now.hour), num(4).unwrap_or(now.min), num(5).unwrap_or(now.sec)], at: 0, format: o.get("time-format").copied().unwrap_or("%H:%M:%S").into() },
            _ => {
                text = Rich::default();
                let folders = kind == "dselect";
                let p = file(first);
                let (dir, name) = if first.ends_with('/') || p.is_dir() { (p, String::new()) } else { (p.parent()?.to_path_buf(), p.file_name()?.to_string_lossy().into_owned()) };
                // (a folder that is not there: the nearest one that is)
                let dir = dir.ancestors().find(|d| d.is_dir()).map_or_else(home, Path::to_path_buf);
                Kind::Pick { dir, name: Field::new(&name), list: vec![], folders, typing: false }
            }
        };
        let label = |k: &str, d: &str| o.get(k).map_or(d.to_string(), |s| ours(s.trim()));
        let mut buttons = vec![];
        let mut add = |label: String, code: i32| buttons.push(Button { label, code, rect: Rect::default() });
        let yesno = args.iter().any(|a| a == "--yesno");
        let only_ok = matches!(kind, Kind::Message) && !yesno || matches!(kind, Kind::Text { edit: false, .. });
        if !matches!(kind, Kind::Info | Kind::Gauge(_)) {
            add(if yesno { label("yes-label", "Yes") } else if o.contains_key("exit-label") && only_ok { label("exit-label", "Close") } else { label("ok-label", if only_ok { "Close" } else { "OK" }) }, 0);
            if has("extra-button") {
                add(label("extra-label", "Extra"), 3);
            }
            if !only_ok && !has("no-cancel") && !has("nocancel") {
                add(if yesno { label("no-label", "No") } else { label("cancel-label", "Cancel") }, 1);
            }
            if has("help-button") {
                add(label("help-label", "Help"), 2);
            }
        }
        let btn = if has("defaultno") { buttons.iter().position(|b| b.code == 1).unwrap_or(0) } else { 0 };
        let card = !matches!(kind, Kind::List { .. } | Kind::Text { .. } | Kind::Pick { .. });
        let mut f = Form {
            title: ours(&unquote_title(o.get("title").copied().unwrap_or(""))),
            text,
            kind,
            buttons,
            btn,
            no_tags: has("no-tags"),
            item_help: has("item-help"),
            separate: has("separate-output"),
            timeout: o.get("timeout").and_then(|t| t.parse().ok()).map(|t| (Instant::now(), Duration::from_secs(t))),
            cur,
            top: 0,
            rows: 1,
            body: Rect::default(),
            card,
            glass: false,
            under: None,
            answer: None,
            waiting: None,
            spin: 0,
            typed: (String::new(), Instant::now()),
            drag: false,
            icon: Default::default(),
            cols: 1,
            spots: vec![],
            follow: true,
            prose: None,
        };
        if matches!(f.kind, Kind::Info | Kind::Gauge(_)) {
            f.answer = Some((0, String::new()));
        }
        f.read_folder();
        Some(f)
    }

    /// What the window showed before this one.
    pub fn over(mut self, old: Form) -> Form {
        let same = |a: &Form, b: &Form| !a.title.is_empty() && a.title == b.title && std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind);
        if self.icon.0.is_empty() {
            self.icon = old.icon.clone();
        }
        if same(&self, &old) && !self.card {
            // the same list once more: where it was
            self.top = old.top;
            (self.card, self.under) = (old.card, old.under);
            return self;
        }
        let page = if old.card { old.under } else { Some(Box::new(old)) };
        if page.as_ref().is_some_and(|p| same(&self, p)) {
            self.top = page.map_or(0, |p| p.top);
            return self;
        }
        if self.card {
            self.under = page.map(|mut p| {
                p.waiting = None;
                p
            });
        }
        self
    }

    /// For a program that asks something itself: over its own picture.
    pub fn on_top(mut self) -> Form {
        self.glass = true;
        self
    }
    /// Start in the field for the name, not in the list of files.
    pub fn type_name(&mut self) {
        if let Kind::Pick { typing, .. } = &mut self.kind {
            *typing = true;
        }
    }

    /// News for a gauge.
    pub fn feed(&mut self, j: &Json) {
        if let Kind::Gauge(p) = &mut self.kind {
            *p = j.get("percent").int().clamp(0, 100) as i32;
            if let Json::Str(t) = j.get("text") {
                self.text = Rich::new(&ours(t));
            }
        }
    }

    /// The answer was given to the program; it is at work until it shows more.
    pub fn wait(&mut self) {
        self.waiting.get_or_insert_with(Instant::now);
    }

    fn read_folder(&mut self) {
        let Kind::Pick { dir, list, folders, .. } = &mut self.kind else { return };
        list.clear();
        for e in std::fs::read_dir(&*dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let m = std::fs::metadata(e.path());
            let d = m.as_ref().is_ok_and(|m| m.is_dir());
            if !name.starts_with('.') && (d || !*folders) {
                list.push(Entry { name, dir: d, size: m.map_or(0, |m| m.len()) });
            }
        }
        list.sort_by_key(|e| (!e.dir, e.name.to_lowercase()));
        if dir.parent().is_some() {
            list.insert(0, Entry { name: "..".into(), dir: true, size: 0 });
        }
        self.cur = 0;
        self.top = 0;
    }

    fn count(&self) -> usize {
        match &self.kind {
            Kind::List { items, .. } => items.len(),
            Kind::Pick { list, .. } => list.len(),
            _ => 0,
        }
    }

    fn enter(&mut self, name: &str) {
        let from = match &mut self.kind {
            Kind::Pick { dir, name: field, folders, .. } => {
                let from = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                if name == ".." {
                    dir.pop();
                } else {
                    dir.push(name);
                }
                if !*folders {
                    *field = Field::default();
                }
                from.filter(|_| name == "..")
            }
            _ => return,
        };
        self.read_folder();
        if let (Some(f), Kind::Pick { list, .. }) = (from, &self.kind) {
            self.cur = list.iter().position(|e| e.name == f).unwrap_or(0);
            self.see();
        }
    }

    fn see(&mut self) {
        self.follow = true;
        if matches!(self.kind, Kind::List { .. }) {
            return;
        }
        self.top = self.top.min(self.cur).max((self.cur + 1).saturating_sub(self.rows)).min(self.count().saturating_sub(self.rows.min(self.count())));
    }

    fn value(&self) -> String {
        match &self.kind {
            Kind::Input(f) => f.get(),
            Kind::List { items, marks: Marks::None } => items.get(self.cur).map_or(String::new(), |i| i.tag.clone()),
            Kind::List { items, marks } => {
                let on: Vec<String> = items.iter().filter(|i| i.on).map(|i| i.tag.clone()).collect();
                if *marks == Marks::One {
                    on.join("")
                } else if self.separate {
                    on.iter().map(|t| format!("{}\n", t)).collect()
                } else {
                    on.iter().map(|t| if t.contains([' ', '"', '\'', '\\']) || t.is_empty() { format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"")) } else { t.clone() }).collect::<Vec<_>>().join(" ")
                }
            }
            Kind::Text { area, edit: true } => area.text() + "\n",
            Kind::Range { val, .. } => val.to_string(),
            Kind::Date { y, m, d, format } => {
                let (y, m, d) = (format!("{:04}", y), format!("{:02}", m), format!("{:02}", d));
                format.replace("%F", "%Y-%m-%d").replace("%Y", &y).replace("%m", &m).replace("%d", &d)
            }
            Kind::Time { v, format, .. } => {
                let f = format.replace("%T", "%H:%M:%S");
                f.replace("%H", &format!("{:02}", v[0])).replace("%M", &format!("{:02}", v[1])).replace("%S", &format!("{:02}", v[2]))
            }
            // (a folder: the one the bar is on, or else the one that is shown)
            Kind::Pick { dir, name, folders, list, .. } => {
                let n = if *folders { list.get(self.cur).filter(|e| e.name != "..").map_or(String::new(), |e| e.name.clone()) } else { name.get() };
                if n.starts_with('/') {
                    return n;
                }
                let p = if n.is_empty() { dir.clone() } else { dir.join(n) };
                let s = p.display().to_string();
                if *folders && !s.ends_with('/') { s + "/" } else { s }
            }
            _ => String::new(),
        }
    }

    fn done(&mut self, code: i32) {
        if self.answer.is_some() || self.waiting.is_some() {
            return;
        }
        if code == 0 {
            // (a folder in a file picker is opened, not chosen)
            if let Kind::Pick { dir, name, folders: false, .. } = &self.kind {
                let n = name.get();
                let p = dir.join(&n);
                if n.is_empty() {
                    return;
                }
                if p.is_dir() {
                    if let Kind::Pick { dir, name, .. } = &mut self.kind {
                        *dir = p;
                        *name = Field::default();
                    }
                    return self.read_folder();
                }
            }
            if let Kind::List { items, marks: Marks::One } = &mut self.kind {
                // what the bar is on counts when nothing else was marked
                if !items.iter().any(|i| i.on) {
                    if let Some(i) = items.get_mut(self.cur) {
                        i.on = true;
                    }
                }
            }
        }
        let v = match (code, &self.kind) {
            (0 | 3, _) => self.value(),
            (2, Kind::List { items, .. }) => items.get(self.cur).map_or(String::new(), |i| if self.item_help { format!("HELP {}", i.help) } else { format!("HELP {}", i.tag) }),
            _ => String::new(),
        };
        self.answer = Some((code, v));
    }

    fn mark(&mut self) -> bool {
        let cur = self.cur;
        if let Kind::List { items, marks } = &mut self.kind {
            match marks {
                Marks::None => return false,
                Marks::Many => {
                    if let Some(i) = items.get_mut(cur) {
                        i.on = !i.on;
                    }
                }
                Marks::One => items.iter_mut().enumerate().for_each(|(k, i)| i.on = k == cur),
            }
            return true;
        }
        false
    }

    /// A row was chosen with Enter or a double click.
    fn go(&mut self) {
        if let Kind::Pick { list, name, folders, .. } = &mut self.kind {
            match list.get(self.cur) {
                Some(e) if e.dir => {
                    let n = e.name.clone();
                    return self.enter(&n);
                }
                Some(e) if !*folders => *name = Field::new(&e.name.clone()),
                _ => {}
            }
        }
        self.done(0);
    }

    fn step(&mut self, n: i32) {
        let all = self.count();
        if all > 0 {
            self.cur = (self.cur as i32 + n).clamp(0, all as i32 - 1) as usize;
            self.see();
            self.picked();
        }
    }
    fn picked(&mut self) {
        let cur = self.cur;
        if let Kind::Pick { list, name, folders: false, typing, .. } = &mut self.kind {
            *typing = false;
            if let Some(e) = list.get(cur).filter(|e| !e.dir) {
                *name = Field::new(&e.name);
            }
        }
    }

    fn typing_field(&mut self) -> Option<&mut Field> {
        match &mut self.kind {
            Kind::Input(f) => Some(f),
            Kind::Pick { name, typing: true, .. } => Some(name),
            _ => None,
        }
    }

    fn look_for(&mut self, c: char) {
        if self.typed.1.elapsed() > Duration::from_millis(900) {
            self.typed.0.clear();
        }
        self.typed.1 = Instant::now();
        self.typed.0.extend(c.to_lowercase());
        let q = self.typed.0.clone();
        // (the same letter again and again goes through all that begin with it)
        let one = q.chars().all(|x| Some(x) == q.chars().next());
        let q = if one { q.chars().take(1).collect() } else { q };
        let n = self.count();
        let no_tags = self.no_tags;
        let name = |i: usize| match &self.kind {
            Kind::List { items, .. } => if no_tags { items[i].text.plain() } else { items[i].tag.clone() },
            Kind::Pick { list, .. } => list[i].name.clone(),
            _ => String::new(),
        };
        let from = self.cur + one as usize;
        if let Some(i) = (0..n).map(|k| (from + k) % n).find(|i| name(*i).to_lowercase().trim_start().starts_with(&q)) {
            self.cur = i;
            self.see();
            self.picked();
        }
    }

    // --- drawing -----------------------------------------------------------------------
    fn place_buttons(&mut self, r: Rect) {
        // OK at the right end, Cancel beside it; the special ones at the left
        let w = |b: &Button| (text_width(&b.label) + 28).max(84);
        let mut right = r.right();
        for code in [0, 1] {
            for b in self.buttons.iter_mut().filter(|b| b.code == code) {
                let w = w(b);
                right -= w;
                b.rect = Rect::new(right, r.y, w, BTN);
                right -= 8;
            }
        }
        let mut left = r.x;
        for code in [2, 3] {
            for b in self.buttons.iter_mut().filter(|b| b.code == code) {
                let w = w(b);
                b.rect = Rect::new(left, r.y, w, BTN);
                left += w + 8;
            }
        }
    }

    fn buttons_wide(&self) -> i32 {
        self.buttons.iter().map(|b| (text_width(&b.label) + 28).max(84) + 8).sum::<i32>()
    }

    fn body_height(&self, w: i32) -> i32 {
        match &self.kind {
            Kind::Message | Kind::Info => 0,
            Kind::Gauge(_) => 24,
            Kind::Input(_) => 30,
            Kind::Range { .. } => 44,
            Kind::Date { .. } => 28 + 7 * 24 + 4,
            Kind::Time { .. } => 88,
            Kind::List { items, marks } => items.len() as i32 * if *marks == Marks::None { 59 } else { 34 } + 8,
            _ => w,
        }
    }

    fn draw_card(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        match &mut self.under {
            Some(u) => {
                u.draw_page(c, r, l, false);
                c.shade(r, l.line, 120);
            }
            None if self.glass => c.shade(r, l.line, 120),
            None => return self.draw_empty(c, r, l, active),
        }
        let list = matches!(self.kind, Kind::List { .. });
        let least = match self.kind { Kind::Date { .. } => 7 * 38 + 8, Kind::List { .. } => 480, Kind::Info => 260, _ => 380 };
        let w = (self.text.widest().min(if self.text.mono { 9999 } else { 460 })).max(self.buttons_wide()).max(least).max(text_width(&self.title) + 40) + 40;
        let w = w.min(r.w - 24);
        let th = self.text.height(w - 40);
        let bh = self.body_height(w - 40);
        let head = if self.title.is_empty() { 20 } else { 56 };
        let foot = if self.buttons.is_empty() { 16 } else { BTN + 30 };
        let gap = if th > 0 && bh > 0 { 12 } else { 0 };
        let h = (head + th + gap + bh + foot).min(r.h - 16);
        let k = Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) * 2 / 5, w, h);
        c.shadow(k, corner(k), 6, l.line);
        c.chip(k, mix(l.panel, l.text, 70));
        c.chip_in(k, 1, l.panel);
        if !self.title.is_empty() {
            let red = self.text.lines.iter().flatten().any(|c| c.1 & 15 == 1);
            let q = Rect::new(k.x + 20, k.y + 14, 30, 30);
            c.chip(q, if red { 0xe0455a } else { l.accent });
            let ask = self.buttons.len() > 1 || !matches!(self.kind, Kind::Message);
            let sign = if red { "!" } else if ask { "?" } else { "i" };
            c.text_big(q.x + (30 - 2 * text_width(sign)) / 2, q.y - 1, sign, if red { 0xffffff } else { l.on_accent }, 2);
            crate::words::raw(|| c.text_fit(k.x + 62, k.y + 21, k.w - 80, &self.title, l.text));
        }
        let t = Rect::new(k.x + 20, k.y + head, k.w - 40, th.min(k.h - head - foot - bh - gap));
        let old = c.push_clip(k.inset(3));
        self.text.draw(c, t, l);
        let y = t.bottom() + gap;
        let b = Rect::new(k.x + 20, y, k.w - 40, k.bottom() - foot - y);
        if list {
            self.draw_menu(c, b, l, active);
        } else {
            self.draw_body(c, b, l, active);
        }
        c.set_clip(old);
        self.place_buttons(Rect::new(k.x + 20, k.bottom() - BTN - 14, k.w - 40, BTN));
        self.draw_buttons(c, l, active);
        if self.waiting.is_some_and(|w| w.elapsed() > Duration::from_millis(500)) || matches!(self.kind, Kind::Info) {
            self.draw_spin(c, k.right() - 34, k.y + 14, l);
        }
    }

    /// Four squares, one of them lit: something is going on.
    fn draw_spin(&self, c: &mut Canvas, x: i32, y: i32, l: &Look) {
        for (i, (dx, dy)) in [(0, 0), (8, 0), (8, 8), (0, 8)].iter().enumerate() {
            c.fill(Rect::new(x + dx, y + dy, 6, 6), if i as u32 == self.spin / 2 % 4 { l.accent } else { mix(l.panel, l.dim, 90) });
        }
    }

    fn draw_buttons(&self, c: &mut Canvas, l: &Look, active: bool) {
        for (i, b) in self.buttons.iter().enumerate() {
            button(c, b.rect, &b.label, l, active && i == self.btn && self.waiting.is_none());
        }
    }

    fn draw_list(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        let mut r = r;
        if let Kind::Pick { dir, name, typing, folders, .. } = &self.kind {
            let d = dir.display().to_string();
            let h = home().display().to_string();
            let d = d.strip_prefix(&h).map_or(d.clone(), |x| format!("Home{}", x));
            icons::draw(c, r.x, r.y + 3, 1, "dir", "", "");
            c.text_fit(r.x + 24, r.y + 4, r.w - 24, &d.replace('/', " / "), l.text);
            r = Rect::new(r.x, r.y + 26, r.w, r.h - 26);
            if !*folders {
                let f = Rect::new(r.x + 50, r.bottom() - 28, r.w - 50, 28);
                c.text(r.x, f.y + 6, "Name", l.dim);
                name.draw(c, f, l, active && *typing);
                r.h -= 36;
            }
        }
        if self.item_help {
            r.h -= 22;
            if let Kind::List { items, .. } = &self.kind {
                if let Some(i) = items.get(self.cur) {
                    c.text_fit(r.x + 2, r.bottom() + 6, r.w - 4, &i.help, l.dim);
                }
            }
        }
        well(c, r, l);
        let i = r.inset(4);
        self.body = i;
        let rows = (i.h / ROW).max(1) as usize;
        if rows != self.rows {
            self.rows = rows;
            self.see();
        }
        self.see_top();
        let all = self.count();
        let bar = if all > self.rows { 10 } else { 0 };
        let old = c.push_clip(i);
        let wide = match &self.kind {
            Kind::List { items, .. } if !self.no_tags => items.iter().map(|i| text_width(&i.tag)).max().unwrap_or(0).min(i.w * 45 / 100),
            _ => 0,
        };
        for (n, k) in (self.top..all).take(self.rows + 1).enumerate() {
            let q = Rect::new(i.x, i.y + n as i32 * ROW, i.w - bar, ROW);
            let on = k == self.cur;
            let ink = if on && active { l.on_accent } else { l.text };
            if on {
                c.fill(q, if active { l.accent } else { mix(l.well, l.accent, 80) });
            }
            let mut x = q.x + 8;
            match &self.kind {
                Kind::List { items, marks } => {
                    let it = &items[k];
                    if *marks != Marks::None {
                        let b = Rect::new(x, q.y + 6, 14, 14);
                        c.chip(b, if on && active { l.on_accent } else { l.dim });
                        c.chip_in(b, 2, l.well);
                        if it.on {
                            if *marks == Marks::One { c.chip(b.inset(4), l.accent) } else { c.fill(b.inset(4), l.accent) }
                        }
                        x += 24;
                    }
                    if !self.no_tags {
                        c.text_fit(x, q.y + 5, wide, &it.tag, ink);
                        x += wide + 18;
                    }
                    let o = c.push_clip(Rect::new(x, q.y, q.right() - x - 6, ROW));
                    let dim = if on && active { mix(l.on_accent, l.accent, 40) } else if self.no_tags { l.text } else { l.dim };
                    let coloured = it.text.lines[0].iter().any(|c| c.1 & 15 != 8);
                    // (columns made with spaces line up only in the console's font)
                    if it.text.mono {
                        it.text.line(c, x, q.y + 5, &it.text.lines[0], l, if coloured && !on { None } else { Some(dim) });
                    } else if coloured && !on {
                        it.text.line(c, x, q.y + 5, &it.text.lines[0], l, None);
                    } else {
                        c.text_fit(x, q.y + 5, q.right() - x - 6, &it.text.plain(), dim);
                    }
                    c.set_clip(o);
                }
                Kind::Pick { list, .. } => {
                    let e = &list[k];
                    icons::draw(c, x, q.y + 5, 1, icons::file_kind(&e.name, e.dir), "", "");
                    let s = if e.dir { String::new() } else { size_text(e.size) };
                    let sw = text_width(&s);
                    c.text(q.right() - sw - 8, q.y + 5, &s, if on && active { l.on_accent } else { l.dim });
                    if e.name == ".." { c.text_fit(x + 24, q.y + 5, q.right() - sw - 24 - x - 24, "Up one folder", ink) } else { crate::words::raw(|| c.text_fit(x + 24, q.y + 5, q.right() - sw - 24 - x - 24, &e.name, ink)) };
                }
                _ => {}
            }
        }
        if all == 0 {
            c.text_center(i, "Nothing here", l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(i.right() - 7, i.y, 7, i.h), self.top as i32, self.rows as i32, all as i32, l);
    }
    fn see_top(&mut self) {
        self.top = self.top.min(self.count().saturating_sub(self.rows));
    }

    fn draw_body(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        self.body = r;
        match &mut self.kind {
            Kind::Gauge(p) => meter(c, Rect::new(r.x, r.y, r.w - 52, 22), *p, 100, l),
            Kind::Input(f) => f.draw(c, Rect::new(r.x, r.y, r.w, 30), l, active),
            Kind::Text { area, .. } => {
                well(c, r, l);
                area.draw(c, r.inset(5), l, active);
            }
            Kind::Range { min, max, val } => {
                let t = Rect::new(r.x + 4, r.y + 28, r.w - 8, 8);
                c.chip(t, l.line);
                let x = (t.w - 14) * (*val - *min) / (*max - *min).max(1);
                c.fill(Rect::new(t.x + 2, t.y + 2, x, 4), l.accent);
                let k = Rect::new(t.x + x, t.y - 6, 14, 20);
                c.chip(k, l.line);
                c.chip_in(k, 2, l.text);
                c.text(r.x + 4, r.y + 2, &min.to_string(), l.dim);
                let m = max.to_string();
                c.text(r.right() - 4 - text_width(&m), r.y + 2, &m, l.dim);
                c.text_center(Rect::new(r.x, r.y, r.w, 18), &val.to_string(), l.text);
            }
            Kind::Date { y, m, d, .. } => {
                let now = crate::sys::now();
                let head = Rect::new(r.x, r.y, r.w, 24);
                c.text_center(head, &format!("{} {}", crate::natives::MONTHS[*m as usize - 1], y), l.text);
                button(c, Rect::new(r.x, r.y, 34, 24), "<", l, false);
                button(c, Rect::new(r.right() - 34, r.y, 34, 24), ">", l, false);
                let cw = r.w / 7;
                for (i, n) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() {
                    c.text_center(Rect::new(r.x + i as i32 * cw, r.y + 28, cw, 20), n, l.dim);
                }
                let first = weekday(*y, *m, 1);
                for day in 1..=days(*y, *m) {
                    let i = first + day - 1;
                    let q = Rect::new(r.x + i % 7 * cw, r.y + 50 + i / 7 * 24, cw, 23);
                    let today = (day, *m - 1, *y - 1900) == (now.day, now.month, now.year);
                    if day == *d {
                        c.chip(q.inset(1), l.accent);
                    } else if today {
                        c.frame(q.inset(1), 1, l.accent);
                    }
                    c.text_center(q, &day.to_string(), if day == *d { l.on_accent } else { l.text });
                }
            }
            Kind::Time { v, at, .. } => {
                for (i, n) in v.iter().enumerate() {
                    let q = Rect::new(r.x + r.w / 2 - 132 + i as i32 * 92, r.y, 80, 88);
                    button(c, Rect::new(q.x, q.y, q.w, 22), "+", l, false);
                    button(c, Rect::new(q.x, q.y + 66, q.w, 22), "-", l, false);
                    let f = Rect::new(q.x, q.y + 24, q.w, 40);
                    c.chip(f, if active && *at == i { l.accent } else { l.line });
                    c.chip_in(f, 2, l.well);
                    c.text_big(f.x + (f.w - text_width("00") * 2) / 2, f.y + 5, &format!("{:02}", n), l.text, 2);
                }
            }
            _ => {}
        }
        if let Kind::Gauge(p) = &self.kind {
            c.text(r.right() - 42, r.y + 3, &format!("{}%", p), l.text);
        }
    }

    fn move_button(&mut self, n: i32) {
        // as they stand on the screen, from the left to the right
        let mut o: Vec<usize> = (0..self.buttons.len()).collect();
        o.sort_by_key(|i| self.buttons[*i].rect.x);
        if let Some(i) = o.iter().position(|b| *b == self.btn) {
            self.btn = o[(i as i32 + n).rem_euclid(o.len() as i32) as usize];
        }
    }

    fn press(&mut self) {
        if let Some(b) = self.buttons.get(self.btn) {
            let code = b.code;
            if code == 0 && self.count() > 0 {
                return if matches!(self.kind, Kind::Pick { typing: false, folders: false, .. }) { self.go() } else { self.done(0) };
            }
            self.done(code);
        }
    }

    fn body_mouse(&mut self, m: Mouse, x: i32, y: i32) -> bool {
        let r = self.body;
        let (dx, dy) = (x - r.x, y - r.y);
        let down = matches!(m, Mouse::Down(1) | Mouse::Double);
        match &mut self.kind {
            Kind::Input(f) if down => {
                f.click(dx, r.w);
                true
            }
            Kind::Text { area, edit: true } => match m {
                Mouse::Down(1) => {
                    area.click(dx - 9, dy - 5, false);
                    self.drag = true;
                    true
                }
                Mouse::Double => {
                    area.word();
                    true
                }
                Mouse::Move if self.drag => {
                    area.click(dx - 9, dy - 5, true);
                    true
                }
                _ => false,
            },
            Kind::Range { min, max, val } if down || (m == Mouse::Move && self.drag) => {
                self.drag = true;
                *val = (*min + ((dx - 11) * (*max - *min) + (r.w - 22) / 2) / (r.w - 22).max(1)).clamp(*min, *max);
                true
            }
            Kind::Date { y: yy, m: mm, d, .. } if down => {
                if dy < 24 {
                    if dx < 34 {
                        month(yy, mm, d, -1);
                    } else if dx > r.w - 34 {
                        month(yy, mm, d, 1);
                    }
                } else if dy >= 50 {
                    let n = (dy - 50) / 24 * 7 + dx / (r.w / 7) - weekday(*yy, *mm, 1) + 1;
                    if (1..=days(*yy, *mm)).contains(&n) {
                        *d = n;
                    }
                }
                true
            }
            Kind::Time { v, at, .. } if down => {
                let i = (dx - (r.w / 2 - 132)).div_euclid(92);
                if (0..3).contains(&i) {
                    *at = i as usize;
                    turn(v, *at, if dy < 24 { 1 } else if dy > 64 { -1 } else { 0 });
                }
                true
            }
            _ => false,
        }
    }
}

fn turn(v: &mut [i32; 3], at: usize, n: i32) {
    v[at] = (v[at] + n).rem_euclid(if at == 0 { 24 } else { 60 });
}
pub fn days(y: i32, m: i32) -> i32 {
    match m {
        2 => 28 + (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as i32,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// 0 is Monday.
pub fn weekday(y: i32, m: i32, d: i32) -> i32 {
    let (y, m) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    (d + 13 * (m + 1) / 5 + y + y / 4 - y / 100 + y / 400 + 5) % 7
}
pub fn month(y: &mut i32, m: &mut i32, d: &mut i32, n: i32) {
    let t = *y * 12 + *m - 1 + n;
    (*y, *m) = (t.div_euclid(12), t.rem_euclid(12) + 1);
    *d = (*d).min(days(*y, *m));
}

impl Native for Form {
    fn title(&self) -> String {
        self.title.clone()
    }
    fn size(&self) -> (i32, i32) {
        (660, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        // (places are kept as from the corner of the window)
        let old = c.push_clip(r);
        let active = self.waiting.is_none();
        if self.card { self.draw_card(c, r, l, active) } else { self.draw_page(c, r, l, active) }
        c.set_clip(old);
        self.body = self.body.shift(-r.x, -r.y);
        for s in &mut self.spots {
            s.1 = s.1.shift(-r.x, -r.y);
        }
        for b in &mut self.buttons {
            b.rect = b.rect.shift(-r.x, -r.y);
        }
    }

    fn key(&mut self, k: &Key) -> bool {
        self.timeout.iter_mut().for_each(|t| t.0 = Instant::now());
        if self.waiting.is_some() || matches!(self.kind, Kind::Gauge(_)) {
            return false;
        }
        let ctrl = k.mods & CTRL != 0;
        match k.sym {
            Sym::Esc => {
                self.done(255);
                return true;
            }
            Sym::Char('c') if ctrl && !matches!(self.kind, Kind::Text { .. }) => {
                self.done(255);
                return true;
            }
            Sym::Tab => {
                let back = k.mods & SHIFT != 0;
                // in a file picker first to the name, then to the buttons
                if let Kind::Pick { typing, folders: false, .. } = &mut self.kind {
                    if !*typing && !back && self.btn == 0 {
                        *typing = true;
                        return true;
                    }
                    *typing = false;
                }
                let n = self.buttons.len().max(1);
                self.btn = (self.btn + if back { n - 1 } else { 1 }) % n;
                return true;
            }
            Sym::Enter if ctrl => {
                self.done(0);
                return true;
            }
            _ => {}
        }
        if let Kind::Text { area, edit } = &mut self.kind {
            if self.btn == 0 || !*edit {
                if *edit && area.key(k) {
                    return true;
                }
                if !*edit {
                    let page = self.rows.max(2) - 1;
                    match k.sym {
                        Sym::Up => self.top = self.top.saturating_sub(1),
                        Sym::Down => self.top += 1,
                        Sym::PageUp => self.top = self.top.saturating_sub(page),
                        Sym::PageDown | Sym::Char(' ') => self.top += page,
                        Sym::Home => self.top = 0,
                        Sym::End => self.top = usize::MAX / 2,
                        Sym::Left | Sym::Right => self.move_button(if k.sym == Sym::Left { -1 } else { 1 }),
                        Sym::Enter => self.press(),
                        _ => return false,
                    }
                    return true;
                }
            }
        }
        if k.sym == Sym::Enter {
            if let Kind::Pick { typing: true, .. } = self.kind {
                self.done(0);
            } else {
                self.press();
            }
            return true;
        }
        if let Some(f) = self.typing_field() {
            if f.key(k) {
                return true;
            }
        }
        let page = self.rows.max(2) as i32 - 1;
        match &mut self.kind {
            Kind::Range { min, max, val } => {
                *val = match k.sym {
                    Sym::Left | Sym::Down | Sym::Char('-') => *val - 1,
                    Sym::Right | Sym::Up | Sym::Char('+') => *val + 1,
                    Sym::PageUp => *val + 10,
                    Sym::PageDown => *val - 10,
                    Sym::Home => *min,
                    Sym::End => *max,
                    _ => return false,
                }
                .clamp(*min, *max);
                return true;
            }
            Kind::Date { y, m, d, .. } => {
                match k.sym {
                    Sym::Left | Sym::Right | Sym::Up | Sym::Down => {
                        let t = *d + match k.sym { Sym::Left => -1, Sym::Right => 1, Sym::Up => -7, _ => 7 };
                        if t < 1 {
                            let mut one = 1;
                            month(y, m, &mut one, -1);
                            *d = t + days(*y, *m);
                        } else if t > days(*y, *m) {
                            let had = days(*y, *m);
                            let mut one = 1;
                            month(y, m, &mut one, 1);
                            *d = t - had;
                        } else {
                            *d = t;
                        }
                    }
                    Sym::PageUp => month(y, m, d, -1),
                    Sym::PageDown => month(y, m, d, 1),
                    _ => return false,
                }
                return true;
            }
            Kind::Time { v, at, .. } => {
                match k.sym {
                    Sym::Left => *at = at.saturating_sub(1),
                    Sym::Right => *at = (*at + 1).min(2),
                    Sym::Up => turn(v, *at, 1),
                    Sym::Down => turn(v, *at, -1),
                    Sym::Char(c) if c.is_ascii_digit() => {
                        let n = v[*at] % 10 * 10 + c as i32 - '0' as i32;
                        v[*at] = if n < if *at == 0 { 24 } else { 60 } { n } else { c as i32 - '0' as i32 };
                    }
                    _ => return false,
                }
                return true;
            }
            _ => {}
        }
        match k.sym {
            Sym::Left if self.cols > 1 => self.step(-1),
            Sym::Right if self.cols > 1 => self.step(1),
            Sym::Up => self.step(-(self.cols as i32)),
            Sym::Down => self.step(self.cols as i32),
            Sym::PageUp => self.step(-page),
            Sym::PageDown => self.step(page),
            Sym::Home => self.step(-1 << 20),
            Sym::End => self.step(1 << 20),
            Sym::Left => self.move_button(-1),
            Sym::Right => self.move_button(1),
            Sym::Char(' ') if self.mark() => {}
            Sym::Char(' ') if matches!(self.kind, Kind::Pick { folders: true, .. }) => self.go(),
            Sym::Char(' ') if self.count() == 0 => self.press(),
            Sym::Backspace if matches!(self.kind, Kind::Pick { .. }) => self.enter(".."),
            Sym::Char(c) if k.mods & (CTRL | ALT) == 0 => {
                if self.count() > 0 {
                    self.look_for(c);
                } else if let Some(i) = self.buttons.iter().position(|b| b.label.to_lowercase().starts_with(c.to_ascii_lowercase())) {
                    // Y and N, and so on
                    self.btn = i;
                    self.press();
                }
            }
            _ => return false,
        }
        true
    }

    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _r: Rect) -> bool {
        self.timeout.iter_mut().for_each(|t| t.0 = Instant::now());
        if self.waiting.is_some() {
            return false;
        }
        if let Mouse::Down(1) | Mouse::Double = m {
            if let Some(i) = self.buttons.iter().position(|b| b.rect.contains(x, y)) {
                self.btn = i;
                self.press();
                return true;
            }
        }
        if let Mouse::Up(_) = m {
            self.drag = false;
        }
        if let Mouse::Wheel(n) = m {
            match &mut self.kind {
                Kind::Text { area, edit: true } => area.scroll(n),
                Kind::Text { .. } => self.top = (self.top as i32 + n).max(0) as usize,
                Kind::Range { min, max, val } => *val = (*val - n.signum()).clamp(*min, *max),
                Kind::Date { y, m, d, .. } => month(y, m, d, n.signum()),
                Kind::Time { v, at, .. } => turn(v, *at, -n.signum()),
                _ => {
                    let most = (self.count().saturating_sub(self.rows) + self.cols - 1) as i32;
                    let n = if self.cols > 1 { n.signum() * self.cols as i32 } else { n.signum() };
                    self.top = (self.top as i32 + n).clamp(0, most as i32) as usize;
                }
            }
            return true;
        }
        if let Kind::List { marks, .. } = &self.kind {
            let cards = *marks == Marks::None;
            let menu = self.is_menu();
            let Some(i) = self.at_spot(x, y) else { return false };
            return match m {
                Mouse::Move if menu && i != self.cur => {
                    self.cur = i;
                    true
                }
                Mouse::Down(1) | Mouse::Double => {
                    self.cur = i;
                    self.btn = 0;
                    if !self.mark() && (menu || (cards && m == Mouse::Double)) {
                        self.go();
                    }
                    true
                }
                _ => false,
            };
        }
        if self.count() > 0 && self.body.contains(x, y) {
            let i = self.top + ((y - self.body.y) / ROW) as usize;
            if i >= self.count() {
                return false;
            }
            match m {
                Mouse::Down(1) | Mouse::Double => {
                    self.cur = i;
                    self.picked();
                    if !self.mark() && m == Mouse::Double {
                        self.go();
                    }
                    return true;
                }
                _ => return false,
            }
        }
        // the name field below the files
        if let Kind::Pick { typing, .. } = &mut self.kind {
            if matches!(m, Mouse::Down(1)) && y > self.body.bottom() {
                *typing = true;
                return true;
            }
        }
        if self.body.contains(x, y) || self.drag { self.body_mouse(m, x, y) } else { false }
    }

    fn tick(&mut self) -> bool {
        if let Some((t, d)) = self.timeout {
            if t.elapsed() > d && self.waiting.is_none() {
                self.timeout = None;
                self.answer = Some((5, String::new()));
            }
        }
        self.spin = self.spin.wrapping_add(1);
        self.waiting.is_some_and(|w| w.elapsed() > Duration::from_millis(500)) || matches!(self.kind, Kind::Info)
    }

    fn answer(&mut self) -> Option<(i32, String)> {
        self.answer.take()
    }
    fn form(self: Box<Self>) -> Option<Form> {
        Some(*self)
    }
    fn as_form(&mut self) -> Option<&mut Form> {
        Some(self)
    }
    fn paste(&mut self, t: &str) -> bool {
        if let Some(f) = self.typing_field() {
            f.insert(t.lines().next().unwrap_or(""));
            return true;
        }
        if let Kind::Text { area, edit: true } = &mut self.kind {
            area.insert(t);
            return true;
        }
        false
    }
    fn copy(&self) -> Option<String> {
        match &self.kind {
            Kind::Text { area, .. } => area.copy(),
            Kind::Message => Some(self.text.plain()),
            _ => None,
        }
    }
    fn dump(&self) -> String {
        let mut v = vec![format!("[{}]", self.title), self.text.plain()];
        match &self.kind {
            Kind::List { items, .. } => v.extend(items.iter().enumerate().map(|(i, t)| format!("{}{} | {}", if i == self.cur { ">" } else { " " }, t.tag, t.text.plain()))),
            Kind::Pick { dir, name, list, .. } => {
                v.push(format!("{} : {}", dir.display(), name.get()));
                v.extend(list.iter().map(|e| e.name.clone()));
            }
            Kind::Text { area, .. } => v.push(area.text()),
            Kind::Input(f) if !f.hidden => v.push(f.get()),
            _ => {}
        }
        v.push(self.buttons.iter().map(|b| format!("({})", b.label)).collect::<Vec<_>>().join(" "));
        v.join("\n")
    }
}

include!("page.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::LOOKS;

    fn form(args: &[&str]) -> Option<Form> {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Form::parse(&v, Path::new("/"))
    }
    fn keys(f: &mut Form, s: &str) -> Option<(i32, String)> {
        let mut c = Canvas::new(600, 400);
        f.draw(&mut c, Rect::new(0, 0, 600, 400), &LOOKS[0]);
        s.split_whitespace().for_each(|k| {
            f.key(&Key::parse(k).unwrap());
        });
        f.answer()
    }

    #[test]
    fn a_menu() {
        let m = ["--title", " A ", "--ok-label", "Go", "--default-item", "b", "--menu", "Pick", "0", "0", "0", "a", "First", "b", "Second", "c", "Third"];
        let mut f = form(&m).unwrap();
        assert_eq!(f.title, "A");
        assert_eq!(keys(&mut f, "down enter"), Some((0, "c".into())));
        assert_eq!(keys(&mut form(&m).unwrap(), "up enter"), Some((0, "a".into())));
        assert_eq!(keys(&mut form(&m).unwrap(), "esc"), Some((255, "".into())));
        assert_eq!(keys(&mut form(&m).unwrap(), "tab enter"), Some((1, "".into())));
        assert_eq!(keys(&mut form(&m).unwrap(), "a enter"), Some((0, "a".into())));
        // with the mouse
        let mut f = form(&m).unwrap();
        keys(&mut f, "");
        let q = f.spots[2].1;
        f.mouse(Mouse::Move, q.x + 5, q.y + 5, Rect::default());
        assert_eq!((f.cur, f.answer()), (2, None));
        f.mouse(Mouse::Down(1), q.x + 5, q.y + 5, Rect::default());
        assert_eq!(f.answer(), Some((0, "c".into())));
    }

    #[test]
    fn lines_say_what_people_need() {
        let f = form(&["--item-help", "--menu", "x", "0", "0", "0", "Show", "Show the tiles: ON", "h", "City", "Weather for: Vienna", "h", "3", "» Kilobyte Update", "Get it", "5", "minutes", "", "HomeNet", "▂▄▆_  secured", ""]).unwrap();
        let t = |i: usize| { let l = f.line_of(i); (l.name, l.more, l.switch) };
        assert_eq!(t(0), ("Show them".into(), "h".into(), Some(true)));
        assert_eq!(t(1), ("Weather for".into(), "Vienna".into(), None));
        assert_eq!(t(3).0, "5");
        assert_eq!(t(3).1, "minutes");
        assert_eq!(t(4).0, "HomeNet");
        assert_eq!(f.line_of(1).icon, "Today");
        let p = prose("BIG NEWS\n════════\n\nSome text.\n  a   b\n", 300);
        assert_eq!(p.iter().map(|l| l.0).collect::<String>(), "httm");
    }

    #[test]
    fn marks() {
        let mut f = form(&["--separate-output", "--checklist", "t", "0", "0", "0", "a b", "1", "on", "c", "2", "off"]).unwrap();
        assert_eq!(keys(&mut f, "down space enter"), Some((0, "a b\nc\n".into())));
        let mut f = form(&["--checklist", "t", "0", "0", "0", "a b", "1", "on", "c", "2", "off"]).unwrap();
        assert_eq!(keys(&mut f, "down space enter"), Some((0, "\"a b\" c".into())));
        let mut f = form(&["--radiolist", "t", "0", "0", "0", "a", "1", "on", "c", "2", "off"]).unwrap();
        assert_eq!(keys(&mut f, "down space enter"), Some((0, "c".into())));
    }

    #[test]
    fn questions_and_fields() {
        assert_eq!(keys(&mut form(&["--yesno", "Sure?", "0", "0"]).unwrap(), "enter"), Some((0, "".into())));
        assert_eq!(keys(&mut form(&["--defaultno", "--yesno", "Sure?", "0", "0"]).unwrap(), "enter"), Some((1, "".into())));
        assert_eq!(keys(&mut form(&["--yesno", "Sure?", "0", "0"]).unwrap(), "n"), Some((1, "".into())));
        assert_eq!(keys(&mut form(&["--inputbox", "Name", "0", "0", "old"]).unwrap(), "x y enter"), Some((0, "xy".into())));
        assert_eq!(keys(&mut form(&["--extra-button", "--inputbox", "Name", "0", "0", "old"]).unwrap(), "tab enter"), Some((3, "old".into())));
        assert_eq!(keys(&mut form(&["--rangebox", "N", "0", "0", "1", "9", "4"]).unwrap(), "right right enter"), Some((0, "6".into())));
        assert_eq!(keys(&mut form(&["--infobox", "Wait", "0", "0"]).unwrap(), ""), Some((0, "".into())));
        assert!(form(&["--treeview", "x"]).is_none() && form(&["--title"]).is_none());
    }

    #[test]
    fn dates() {
        assert_eq!((weekday(2026, 12, 23), weekday(2024, 2, 29), weekday(2000, 1, 1)), (2, 3, 5));
        let c = ["--date-format", "%Y-%m-%d", "--calendar", "x", "0", "0", "31", "12", "2026"];
        assert_eq!(keys(&mut form(&c).unwrap(), "right enter"), Some((0, "2027-01-01".into())));
        assert_eq!(keys(&mut form(&c).unwrap(), "pagedown pagedown enter"), Some((0, "2027-02-28".into())));
        let mut f = form(&["--timebox", "x", "0", "0", "23", "59", "7"]).unwrap();
        assert_eq!(keys(&mut f, "up right down enter"), Some((0, "00:58:07".into())));
    }

    #[test]
    fn choosing_a_file() {
        let d = std::env::temp_dir().join(format!("mb-form-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), "x").unwrap();
        std::fs::write(d.join("sub/b.txt"), "x").unwrap();
        let p = format!("{}/", d.display());
        let mut f = form(&["--fselect", &p, "0", "0"]).unwrap();
        // "..", "sub", "a.txt"
        assert_eq!(keys(&mut f, "down enter"), None);
        assert_eq!(keys(&mut f, "down enter"), Some((0, format!("{}sub/b.txt", p))));
        let mut f = form(&["--fselect", &p, "0", "0"]).unwrap();
        assert_eq!(keys(&mut f, "tab n e w enter"), Some((0, format!("{}new", p))));
        assert_eq!(keys(&mut form(&["--dselect", &p, "0", "0"]).unwrap(), "down enter"), Some((0, format!("{}sub/", p))));
        assert_eq!(keys(&mut form(&["--dselect", &p, "0", "0"]).unwrap(), "down space enter"), Some((0, format!("{}sub/", p))));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn text_keeps_its_colours_and_wraps() {
        let r = Rich::new("one \\Z1red\\Zn two\\nnext");
        assert_eq!(r.plain(), "one red two\nnext");
        assert_eq!(r.lines[0][4], ('r', 1));
        assert!(!r.mono && Rich::new("a    b").mono);
        let long = Rich::new(&"word ".repeat(50));
        assert!(long.wrapped(200).iter().all(|l| long.width(l) <= 200) && long.height(200) > 100);
    }

    #[test]
    fn every_kind_draws_in_any_size_and_over_another() {
        let all: [&[&str]; 8] = [
            &["--title", "T", "--msgbox", "Hello\\nthere", "0", "0"],
            &["--gauge", "x", "0", "0", "30"],
            &["--calendar", "x", "0", "0"],
            &["--timebox", "x", "0", "0"],
            &["--rangebox", "x", "0", "0", "1", "1", "1"],
            &["--item-help", "--menu", "x", "0", "0", "0", "a", "b", "c"],
            &["--textbox", "/etc/passwd", "0", "0"],
            &["--fselect", "/", "0", "0"],
        ];
        for a in all {
            for (w, h) in [(900, 600), (320, 200), (90, 60)] {
                let mut f = form(a).unwrap().over(form(&["--title", "Main", "--menu", "m", "0", "0", "0", "a", "b"]).unwrap());
                f.draw(&mut Canvas::new(w, h), Rect::new(0, 0, w, h), &LOOKS[1]);
                f.wait();
                f.tick();
                f.draw(&mut Canvas::new(w, h), Rect::new(3, 3, w - 6, h - 6), &LOOKS[1]);
            }
        }
    }
}
