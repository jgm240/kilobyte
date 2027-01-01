//! The podcast window: find podcasts, follow them, listen while they come from
//! the Internet, or keep episodes for later. It remembers where you stopped.
//! It shares its lists and downloads with the text program (apps/podcasts).
use crate::apps::{probe, Playing};
use crate::edit::Field;
use crate::gfx::{fit, mix, text_width, wrap, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::{config, home, Look};
use crate::natives::{self, button, scroll_mark, Ask, Mouse, Native};
use crate::wire::{answer, ask, helper, Job, Pics};
use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HEAD: i32 = 104;
const FOOT: i32 = 74;
const ROW: i32 = 46;
const SPEEDS: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];
const SUBJECTS: [&str; 8] = ["News", "Science", "History", "Comedy", "Technology", "Health", "Music", "Stories"];

#[derive(Clone, Debug, PartialEq, Default)]
struct Cast {
    feed: String,
    title: String,
    author: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
struct Episode {
    feed: String,
    cast: String,
    url: String,
    day: String,
    minutes: String,
    title: String,
}
#[derive(Clone, Debug, Default)]
struct About {
    author: String,
    cover: String,
    text: String,
}

fn followed() -> PathBuf {
    config().join("kilobyte/podcasts")
}
fn played() -> PathBuf {
    config().join("kilobyte/podcasts-played")
}
fn places() -> PathBuf {
    home().join(".local/share/megabyte/podcasts-at")
}
fn casts(t: &str) -> Vec<Cast> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<&str> = l.split('\t').collect();
            (v.len() > 1 && !v[0].is_empty()).then(|| Cast { feed: v[0].into(), title: v[1].into(), author: v.get(2).unwrap_or(&"").to_string() })
        })
        .collect()
}
/// Lines of "episodes" (with `cast` the podcast they are of) or of "newest".
fn episodes(t: &str, cast: Option<(&str, &str)>) -> Vec<Episode> {
    t.lines()
        .filter_map(|l| {
            let mut v: Vec<&str> = l.split('\t').collect();
            if let Some((feed, title)) = cast {
                v.splice(0..0, [feed, title]);
            }
            (v.len() >= 6).then(|| Episode { feed: v[0].into(), cast: v[1].into(), url: v[2].into(), day: v[3].trim().into(), minutes: v[4].into(), title: v[5].into() })
        })
        .collect()
}
/// The file an episode is kept in: the same as apps/podcasts makes of it
/// (which counts bytes, not letters).
fn file(e: &Episode) -> PathBuf {
    let clean = |s: &str, n: usize| {
        let mut b: Vec<u8> = s.bytes().filter(|b| !b"/\\:*?\"<>|".contains(b)).collect();
        b.truncate(n);
        b
    };
    let end = e.url.split('?').next().unwrap_or("").rsplit('.').next().unwrap_or("");
    let end = if e.url.starts_with("https://www.youtube.com/") { "m4a".into() } else if (2..=4).contains(&end.len()) && end.bytes().all(|b| b.is_ascii_alphanumeric()) { end.to_lowercase() } else { "mp3".to_string() };
    let mut dir = clean(&e.cast, 60);
    if dir.is_empty() || dir == b"." || dir == b".." {
        dir = b"Podcast".to_vec();
    }
    let mut name = clean(&format!("{} {}", e.day, e.title), 90);
    name.extend(format!(".{}", end).bytes());
    home().join("Music/Podcasts").join(std::ffi::OsString::from_vec(dir)).join(std::ffi::OsString::from_vec(name))
}
fn there(e: &Episode) -> bool {
    file(e).metadata().is_ok_and(|m| m.len() > 0)
}
fn clock(s: f64) -> String {
    let s = s.max(0.0) as i64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Notes without the title and the line under it, and without empty lines.
fn words(t: &str) -> String {
    let v: Vec<&str> = t.lines().map(str::trim).collect();
    let line = |s: &str| !s.is_empty() && s.chars().all(|c| matches!(c, '-' | '=' | '─'));
    let from = if v.get(1).is_some_and(|s| line(s)) { 2 } else { 0 };
    let t = v[from.min(v.len())..].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\n");
    if t.is_empty() { "There is no description.".into() } else { t }
}
/// "2026-12-25" as "Today", "Yesterday", "3 December" or "3 December 2025".
fn date(d: &str, now: (i32, i32, i32)) -> String {
    let v: Vec<i32> = d.split('-').filter_map(|n| n.parse().ok()).collect();
    let [y, m, k] = v[..] else { return d.into() };
    let name = natives::MONTHS.get((m - 1).max(0) as usize).copied().unwrap_or("");
    match (y, m) == (now.0, now.1) {
        true if k == now.2 => "Today".into(),
        true if k + 1 == now.2 => "Yesterday".into(),
        _ if y == now.0 => format!("{} {}", k, name),
        _ => format!("{} {} {}", k, name, y),
    }
}

#[derive(Clone, PartialEq, Debug)]
enum View {
    Newest,
    Cast(usize),
    Find,
}
#[derive(Clone, PartialEq, Debug)]
enum Act {
    See(View),
    Search,
    Subject(usize),
    Follow(usize),
    Look(usize),
    Leave,
    Again,
    Episode(usize),
    Play(usize),
    Keep(usize),
    Discard(usize),
    Heard(usize),
    More,
    Toggle,
    Skip(i32),
    Speed,
    Line,
}
struct Down {
    url: String,
    percent: Arc<AtomicU32>,
    done: Receiver<bool>,
}
/// What is in the player at the bottom.
struct Run {
    e: Episode,
    /// Where its sound comes from: a file, or an address.
    from: Option<PathBuf>,
    job: Option<Job>,
    playing: Option<Playing>,
    at: f64,
    long: f64,
    probe: Option<Receiver<f64>>,
    since: Instant,
}

pub struct Podcasts {
    casts: Vec<Cast>,
    view: View,
    /// A podcast that was found and is looked at, not followed (yet).
    guest: Option<Cast>,
    list: Vec<Episode>,
    job: Option<Job>,
    error: String,
    about: HashMap<String, About>,
    asking: Option<(String, Job)>,
    unknown: HashSet<String>,
    sel: Option<usize>,
    notes: Option<Result<String, String>>,
    notes_job: Option<Job>,
    more: bool,
    top: i32,
    long: i32,
    side: i32,
    field: Field,
    search: Option<Job>,
    found: Vec<Cast>,
    message: String,
    heard: HashSet<String>,
    /// Where it was stopped, and how long it is.
    at: HashMap<String, (f64, f64)>,
    saved: Instant,
    run: Option<Run>,
    speed: usize,
    downs: Vec<Down>,
    pics: Pics,
    hits: Vec<(Rect, Act)>,
    asks: Vec<Ask>,
    began: Instant,
    drag: Option<f64>,
}

impl Podcasts {
    pub fn new() -> Podcasts {
        let text = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        let at = text(places()).lines().filter_map(|l| {
            let v: Vec<&str> = l.split('\t').collect();
            Some((v.first()?.to_string(), (v.get(1)?.parse().ok()?, v.get(2)?.parse().ok()?)))
        }).collect();
        let casts = casts(&text(followed()));
        let mut p = Podcasts {
            view: if casts.is_empty() { View::Find } else { View::Newest },
            casts, guest: None, list: vec![], job: None, error: String::new(), about: HashMap::new(), asking: None, unknown: HashSet::new(), sel: None, notes: None, notes_job: None, more: false,
            top: 0, long: 0, side: 210, field: Field::default(), search: None, found: vec![], message: String::new(),
            heard: text(played()).lines().map(String::from).collect(), at, saved: Instant::now(), run: None, speed: 0, downs: vec![], pics: Pics::new(), hits: vec![], asks: vec![], began: Instant::now(), drag: None,
        };
        if !cfg!(test) {
            p.get(false);
        }
        p
    }
    /// The podcast on the right, if it is one.
    fn cast(&self) -> Option<Cast> {
        match self.view {
            View::Cast(i) => self.casts.get(i).cloned(),
            View::Find => self.guest.clone(),
            View::Newest => None,
        }
    }
    fn get(&mut self, new: bool) {
        (self.error, self.job) = (String::new(), None);
        let new = if new { "new" } else { "" };
        self.job = match self.cast() {
            Some(c) => Some(if new.is_empty() { ask("podcasts.py", &["episodes", &c.feed]) } else { ask("podcasts.py", &["episodes", &c.feed, new]) }),
            None if self.view == View::Newest && !self.casts.is_empty() => Some(if new.is_empty() { ask("podcasts.py", &["newest"]) } else { ask("podcasts.py", &["newest", new]) }),
            None => None,
        };
    }
    fn see(&mut self, v: View) {
        (self.view, self.guest, self.sel, self.top, self.notes, self.more) = (v, None, None, 0, None, false);
        self.list.clear();
        self.get(false);
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(config().join("kilobyte"));
        let _ = std::fs::write(followed(), self.casts.iter().map(|c| format!("{}\t{}\n", c.feed, c.title)).collect::<String>());
    }
    fn mark(&mut self, url: &str, on: bool) {
        if on { self.heard.insert(url.into()) } else { self.heard.remove(url) };
        // (the list may have grown in the text program)
        let old = std::fs::read_to_string(played()).unwrap_or_default();
        let mut v: Vec<&str> = old.lines().filter(|l| *l != url && !l.is_empty()).collect();
        if on {
            v.push(url);
        }
        let _ = std::fs::create_dir_all(config().join("kilobyte"));
        let _ = std::fs::write(played(), v.iter().map(|l| format!("{}\n", l)).collect::<String>());
    }
    fn follow(&mut self, c: Cast) {
        let i = self.casts.iter().position(|k| k.feed == c.feed).unwrap_or_else(|| {
            self.casts.push(Cast { title: c.title.replace('\t', " "), ..c });
            self.save();
            self.casts.len() - 1
        });
        self.see(View::Cast(i));
    }
    /// Words are searched for, an address is looked at.
    fn find(&mut self) {
        let t = self.field.get().trim().to_string();
        if t.is_empty() {
            return;
        }
        let address = t.starts_with("http") || t.starts_with('@') || (t.contains('.') && !t.contains(' '));
        (self.found, self.guest, self.message) = (vec![], None, String::new());
        self.search = Some(ask("podcasts.py", &[if address { "find" } else { "search" }, &t]));
    }
    fn choose(&mut self, i: usize) {
        if self.sel == Some(i) {
            self.sel = None;
            return;
        }
        let Some(e) = self.list.get(i).cloned() else { return };
        (self.sel, self.notes, self.more) = (Some(i), None, false);
        self.notes_job = Some(ask("podcasts.py", &["notes", &e.feed, &e.url]));
        if !there(&e) && e.url.starts_with("https://www.youtube.com/") {
            // (looked up already, so that it starts at once)
            drop(ask("ytfast.py", &["ahead", "sound", &e.url]));
        }
    }

    // --- playing -------------------------------------------------------------------
    fn play(&mut self, e: Episode) {
        self.remember();
        let (at, long) = self.at.get(&e.url).copied().unwrap_or((0.0, 0.0));
        let long = if long > 0.0 { long } else { e.minutes.parse::<f64>().unwrap_or(0.0) * 60.0 };
        let kept = there(&e).then(|| file(&e));
        let job = kept.is_none().then(|| ask("podcasts.py", &["stream", &e.url]));
        self.error.clear();
        // (a few words again, to find back into it)
        self.run = Some(Run { e, from: kept.clone(), job, playing: None, at: (at - 4.0).max(0.0), long, probe: None, since: Instant::now() });
        if kept.is_some() {
            self.start();
        }
    }
    fn start(&mut self) {
        let speed = SPEEDS[self.speed];
        let Some(r) = &mut self.run else { return };
        let Some(from) = r.from.clone() else { return };
        r.playing = None;
        r.since = Instant::now();
        match Playing::faster(&from, r.at, None, speed) {
            Ok(p) => r.playing = Some(p),
            Err(_) => self.error = "Playing needs ffmpeg and aplay.".into(),
        }
        if r.probe.is_none() {
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(probe(&from).1));
            r.probe = Some(rx);
        }
    }
    fn time(&self) -> f64 {
        self.run.as_ref().map_or(0.0, |r| r.playing.as_ref().map_or(r.at, Playing::time))
    }
    fn toggle(&mut self) {
        match &self.run {
            Some(r) => match &r.playing {
                Some(p) => {
                    p.pause.fetch_xor(true, Relaxed);
                    self.remember();
                }
                None => self.start(),
            },
            None => {
                if let Some(e) = self.list.get(self.sel.unwrap_or(0)).cloned() {
                    self.play(e);
                }
            }
        }
    }
    fn seek(&mut self, to: f64) {
        if let Some(r) = &mut self.run {
            r.at = if r.long > 0.0 { to.min(r.long - 2.0) } else { to }.max(0.0);
            self.start();
            self.remember();
        }
    }
    /// Write down where it is.
    fn remember(&mut self) {
        self.saved = Instant::now();
        let t = self.time();
        let Some(r) = &self.run else { return };
        let (url, long) = (r.e.url.clone(), r.long);
        if t < 5.0 {
            return;
        }
        if long > 0.0 && t > (long - 60.0).max(long * 0.9) {
            self.at.remove(&url);
            if !self.heard.contains(&url) {
                self.mark(&url, true);
            }
        } else {
            self.at.insert(url, (t, long));
        }
        if let Some(d) = places().parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(places(), self.at.iter().map(|(u, (a, l))| format!("{}\t{:.0}\t{:.0}\n", u, a, l)).collect::<String>());
    }
    fn plays(&self, url: &str) -> bool {
        self.run.as_ref().is_some_and(|r| r.e.url == url && r.playing.as_ref().is_some_and(|p| !p.pause.load(Relaxed)))
    }
    fn keep(&mut self, e: Episode) {
        if self.downs.iter().any(|d| d.url == e.url) {
            return;
        }
        let f = file(&e);
        let percent = Arc::new(AtomicU32::new(0));
        let (tx, done) = channel();
        self.downs.push(Down { url: e.url.clone(), percent: percent.clone(), done });
        std::thread::spawn(move || {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let c = Command::new("python3").arg(helper("podcasts.py")).args(["download", &e.url]).arg(&f).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let ok = c.is_ok_and(|mut c| {
                for l in c.stdout.take().into_iter().flat_map(|o| std::io::BufReader::new(o).lines()).map_while(Result::ok) {
                    if let Ok(n) = l.trim().parse() {
                        percent.store(n, Relaxed);
                    }
                }
                c.wait().is_ok_and(|s| s.success())
            });
            let _ = tx.send(ok);
        });
    }
    fn act(&mut self, a: Act, x: i32) {
        match a {
            Act::See(v) => self.see(v),
            Act::Search => self.find(),
            Act::Subject(i) => {
                self.field = Field::new(SUBJECTS[i]);
                self.find();
            }
            Act::Look(i) => {
                if let Some(c) = self.found.get(i).cloned() {
                    (self.guest, self.sel, self.top) = (Some(c), None, 0);
                    self.list.clear();
                    self.get(false);
                }
            }
            Act::Follow(i) => {
                if let Some(c) = self.guest.clone().or_else(|| self.found.get(i).cloned()) {
                    self.follow(c);
                }
            }
            Act::Leave => {
                if self.guest.take().is_some() {
                    (self.sel, self.top) = (None, 0);
                    self.list.clear();
                    self.job = None;
                } else if let View::Cast(i) = self.view {
                    self.asks.push(Ask::Menu(vec![(format!("Do not follow {} any more", fit(&self.casts[i].title, 200)), format!("drop {}", self.casts[i].feed)), ("Go on following it".into(), String::new())]));
                }
            }
            Act::Again => self.get(true),
            Act::Episode(i) => self.choose(i),
            Act::Play(i) => {
                if let Some(e) = self.list.get(i).cloned() {
                    if self.run.as_ref().is_some_and(|r| r.e.url == e.url && r.playing.is_some()) {
                        self.toggle();
                    } else {
                        self.play(e);
                    }
                }
            }
            Act::Keep(i) => {
                if let Some(e) = self.list.get(i).cloned() {
                    self.keep(e);
                }
            }
            Act::Discard(i) => self.asks.extend(self.list.get(i).map(|e| Ask::Discard(vec![file(e)]))),
            Act::Heard(i) => {
                if let Some(e) = self.list.get(i).cloned() {
                    let on = !self.heard.contains(&e.url);
                    self.mark(&e.url, on);
                }
            }
            Act::More => self.more = !self.more,
            Act::Toggle => self.toggle(),
            Act::Skip(n) => self.seek(self.time() + n as f64),
            Act::Speed => {
                self.speed = (self.speed + 1) % SPEEDS.len();
                if self.run.as_ref().is_some_and(|r| r.playing.is_some()) {
                    let (t, stood) = (self.time(), self.run.as_ref().is_some_and(|r| r.playing.as_ref().is_some_and(|p| p.pause.load(Relaxed))));
                    self.seek(t);
                    if let Some(p) = self.run.as_ref().and_then(|r| r.playing.as_ref()).filter(|_| stood) {
                        p.pause.store(true, Relaxed);
                    }
                }
            }
            Act::Line => self.slide(x),
        }
    }
    fn line(&self) -> Option<Rect> {
        self.hits.iter().find(|h| h.1 == Act::Line).map(|h| h.0)
    }
    fn slide(&mut self, x: i32) {
        if let (Some(q), Some(r)) = (self.line(), &self.run) {
            self.drag = Some((r.long * (x - q.x) as f64 / q.w.max(1) as f64).clamp(0.0, r.long));
        }
    }

    // --- drawing --------------------------------------------------------------------
    fn cover(&mut self, c: &mut Canvas, q: Rect, feed: &str, title: &str, l: &Look) {
        let url = self.about.get(feed).map(|a| a.cover.clone()).unwrap_or_default();
        let n = crate::look::hash(title.len() as i32, title.bytes().map(i32::from).sum());
        c.fill(q, mix(l.accent, l.sky[(n % 5) as usize], 150));
        if !self.pics.cover(c, q, &url) {
            let s: String = title.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
            let n = (q.h / 24).max(1);
            c.text_big(q.x + (q.w - text_width(&s) * n) / 2, q.y + (q.h - 16 * n) / 2, &s, 0xffffff, n);
        }
    }
    fn draw_side(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let q = Rect::new(r.x, r.y, self.side, r.h);
        c.fill(q, l.panel);
        c.fill(Rect::new(q.right() - 1, q.y, 1, q.h), mix(l.panel, l.line, 140));
        let mut y = 8;
        let mut v = vec![(View::Find, "Find podcasts".to_string(), String::new())];
        if !self.casts.is_empty() {
            v.push((View::Newest, "Newest episodes".into(), String::new()));
        }
        v.extend(self.casts.iter().enumerate().map(|(i, k)| (View::Cast(i), k.title.clone(), k.feed.clone())));
        for (view, t, feed) in v {
            let b = Rect::new(6, y, self.side - 13, 36);
            if b.bottom() > r.h {
                break;
            }
            let a = b.shift(r.x, r.y);
            let on = self.view == view;
            if on {
                c.chip(a, l.accent);
            }
            if feed.is_empty() {
                icons::draw(c, a.x + 5, a.y + 10, 1, if view == View::Find { "mb:find" } else { "Podcasts" }, "", "");
            } else {
                self.cover(c, Rect::new(a.x + 4, a.y + 4, 28, 28), &feed, &t, l);
            }
            c.text_fit(a.x + 40, a.y + 10, a.w - 46, &t, if on { l.on_accent } else { l.text });
            self.hits.push((b, Act::See(view)));
            y += 38;
        }
    }
    fn draw_find(&mut self, c: &mut Canvas, r: Rect, q: Rect, l: &Look) {
        let f = Rect::new(q.x + 14, q.y + 34, q.w - 112, 30);
        c.text_fit(q.x + 16, q.y + 12, q.w - 30, "A name, a subject or somebody in it. Or an address, also of a video channel:", l.dim);
        self.field.draw(c, f, l, true);
        let b = Rect::new(f.right() + 8, f.y, 76, 30);
        button(c, b, "Find", l, true);
        self.hits.push((b.shift(-r.x, -r.y), Act::Search));
        let y = f.bottom() + 14;
        if self.found.is_empty() {
            if self.search.is_some() {
                c.text(f.x + 2, y, "Looking…", l.dim);
            } else if !self.message.is_empty() {
                for (i, s) in wrap(&self.message, q.w - 40).iter().enumerate() {
                    c.text(f.x + 2, y + i as i32 * 18, s, l.dim);
                }
            } else {
                c.text(f.x + 2, y, "Or begin with a subject:", l.dim);
                let (mut x, mut y) = (f.x, y + 24);
                for (i, s) in SUBJECTS.iter().enumerate() {
                    let w = text_width(s) + 24;
                    if x + w > q.right() - 10 {
                        (x, y) = (f.x, y + 34);
                    }
                    let b = Rect::new(x, y, w, 28);
                    button(c, b, s, l, false);
                    self.hits.push((b.shift(-r.x, -r.y), Act::Subject(i)));
                    x += w + 6;
                }
            }
            return;
        }
        let area = Rect::new(q.x, y - 4, q.w, q.bottom() - y + 4);
        self.long = self.found.len() as i32 * 44;
        self.top = self.top.clamp(0, (self.long - area.h).max(0));
        let old = c.push_clip(area);
        for (i, k) in self.found.clone().iter().enumerate() {
            let b = Rect::new(q.x + 14, area.y + i as i32 * 44 - self.top, q.w - 34, 40);
            if b.bottom() < area.y || b.y > area.bottom() {
                continue;
            }
            c.chip(b, l.panel);
            let have = self.casts.iter().any(|x| x.feed == k.feed);
            let t = if have { "Followed" } else { "+ Follow" };
            let k2 = Rect::new(b.right() - 92, b.y + 7, 84, 26);
            crate::words::raw(|| c.text_fit(b.x + 12, b.y + 4, b.w - 116, &k.title, l.text));
            c.text_fit(b.x + 12, b.y + 21, b.w - 116, &k.author, l.dim);
            self.hits.push((b.and(area).shift(-r.x, -r.y), Act::Look(i)));
            button(c, k2, t, l, !have);
            self.hits.push((k2.and(area).shift(-r.x, -r.y), Act::Follow(i)));
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(q.right() - 9, area.y, 7, area.h - 4), self.top, area.h, self.long, l);
    }
    fn draw_episodes(&mut self, c: &mut Canvas, r: Rect, mut q: Rect, l: &Look) {
        let cast = self.cast();
        // which podcast it is
        let head = Rect::new(q.x, q.y, q.w, if cast.is_some() { HEAD } else { 40 });
        let mut x = head.x + 14;
        if let Some(k) = &cast {
            let a = self.about.get(&k.feed).cloned().unwrap_or_default();
            self.cover(c, Rect::new(x, head.y + 12, 80, 80), &k.feed, &k.title, l);
            x += 94;
            let w = head.right() - x - 12;
            crate::words::raw(|| c.text_big(x, head.y + 8, &fit(&k.title, w / if text_width(&k.title) * 2 <= w { 2 } else { 1 }), l.text, if text_width(&k.title) * 2 <= w { 2 } else { 1 }));
            c.text_fit(x, head.y + 42, w, if a.author.is_empty() { &a.text } else { &a.author }, l.dim);
        } else {
            c.text(x, head.y + 13, "The newest of every podcast you follow", l.text);
        }
        let v: Vec<(&str, Act)> = match (&cast, &self.guest) {
            (Some(_), Some(_)) => vec![("← Back", Act::Leave), ("+ Follow", Act::Follow(0))],
            (Some(_), None) => vec![("Again", Act::Again), ("Followed", Act::Leave)],
            _ => vec![("Again", Act::Again)],
        };
        let mut bx = if cast.is_some() { x } else { head.right() - 76 };
        for (t, a) in v {
            let b = Rect::new(bx, head.bottom() - 36 + if cast.is_some() { 0 } else { 4 }, text_width(t) + 20, 26);
            button(c, b, t, l, a == Act::Follow(0));
            self.hits.push((b.shift(-r.x, -r.y), a));
            bx = b.right() + 6;
        }
        q = Rect::new(q.x, head.bottom(), q.w, q.bottom() - head.bottom());
        if self.list.is_empty() {
            let t = if self.job.is_some() { "Fetching the episodes…" } else if self.error.is_empty() { "There are no episodes." } else { &self.error };
            for (i, s) in wrap(t, q.w - 40).iter().enumerate() {
                c.text(q.x + 16, q.y + 16 + i as i32 * 18, s, l.dim);
            }
            return;
        }
        let old = c.push_clip(q);
        let tm = crate::sys::now();
        let now = (tm.year + 1900, tm.month + 1, tm.day);
        let mut y = q.y - self.top;
        for i in 0..self.list.len() {
            let e = self.list[i].clone();
            let on = self.sel == Some(i);
            let mut lines = vec![];
            let mut cut = false;
            if on {
                let t = match &self.notes { Some(Ok(t)) => t.trim(), Some(Err(t)) => t, None => "…" };
                lines = wrap(t, q.w - 84);
                cut = lines.len() > 6;
                if cut && !self.more {
                    lines.truncate(6);
                }
            }
            let high = ROW + if on { 38 + lines.len() as i32 * 17 + 8 } else { 0 };
            if y + high > q.y && y < q.bottom() {
                let b = Rect::new(q.x + 8, y, q.w - 24, high - 4);
                c.chip(b, if on { mix(l.well, l.accent, 40) } else { mix(l.well, l.panel, 130) });
                self.hits.push((Rect::new(b.x, b.y, b.w, ROW - 4).and(q).shift(-r.x, -r.y), Act::Episode(i)));
                // play
                let p = Rect::new(b.x + 8, b.y + 6, 30, 30);
                let runs = self.plays(&e.url);
                c.round(p, 14, l.accent);
                if runs {
                    c.fill(Rect::new(p.x + 9, p.y + 8, 4, 14), l.on_accent);
                    c.fill(Rect::new(p.x + 17, p.y + 8, 4, 14), l.on_accent);
                } else {
                    (0..7).for_each(|d| c.fill(Rect::new(p.x + 11 + d * 2, p.y + 8 + d, 2, 14 - d * 2), l.on_accent));
                }
                self.hits.push((p.and(q).shift(-r.x, -r.y), Act::Play(i)));
                let heard = self.heard.contains(&e.url);
                crate::words::raw(|| c.text_fit(b.x + 48, b.y + 5, b.w - 60, &e.title, if heard { l.dim } else { l.text }));
                let mut s = vec![date(&e.day, now)];
                if cast.is_none() {
                    s.insert(0, e.cast.clone());
                }
                if !e.minutes.is_empty() {
                    s.push(format!("{} min", e.minutes));
                }
                if let Some(d) = self.downs.iter().find(|d| d.url == e.url) {
                    s.push(format!("downloading: {} %", d.percent.load(Relaxed)));
                } else if there(&e) {
                    s.push("on this computer".into());
                }
                match self.at.get(&e.url) {
                    Some((at, long)) if *long > at + 60.0 => s.push(format!("{} min left", ((long - at) / 60.0).ceil())),
                    _ if heard => s.push("heard".into()),
                    _ => {}
                }
                c.text_fit(b.x + 48, b.y + 23, b.w - 60, &s.join("   "), l.dim);
                if on {
                    let mut x = b.x + 48;
                    let by = b.y + ROW;
                    let mut v = vec![(if runs { "Pause" } else { "Play" }, Act::Play(i))];
                    if there(&e) {
                        v.push(("Throw the download away", Act::Discard(i)));
                    } else if !self.downs.iter().any(|d| d.url == e.url) {
                        v.push(("Download", Act::Keep(i)));
                    }
                    v.push((if heard { "Mark as new" } else { "Mark as heard" }, Act::Heard(i)));
                    if cut {
                        v.push((if self.more { "Less" } else { "More" }, Act::More));
                    }
                    for (t, a) in v {
                        let k = Rect::new(x, by, text_width(t) + 18, 26);
                        button(c, k, t, l, false);
                        self.hits.push((k.and(q).shift(-r.x, -r.y), a));
                        x = k.right() + 6;
                    }
                    for (n, s) in lines.iter().enumerate() {
                        c.text(b.x + 48, by + 34 + n as i32 * 17, s, mix(l.text, l.dim, 90));
                    }
                }
            }
            y += high;
        }
        c.set_clip(old);
        self.long = y + self.top - q.y;
        self.top = self.top.clamp(0, (self.long - q.h).max(0));
        scroll_mark(c, Rect::new(q.right() - 9, q.y, 7, q.h - 4), self.top, q.h, self.long, l);
    }
    fn draw_player(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let q = Rect::new(r.x, r.bottom() - FOOT, r.w, FOOT);
        c.fill(q, l.panel);
        c.fill(Rect::new(q.x, q.y, q.w, 1), mix(l.panel, l.line, 140));
        let Some(run) = &self.run else { return };
        let (e, long) = (run.e.clone(), run.long);
        let quiet = run.playing.as_ref().is_some_and(|p| p.frames.load(Relaxed) == 0);
        let waits = run.job.is_some() || quiet;
        let t = self.drag.unwrap_or_else(|| self.time());
        self.cover(c, Rect::new(q.x + 10, q.y + 11, 52, 52), &e.feed, &e.cast, l);
        let x = q.x + 74;
        let right = q.right() - 12;
        let buttons = [("-15", Act::Skip(-15), 40), (if self.plays(&e.url) || waits { "Pause" } else { "Play" }, Act::Toggle, 64), ("+30", Act::Skip(30), 40)];
        let speed = format!("{}×", SPEEDS[self.speed]);
        let all = 40 + 64 + 40 + 52 + 18;
        let mut bx = right - all;
        for (t, a, w) in buttons.into_iter().chain([(speed.as_str(), Act::Speed, 52)]) {
            let b = Rect::new(bx, q.y + 8, w, 28);
            button(c, b, t, l, a == Act::Toggle);
            self.hits.push((b.shift(-r.x, -r.y), a));
            bx += w + 6;
        }
        crate::words::raw(|| c.text_fit(x, q.y + 6, right - all - x - 10, &e.title, l.text));
        let s = if !self.error.is_empty() { self.error.clone() } else if waits { format!("Starting{}", ".".repeat(1 + (self.began.elapsed().as_millis() / 400 % 3) as usize)) } else { e.cast.clone() };
        c.text_fit(x, q.y + 23, right - all - x - 10, &s, l.dim);
        let (a, b) = (clock(t), if long > 0.0 { clock(long) } else { "?".into() });
        let line = Rect::new(x + 62, q.y + 50, right - x - 124, 12);
        c.text(x, line.y - 2, &a, l.dim);
        c.text(right - text_width(&b), line.y - 2, &b, l.dim);
        c.chip(line, l.line);
        c.chip_in(line, 2, l.well);
        if long > 0.0 {
            let n = ((line.w - 6) as f64 * (t / long).clamp(0.0, 1.0)) as i32;
            c.fill(Rect::new(line.x + 3, line.y + 3, n, line.h - 6), l.accent);
            c.round(Rect::new(line.x + n - 4, line.y - 2, 14, 16), 6, l.accent);
            self.hits.push((Rect::new(line.x, line.y - 6, line.w, line.h + 12).shift(-r.x, -r.y), Act::Line));
        }
    }
}

