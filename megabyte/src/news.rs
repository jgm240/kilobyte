//! The news window: everything the sites, blogs and channels somebody follows
//! have to say in one list, and beside it the whole article, not just its
//! first lines. py/news.py reads both.
use crate::edit::Field;
use crate::gfx::{fit, mix, text_width, wrap, Canvas, Rect};
use crate::keys::{Key, Sym, CTRL};
use crate::look::{home, Look};
use crate::natives::{button, scroll_mark, Ask, Mouse, Native};
use crate::wire::{answer, ask, Job, Pics};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const BAR: i32 = 42;
const ROW: i32 = 78;

/// To begin with: address, name, what it is.
const IDEAS: &[(&str, &str, &str)] = &[
    ("https://feeds.bbci.co.uk/news/world/rss.xml", "BBC World", "News from everywhere"),
    ("https://www.theguardian.com/world/rss", "The Guardian", "News from everywhere"),
    ("https://rss.dw.com/rdf/rss-en-all", "Deutsche Welle", "News from everywhere, in English"),
    ("https://www.tagesschau.de/xml/rss2", "tagesschau", "Nachrichten, auf Deutsch"),
    ("https://rss.orf.at/news.xml", "ORF", "Nachrichten aus Österreich"),
    ("https://www.nasa.gov/feed/", "NASA", "Space"),
    ("https://feeds.arstechnica.com/arstechnica/index", "Ars Technica", "Computers and science"),
    ("https://www.heise.de/rss/heise-atom.xml", "heise online", "Computer, auf Deutsch"),
];

#[derive(Clone, Debug, PartialEq, Default)]
struct Item {
    link: String,
    when: i64,
    source: String,
    title: String,
    pic: String,
    feed: String,
    text: String,
}
fn items(t: &str) -> Vec<Item> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<&str> = l.splitn(7, '\t').collect();
            (v.len() == 7).then(|| Item { link: v[0].into(), when: v[1].parse().unwrap_or(0), source: v[2].into(), title: v[3].into(), pic: v[4].into(), feed: v[5].into(), text: v[6].into() })
        })
        .collect()
}
/// "5 min", "3 h", "Yesterday" or "4 days".
fn ago(when: i64, now: i64) -> String {
    match (now - when).max(0) {
        _ if when == 0 => String::new(),
        0..=89 => "now".into(),
        s @ 90..=3599 => format!("{} min", s / 60),
        s @ 3600..=86399 => format!("{} h", s / 3600),
        86400..=172799 => "yesterday".into(),
        s => format!("{} days", s / 86400),
    }
}
fn seconds() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
/// The pieces of an article: what kind, and the words or address.
type Pieces = Vec<(char, String)>;
fn pieces(t: &str) -> Pieces {
    t.lines().filter_map(|l| Some((l.chars().next()?, l.get(2..)?.trim().to_string()))).filter(|(_, t)| !t.is_empty()).collect()
}
fn read_file() -> PathBuf {
    home().join(".local/share/megabyte/news-read")
}

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Which,
    Add,
    Never,
    Idea(usize),
    Again,
    Back,
    Web,
    Larger,
    Item(usize),
}
struct Adding {
    field: Field,
    job: Option<Job>,
    message: String,
}

pub struct News {
    items: Vec<Item>,
    feeds: Vec<(String, String)>,
    /// Only this one's.
    only: Option<String>,
    list: Option<Job>,
    names: Option<Job>,
    asked: Instant,
    error: String,
    /// The link of the one that is open.
    open: Option<String>,
    article: Pieces,
    job: Option<Job>,
    /// It was chosen just now: it is fetched when the choice stays.
    soon: Option<Instant>,
    top: i32,
    scroll: i32,
    /// How long list and article are, and how high the window is for them.
    long: (i32, i32),
    high: i32,
    narrow: bool,
    /// In a narrow window: the article is in front.
    reads: bool,
    big: bool,
    read: HashSet<String>,
    adding: Option<Adding>,
    pics: Pics,
    hits: Vec<(Rect, Act)>,
    asks: Vec<Ask>,
}

