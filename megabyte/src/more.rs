//! More small programs of the desktop's own: the trash, to-do lists, a journal,
//! the weather, a converter, clocks of the world, cards to learn with, a
//! piano, a recorder and a minute to breathe.
use crate::apps::{answered, asking, draw_tools, tool_at, Asking};
use crate::edit::{Area, Field};
use crate::gfx::{fit, mix, text_width, wrap, Canvas, Color, Rect};
use crate::icons;
use crate::keys::{Key, Sym, CTRL};
use crate::look::{hash, home, kilobyte_setting, Look};
use crate::natives::{button, scroll_mark, well, Ask, Mouse, Native, MONTHS};
use crate::sys;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant, SystemTime};

const LIB: &str = "/usr/lib/kilobyte";

fn own(name: &str) -> PathBuf {
    home().join(".local/share/megabyte").join(name)
}
/// Write a file whole or not at all.
fn keep(p: &Path, t: &str) -> bool {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let new = p.with_extension("new");
    std::fs::write(&new, t).is_ok() && std::fs::rename(&new, p).is_ok()
}
fn head(c: &mut Canvas, r: Rect, l: &Look, icon: &str, title: &str, more: &str) -> Rect {
    const H: i32 = 62;
    let band = mix(l.panel, l.accent, 26);
    c.fill(Rect::new(r.x, r.y, r.w, H), band);
    c.fill(Rect::new(r.x, r.y + H, r.w, 1), mix(band, l.accent, 90));
    let t = Rect::new(r.x + 14, r.y + 9, 44, 44);
    c.chip(t, mix(l.panel, l.accent, 80));
    icons::draw(c, t.x + 6, t.y + 6, 2, icon, "", "");
    let n = if text_width(title) * 2 < r.w - 90 { 2 } else { 1 };
    c.text_big(r.x + 70, r.y + if more.is_empty() { 15 } else { 5 }, &fit(title, (r.w - 80) / n), l.text, n);
    c.text_fit(r.x + 71, r.y + 40, r.w - 80, more, mix(l.text, band, 90));
    Rect::new(r.x, r.y + H + 1, r.w, r.h - H - 1)
}

// --- the trash ------------------------------------------------------------------------------
#[derive(Clone, PartialEq, Debug)]
struct Thrown {
    name: String,
    from: PathBuf,
    when: String,
    dir: bool,
}
pub struct Trash {
    all: Vec<Thrown>,
    sel: Vec<usize>,
    top: i32,
    rows: i32,
    looked: Instant,
    /// "Really?" for deleting: what, and the ones it is about.
    sure: Option<Vec<usize>>,
    asks: Vec<Ask>,
}
const BIN_TOOLS: [&str; 4] = ["Put back", "Delete for good", "", "Empty the trash"];
const BIN_ROW: i32 = 46;