impl Native for Podcasts {
    fn title(&self) -> String {
        match &self.run {
            Some(r) if r.playing.is_some() => r.e.title.clone(),
            _ => "Podcasts".into(),
        }
    }
    fn plays(&self) -> Option<bool> {
        self.run.as_ref().map(|r| r.playing.as_ref().is_some_and(|p| !p.pause.load(Relaxed)))
    }
    fn media(&mut self, e: crate::keys::Extra) {
        use crate::keys::Extra;
        match e {
            Extra::Before => self.seek((self.time() - 15.0).max(0.0)),
            Extra::Next => self.seek(self.time() + 30.0),
            _ => self.toggle(),
        }
    }
    fn size(&self) -> (i32, i32) {
        (860, 600)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let all = c.push_clip(r);
        c.fill(r, l.well);
        self.hits.clear();
        self.side = if r.w < 560 { 47 } else { 220 };
        let body = r.h - if self.run.is_some() { FOOT } else { 0 };
        let up = Rect::new(r.x, r.y, r.w, body);
        let old = c.push_clip(up);
        self.draw_side(c, up, l);
        let q = Rect::new(r.x + self.side, r.y, r.w - self.side, body);
        c.push_clip(q);
        if self.view == View::Find && self.guest.is_none() {
            self.draw_find(c, r, q, l);
        } else {
            self.draw_episodes(c, r, q, l);
        }
        c.set_clip(old);
        if self.run.is_some() {
            self.draw_player(c, r, l);
        }
        c.set_clip(all);
    }
    fn key(&mut self, k: &Key) -> bool {
        if self.view == View::Find && self.guest.is_none() {
            return match k.sym {
                Sym::Enter => {
                    self.find();
                    true
                }
                Sym::PageDown => {
                    self.top += 200;
                    true
                }
                Sym::PageUp => {
                    self.top = (self.top - 200).max(0);
                    true
                }
                _ => self.field.key(k),
            };
        }
        let n = self.list.len();
        match k.sym {
            Sym::Down | Sym::Up if n > 0 => {
                let i = match (self.sel, k.sym) { (None, _) => 0, (Some(i), Sym::Down) => (i + 1).min(n - 1), (Some(i), _) => i.saturating_sub(1) };
                if self.sel != Some(i) {
                    self.choose(i);
                }
                let y = i as i32 * ROW;
                self.top = self.top.min(y).max(y - 200);
            }
            Sym::Enter => {
                if let Some(i) = self.sel {
                    self.act(Act::Play(i), 0);
                }
            }
            Sym::Char(' ') => self.toggle(),
            Sym::Left => self.act(Act::Skip(-15), 0),
            Sym::Right => self.act(Act::Skip(30), 0),
            Sym::PageDown => self.top += 300,
            Sym::PageUp => self.top = (self.top - 300).max(0),
            Sym::Esc if self.guest.is_some() => self.act(Act::Leave, 0),
            Sym::F(5) => self.get(true),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top = (self.top + n * 26).max(0),
            Mouse::Move if self.drag.is_some() => self.slide(x),
            Mouse::Up(_) => match self.drag.take() {
                Some(t) => self.seek(t),
                None => return false,
            },
            Mouse::Down(1) | Mouse::Double => {
                let Some(a) = self.hits.iter().rev().find(|(q, _)| q.contains(x, y)).map(|h| h.1.clone()) else { return false };
                // (the second half of a double click does not undo the first)
                match (m, &a) {
                    (Mouse::Double, Act::Episode(i)) => self.act(Act::Play(*i), x),
                    (Mouse::Double, Act::Play(_) | Act::Toggle) => {}
                    _ => self.act(a, x),
                }
            }
            _ => return false,
        }
        true
    }
    fn menu(&mut self, a: &str) {
        if let Some(u) = a.strip_prefix("drop ") {
            self.casts.retain(|c| c.feed != u);
            self.save();
            self.see(if self.casts.is_empty() { View::Find } else { View::Newest });
        }
    }
    fn paste(&mut self, t: &str) -> bool {
        if self.view != View::Find {
            return false;
        }
        self.field.insert(t);
        true
    }
    fn copy(&self) -> Option<String> {
        self.sel.and_then(|i| self.list.get(i)).map(|e| e.url.clone())
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn tick(&mut self) -> bool {
        let mut again = self.pics.tick();
        if let Some(a) = answer(&mut self.job) {
            match a {
                Ok(t) => {
                    let k = self.cast();
                    self.list = episodes(&t, k.as_ref().map(|k| (k.feed.as_str(), k.title.as_str())));
                }
                Err(e) => self.error = e,
            }
            again = true;
        }
        if let Some(a) = answer(&mut self.notes_job) {
            self.notes = Some(a.map(|t| words(&t)));
            again = true;
        }
        if let Some(a) = answer(&mut self.search) {
            match a {
                Ok(t) => {
                    (self.found, self.top) = (casts(&t), 0);
                    if self.found.is_empty() {
                        self.message = "Nothing was found. Try other words, or paste the address of the podcast.".into();
                    }
                }
                Err(e) => self.message = e,
            }
            again = true;
        }
        // covers and authors, one after the other
        if let Some((feed, j)) = &self.asking {
            if let Some(a) = j.done() {
                match a.map(|t| t.trim_end_matches('\n').split('\t').map(String::from).collect::<Vec<_>>()) {
                    Ok(v) if v.len() > 3 => drop(self.about.insert(feed.clone(), About { author: v[1].clone(), cover: v[2].clone(), text: v[3].clone() })),
                    _ => drop(self.unknown.insert(feed.clone())),
                }
                self.asking = None;
                again = true;
            }
        } else if self.job.is_none() && !cfg!(test) {
            let next = self.guest.iter().chain(&self.casts).map(|c| &c.feed).find(|f| !self.about.contains_key(*f) && !self.unknown.contains(*f)).cloned();
            self.asking = next.map(|f| (f.clone(), ask("podcasts.py", &["about", &f])));
        }
        let mut told = vec![];
        self.downs.retain(|d| match d.done.try_recv() {
            Ok(ok) => {
                told.push(ok);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for ok in told {
            self.asks.push(Ask::Tell("Podcasts".into(), if ok { "An episode was downloaded." } else { "An episode could not be downloaded." }.into()));
            if !ok {
                self.error = "The episode could not be downloaded.".into();
            }
            again = true;
        }
        // the player
        let mut go = false;
        if let Some(r) = &mut self.run {
            if let Some(a) = answer(&mut r.job) {
                match a {
                    Ok(t) if !t.trim().is_empty() => {
                        r.from = Some(t.trim().into());
                        go = true;
                    }
                    Ok(_) => self.error = "The episode cannot be reached.".into(),
                    Err(e) => self.error = e,
                }
                again = true;
            }
            if let Some(s) = r.probe.as_ref().and_then(|p| p.try_recv().ok()).filter(|s| *s > 0.0) {
                r.long = s;
                again = true;
            }
        }
        if go {
            self.start();
        }
        if self.run.as_ref().and_then(|r| r.playing.as_ref()).is_some_and(|p| p.ended.load(Relaxed)) {
            let t = self.time();
            self.remember();
            if let Some(r) = &mut self.run {
                let none = r.playing.as_ref().is_some_and(|p| p.frames.load(Relaxed) < 44100);
                r.playing = None;
                if none && r.since.elapsed() < Duration::from_secs(30) {
                    self.error = "It could not be played. Is there a sound card, and the Internet?".into();
                } else if r.long > 0.0 && t < r.long - 60.0 {
                    // (the connection broke; Play goes on from there)
                    r.at = t;
                    self.error = "The connection was lost. Press Play to go on.".into();
                } else {
                    r.at = 0.0;
                }
            }
            again = true;
        }
        let runs = self.run.as_ref().is_some_and(|r| r.job.is_some() || r.playing.as_ref().is_some_and(|p| !p.pause.load(Relaxed)));
        if runs && self.saved.elapsed() > Duration::from_secs(15) {
            self.remember();
        }
        again || runs || !self.downs.is_empty()
    }
    fn lively(&self) -> bool {
        self.pics.busy() || self.run.as_ref().is_some_and(|r| r.job.is_some())
    }
    fn closing(&mut self) -> bool {
        self.remember();
        true
    }
    fn dump(&self) -> String {
        let run = self.run.as_ref().map_or("nothing".into(), |r| format!("{} at {} of {}", r.e.title, clock(self.time()), clock(r.long)));
        format!("{:?} {} podcasts, {} found, {} episodes\nplays {}\n{} {}\n{}", self.view, self.casts.len(), self.found.len(), self.list.len(), run, self.error, self.message, self.list.iter().take(5).map(|e| format!("{} {}\n", e.day, e.title)).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "https://a/1.mp3?x=1\t2026-12-24\t31\tThe first\nhttps://a/2.mp3\t2026-12-20\t\tThe second\n";

    fn window() -> Podcasts {
        let mut p = Podcasts::new();
        p.casts = casts("https://a/feed\tA cast\nhttps://b/feed\tAnother\n");
        (p.heard, p.at) = Default::default();
        p.view = View::Cast(0);
        p.job = Some(Job::ready(LIST));
        p.tick();
        p
    }

    #[test]
    fn the_same_file_as_the_text_program() {
        let e = Episode { cast: "What? A: \"cast\"/x".into(), day: "2026-12-24".into(), title: "ä".repeat(60), url: "https://a/b/c.MP3?token=1.2".into(), ..Default::default() };
        let f = file(&e);
        assert_eq!(f.parent().unwrap().file_name().unwrap(), "What A castx");
        let n = f.file_name().unwrap().to_os_string().into_vec();
        assert_eq!((n.len(), n.ends_with(b".mp3")), (94, true));
        let end = |u: &str| file(&Episode { url: u.into(), ..e.clone() }).extension().unwrap().to_string_lossy().into_owned();
        assert_eq!((end("https://www.youtube.com/watch?v=abc"), end("https://a/play/12345678"), end("https://a/x.ogg")), ("m4a".into(), "mp3".into(), "ogg".into()));
        assert!(file(&Episode { cast: "..".into(), ..e }).starts_with(home().join("Music/Podcasts/Podcast")));
    }

    #[test]
    fn lists() {
        let p = window();
        assert_eq!(p.list.len(), 2);
        assert_eq!((p.list[0].cast.as_str(), p.list[0].minutes.as_str(), p.list[1].title.as_str()), ("A cast", "31", "The second"));
        let v = episodes("https://b/feed\tAnother\thttps://b/9.mp3\t2026-12-25\t5\tNew\nbroken\n", None);
        assert_eq!((v.len(), v[0].cast.as_str(), v[0].title.as_str()), (1, "Another", "New"));
        assert_eq!(words("Title\n-----\n\nOne.\n\nTwo.\n"), "One.\nTwo.");
        assert_eq!(words("Title\n-----\n"), "There is no description.");
        let d = |s| date(s, (2026, 12, 25));
        assert_eq!([d("2026-12-25"), d("2026-12-24"), d("2026-11-09"), d("2025-01-02"), d("")], ["Today", "Yesterday", "9 November", "2 January 2025", ""]);
        assert_eq!((clock(65.0), clock(3725.9), clock(-3.0)), ("1:05".into(), "1:02:05".into(), "0:00".into()));
    }

    #[test]
    fn it_draws_at_every_size() {
        let mut p = window();
        let e = p.list[0].clone();
        p.run = Some(Run { e, from: None, job: None, playing: None, at: 60.0, long: 1860.0, probe: None, since: Instant::now() });
        p.sel = Some(0);
        p.notes = Some(Ok("Words about it. ".repeat(80)));
        for (a, b) in [(860, 600), (300, 240), (1600, 1000), (560, 420), (100, 60)] {
            for v in [View::Cast(0), View::Newest, View::Find] {
                p.view = v;
                p.draw(&mut Canvas::new(a, b), Rect::new(0, 0, a, b), &crate::look::LOOKS[1]);
                p.found = casts("https://c\tC\tAnn\nhttps://d\tD\tBen\n");
            }
        }
        // a drag on the line chooses the place; the player's buttons lie over the rest
        let r = Rect::new(0, 0, 860, 600);
        p.view = View::Cast(0);
        p.draw(&mut Canvas::new(860, 600), r, &crate::look::LOOKS[1]);
        let q = p.line().unwrap();
        p.mouse(Mouse::Down(1), q.x + q.w / 2, q.y + 8, r);
        assert!((p.drag.unwrap() - 930.0).abs() < 10.0);
    }
}