impl News {
    pub fn new() -> News {
        let mut n = News {
            items: vec![], feeds: vec![], only: None, list: None, names: None, asked: Instant::now(), error: String::new(), open: None, article: vec![], job: None, soon: None,
            top: 0, scroll: 0, long: (0, 0), high: 1, narrow: false, reads: false, big: false,
            read: std::fs::read_to_string(read_file()).unwrap_or_default().lines().map(String::from).collect(),
            adding: None, pics: Pics::new(), hits: vec![], asks: vec![],
        };
        if !cfg!(test) {
            n.get(false);
        }
        n
    }
    fn get(&mut self, new: bool) {
        self.asked = Instant::now();
        self.error.clear();
        self.list = Some(ask("news.py", if new { &["items", "new"] } else { &["items"] }));
        self.names = Some(ask("news.py", &["feeds"]));
    }
    fn shown(&self) -> Vec<usize> {
        (0..self.items.len()).filter(|i| self.only.as_ref().is_none_or(|f| *f == self.items[*i].feed)).collect()
    }
    fn show(&mut self, i: usize) {
        let Some(it) = self.items.get(i) else { return };
        self.reads = true;
        if self.open.as_ref() == Some(&it.link) {
            return;
        }
        // (what the feed says is there at once, the rest comes)
        self.article = vec![('T', it.title.clone()), ('B', it.source.clone())];
        if !it.text.is_empty() {
            self.article.push(('P', it.text.clone()));
        }
        (self.open, self.scroll, self.job, self.soon) = (Some(it.link.clone()), 0, None, Some(Instant::now()));
        let link = it.link.clone();
        if self.read.insert(link) && !cfg!(test) {
            self.keep();
        }
    }
    fn keep(&mut self) {
        // (only what is still in the news)
        if self.read.len() > 3000 {
            let now: HashSet<&String> = self.items.iter().map(|i| &i.link).collect();
            self.read.retain(|l| now.contains(l));
        }
        if let Some(d) = read_file().parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(read_file(), self.read.iter().map(|l| format!("{}\n", l)).collect::<String>());
    }
    fn step(&mut self, by: i32) {
        let v = self.shown();
        if v.is_empty() {
            return;
        }
        let at = v.iter().position(|i| Some(&self.items[*i].link) == self.open.as_ref());
        let k = at.map_or(0, |a| (a as i32 + by).clamp(0, v.len() as i32 - 1));
        self.show(v[k as usize]);
        self.top = self.top.min(k * ROW).max((k + 1) * ROW - self.high);
    }
    fn follow(&mut self, address: &str) {
        if let Some(a) = &mut self.adding {
            if !address.trim().is_empty() {
                a.job = Some(ask("news.py", &["add", address.trim()]));
            }
        }
    }
    fn act(&mut self, a: Act) {
        match a {
            Act::Which => {
                let mut v = vec![("Everything".to_string(), "only ".to_string())];
                v.extend(self.feeds.iter().map(|(u, n)| (n.clone(), format!("only {}", u))));
                if let Some(u) = &self.only {
                    let n = self.feeds.iter().find(|(f, _)| f == u).map_or("this", |(_, n)| n);
                    v.push((format!("Do not follow {} any more", n), format!("drop {}", u)));
                }
                v.push(("Mark all as read".into(), "seen".into()));
                self.asks.push(Ask::Menu(v));
            }
            Act::Add => self.adding = Some(Adding { field: Field::default(), job: None, message: String::new() }),
            Act::Never => self.adding = None,
            Act::Idea(i) => self.follow(IDEAS[i].0),
            Act::Again => self.get(true),
            Act::Back => self.reads = false,
            Act::Web => self.asks.extend(self.open.clone().map(|u| Ask::With("mb:browser", u.into()))),
            Act::Larger => self.big = !self.big,
            Act::Item(i) => self.show(i),
        }
    }
    /// The article into `r`; how high it is.
    fn page(&mut self, c: &mut Canvas, r: Rect, l: &Look) -> i32 {
        let n = if self.big { 2 } else { 1 };
        let w = (r.w - 48).min(620 * n).max(60);
        let x = r.x + (r.w - w) / 2;
        let from = r.y + 18 - self.scroll;
        let mut y = from;
        let mut soon = 0;
        let seen = |y: i32, h: i32| y + h > r.y && y < r.bottom();
        for (i, (k, t)) in self.article.clone().iter().enumerate() {
            let (size, ink, indent, high) = match k {
                'T' => (2, l.text, 0, 36),
                'B' => (1, l.dim, 0, 22),
                'H' => (n, l.accent, 0, 20 * n),
                'Q' => (n, mix(l.text, l.dim, 90), 16, 20 * n),
                'L' => (n, l.text, 16, 20 * n),
                'N' => (1, l.dim, 12, 19),
                _ => (n, l.text, 0, 20 * n),
            };
            if *k == 'I' {
                // (only what is seen or will be soon is fetched, from the top on)
                let near = y < r.bottom() + r.h / 2 && y > r.y - 3 * r.h && soon < 2;
                let p = if near { self.pics.get(t, w) } else { self.pics.peek(t, w) };
                soon += (near && p.is_none()) as i32;
                match p {
                    Some(Some(p)) => {
                        if seen(y, p.1) {
                            c.blit(&p.2, p.0, p.1, x + (w - p.0) / 2, y);
                        }
                        y += p.1 + 14;
                    }
                    Some(None) => {}
                    None => {
                        let q = Rect::new(x, y, w, w * 9 / 16);
                        if seen(y, q.h) {
                            c.chip(q, mix(l.well, l.text, 16));
                            c.text_center(q, "The picture is coming…", l.dim);
                        }
                        y += q.h + 14;
                    }
                }
                continue;
            }
            if *k == 'H' && i > 0 {
                y += 8;
            }
            let lines = wrap(t, (w - indent) / size);
            let all = lines.len() as i32 * high;
            if *k == 'Q' && seen(y, all) {
                c.fill(Rect::new(x, y, 3, all), l.accent);
            }
            if *k == 'L' && seen(y, all) {
                c.fill(Rect::new(x + 4, y + 6 * n, 4 * n, 4 * n), l.accent);
            }
            for s in &lines {
                if seen(y, high) {
                    c.text_big(x + indent, y, s, ink, size);
                }
                y += high;
            }
            y += if *k == 'T' { 4 } else { 11 };
        }
        if self.job.is_some() || self.soon.is_some() {
            c.text(x, y, "The whole article is coming…", l.dim);
            y += 22;
        }
        y - from + 40
    }
    fn draw_list(&mut self, c: &mut Canvas, r: Rect, me: Rect, l: &Look) {
        let now = seconds();
        let v = self.shown();
        self.long.0 = v.len() as i32 * ROW;
        self.top = self.top.clamp(0, (self.long.0 - r.h).max(0));
        let old = c.push_clip(r);
        for (n, i) in v.iter().enumerate().skip((self.top / ROW) as usize).take((r.h / ROW + 2) as usize) {
            let it = self.items[*i].clone();
            let q = Rect::new(r.x + 4, r.y + n as i32 * ROW - self.top, r.w - 16, ROW - 2);
            let on = self.open.as_ref() == Some(&it.link);
            if on {
                c.chip(q, l.accent);
            }
            let (ink, dim) = if on { (l.on_accent, l.on_accent) } else if self.read.contains(&it.link) { (l.dim, l.dim) } else { (l.text, l.dim) };
            let mut w = q.w - 16;
            if !it.pic.is_empty() {
                let p = Rect::new(q.right() - 80, q.y + 9, 74, 58);
                c.fill(p, mix(l.well, l.text, 20));
                self.pics.cover(c, p, &it.pic);
                w -= 82;
            }
            c.text_fit(q.x + 8, q.y + 5, w, &format!("{}  {}", ago(it.when, now), it.source), dim);
            let mut lines = wrap(&it.title, w);
            if lines.len() > 3 {
                lines.truncate(3);
                lines[2] = fit(&format!("{} …", lines[2]), w);
            }
            for (k, s) in lines.iter().enumerate() {
                c.text(q.x + 8, q.y + 23 + k as i32 * 16, s, ink);
            }
            self.hits.push((q.and(r).shift(-me.x, -me.y), Act::Item(*i)));
        }
        if v.is_empty() {
            let t = if self.list.is_some() { "Fetching the news…" } else if !self.error.is_empty() { &self.error } else { "Nothing here yet." };
            for (i, s) in wrap(t, r.w - 40).iter().enumerate() {
                c.text(r.x + 20, r.y + 20 + i as i32 * 18, s, l.dim);
            }
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(r.right() - 9, r.y + 2, 7, r.h - 4), self.top, r.h, self.long.0, l);
    }
    fn draw_adding(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let Some(a) = &self.adding else { return };
        c.shade(r, l.line, 150);
        let q = Rect::new(r.x + (r.w - 460.min(r.w - 16)) / 2, r.y + 24, 460.min(r.w - 16), 400.min(r.h - 40));
        c.chip(q, l.line);
        c.chip_in(q, 2, l.panel);
        c.text_fit(q.x + 18, q.y + 14, q.w - 120, "The address of a news site, blog or video channel:", l.text);
        self.hits.clear();
        let old = c.push_clip(q);
        a.field.draw(c, Rect::new(q.x + 16, q.y + 38, q.w - 32, 30), l, true);
        let b = Rect::new(q.right() - 86, q.y + 8, 72, 24);
        button(c, b, "Close", l, false);
        self.hits.push((b.shift(-r.x, -r.y), Act::Never));
        let t = if a.job.is_some() { "Looking what is there…" } else if a.message.is_empty() { "Press Enter to follow it. Or one of these:" } else { &a.message };
        c.text_fit(q.x + 18, q.y + 76, q.w - 36, t, l.dim);
        for (i, (u, n, what)) in IDEAS.iter().enumerate() {
            let b = Rect::new(q.x + 16, q.y + 100 + i as i32 * 35, q.w - 32, 32);
            if b.bottom() > q.bottom() - 6 {
                break;
            }
            let have = self.feeds.iter().any(|(f, _)| f == u);
            c.chip(b, l.well);
            c.text(b.x + 12, b.y + 8, n, if have { l.dim } else { l.text });
            c.text_fit(b.x + 140, b.y + 8, b.w - 230, what, l.dim);
            let t = if have { "followed" } else { "+ Follow" };
            c.text(b.right() - 12 - text_width(t), b.y + 8, t, if have { l.dim } else { l.accent });
            if !have {
                self.hits.push((b.shift(-r.x, -r.y), Act::Idea(i)));
            }
        }
        c.set_clip(old);
    }
}