pub fn bin() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map_or(home().join(".local/share"), PathBuf::from).join("Trash")
}
/// "%20" and the like, which other desktops write.
fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(n)) => {
                out.push(n);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn thrown(bin: &Path) -> Vec<Thrown> {
    let mut v: Vec<Thrown> = std::fs::read_dir(bin.join("files"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let info = std::fs::read_to_string(bin.join("info").join(format!("{}.trashinfo", name))).unwrap_or_default();
            let get = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").to_string();
            let p = get("Path=");
            // (Kilobyte writes the path as it is)
            let from = if Path::new(&p).parent().is_some_and(Path::is_dir) { p } else { unquote(&p) };
            Thrown { from: if from.is_empty() { home().join(&name) } else { from.into() }, when: get("DeletionDate="), dir: e.path().is_dir(), name }
        })
        .collect();
    v.sort_by(|a, b| b.when.cmp(&a.when).then(a.name.cmp(&b.name)));
    v
}
/// Back where it was (or beside it, when there is a new one there).
fn put_back(bin: &Path, t: &Thrown) -> std::io::Result<PathBuf> {
    if let Some(d) = t.from.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut to = t.from.clone();
    let mut n = 1;
    while to.symlink_metadata().is_ok() {
        n += 1;
        let stem = t.from.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let ext = t.from.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
        to = t.from.with_file_name(format!("{} ({}){}", stem, n, ext));
    }
    std::fs::rename(bin.join("files").join(&t.name), &to)?;
    let _ = std::fs::remove_file(bin.join("info").join(format!("{}.trashinfo", t.name)));
    Ok(to)
}
/// Put back the newest thing that was thrown away from there.
pub fn restore(from: &Path) -> bool {
    let b = bin();
    thrown(&b).iter().find(|t| t.from == from).is_some_and(|t| put_back(&b, t).is_ok())
}
fn gone(bin: &Path, t: &Thrown) -> std::io::Result<()> {
    let p = bin.join("files").join(&t.name);
    if p.symlink_metadata()?.is_dir() { std::fs::remove_dir_all(&p)? } else { std::fs::remove_file(&p)? }
    let _ = std::fs::remove_file(bin.join("info").join(format!("{}.trashinfo", t.name)));
    Ok(())
}

impl Trash {
    pub fn new() -> Trash {
        Trash { all: thrown(&bin()), sel: vec![], top: 0, rows: 1, looked: Instant::now(), sure: None, asks: vec![] }
    }
    fn look(&mut self) -> bool {
        self.looked = Instant::now();
        let new = thrown(&bin());
        if new == self.all {
            return false;
        }
        let keep: Vec<String> = self.sel.iter().filter_map(|i| self.all.get(*i)).map(|t| t.name.clone()).collect();
        self.sel = (0..new.len()).filter(|i| keep.contains(&new[*i].name)).collect();
        self.all = new;
        self.sure = None;
        true
    }
    fn act(&mut self, what: usize) {
        match what {
            0 => {
                let mut bad = vec![];
                for i in &self.sel {
                    if put_back(&bin(), &self.all[*i]).is_err() {
                        bad.push(self.all[*i].name.clone());
                    }
                }
                if !bad.is_empty() {
                    self.asks.push(Ask::Note("Trash".into(), format!("Could not be put back: {}", bad.join(", "))));
                }
            }
            1 if !self.sel.is_empty() => self.sure = Some(self.sel.clone()),
            3 if !self.all.is_empty() => self.sure = Some((0..self.all.len()).collect()),
            _ => {}
        }
        if what == 0 {
            self.look();
        }
    }
    fn answer_boxes(r: Rect) -> (Rect, Rect) {
        (Rect::new(r.w / 2 - 130, r.h / 2 + 24, 124, 30), Rect::new(r.w / 2 + 6, r.h / 2 + 24, 124, 30))
    }
    fn sure(&mut self, yes: bool) {
        let Some(v) = self.sure.take().filter(|_| yes) else { return };
        let bad = v.iter().filter(|i| gone(&bin(), &self.all[**i]).is_err()).count();
        if bad > 0 {
            self.asks.push(Ask::Note("Trash".into(), format!("{} could not be deleted.", bad)));
        }
        self.look();
    }
}

impl Native for Trash {
    fn title(&self) -> String {
        "Trash".into()
    }
    fn size(&self) -> (i32, i32) {
        (640, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let more = match self.all.len() { 0 => "It is empty".to_string(), 1 => "One thing, which can still be put back".into(), n => format!("{} things, which can still be put back", n) };
        let b = head(c, r, l, "Trash", "Trash", &more);
        draw_tools(c, Rect::new(b.x + 6, b.y, b.w, b.h), &BIN_TOOLS, 10, l, |i| i == 0 && !self.sel.is_empty());
        let i = Rect::new(b.x + 14, b.y + 46, b.w - 28, b.h - 58);
        self.rows = (i.h / BIN_ROW).max(1);
        self.top = self.top.clamp(0, (self.all.len() as i32 - self.rows).max(0));
        for (k, t) in self.all.iter().enumerate().skip(self.top as usize).take(self.rows as usize) {
            let q = Rect::new(i.x, i.y + (k as i32 - self.top) * BIN_ROW, i.w - 12, BIN_ROW - 6);
            let on = self.sel.contains(&k);
            c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
            c.chip_in(q, 1, if on { mix(l.panel, l.accent, 60) } else { mix(l.panel, l.text, 14) });
            icons::draw(c, q.x + 8, q.y + 4, 2, icons::file_kind(&t.name, t.dir), "", "");
            c.text_fit(q.x + 50, q.y + 4, q.w - 60, &t.from.file_name().map_or(t.name.clone(), |n| n.to_string_lossy().into_owned()), l.text);
            let h = home();
            let at = t.from.parent().map_or(String::new(), |d| d.strip_prefix(&h).map_or(d.display().to_string(), |d| if d.as_os_str().is_empty() { "Home".into() } else { d.display().to_string() }));
            c.text_fit(q.x + 50, q.y + 21, q.w - 60, &format!("from {}   {}", at, t.when.replace('T', "  ").get(..17).unwrap_or(&t.when)), l.dim);
        }
        if self.all.is_empty() {
            icons::draw(c, i.x + i.w / 2 - 32, i.y + 40, 4, "Trash", "", "");
            c.text_center(Rect::new(i.x, i.y + 116, i.w, 18), "What you throw away waits here until you want it back.", l.dim);
        }
        scroll_mark(c, Rect::new(i.right() - 7, i.y, 7, i.h), self.top, self.rows, self.all.len() as i32, l);
        if let Some(v) = &self.sure {
            c.shade(r, l.line, 130);
            let k = Rect::new(r.x + r.w / 2 - 180, r.y + r.h / 2 - 66, 360, 134);
            c.chip_line(k, mix(l.panel, l.text, 70), l.panel);
            let t = if v.len() == 1 { fit(&self.all[v[0]].name, 200) } else { format!("{} things", v.len()) };
            c.text_center(Rect::new(k.x, k.y + 18, k.w, 18), &format!("Delete {} for good?", t), l.text);
            c.text_center(Rect::new(k.x, k.y + 44, k.w, 18), "Nobody can bring it back then.", l.dim);
            let (yes, no) = Trash::answer_boxes(r);
            button(c, yes.shift(r.x, r.y), "Delete", l, false);
            button(c, no.shift(r.x, r.y), "Keep", l, true);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if self.sure.is_some() {
            match k.sym {
                Sym::Esc | Sym::Enter => self.sure(false),
                Sym::Char('d' | 'y') => self.sure(true),
                _ => return false,
            }
            return true;
        }
        let at = self.sel.last().copied();
        match k.sym {
            Sym::Down => self.sel = if self.all.is_empty() { vec![] } else { vec![at.map_or(0, |i| (i + 1).min(self.all.len() - 1))] },
            Sym::Up => self.sel = at.map_or(vec![], |i| vec![i.saturating_sub(1)]),
            Sym::Char('a') if k.mods & CTRL != 0 => self.sel = (0..self.all.len()).collect(),
            Sym::Enter => self.act(0),
            Sym::Delete => self.act(1),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        if let Some(i) = self.sel.last() {
            self.top = self.top.min(*i as i32).max(*i as i32 + 1 - self.rows);
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if self.sure.is_some() {
            if let Mouse::Down(1) = m {
                let (yes, no) = Trash::answer_boxes(r);
                if yes.contains(x, y) { self.sure(true) } else if no.contains(x, y) { self.sure(false) }
                return true;
            }
            return false;
        }
        match m {
            Mouse::Wheel(n) => self.top += n.signum(),
            Mouse::Down(b) => {
                if let Some(i) = tool_at(&BIN_TOOLS, 73, x - 6, y) {
                    self.act(i);
                } else {
                    let i = self.top + (y - 109).div_euclid(BIN_ROW);
                    if y >= 109 && (i as usize) < self.all.len() {
                        let i = i as usize;
                        // one click after the other chooses several
                        match self.sel.iter().position(|s| *s == i) {
                            Some(k) if b == 1 => { self.sel.remove(k); }
                            None => self.sel.push(i),
                            _ => {}
                        }
                        if b == 3 {
                            self.asks.push(Ask::Menu([("Put back", "0"), ("Delete for good", "1")].map(|(t, a)| (t.to_string(), a.to_string())).to_vec()));
                        }
                    } else {
                        self.sel.clear();
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn menu(&mut self, a: &str) {
        self.act(a.parse().unwrap_or(9));
    }
    fn tick(&mut self) -> bool {
        self.looked.elapsed() > Duration::from_millis(700) && self.look()
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("{} in the trash\n{}", self.all.len(), self.all.iter().map(|t| format!("{} {}", t.name, t.from.display())).collect::<Vec<_>>().join("\n"))
    }
}

// --- to do ------------------------------------------------------------------------------------
/// ~/.local/share/megabyte/todo.txt: "# a list", "- to do", "x done".
pub struct Todo {
    lists: Vec<(String, Vec<(bool, String)>)>,
    at: usize,
    field: Field,
    top: i32,
    rows: i32,
    naming: bool,
    asks: Vec<Ask>,
}
const TODO_W: i32 = 170;

impl Todo {
    pub fn new() -> Todo {
        let t = std::fs::read_to_string(own("todo.txt")).unwrap_or_default();
        let mut lists: Vec<(String, Vec<(bool, String)>)> = vec![];
        for l in t.lines() {
            match (l.split_at_checked(2), lists.last_mut()) {
                (Some(("# ", n)), _) => lists.push((n.into(), vec![])),
                (Some(("- ", n)), Some(v)) => v.1.push((false, n.into())),
                (Some(("x ", n)), Some(v)) => v.1.push((true, n.into())),
                _ => {}
            }
        }
        if lists.is_empty() {
            lists = vec![("To do".into(), vec![]), ("Shopping".into(), vec![])];
        }
        Todo { lists, at: 0, field: Field::default(), top: 0, rows: 1, naming: false, asks: vec![] }
    }
    fn save(&mut self) {
        let t: String = self.lists.iter().map(|(n, v)| format!("# {}\n{}", n, v.iter().map(|(d, t)| format!("{} {}\n", if *d { 'x' } else { '-' }, t)).collect::<String>())).collect();
        if !keep(&own("todo.txt"), &t) {
            self.asks.push(Ask::Note("To Do".into(), "Your list could not be saved. Is the disk full?".into()));
        }
    }
    fn enter(&mut self) {
        let t = self.field.get().trim().replace('\n', " ");
        self.field = Field::default();
        if t.is_empty() {
            self.naming = false;
            return;
        }
        if std::mem::take(&mut self.naming) {
            self.lists.push((t, vec![]));
            self.at = self.lists.len() - 1;
        } else {
            // new things come before what is done
            let v = &mut self.lists[self.at].1;
            let i = v.iter().position(|x| x.0).unwrap_or(v.len());
            v.insert(i, (false, t));
        }
        self.save();
    }
}
impl Native for Todo {
    fn title(&self) -> String {
        "To Do".into()
    }
    fn size(&self) -> (i32, i32) {
        (620, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.fill(Rect::new(r.x, r.y, TODO_W, r.h), mix(l.panel, l.line, 70));
        c.text_big(r.x + 14, r.y + 14, "To Do", l.text, 2);
        for (i, (n, v)) in self.lists.iter().enumerate() {
            let q = Rect::new(r.x + 8, r.y + 58 + i as i32 * 34, TODO_W - 16, 30);
            if q.bottom() > r.bottom() - 44 {
                break;
            }
            let on = i == self.at && !self.naming;
            if on {
                c.chip(q, l.accent);
            }
            let open = v.iter().filter(|x| !x.0).count().to_string();
            c.text_fit(q.x + 10, q.y + 7, q.w - 40, n, if on { l.on_accent } else { l.text });
            c.text(q.right() - text_width(&open) - 10, q.y + 7, &open, if on { l.on_accent } else { l.dim });
        }
        button(c, Rect::new(r.x + 8, r.bottom() - 40, TODO_W - 16, 30), "+ New list", l, self.naming);
        let b = Rect::new(r.x + TODO_W + 14, r.y + 14, r.w - TODO_W - 28, 32);
        self.field.draw(c, b, l, true);
        if self.field.text.is_empty() {
            c.text(b.x + 14, b.y + 8, if self.naming { "What is the new list called?" } else { "Something to do… (Enter)" }, l.dim);
        }
        let v = &self.lists[self.at].1;
        let i = Rect::new(b.x, b.bottom() + 12, b.w, r.bottom() - b.bottom() - 26);
        self.rows = (i.h / 36).max(1);
        self.top = self.top.clamp(0, (v.len() as i32 - self.rows).max(0));
        for (k, (done, t)) in v.iter().enumerate().skip(self.top as usize).take(self.rows as usize) {
            let q = Rect::new(i.x, i.y + (k as i32 - self.top) * 36, i.w - 12, 32);
            c.chip(q, mix(l.panel, l.text, 40));
            c.chip_in(q, 1, mix(l.panel, l.text, if *done { 4 } else { 14 }));
            let o = Rect::new(q.x + 9, q.y + 8, 16, 16);
            c.round(o, 8, if *done { l.accent } else { mix(l.panel, l.text, 140) });
            if *done {
                (0..3).for_each(|d| c.fill(Rect::new(o.x + 3 + d, o.y + 7 + d, 2, 2), l.on_accent));
                (0..6).for_each(|d| c.fill(Rect::new(o.x + 6 + d, o.y + 9 - d, 2, 2), l.on_accent));
            } else {
                c.round(o.inset(2), 6, l.panel);
            }
            let x = c.text_fit(q.x + 36, q.y + 8, q.w - 70, t, if *done { l.dim } else { l.text });
            if *done {
                c.fill(Rect::new(q.x + 36, q.y + 16, x - q.x - 36, 1), l.dim);
            }
            c.text(q.right() - 22, q.y + 8, "×", l.dim);
        }
        if v.is_empty() {
            c.text_center(Rect::new(i.x, i.y + 40, i.w, 18), "Nothing to do here. Enjoy it!", l.dim);
        } else if v.iter().all(|x| x.0) {
            c.text_center(Rect::new(i.x, i.y + (v.len() as i32 * 36 + 14).min(i.h - 18), i.w, 18), "All done. Well done!", l.accent);
        }
        scroll_mark(c, Rect::new(i.right() - 7, i.y, 7, i.h), self.top, self.rows, v.len() as i32, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter => self.enter(),
            Sym::Esc if self.naming || !self.field.text.is_empty() => (self.naming, self.field) = (false, Field::default()),
            Sym::PageDown => self.top += self.rows,
            Sym::PageUp => self.top -= self.rows,
            Sym::Tab => (self.at, self.top) = ((self.at + 1) % self.lists.len(), 0),
            _ => return self.field.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top += n.signum(),
            Mouse::Down(b) if x < TODO_W => {
                if y > r.h - 42 {
                    self.naming = !self.naming;
                } else {
                    let i = (y - 58).div_euclid(34);
                    if y >= 58 && (i as usize) < self.lists.len() {
                        (self.at, self.top, self.naming) = (i as usize, 0, false);
                        if b == 3 {
                            self.asks.push(Ask::Menu(vec![("Remove what is done".into(), "done".into()), ("Delete this list".into(), "list".into())]));
                        }
                    }
                }
            }
            Mouse::Down(1) if y >= 58 => {
                let i = (self.top + (y - 58) / 36) as usize;
                let v = &mut self.lists[self.at].1;
                if i < v.len() && y < 58 + self.rows * 36 {
                    if x > r.w - 56 {
                        v.remove(i);
                    } else {
                        // done things go to the end, others come back before them
                        let (d, t) = v.remove(i);
                        let k = if d { v.iter().position(|x| x.0).unwrap_or(v.len()) } else { v.len() };
                        v.insert(k, (!d, t));
                    }
                    self.save();
                }
            }
            Mouse::Down(1) => self.field.click(x - TODO_W - 14, r.w - TODO_W - 28),
            _ => return false,
        }
        true
    }
    fn menu(&mut self, a: &str) {
        match a {
            "done" => self.lists[self.at].1.retain(|x| !x.0),
            "list" if self.lists.len() > 1 => {
                self.lists.remove(self.at);
                self.at = 0;
            }
            _ => self.lists[self.at].1.clear(),
        }
        self.save();
    }
    fn paste(&mut self, t: &str) -> bool {
        self.field.insert(t);
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.lists.iter().map(|(n, v)| format!("# {}\n{}", n, v.iter().map(|x| format!("{} {}", if x.0 { 'x' } else { '-' }, x.1)).collect::<Vec<_>>().join("\n"))).collect::<Vec<_>>().join("\n")
    }
}

// --- the journal ----------------------------------------------------------------------------------
/// Days since 1 March 0000, and back: for going from day to day.
fn day_number(y: i32, m: i32, d: i32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
}
fn day_date(n: i32) -> (i32, i32, i32) {
    let (era, doe) = (n.div_euclid(146097), n.rem_euclid(146097));
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i32, m, doy - (153 * mp + 2) / 5 + 1)
}
pub struct Journal {
    day: i32,
    today: i32,
    mood: usize,
    area: Area,
    drag: bool,
    saved: Instant,
    inside: Rect,
}
const MOODS: [(&str, Color); 5] = [("Awful", 0x6d7b98), ("Not so good", 0x4a86f0), ("All right", 0xf5c542), ("Good", 0x8fcf4a), ("Wonderful", 0xff7a59)];

impl Journal {
    pub fn new() -> Journal {
        let t = sys::now();
        let d = day_number(t.year + 1900, t.month + 1, t.day);
        let mut j = Journal { day: d, today: d, mood: 0, area: Area::new(""), drag: false, saved: Instant::now(), inside: Rect::default() };
        j.load();
        j
    }
    fn file(&self) -> PathBuf {
        let (y, m, d) = day_date(self.day);
        home().join("Documents/Journal").join(format!("{:04}-{:02}-{:02}.txt", y, m, d))
    }
    fn load(&mut self) {
        let t = std::fs::read_to_string(self.file()).unwrap_or_default();
        let (mood, text) = match t.split_once('\n') {
            Some((a, rest)) if a.starts_with("Mood: ") => (MOODS.iter().position(|m| m.0 == &a[6..]).map_or(0, |i| i + 1), rest.trim_start_matches('\n').to_string()),
            _ => (0, t.clone()),
        };
        (self.mood, self.area) = (mood, Area::new(&text));
    }
    fn save(&mut self) {
        self.saved = Instant::now();
        self.area.changed = false;
        let t = self.area.text();
        if t.trim().is_empty() && self.mood == 0 {
            let _ = std::fs::remove_file(self.file());
            return;
        }
        let m = if self.mood > 0 { format!("Mood: {}\n\n", MOODS[self.mood - 1].0) } else { String::new() };
        keep(&self.file(), &(m + &t));
    }
    fn go(&mut self, n: i32) {
        if self.area.changed {
            self.save();
        }
        self.day = n.min(self.today);
        self.load();
    }
    fn face(i: i32, r: Rect) -> Rect {
        Rect::new(r.w - 5 * 40 - 12 + i * 40, 72, 34, 34)
    }
}
impl Native for Journal {
    fn title(&self) -> String {
        "Journal".into()
    }
    fn size(&self) -> (i32, i32) {
        (600, 460)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let (y, m, d) = day_date(self.day);
        let name = ["Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday"][self.day.rem_euclid(7) as usize];
        let ago = match self.today - self.day { 0 => "Today".to_string(), 1 => "Yesterday".into(), n => format!("{} days ago", n) };
        head(c, r, l, "mb:journal", &format!("{}, {} {} {}", name, d, MONTHS[m as usize - 1], y), &ago);
        for (i, (t, on)) in [("← Before", true), ("After →", self.day < self.today), ("Today", self.day < self.today)].into_iter().enumerate() {
            if on {
                button(c, Rect::new(r.x + 14 + i as i32 * 86, r.y + 74, 82, 28), t, l, false);
            }
        }
        for (i, (_, tint)) in MOODS.iter().enumerate() {
            let q = Journal::face(i as i32, r).shift(r.x, r.y);
            let on = self.mood == i + 1;
            c.round(q, 16, if on { l.text } else { mix(l.panel, l.text, 60) });
            c.round(q.inset(if on { 3 } else { 1 }), 14, if on || self.mood == 0 { *tint } else { mix(*tint, l.panel, 150) });
            for x in [10, 20] {
                c.fill(Rect::new(q.x + x, q.y + 11, 4, 5), 0x1b1726);
            }
            // from a frown to a laugh
            let bend = [-4, -2, 0, 3, 5][i];
            for x in 0..14 {
                let u = (x - 6) as f32 / 7.0;
                let y = 22 + (bend as f32 * (0.5 - u * u)) as i32;
                c.fill(Rect::new(q.x + 10 + x, q.y + y, 1, if i == 4 { 4 } else { 2 }), 0x1b1726);
            }
        }
        let i = Rect::new(r.x + 14, r.y + 114, r.w - 28, r.h - 128);
        well(c, i, l);
        self.inside = i.shift(-r.x, -r.y);
        self.area.draw(c, Rect::new(i.x + 8, i.y + 8, i.w - 12, i.h - 14), l, true);
        if self.area.lines.len() == 1 && self.area.lines[0].is_empty() {
            c.text(i.x + 24, i.y + 8, if self.day == self.today { "How was your day?" } else { "Nothing was written that day." }, l.dim);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::PageUp => self.go(self.day - 1),
            Sym::PageDown => self.go(self.day + 1),
            Sym::F(1) => return false,
            _ => return self.area.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let i = self.inside;
        match m {
            Mouse::Down(1) if y < i.y => {
                match (x - 14).div_euclid(86) {
                    k @ 0..=2 if (74..102).contains(&y) => self.go([self.day - 1, self.day + 1, self.today][k as usize]),
                    _ => {
                        if let Some(k) = (0..5).find(|k| Journal::face(*k, r).contains(x, y)) {
                            self.mood = if self.mood == k as usize + 1 { 0 } else { k as usize + 1 };
                            self.save();
                        }
                    }
                }
            }
            Mouse::Down(1) => {
                self.area.click(x - i.x - 12, y - i.y - 8, false);
                self.drag = true;
            }
            Mouse::Double => self.area.word(),
            Mouse::Move if self.drag => self.area.click(x - i.x - 12, y - i.y - 8, true),
            Mouse::Up(_) => self.drag = false,
            Mouse::Wheel(n) => self.area.scroll(n),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.area.changed && self.saved.elapsed() > Duration::from_secs(2) {
            self.save();
        }
        false
    }
    fn closing(&mut self) -> bool {
        if self.area.changed {
            self.save();
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        self.area.insert(t);
        true
    }
    fn copy(&self) -> Option<String> {
        self.area.copy()
    }
    fn dump(&self) -> String {
        self.area.text()
    }
}

// --- the weather ----------------------------------------------------------------------------------------
#[derive(Default, Clone, PartialEq)]
struct Report {
    place: String,
    what: String,
    degrees: String,
    more: String,
    /// Day, lowest, highest, what.
    days: Vec<[String; 4]>,
}
/// What Kilobyte's kb-tiles keeps in tiles/weather.
fn report(t: &str) -> Option<Report> {
    let l: Vec<&str> = t.lines().collect();
    let (what, degrees) = l.get(1)?.trim_end().rsplit_once(' ').unwrap_or((l[1], ""));
    let days = l.iter().skip(4).filter_map(|d| {
        let w: Vec<&str> = d.split_whitespace().collect();
        (w.len() > 3).then(|| [w[0].to_string(), w[1].to_string(), w[2].to_string(), w[3..].join(" ")])
    });
    Some(Report { place: l[0].into(), what: what.trim().into(), degrees: degrees.into(), more: l.get(2).unwrap_or(&"").to_string(), days: days.collect() })
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sky {
    Sun,
    Some,
    Cloud,
    Rain,
    Snow,
    Storm,
    Fog,
}
/// The weather now, as far as it is known, and the degrees (Celsius).
pub fn weather_now() -> Option<(Sky, f32)> {
    let r = kilobyte_setting("tiles/weather").as_deref().and_then(report)?;
    let n: f32 = r.degrees.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?;
    Some((sky_for(&r.what), if r.degrees.ends_with('F') { (n - 32.0) / 1.8 } else { n }))
}
fn sky_for(t: &str) -> Sky {
    let t = t.to_lowercase();
    let has = |v: &[&str]| v.iter().any(|w| t.contains(w));
    if has(&["thunder"]) { Sky::Storm } else if has(&["snow", "blizzard", "sleet", "ice"]) { Sky::Snow } else if has(&["rain", "drizzle", "shower"]) { Sky::Rain } else if has(&["fog", "mist", "haze"]) { Sky::Fog } else if has(&["partly"]) { Sky::Some } else if has(&["cloud", "overcast"]) { Sky::Cloud } else { Sky::Sun }
}
pub struct Weather {
    now: Option<Report>,
    fetch: Option<Child>,
    asked: Instant,
    began: Instant,
    failed: bool,
    asks: Vec<Ask>,
}
impl Weather {
    pub fn new() -> Weather {
        let now = Instant::now();
        let mut w = Weather { now: None, fetch: None, asked: now, began: now, failed: false, asks: vec![] };
        w.read();
        w.get();
        w
    }
    fn read(&mut self) {
        self.now = kilobyte_setting("tiles/weather").as_deref().and_then(report);
    }
    fn get(&mut self) {
        self.asked = Instant::now();
        self.failed = false;
        // (it asks only when what is there is older than half an hour)
        self.fetch = Command::new(format!("{}/kb-tiles", LIB)).arg("refresh").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
        self.failed = self.fetch.is_none();
    }
    fn picture(c: &mut Canvas, x: i32, y: i32, n: i32, s: Sky, t: f32) {
        let sun = |c: &mut Canvas, cx: i32, cy: i32, r: i32| {
            for i in 0..8 {
                let a = i as f32 * 0.785 + t * 0.25;
                for d in [r + 3 * n, r + 4 * n + (((t * 2.0).sin() + 1.0) * n as f32) as i32] {
                    c.fill(Rect::new(cx + (a.cos() * d as f32) as i32 - n / 2, cy + (a.sin() * d as f32) as i32 - n / 2, n, n), 0xffc845);
                }
            }
            c.round(Rect::new(cx - r, cy - r, 2 * r, 2 * r), r, 0xffd35c);
        };
        let cloud = |c: &mut Canvas, x: i32, y: i32, tint: Color| {
            for (a, b, r) in [(5, 8, 4), (10, 5, 5), (16, 8, 4)] {
                c.round(Rect::new(x + (a - r) * n, y + (b - r) * n, 2 * r * n, 2 * r * n), r * n, tint);
            }
            c.round(Rect::new(x + n, y + 7 * n, 19 * n, 5 * n), 2 * n, tint);
        };
        let drift = ((t * 0.5).sin() * 1.5 * n as f32) as i32;
        match s {
            Sky::Sun => sun(c, x + 11 * n, y + 9 * n, 6 * n),
            Sky::Some => {
                sun(c, x + 15 * n, y + 6 * n, 5 * n);
                cloud(c, x + drift, y + 6 * n, 0xf4f4ff);
            }
            Sky::Fog => {
                for i in 0..5 {
                    let d = ((t * 0.6 + i as f32).sin() * 2.0 * n as f32) as i32;
                    c.round(Rect::new(x + n * (2 - i % 2) + d, y + n * (2 + i * 4), n * 18, n * 2), n, mix(0xd8d8e6, 0x8f95b8, i as u32 * 40));
                }
            }
            _ => {
                let dark = if s == Sky::Storm { 0x7a7f9a } else if s == Sky::Cloud { 0xe4e6f0 } else { 0xb4bace };
                if s == Sky::Cloud {
                    cloud(c, x + 4 * n - drift, y - n, 0xb4bace);
                }
                cloud(c, x + drift, y + n, dark);
                for i in 0..if s == Sky::Cloud { 0 } else { 9 } {
                    let speed = if s == Sky::Snow { 5.0 } else { 17.0 };
                    let f = (t * speed + i as f32 * 3.7).rem_euclid(9.0);
                    let px = x + n * (2 + i * 2) + if s == Sky::Snow { ((t * 2.0 + i as f32).sin() * n as f32) as i32 } else { -(f * n as f32 * 0.25) as i32 };
                    let q = Rect::new(px, y + 13 * n + (f * n as f32) as i32, n, if s == Sky::Snow { n } else { 2 * n });
                    c.fill(q, if s == Sky::Snow { 0xffffff } else { 0x5aa8f0 });
                }
                if s == Sky::Storm && t.rem_euclid(3.0) < 0.35 {
                    for (i, (a, b)) in [(11, 12), (10, 14), (9, 16), (11, 16), (10, 18), (9, 20)].iter().enumerate() {
                        c.fill(Rect::new(x + a * n, y + b * n, n * if i == 3 { 1 } else { 2 }, 2 * n), 0xffe27a);
                    }
                }
            }
        }
    }
}
impl Native for Weather {
    fn title(&self) -> String {
        "Weather".into()
    }
    fn size(&self) -> (i32, i32) {
        (560, 400)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let t = self.began.elapsed().as_secs_f32();
        let kind = self.now.as_ref().map_or(Sky::Some, |n| sky_for(&n.what));
        let (top, low) = match kind {
            Sky::Sun | Sky::Some => (0x3f7fd0, 0xa8d4f0),
            Sky::Storm => (0x23243c, 0x555a78),
            Sky::Snow => (0x7f95b8, 0xd4dfec),
            _ => (0x4a5a78, 0x8f9db4),
        };
        for y in (0..r.h).step_by(4) {
            c.fill(Rect::new(r.x, r.y + y, r.w, 4), mix(top, low, (y * 256 / r.h.max(1)) as u32));
        }
        let white = 0xffffff;
        match &self.now {
            Some(n) => {
                c.text_fit(r.x + 24, r.y + 20, r.w - 48, &n.place, white);
                c.text_big(r.x + 24, r.y + 48, &n.degrees, white, if r.w > 420 { 5 } else { 3 });
                Weather::picture(c, r.x + r.w - 190, r.y + 36, 7, kind, t);
                c.text_big(r.x + 24, r.y + 142, &fit(&n.what, (r.w - 60) / 2), white, 2);
                c.text_fit(r.x + 25, r.y + 184, r.w - 48, &n.more, mix(white, top, 40));
                let w = (r.w - 48 - 16) / 3;
                for (i, d) in n.days.iter().take(3).enumerate() {
                    let q = Rect::new(r.x + 24 + i as i32 * (w + 8), r.y + 216, w, r.h - 216 - 52);
                    c.shade(q, 0x0a1020, 80);
                    c.text(q.x + 12, q.y + 10, if i == 0 { "Today" } else { &d[0] }, white);
                    Weather::picture(c, q.x + 14, q.y + 38, 3, sky_for(&d[3]), t + i as f32);
                    c.text(q.right() - text_width(&d[2]) - 12, q.y + 38, &d[2], white);
                    c.text(q.right() - text_width(&d[1]) - 12, q.y + 58, &d[1], mix(white, top, 90));
                }
            }
            None => {
                Weather::picture(c, r.x + r.w / 2 - 80, r.y + 50, 7, Sky::Some, t);
                let s = if self.failed { "The weather cannot be had right now. Is the computer connected to the Internet?" } else { "Looking out of the window…" };
                for (i, s) in wrap(s, r.w - 80).iter().enumerate() {
                    c.text_center(Rect::new(r.x, r.y + 226 + i as i32 * 18, r.w, 18), s, white);
                }
            }
        }
        button(c, Rect::new(r.x + 24, r.bottom() - 42, 130, 30), "Another place", l, false);
        button(c, Rect::new(r.x + 162, r.bottom() - 42, 90, 30), "Again", l, false);
        c.text(r.right() - text_width("From wttr.in") - 24, r.bottom() - 35, "From wttr.in", mix(white, low, 90));
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if m == Mouse::Down(1) && y > r.h - 44 {
            if (24..154).contains(&x) {
                self.asks.push(Ask::Start("Settings:Tiles".into()));
            } else if (162..252).contains(&x) {
                let _ = std::fs::remove_file(home().join(".config/kilobyte/tiles/attempt"));
                self.get();
                return true;
            }
        }
        false
    }
    fn tick(&mut self) -> bool {
        if let Some(p) = &mut self.fetch {
            if p.try_wait().is_ok_and(|s| s.is_some()) {
                self.fetch = None;
                self.read();
                self.failed = self.now.is_none();
            }
        }
        if self.fetch.is_none() && self.asked.elapsed() > Duration::from_secs(if self.now.is_some() { 900 } else { 60 }) {
            self.get();
        }
        if self.asked.elapsed() > Duration::from_secs(3) && self.now.is_none() {
            self.read();
        }
        true
    }
    fn lively(&self) -> bool {
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.now.as_ref().map_or(format!("no weather {}", self.failed), |n| format!("{} {} {}", n.place, n.what, n.degrees))
    }
}

// --- the converter ----------------------------------------------------------------------------------------
type Unit = (&'static str, f64, f64);
/// Units: a name, times what, plus what gives the first one.
const UNITS: [(&str, &[Unit]); 8] = [
    ("Length", &[("centimetres", 0.01, 0.0), ("metres", 1.0, 0.0), ("kilometres", 1000.0, 0.0), ("inches", 0.0254, 0.0), ("feet", 0.3048, 0.0), ("yards", 0.9144, 0.0), ("miles", 1609.344, 0.0)]),
    ("Weight", &[("grams", 0.001, 0.0), ("kilograms", 1.0, 0.0), ("tonnes", 1000.0, 0.0), ("ounces", 0.028349523125, 0.0), ("pounds", 0.45359237, 0.0), ("stones", 6.35029318, 0.0)]),
    ("Temperature", &[("Celsius", 1.0, 0.0), ("Fahrenheit", 5.0 / 9.0, -160.0 / 9.0), ("Kelvin", 1.0, -273.15)]),
    ("Kitchen", &[("millilitres", 1.0, 0.0), ("litres", 1000.0, 0.0), ("teaspoons", 5.0, 0.0), ("tablespoons", 15.0, 0.0), ("cups (US)", 236.588, 0.0), ("pints (UK)", 568.26125, 0.0), ("gallons (US)", 3785.41, 0.0)]),
    ("Speed", &[("km/h", 1.0, 0.0), ("m/s", 3.6, 0.0), ("miles/h", 1.609344, 0.0), ("knots", 1.852, 0.0)]),
    ("Area", &[("square metres", 1.0, 0.0), ("hectares", 10000.0, 0.0), ("km²", 1e6, 0.0), ("square feet", 0.09290304, 0.0), ("acres", 4046.8564224, 0.0)]),
    ("Time", &[("seconds", 1.0, 0.0), ("minutes", 60.0, 0.0), ("hours", 3600.0, 0.0), ("days", 86400.0, 0.0), ("weeks", 604800.0, 0.0), ("years", 31557600.0, 0.0)]),
    ("Data", &[("kilobytes", 1e3, 0.0), ("megabytes", 1e6, 0.0), ("gigabytes", 1e9, 0.0), ("terabytes", 1e12, 0.0), ("mebibytes", 1048576.0, 0.0), ("floppy disks", 1474560.0, 0.0)]),
];
pub struct Convert {
    kind: usize,
    from: usize,
    field: Field,
    asks: Vec<Ask>,
}
fn convert(v: f64, a: &Unit, b: &Unit) -> f64 {
    (v * a.1 + a.2 - b.2) / b.1
}
impl Convert {
    pub fn new() -> Convert {
        Convert { kind: 0, from: 1, field: Field::new("1"), asks: vec![] }
    }
    fn value(&self) -> Option<f64> {
        crate::apps::calculate(&self.field.get().replace(',', "."), 0.0, true)
    }
    fn row(i: i32, r: Rect) -> Rect {
        Rect::new(160, 72 + i * 42, r.w - 174, 36)
    }
}
impl Native for Convert {
    fn title(&self) -> String {
        "Converter".into()
    }
    fn size(&self) -> (i32, i32) {
        (560, 390)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.fill(Rect::new(r.x, r.y, 146, r.h), mix(l.panel, l.line, 70));
        for (i, (n, _)) in UNITS.iter().enumerate() {
            let q = Rect::new(r.x + 8, r.y + 14 + i as i32 * 36, 130, 31);
            if i == self.kind {
                c.chip(q, l.accent);
            }
            c.text(q.x + 12, q.y + 8, n, if i == self.kind { l.on_accent } else { l.text });
        }
        let units = UNITS[self.kind].1;
        self.field.draw(c, Rect::new(r.x + 160, r.y + 16, 150, 34), l, true);
        c.text_fit(r.x + 322, r.y + 25, r.w - 332, &format!("{} are", units[self.from].0), l.text);
        for (i, u) in units.iter().enumerate() {
            let q = Convert::row(i as i32, r).shift(r.x, r.y);
            let on = i == self.from;
            c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
            c.chip_in(q, 1, if on { mix(l.panel, l.accent, 50) } else { mix(l.panel, l.text, 14) });
            c.text(q.x + 14, q.y + 10, u.0, l.dim);
            let t = self.value().map_or("?".into(), |v| crate::apps::number((convert(v, &units[self.from], u) * 1e6).round() / 1e6));
            c.text(q.right() - text_width(&t) - 14, q.y + 10, &t, l.text);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Up => self.from = self.from.saturating_sub(1),
            Sym::Down => self.from = (self.from + 1).min(UNITS[self.kind].1.len() - 1),
            Sym::Tab => (self.kind, self.from) = ((self.kind + 1) % UNITS.len(), 0),
            _ => return self.field.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if x < 146 {
            let i = (y - 14).div_euclid(36);
            if (0..UNITS.len() as i32).contains(&i) {
                (self.kind, self.from) = (i as usize, 0);
            }
        } else if let Some(i) = (0..UNITS[self.kind].1.len()).find(|i| Convert::row(*i as i32, r).contains(x, y)) {
            self.from = i;
        } else if y < 54 {
            self.field.click(x - 160, 150);
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        self.field.insert(t.trim());
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

// --- clocks of the world --------------------------------------------------------------------------------------
const CITIES: [(&str, &str); 28] = [
    ("Honolulu", "Pacific/Honolulu"), ("Los Angeles", "America/Los_Angeles"), ("Denver", "America/Denver"), ("Mexico City", "America/Mexico_City"), ("Chicago", "America/Chicago"), ("New York", "America/New_York"), ("São Paulo", "America/Sao_Paulo"),
    ("Reykjavik", "Atlantic/Reykjavik"), ("London", "Europe/London"), ("Lisbon", "Europe/Lisbon"), ("Lagos", "Africa/Lagos"), ("Vienna", "Europe/Vienna"), ("Paris", "Europe/Paris"), ("Cairo", "Africa/Cairo"), ("Athens", "Europe/Athens"), ("Istanbul", "Europe/Istanbul"),
    ("Nairobi", "Africa/Nairobi"), ("Dubai", "Asia/Dubai"), ("Karachi", "Asia/Karachi"), ("Delhi", "Asia/Kolkata"), ("Dhaka", "Asia/Dhaka"), ("Bangkok", "Asia/Bangkok"), ("Beijing", "Asia/Shanghai"), ("Singapore", "Asia/Singapore"), ("Seoul", "Asia/Seoul"), ("Tokyo", "Asia/Tokyo"),
    ("Sydney", "Australia/Sydney"), ("Auckland", "Pacific/Auckland"),
];
pub struct World {
    /// Minutes from Greenwich, for each city.
    off: Vec<Option<i32>>,
    news: Receiver<Vec<Option<i32>>>,
    chosen: Vec<usize>,
    choosing: bool,
    minute: i32,
}
impl World {
    pub fn new() -> World {
        let (tx, news) = channel();
        std::thread::spawn(move || {
            let v = CITIES.iter().map(|(_, z)| {
                let o = Command::new("date").arg("+%z").env("TZ", z).output().ok()?;
                let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let n: i32 = t.get(1..)?.parse().ok()?;
                Some((n / 100 * 60 + n % 100) * if t.starts_with('-') { -1 } else { 1 })
            });
            let _ = tx.send(v.collect());
        });
        let t = std::fs::read_to_string(own("cities")).unwrap_or("New York\nLondon\nVienna\nDelhi\nTokyo\nSydney\n".into());
        let chosen = t.lines().filter_map(|l| CITIES.iter().position(|c| c.0 == l)).collect();
        World { off: vec![None; CITIES.len()], news, chosen, choosing: false, minute: -1 }
    }
    fn cell(i: i32, r: Rect) -> Rect {
        let cols = ((r.w - 20) / 176).max(1);
        let w = (r.w - 28 - (cols - 1) * 8) / cols;
        Rect::new(14 + i % cols * (w + 8), 74 + i / cols * 88, w, 80)
    }
    fn tick_box(i: i32, r: Rect) -> Rect {
        let w = (r.w - 28) / 3;
        Rect::new(14 + i % 3 * w, 74 + i / 3 * 32, w - 6, 28)
    }
}
impl Native for World {
    fn title(&self) -> String {
        "World Clock".into()
    }
    fn size(&self) -> (i32, i32) {
        (570, 420)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        head(c, r, l, "mb:world", "World Clock", if self.choosing { "Choose the places you want to see" } else { "Is it a good time to call?" });
        button(c, Rect::new(r.right() - 130, r.y + 16, 116, 30), if self.choosing { "Done" } else { "Choose places" }, l, self.choosing);
        if self.choosing {
            for (i, (n, _)) in CITIES.iter().enumerate() {
                button(c, World::tick_box(i as i32, r).shift(r.x, r.y), n, l, self.chosen.contains(&i));
            }
            return;
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 60);
        for (k, i) in self.chosen.iter().enumerate() {
            let q = World::cell(k as i32, r).shift(r.x, r.y);
            let Some(off) = self.off[*i] else {
                c.chip(q, mix(l.panel, l.text, 20));
                c.text(q.x + 12, q.y + 10, CITIES[*i].0, l.dim);
                continue;
            };
            let m = (now + off as i64).rem_euclid(1440) as i32;
            let (h, m) = (m / 60, m % 60);
            // night, morning, day, evening
            let (sky, ink) = match h { 0..=5 | 22..=23 => (0x1a1f3c, 0xe8ecff), 6..=8 => (0xf5a878, 0x3a1c14), 9..=17 => (0x8cc8f0, 0x0c2a44), _ => (0x7a4a88, 0xffecd8) };
            c.chip(q, mix(sky, 0, 60));
            c.chip_in(q, 1, sky);
            if !(6..=21).contains(&h) {
                for s in 0..9 {
                    let p = hash(s + 9 * *i as i32, 6);
                    c.fill(Rect::new(q.x + 8 + (p % (q.w as u32 - 16)) as i32, q.y + 6 + (p >> 12) as i32 % 40, 2, 2), 0x8a92c8);
                }
                c.round(Rect::new(q.right() - 32, q.y + 10, 18, 18), 8, 0xf4f0d0);
                c.round(Rect::new(q.right() - 27, q.y + 7, 18, 18), 8, sky);
            } else {
                c.round(Rect::new(q.right() - 32, q.y + 10, 18, 18), 8, 0xffe27a);
            }
            c.text_fit(q.x + 12, q.y + 10, q.w - 50, CITIES[*i].0, ink);
            let t = if crate::look::twelve() { format!("{}:{:02} {}", (h + 11) % 12 + 1, m, if h < 12 { "am" } else { "pm" }) } else { format!("{:02}:{:02}", h, m) };
            c.text_big(q.x + 12, q.y + 36, &t, ink, 2);
        }
        if self.chosen.is_empty() {
            c.text_center(Rect::new(r.x, r.y + 130, r.w, 18), "No places chosen yet", l.dim);
        }
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if m != Mouse::Down(1) {
            return false;
        }
        if Rect::new(r.w - 130, 16, 116, 30).contains(x, y) {
            self.choosing = !self.choosing;
            return true;
        }
        if self.choosing {
            if let Some(i) = (0..CITIES.len()).find(|i| World::tick_box(*i as i32, r).contains(x, y)) {
                match self.chosen.iter().position(|c| *c == i) {
                    Some(k) => { self.chosen.remove(k); }
                    None => self.chosen.push(i),
                }
                self.chosen.sort();
                keep(&own("cities"), &self.chosen.iter().map(|i| format!("{}\n", CITIES[*i].0)).collect::<String>());
                return true;
            }
        }
        false
    }
    fn tick(&mut self) -> bool {
        let new = self.news.try_recv().map(|v| self.off = v).is_ok();
        let m = sys::now().min;
        std::mem::replace(&mut self.minute, m) != m || new
    }
}

// --- cards to learn with ------------------------------------------------------------------------------------------
/// ~/Documents/Flashcards/NAME.txt: "front = back" lines.
pub struct Cards {
    decks: Vec<(String, Vec<(String, String)>)>,
    deck: Option<usize>,
    /// Those still to learn, the one in front first.
    pile: Vec<usize>,
    back: bool,
    known: usize,
    ask: Option<Asking>,
    front: String,
    asks: Vec<Ask>,
}
const FIRST_DECK: &str = "Guten Tag = Hello\nDanke = Thank you\nBitte = Please; you are welcome\nJa = Yes\nNein = No\nWasser = Water\nBrot = Bread\nHaus = House\nKatze = Cat\nHund = Dog\nFreund = Friend\nWie geht es dir? = How are you?\n";
impl Cards {
    fn dir() -> PathBuf {
        home().join("Documents/Flashcards")
    }
    pub fn new() -> Cards {
        let mut c = Cards { decks: vec![], deck: None, pile: vec![], back: false, known: 0, ask: None, front: String::new(), asks: vec![] };
        c.read();
        c
    }
    fn read(&mut self) {
        let pairs = |t: &str| t.lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).filter(|p| !p.0.is_empty()).collect();
        let mut v: Vec<(String, Vec<(String, String)>)> = std::fs::read_dir(Cards::dir()).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
            .map(|e| (e.path().file_stem().unwrap_or_default().to_string_lossy().into_owned(), pairs(&std::fs::read_to_string(e.path()).unwrap_or_default()))).collect();
        v.sort();
        if v.is_empty() {
            v.push(("A little German".into(), pairs(FIRST_DECK)));
        }
        self.decks = v;
    }
    fn begin(&mut self, i: usize) {
        self.pile = (0..self.decks[i].1.len()).collect();
        crate::games::Dice::new().shuffle(&mut self.pile);
        (self.deck, self.back, self.known) = (Some(i), false, 0);
    }
    fn save(&mut self, i: usize) {
        let (n, v) = &self.decks[i];
        keep(&Cards::dir().join(format!("{}.txt", n)), &v.iter().map(|(a, b)| format!("{} = {}\n", a, b)).collect::<String>());
    }
    fn answers(&mut self) {
        let Some((what, code, text)) = answered(&mut self.ask) else { return };
        let t = text.trim().replace(['\n', '=', '/'], " ");
        if code != 0 || t.is_empty() {
            return;
        }
        match what {
            "deck" => {
                self.decks.push((t, vec![]));
                self.save(self.decks.len() - 1);
                self.begin(self.decks.len() - 1);
            }
            "front" => {
                self.front = t;
                self.ask = asking("back", &["--title", "New card", "--ok-label", "Add", "--inputbox", "What is on the back?", "0", "0", ""]);
            }
            _ => {
                if let Some(d) = self.deck {
                    let f = std::mem::take(&mut self.front);
                    self.decks[d].1.push((f, t));
                    self.pile.push(self.decks[d].1.len() - 1);
                    self.save(d);
                }
            }
        }
    }
    fn boxes(r: Rect) -> [Rect; 5] {
        let y = r.h - 48;
        [Rect::new(r.w / 2 - 134, y, 130, 34), Rect::new(r.w / 2 + 4, y, 130, 34), Rect::new(14, 74, 90, 28), Rect::new(r.w - 110, 74, 96, 28), Rect::new(r.w / 2 - 200, 112, 400, r.h - 176)]
    }
    fn know(&mut self, yes: bool) {
        if self.pile.is_empty() {
            return;
        }
        let i = self.pile.remove(0);
        self.back = false;
        if yes {
            self.known += 1;
        } else {
            // once more, soon
            self.pile.insert(self.pile.len().min(3), i);
        }
    }
}
impl Native for Cards {
    fn title(&self) -> String {
        "Flashcards".into()
    }
    fn size(&self) -> (i32, i32) {
        (580, 420)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        match self.deck {
            None => {
                head(c, r, l, "mb:cards", "Flashcards", "Learn words, capitals, anything with a question and an answer");
                for (i, (n, v)) in self.decks.iter().map(|d| (d.0.clone(), format!("{} cards", d.1.len()))).chain([("New pile".to_string(), "Make cards of your own".to_string())]).enumerate() {
                    let q = Rect::new(r.x + 14 + i as i32 % 2 * ((r.w - 20) / 2), r.y + 76 + i as i32 / 2 * 64, (r.w - 36) / 2, 56);
                    c.chip(q, mix(l.panel, l.text, 40));
                    c.chip_in(q, 1, mix(l.panel, l.text, 14));
                    icons::draw(c, q.x + 12, q.y + 12, 2, if i == self.decks.len() { "add" } else { "mb:cards" }, "", "");
                    c.text_fit(q.x + 56, q.y + 11, q.w - 64, &n, l.text);
                    c.text_fit(q.x + 56, q.y + 29, q.w - 64, &v, l.dim);
                }
            }
            Some(d) => {
                let (name, cards) = &self.decks[d];
                head(c, r, l, "mb:cards", name, &format!("{} known, {} to go", self.known, self.pile.len()));
                let [no, yes, all, new, card] = Cards::boxes(r).map(|q| q.shift(r.x, r.y));
                button(c, all, "← Piles", l, false);
                button(c, new, "New card", l, false);
                match self.pile.first() {
                    Some(i) => {
                        for k in (1..self.pile.len().min(4) as i32).rev() {
                            let q = card.shift(k * 5, k * 5);
                            c.chip(q, 0x9a8f78);
                            c.chip_in(q, 1, mix(0xf4efe2, 0, 20 * k as u32));
                        }
                        c.chip(card, 0x9a8f78);
                        c.chip_in(card, 1, if self.back { 0xe6f2dc } else { 0xfffaf0 });
                        let t = if self.back { &cards[*i].1 } else { &cards[*i].0 };
                        let n = if text_width(t) * 2 < card.w - 40 { 2 } else { 1 };
                        let lines = wrap(t, (card.w - 40) / n);
                        for (k, s) in lines.iter().enumerate() {
                            let w = text_width(s) * n;
                            c.text_big(card.x + (card.w - w) / 2, card.y + card.h / 2 - lines.len() as i32 * 9 * n + k as i32 * 18 * n, s, 0x2c2436, n);
                        }
                        c.text_center(Rect::new(card.x, card.bottom() - 28, card.w, 18), if self.back { "Did you know it?" } else { "Click to turn it over" }, 0x8a7f6c);
                        if self.back {
                            button(c, no, "Not yet", l, false);
                            button(c, yes, "I knew it!", l, true);
                        }
                    }
                    None => {
                        c.text_center(Rect::new(card.x, card.y + card.h / 2 - 26, card.w, 18), if cards.is_empty() { "No cards yet: make one with \"New card\"" } else { "All of them known. Very good!" }, l.text);
                        if !cards.is_empty() {
                            button(c, Rect::new(card.x + card.w / 2 - 65, card.y + card.h / 2 + 4, 130, 34), "Once more", l, true);
                        }
                    }
                }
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
        match k.sym {
            Sym::Char(' ') | Sym::Enter if self.deck.is_some() && !self.back && !self.pile.is_empty() => self.back = true,
            Sym::Right | Sym::Enter if self.back => self.know(true),
            Sym::Left if self.back => self.know(false),
            Sym::Esc if self.deck.is_some() => self.deck = None,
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
        if m != Mouse::Down(1) {
            return false;
        }
        match self.deck {
            None if y > 76 => {
                let i = ((y - 76) / 64 * 2 + (x > r.w / 2) as i32) as usize;
                if i < self.decks.len() {
                    self.begin(i);
                } else if i == self.decks.len() {
                    self.ask = asking("deck", &["--title", "New pile", "--ok-label", "Next", "--inputbox", "What are the cards about?", "0", "0", ""]);
                }
            }
            Some(d) => {
                let [no, yes, all, new, card] = Cards::boxes(r);
                if all.contains(x, y) {
                    self.deck = None;
                } else if new.contains(x, y) {
                    self.ask = asking("front", &["--title", "New card", "--ok-label", "Next", "--inputbox", "What is on the front?", "0", "0", ""]);
                } else if self.back && yes.contains(x, y) {
                    self.know(true);
                } else if self.back && no.contains(x, y) {
                    self.know(false);
                } else if card.contains(x, y) {
                    if self.pile.is_empty() { self.begin(d) } else { self.back = !self.back }
                }
            }
            _ => {}
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        self.ask.as_mut().is_some_and(|a| a.form.paste(t))
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("{:?} {} {}", self.deck, self.known, self.pile.len())
    }
}

// --- the piano -------------------------------------------------------------------------------------------------------
const RATE: usize = 22050;
/// A tone that begins at once and dies away, like a string: 16-bit samples.
fn tone(freq: f32, seconds: f32, kind: usize) -> Vec<u8> {
    let n = (RATE as f32 * seconds) as usize;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let p = t * freq * std::f32::consts::TAU;
        let v = match kind {
            0 => (p.sin() + 0.45 * (2.0 * p).sin() * (-t * 2.0).exp() + 0.22 * (3.0 * p).sin() * (-t * 4.0).exp() + 0.1 * (5.0 * p).sin() * (-t * 7.0).exp()) * (-t * 3.0).exp() * 0.55,
            1 => (p.sin() + 0.6 * (2.0 * p).sin() + 0.4 * (3.0 * p).sin() + 0.25 * (4.0 * p).sin()) * 0.28 * (1.0 + 0.1 * (t * 37.0).sin()) * (1.0 - t / seconds),
            2 => (p.sin() + 0.7 * (p * 2.756).sin() * (-t * 5.0).exp() + 0.4 * (p * 5.404).sin() * (-t * 9.0).exp()) * (-t * 2.2).exp() * 0.45,
            _ => (if (t * freq).fract() < 0.5 { 0.22 } else { -0.22 }) * (-t * 2.5).exp(),
        };
        // (no click at the beginning and the end)
        let edge = (i as f32 / 60.0).min((n - i) as f32 / 300.0).min(1.0);
        out.extend(((v * edge * 26000.0).clamp(-32000.0, 32000.0) as i16).to_le_bytes());
    }
    out
}
pub fn play_sound(d: Vec<u8>) {
    std::thread::spawn(move || {
        let r = Command::new("aplay").args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "1", "-r", &RATE.to_string(), "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        if let Ok(mut p) = r {
            if let Some(mut i) = p.stdin.take() {
                let _ = i.write_all(&d);
            }
            let _ = p.wait();
        }
    });
}
/// The quiet tone of a note in the corner.
pub fn chime() {
    let (mut a, b) = (tone(880.0, 0.35, 2), tone(1174.7, 0.5, 2));
    a.truncate(RATE / 8 * 2);
    a.extend(b);
    for s in a.chunks_exact_mut(2) {
        let v = i16::from_le_bytes([s[0], s[1]]) / 3;
        s.copy_from_slice(&v.to_le_bytes());
    }
    play_sound(a);
}
pub struct Piano {
    kind: usize,
    lit: Vec<(usize, Instant)>,
    /// The song that shows its keys, and how far one is in it.
    song: Option<(usize, usize)>,
    down: bool,
}
const PIANO_TOOLS: [&str; 5] = ["Piano", "Organ", "Bells", "Game", ""];
/// Notes as keys from the first C.
const SONGS: [(&str, &[u8]); 4] = [
    ("Twinkle, twinkle", &[0, 0, 7, 7, 9, 9, 7, 5, 5, 4, 4, 2, 2, 0, 7, 7, 5, 5, 4, 4, 2, 7, 7, 5, 5, 4, 4, 2, 0, 0, 7, 7, 9, 9, 7, 5, 5, 4, 4, 2, 2, 0]),
    ("Ode to Joy", &[4, 4, 5, 7, 7, 5, 4, 2, 0, 0, 2, 4, 4, 2, 2, 4, 4, 5, 7, 7, 5, 4, 2, 0, 0, 2, 4, 2, 0, 0]),
    ("Brother John", &[0, 2, 4, 0, 0, 2, 4, 0, 4, 5, 7, 4, 5, 7, 7, 9, 7, 5, 4, 0, 7, 9, 7, 5, 4, 0]),
    ("Jingle Bells", &[4, 4, 4, 4, 4, 4, 4, 7, 0, 2, 4, 5, 5, 5, 5, 5, 4, 4, 4, 4, 2, 2, 4, 2, 7]),
];
const WHITE: [usize; 14] = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23];
impl Piano {
    pub fn new() -> Piano {
        Piano { kind: 0, lit: vec![], song: None, down: false }
    }
    fn hit(&mut self, k: usize) {
        play_sound(tone(261.63 * 2f32.powf(k as f32 / 12.0), 1.5, self.kind));
        self.lit.push((k, Instant::now()));
        if let Some((s, n)) = &mut self.song {
            if SONGS[*s].1.get(*n) == Some(&(k as u8)) {
                *n += 1;
            }
        }
    }
    fn keys(r: Rect) -> Vec<(usize, Rect)> {
        let (w, top) = ((r.w - 28) / 14, 118);
        let h = r.h - top - 14;
        let mut v: Vec<(usize, Rect)> = vec![];
        // black ones first: they lie on top
        for (i, n) in WHITE.iter().enumerate() {
            if ![4, 11].contains(&(n % 12)) && i < 13 {
                v.push((n + 1, Rect::new(14 + (i as i32 + 1) * w - w / 3, top, w * 2 / 3, h * 6 / 10)));
            }
        }
        v.extend(WHITE.iter().enumerate().map(|(i, n)| (*n, Rect::new(14 + i as i32 * w, top, w - 2, h))));
        v
    }
}
impl Native for Piano {
    fn title(&self) -> String {
        "Piano".into()
    }
    fn size(&self) -> (i32, i32) {
        (640, 330)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &PIANO_TOOLS, 10, l, |i| i == self.kind);
        for (i, (n, _)) in SONGS.iter().enumerate() {
            button(c, Rect::new(r.x + 8 + i as i32 * 132, r.y + 44, 126, 26), n, l, self.song.is_some_and(|s| s.0 == i));
        }
        let next = self.song.and_then(|(s, n)| SONGS[s].1.get(n)).map(|k| *k as usize);
        let t = match (self.song, next) {
            (Some(_), None) => "Bravo! That was the whole song.".to_string(),
            (Some((s, n)), _) => format!("Press the key with the dot: {} of {}", n + 1, SONGS[s].1.len()),
            _ => "Click the keys, or play with A S D F G H J K (black ones: W E T Y U)".into(),
        };
        c.text_fit(r.x + 14, r.y + 84, r.w - 28, &t, l.dim);
        let names = ["C", "D", "E", "F", "G", "A", "B"];
        let v = Piano::keys(r);
        for (n, q) in v.iter().rev() {
            let q = q.shift(r.x, r.y);
            let black = ![0, 2, 4, 5, 7, 9, 11].contains(&(n % 12));
            let lit = self.lit.iter().any(|x| x.0 == *n);
            let face = if lit { l.accent } else if black { 0x24242e } else { 0xfaf7ee };
            c.round(Rect::new(q.x, q.y - 4, q.w, q.h + 4), 4, 0x1b1726);
            c.round(Rect::new(q.x + 1, q.y - 4, q.w - 2, q.h + 3 - if lit { 0 } else { 4 }), 4, face);
            if !black {
                let i = WHITE.iter().position(|w| w == n).unwrap_or(0);
                c.text_center(Rect::new(q.x, q.bottom() - 28, q.w, 16), names[i % 7], if lit { l.on_accent } else { 0x9a93a8 });
            }
            if next == Some(*n) && !lit {
                c.round(Rect::new(q.x + q.w / 2 - 7, q.bottom() - if black { 28 } else { 50 }, 14, 14), 6, l.accent);
            }
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if k.repeat {
            return true;
        }
        let Sym::Char(ch) = k.sym else { return false };
        match "awsedftgyhujkolp;".find(ch.to_ascii_lowercase()) {
            Some(i) if k.mods & CTRL == 0 => self.hit(i),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double => {
                if let Some(i) = tool_at(&PIANO_TOOLS, 10, x, y) {
                    self.kind = i.min(3);
                } else if (44..70).contains(&y) {
                    let i = (x - 8).div_euclid(132);
                    if (0..SONGS.len() as i32).contains(&i) {
                        self.song = if self.song.is_some_and(|s| s.0 == i as usize) { None } else { Some((i as usize, 0)) };
                    }
                } else if let Some((n, _)) = Piano::keys(r).into_iter().find(|k| k.1.contains(x, y)) {
                    self.down = true;
                    self.hit(n);
                }
            }
            Mouse::Up(_) => self.down = false,
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let n = self.lit.len();
        self.lit.retain(|x| x.1.elapsed() < Duration::from_millis(220));
        n != self.lit.len()
    }
    fn lively(&self) -> bool {
        !self.lit.is_empty()
    }
}

// --- the recorder ------------------------------------------------------------------------------------------------------
pub struct Recorder {
    run: Option<(Child, PathBuf, Instant)>,
    list: Vec<(PathBuf, u64)>,
    said: String,
    top: i32,
    asks: Vec<Ask>,
}
impl Recorder {
    fn dir() -> PathBuf {
        home().join("Music/Recordings")
    }
    pub fn new() -> Recorder {
        let mut r = Recorder { run: None, list: vec![], said: String::new(), top: 0, asks: vec![] };
        r.read();
        r
    }
    fn read(&mut self) {
        self.list = std::fs::read_dir(Recorder::dir()).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "wav")).map(|e| (e.path(), e.metadata().map_or(0, |m| m.len()))).collect();
        self.list.sort_by(|a, b| b.0.cmp(&a.0));
    }
    fn stop(&mut self) {
        if let Some((mut p, _, _)) = self.run.take() {
            // (SIGINT: it writes the file's head before it goes)
            let _ = Command::new("kill").args(["-INT", &p.id().to_string()]).status();
            let _ = p.wait();
            self.read();
        }
    }
    fn begin(&mut self) {
        let _ = std::fs::create_dir_all(Recorder::dir());
        let t = sys::now();
        let f = Recorder::dir().join(format!("Recording {:04}-{:02}-{:02} {:02}.{:02}.{:02}.wav", t.year + 1900, t.month + 1, t.day, t.hour, t.min, t.sec));
        self.said.clear();
        match Command::new("arecord").args(["-q", "-f", "S16_LE", "-c", "1", "-r", "44100"]).arg(&f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(p) => self.run = Some((p, f, Instant::now())),
            Err(_) => self.said = "The program that records (arecord) is not here.".into(),
        }
    }
}
impl Native for Recorder {
    fn title(&self) -> String {
        "Recorder".into()
    }
    fn size(&self) -> (i32, i32) {
        (500, 400)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let b = head(c, r, l, "mb:recorder", "Recorder", "Your voice, a song, an idea");
        let q = Rect::new(b.x + b.w / 2 - 34, b.y + 18, 68, 68);
        c.round(q, 32, mix(l.panel, l.text, 90));
        c.round(q.inset(2), 30, l.well);
        let s = self.run.as_ref().map(|x| x.2.elapsed().as_secs());
        if s.is_some() { c.round(q.inset(22), 4, 0xe0455a) } else { c.round(q.inset(14), 20, 0xe0455a) }
        let t = match s {
            Some(s) => format!("Recording  {}:{:02}   click to stop", s / 60, s % 60),
            None if !self.said.is_empty() => self.said.clone(),
            None => "Click to record".into(),
        };
        c.text_center(Rect::new(b.x, q.bottom() + 8, b.w, 18), &fit(&t, b.w - 20), l.text);
        let i = Rect::new(b.x + 14, q.bottom() + 36, b.w - 28, b.bottom() - q.bottom() - 48);
        self.top = self.top.clamp(0, (self.list.len() as i32 - i.h / 40).max(0));
        for (k, (p, n)) in self.list.iter().skip(self.top as usize).take((i.h / 40) as usize).enumerate() {
            let q = Rect::new(i.x, i.y + k as i32 * 40, i.w - 12, 36);
            well(c, q, l);
            icons::draw(c, q.x + 10, q.y + 10, 1, "audio", "", "");
            let s = n.saturating_sub(44) / 88200;
            c.text_fit(q.x + 36, q.y + 10, q.w - 190, &p.file_stem().unwrap_or_default().to_string_lossy(), l.text);
            c.text(q.right() - 146, q.y + 10, &format!("{}:{:02}", s / 60, s % 60), l.dim);
            button(c, Rect::new(q.right() - 104, q.y + 4, 56, 28), "Play", l, false);
            icons::draw(c, q.right() - 34, q.y + 10, 1, "Trash", "", "");
        }
        scroll_mark(c, Rect::new(i.right() - 7, i.y, 7, i.h), self.top, i.h / 40, self.list.len() as i32, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        if matches!(k.sym, Sym::Char(' ') | Sym::Enter) {
            if self.run.is_some() { self.stop() } else { self.begin() }
            return true;
        }
        false
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top += n.signum(),
            Mouse::Down(1) if (81..149).contains(&y) && (x - r.w / 2).abs() < 34 => {
                if self.run.is_some() { self.stop() } else { self.begin() }
            }
            Mouse::Down(1) if y >= 185 => {
                if let Some((p, _)) = self.list.get((self.top + (y - 185) / 40) as usize).cloned() {
                    let right = r.w - 26;
                    if (right - 104..right - 48).contains(&x) {
                        self.asks.push(Ask::Open(p, false));
                    } else if x > right - 40 {
                        self.asks.push(Ask::Discard(vec![p]));
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if let Some((p, f, since)) = &mut self.run {
            if p.try_wait().is_ok_and(|s| s.is_some()) {
                if since.elapsed() < Duration::from_secs(2) {
                    self.said = "No microphone was found. Plug one in and try again.".into();
                    let _ = std::fs::remove_file(f);
                }
                self.run = None;
            }
            self.read();
            return true;
        }
        let n = self.list.len();
        self.list.retain(|x| x.0.exists());
        n != self.list.len()
    }
    fn closing(&mut self) -> bool {
        self.stop();
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

// --- a minute to breathe --------------------------------------------------------------------------------------------------
pub struct Breathe {
    since: Instant,
    way: usize,
}
const WAYS: [(&str, [f32; 4]); 3] = [("Calm", [4.0, 0.0, 6.0, 0.0]), ("Square", [4.0, 4.0, 4.0, 4.0]), ("Sleep", [4.0, 7.0, 8.0, 0.0])];
impl Breathe {
    pub fn new() -> Breathe {
        Breathe { since: Instant::now(), way: 0 }
    }
    /// How large the ring is (0 to 1), what to do, and for how much longer.
    fn now(&self, t: f32) -> (f32, &'static str, f32) {
        let w = WAYS[self.way].1;
        let mut t = t.rem_euclid(w.iter().sum());
        for (i, s) in w.iter().enumerate() {
            if t < *s {
                let f = t / s;
                let soft = f * f * (3.0 - 2.0 * f);
                return ([soft, 1.0, 1.0 - soft, 0.0][i], ["Breathe in", "Hold", "Breathe out", "Hold"][i], s - t);
            }
            t -= s;
        }
        (0.0, "Breathe in", 0.0)
    }
}
impl Native for Breathe {
    fn title(&self) -> String {
        "Breathe".into()
    }
    fn size(&self) -> (i32, i32) {
        (440, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let s = self.since.elapsed().as_secs_f32();
        let (size, what, left) = self.now(s);
        for y in (0..r.h).step_by(4) {
            c.fill(Rect::new(r.x, r.y + y, r.w, 4), mix(l.sky[0], l.sky[1], (y * 256 / r.h.max(1)) as u32));
        }
        let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2 - 8);
        let most = (r.w.min(r.h) / 2 - 56).max(10) as f32;
        for k in (0..5).rev() {
            let rad = (most * (0.32 + 0.68 * size) * (1.0 - 0.15 * k as f32).max(0.1)) as i32;
            c.round(Rect::new(cx - rad, cy - rad, 2 * rad, 2 * rad), rad, mix(mix(l.sky[1], l.accent, 200), l.glow, k as u32 * 50));
            if k == 4 {
                break;
            }
        }
        for k in 0..5 {
            let rad = (most * (0.32 + 0.68 * size) * (1.0 - 0.15 * k as f32)) as i32;
            c.round(Rect::new(cx - rad, cy - rad, 2 * rad, 2 * rad), rad, mix(mix(l.sky[1], l.accent, 70 + 35 * k as u32), l.glow, k as u32 * 26));
        }
        let ink = if crate::gfx::luma(l.glow) > 120 { 0x2a1a24 } else { 0xffffff };
        c.text_center(Rect::new(cx - 80, cy - 17, 160, 18), what, ink);
        c.text_center(Rect::new(cx - 80, cy + 3, 160, 18), &format!("{}", left.ceil() as i32), ink);
        for (i, (n, _)) in WAYS.iter().enumerate() {
            button(c, Rect::new(r.x + r.w / 2 - 138 + i as i32 * 94, r.bottom() - 42, 88, 30), n, l, i == self.way);
        }
        let m = s as i32 / 60;
        c.text(r.x + 14, r.y + 12, &if m > 0 { format!("{} minute{}", m, if m > 1 { "s" } else { "" }) } else { "Let your shoulders drop.".into() }, 0xd8d3e6);
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let i = (x - r.w / 2 + 138).div_euclid(94);
        if m == Mouse::Down(1) && y > r.h - 44 && (0..3).contains(&i) {
            (self.way, self.since) = (i as usize, Instant::now());
            return true;
        }
        false
    }
    fn tick(&mut self) -> bool {
        true
    }
    fn lively(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trash_gives_back() {
        let d = std::env::temp_dir().join(format!("mb-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for p in ["bin/files", "bin/info", "place"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
        }
        let bin = d.join("bin");
        for (n, from) in [("a b.txt", "place/a b.txt"), ("b.txt.2", "place/b.txt"), ("c.txt", "new%20one/c.txt")] {
            std::fs::write(bin.join("files").join(n), n).unwrap();
            std::fs::write(bin.join("info").join(format!("{}.trashinfo", n)), format!("[Trash Info]\nPath={}/{}\nDeletionDate=2026-12-23T10:00:00\n", d.display(), from)).unwrap();
        }
        std::fs::create_dir(bin.join("files/lost")).unwrap();
        std::fs::write(d.join("place/b.txt"), "a new one").unwrap();
        let v = thrown(&bin);
        assert_eq!(v.len(), 4);
        let get = |n: &str| v.iter().find(|t| t.name == n).unwrap();
        assert_eq!(put_back(&bin, get("a b.txt")).unwrap(), d.join("place/a b.txt"));
        assert_eq!(put_back(&bin, get("b.txt.2")).unwrap(), d.join("place/b (2).txt"));
        assert_eq!(put_back(&bin, get("c.txt")).unwrap(), d.join("new one/c.txt"));
        assert_eq!(std::fs::read_to_string(d.join("place/b.txt")).unwrap(), "a new one");
        gone(&bin, get("lost")).unwrap();
        assert!(thrown(&bin).is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn days_go_on() {
        for (y, m, d) in [(2026, 12, 31), (2024, 2, 29), (2000, 3, 1), (1999, 1, 1)] {
            assert_eq!(day_date(day_number(y, m, d)), (y, m, d));
        }
        assert_eq!(day_date(day_number(2026, 12, 31) + 1), (2027, 1, 1));
        // 23 December 2026 is a Wednesday
        assert_eq!(day_number(2026, 12, 23).rem_euclid(7), 0);
    }

    #[test]
    fn units_and_the_weather() {
        let u = |k: usize, i: usize| &UNITS[k].1[i];
        assert!((convert(100.0, u(2, 0), u(2, 1)) - 212.0).abs() < 1e-9 && (convert(32.0, u(2, 1), u(2, 0))).abs() < 1e-9);
        assert!((convert(1.0, u(0, 6), u(0, 2)) - 1.609344).abs() < 1e-9);
        let r = report("Vienna, Austria\nLight rain                                 7°C\nFeels 4°  Wind 19 km/h W  Humidity 81%\n\nWed    4°   8°  Partly cloudy\nThu    1°   5°  Snow\n").unwrap();
        assert_eq!((r.what.as_str(), r.degrees.as_str(), r.days.len(), r.days[1][3].as_str()), ("Light rain", "7°C", 2, "Snow"));
        assert_eq!((sky_for("Light rain"), sky_for("Partly cloudy"), sky_for("Sunny")), (Sky::Rain, Sky::Some, Sky::Sun));
        assert!(report("").is_none());
    }

    #[test]
    fn breathing_and_tones() {
        let b = Breathe { since: Instant::now(), way: 1 };
        assert_eq!((b.now(1.0).1, b.now(5.0).1, b.now(9.0).1, b.now(13.0).1, b.now(17.0).1), ("Breathe in", "Hold", "Breathe out", "Hold", "Breathe in"));
        assert_eq!(tone(440.0, 0.1, 0).len(), RATE / 10 * 2);
    }
}