impl Native for News {
    fn title(&self) -> String {
        "News".into()
    }
    fn size(&self) -> (i32, i32) {
        (980, 620)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let all = c.push_clip(r);
        c.fill(r, l.well);
        self.hits.clear();
        self.narrow = r.w < 640;
        self.high = r.h - BAR;
        let side = if self.narrow { r.w } else { (r.w * 2 / 5).clamp(280, 380) };
        let bar = |c: &mut Canvas, q: Rect| {
            c.fill(q, l.panel);
            c.fill(Rect::new(q.x, q.bottom() - 1, q.w, 1), mix(l.panel, l.line, 140));
        };
        let row = |c: &mut Canvas, hits: &mut Vec<(Rect, Act)>, mut x: i32, v: &[(&str, Act)]| {
            for (t, a) in v {
                let q = Rect::new(x, 8, text_width(t) + 20, 26);
                button(c, q.shift(r.x, r.y), t, l, false);
                hits.push((q, a.clone()));
                x = q.right() + 6;
            }
        };
        if !(self.narrow && self.reads) {
            let mut h = std::mem::take(&mut self.hits);
            bar(c, Rect::new(r.x, r.y, side, BAR));
            let name = self.only.as_ref().and_then(|u| self.feeds.iter().find(|(f, _)| f == u)).map_or("Everything", |(_, n)| n);
            row(c, &mut h, 8, &[(&format!("{} ▼", fit(name, side - 220)), Act::Which), ("+ Add", Act::Add), (if self.list.is_some() { "…" } else { "Again" }, Act::Again)]);
            self.hits = h;
            self.draw_list(c, Rect::new(r.x, r.y + BAR, side, r.h - BAR), r, l);
        }
        if !self.narrow || self.reads {
            let x = if self.narrow { 0 } else { side + 1 };
            let q = Rect::new(r.x + x, r.y, r.w - x, r.h);
            c.fill(Rect::new(q.x - 1, q.y, 1, q.h), mix(l.panel, l.line, 140));
            bar(c, Rect::new(q.x, q.y, q.w, BAR));
            let mut h = std::mem::take(&mut self.hits);
            let mut v = vec![];
            if self.narrow {
                v.push(("← Back", Act::Back));
            }
            if self.open.is_some() {
                v.push((if self.big { "Smaller letters" } else { "Larger letters" }, Act::Larger));
                v.push(("Open in the Browser", Act::Web));
            }
            row(c, &mut h, x + 8, &v);
            self.hits = h;
            let q = Rect::new(q.x, q.y + BAR, q.w, q.h - BAR);
            if self.open.is_some() {
                let old = c.push_clip(q);
                self.long.1 = self.page(c, Rect::new(q.x, q.y, q.w - 10, q.h), l);
                c.set_clip(old);
                self.scroll = self.scroll.clamp(0, (self.long.1 - q.h).max(0));
                scroll_mark(c, Rect::new(q.right() - 9, q.y + 2, 7, q.h - 4), self.scroll, q.h, self.long.1, l);
            } else {
                c.text_center(q, "Choose something on the left to read all of it", l.dim);
            }
        }
        self.draw_adding(c, r, l);
        c.set_clip(all);
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.adding {
            match k.sym {
                Sym::Esc => self.adding = None,
                Sym::Enter => {
                    let t = a.field.get();
                    self.follow(&t);
                }
                _ => return a.field.key(k),
            }
            return true;
        }
        let page = self.high - 60;
        match k.sym {
            Sym::Down | Sym::Char('j') => self.step(1),
            Sym::Up | Sym::Char('k') => self.step(-1),
            Sym::PageDown | Sym::Char(' ') => self.scroll += page,
            Sym::PageUp => self.scroll = (self.scroll - page).max(0),
            Sym::Home => self.scroll = 0,
            Sym::End => self.scroll = i32::MAX / 2,
            Sym::Enter => self.reads = self.open.is_some(),
            Sym::Esc | Sym::Backspace if self.narrow && self.reads => self.reads = false,
            Sym::Char('b') => self.act(Act::Web),
            Sym::Char('+' | '-') => self.big = k.sym == Sym::Char('+'),
            Sym::F(5) => self.get(true),
            Sym::Char('r') if k.mods & CTRL != 0 => self.get(true),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) if self.adding.is_none() => {
                let list = if self.narrow { !self.reads } else { x < (r.w * 2 / 5).clamp(280, 380) };
                if list {
                    self.top = (self.top + n * 26).max(0);
                } else {
                    self.scroll = (self.scroll + n * 26).max(0);
                }
                true
            }
            Mouse::Down(1) | Mouse::Double => {
                let hit = self.hits.iter().rev().find(|(q, _)| q.contains(x, y)).map(|h| h.1.clone());
                let some = hit.is_some();
                hit.into_iter().for_each(|a| self.act(a));
                some
            }
            _ => false,
        }
    }
    fn menu(&mut self, a: &str) {
        if let Some(u) = a.strip_prefix("only ") {
            (self.only, self.top) = ((!u.is_empty()).then(|| u.to_string()), 0);
        } else if let Some(u) = a.strip_prefix("drop ") {
            // (the list of feeds is short: it is written at once)
            let _ = std::process::Command::new("python3").arg(crate::wire::helper("news.py")).args(["remove", u]).status();
            self.only = None;
            self.items.retain(|i| i.feed != u);
            self.get(false);
        } else if a == "seen" {
            let v = self.shown();
            self.read.extend(v.iter().map(|i| self.items[*i].link.clone()));
            self.keep();
        }
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn copy(&self) -> Option<String> {
        self.open.clone()
    }
    fn paste(&mut self, t: &str) -> bool {
        self.adding.as_mut().map(|a| a.field.insert(t)).is_some()
    }
    fn tick(&mut self) -> bool {
        let mut again = self.pics.tick();
        if let Some(Ok(t)) = answer(&mut self.names) {
            self.feeds = t.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.into(), b.into())).collect();
            again = true;
        }
        if let Some(a) = answer(&mut self.list) {
            match a {
                Ok(t) => self.items = items(&t),
                Err(e) => self.error = e,
            }
            again = true;
        }
        if self.soon.is_some_and(|s| s.elapsed() > Duration::from_millis(250)) {
            self.soon = None;
            self.job = self.open.as_ref().map(|u| ask("news.py", &["article", u]));
        }
        if let Some(a) = answer(&mut self.job) {
            match a.map(|t| pieces(&t)) {
                Ok(v) if v.len() > 1 => self.article = v,
                Ok(_) => {}
                Err(e) => self.article.push(('N', e)),
            }
            again = true;
        }
        if let Some(a) = &mut self.adding {
            match answer(&mut a.job) {
                Some(Ok(_)) => {
                    self.adding = None;
                    self.get(false);
                    again = true;
                }
                Some(Err(e)) => (a.message, again) = (e, true),
                None => {}
            }
        }
        if self.list.is_none() && self.asked.elapsed() > Duration::from_secs(if self.items.is_empty() { 60 } else { 1200 }) && !cfg!(test) {
            self.get(false);
        }
        again
    }
    fn lively(&self) -> bool {
        self.pics.busy() || self.job.is_some() || self.soon.is_some() || self.list.is_some()
    }
    fn dump(&self) -> String {
        format!("{} items, {} feeds {}\n{}", self.items.len(), self.feeds.len(), self.error, self.article.iter().map(|(k, t)| format!("{} {}\n", k, t)).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> News {
        let mut n = News::new();
        n.read.clear();
        n.list = Some(Job::ready("https://a/1\t1000\tOne\tFirst\t\thttps://a\tsome words\nhttps://b/2\t900\tTwo\tSecond, with a title that is long enough for more than one line of the list\thttps://b/p.png\thttps://b\t\nbroken line\n"));
        n.names = Some(Job::ready("https://a\tOne\nhttps://b\tTwo\n"));
        n.tick();
        n
    }

    #[test]
    fn a_click_reads_all_of_it() {
        let mut n = window();
        let r = Rect::new(0, 0, 980, 620);
        let l = &crate::look::LOOKS[0];
        n.draw(&mut Canvas::new(980, 620), r, l);
        assert_eq!((n.items.len(), n.feeds.len()), (2, 2));
        n.mouse(Mouse::Down(1), 30, BAR + 10, r);
        assert_eq!(n.open.as_deref(), Some("https://a/1"));
        assert_eq!(n.article[2], ('P', "some words".into()));
        assert!(n.read.contains("https://a/1"));
        n.soon = None;
        n.job = Some(Job::ready("T First\nB Ann   today\nP All of the words.\nH More\nL a point\nQ said\nI https://a/x.png\nN a note\nP \n"));
        n.tick();
        assert_eq!(n.article.len(), 8);
        // the next one, and only those of one site
        n.key(&Key::parse("down").unwrap());
        assert_eq!(n.open.as_deref(), Some("https://b/2"));
        n.menu("only https://a");
        assert_eq!(n.shown(), [0]);
        n.menu("only ");
        assert_eq!(n.shown().len(), 2);
    }

    #[test]
    fn it_draws_at_every_size() {
        let mut n = window();
        n.show(0);
        n.article = pieces(&"P Many words that have to be broken into lines somewhere, whatever the width is.\nH Head\nQ Quoted\nL Point\nI https://x/y.png\n".repeat(20));
        for (a, b) in [(980, 620), (300, 240), (1600, 1000), (640, 500), (100, 50)] {
            for reads in [true, false] {
                (n.reads, n.big) = (reads, reads);
                n.draw(&mut Canvas::new(a, b), Rect::new(0, 0, a, b), &crate::look::LOOKS[1]);
            }
        }
        n.act(Act::Add);
        n.draw(&mut Canvas::new(300, 240), Rect::new(0, 0, 300, 240), &crate::look::LOOKS[1]);
        assert!(n.long.1 > 1000);
    }

    #[test]
    fn times() {
        for (s, t) in [(10, "now"), (300, "5 min"), (7300, "2 h"), (100000, "yesterday"), (400000, "4 days")] {
            assert_eq!(ago(1_000_000 - s, 1_000_000), t);
        }
        assert_eq!(ago(0, 5), "");
    }
}
