//! Rewind: folders as they were an hour, a day or a month ago. Versions of the
//! files in Documents, Desktop and Pictures are kept by themselves, every hour
//! in which something changed (only what is new takes room), and a slider goes
//! through them. The days of the encrypted Backup can be looked at, too.
use crate::gfx::{fit, mix, text_width, Canvas, Rect};
use crate::icons;
use crate::json::Json;
use crate::keys::{Key, Sym};
use crate::look::{home, Look};
use crate::natives::{button, decode, scroll_mark, size_text, well, Ask, Mouse, Native, Picture, MONTHS};
use crate::sys::{self, Tm};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant, UNIX_EPOCH};

const FOLDERS: [&str; 3] = ["Documents", "Desktop", "Pictures"];
/// Larger files are not kept (films are better off in Backup).
const LARGEST: u64 = 25 << 20;
const DEEPEST: usize = 8;

/// One file at one time.
#[derive(Clone, PartialEq, Debug)]
pub struct Was {
    id: String,
    size: u64,
    /// When it was changed, in thousandths of a second.
    time: u64,
}
/// Path (from home) to file.
type Then = BTreeMap<String, Was>;

fn store() -> PathBuf {
    home().join(".local/share/megabyte/rewind")
}
fn secs() -> u64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What is in a file, as a name: two running sums and the size.
fn sum(p: &Path) -> Option<(String, u64)> {
    let mut f = std::fs::File::open(p).ok()?;
    let (mut a, mut b, mut n) = (0xcbf29ce484222325u64, 0x9e3779b97f4a7c15u64, 0u64);
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let k = f.read(&mut buf).ok()?;
        if k == 0 {
            break;
        }
        n += k as u64;
        for x in &buf[..k] {
            a = (a ^ *x as u64).wrapping_mul(0x100000001b3);
            b = (b.rotate_left(5) ^ *x as u64).wrapping_mul(0x2545f4914f6cdd1d);
        }
    }
    Some((format!("{:016x}{:016x}{:x}", a, b, n), n))
}

fn write_then(t: &Then) -> String {
    t.iter().map(|(p, w)| format!("{}\t{}\t{}\t{}\n", w.id, w.size, w.time, p)).collect()
}
fn read_then(s: &str) -> Then {
    s.lines()
        .filter_map(|l| {
            let mut v = l.splitn(4, '\t');
            let (id, size, time, p) = (v.next()?, v.next()?.parse().ok()?, v.next()?.parse().ok()?, v.next()?);
            // (what is written there is used as a path)
            let safe = !p.is_empty() && !p.starts_with('/') && !p.split('/').any(|k| k == ".." || k.is_empty()) && id.bytes().all(|b| b.is_ascii_hexdigit());
            safe.then(|| (p.to_string(), Was { id: id.into(), size, time }))
        })
        .collect()
}

/// When there are versions of: seconds since 1970, the oldest first.
fn times(at: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = std::fs::read_dir(at.join("days")).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    v.sort();
    v
}
fn load(at: &Path, t: u64) -> Then {
    read_then(&std::fs::read_to_string(at.join("days").join(t.to_string())).unwrap_or_default())
}

fn walk(base: &Path, dir: &Path, deep: usize, old: &Then, out: &mut Vec<(String, PathBuf, u64, u64)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = e.metadata() else { continue };
        if name.starts_with('.') || name.ends_with(".part") || name.contains(['\n', '\t']) {
            continue;
        }
        if m.is_dir() && deep < DEEPEST {
            walk(base, &e.path(), deep + 1, old, out);
        } else if m.is_file() && m.len() <= LARGEST && out.len() < 50_000 {
            let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
            if let Ok(p) = e.path().strip_prefix(base) {
                out.push((p.to_string_lossy().into_owned(), e.path(), m.len(), time));
            }
        }
    }
}

/// Keep how the folders are now. False: nothing is different from the last time.
pub fn keep(at: &Path, base: &Path, now: u64) -> bool {
    let old = times(at).last().map_or(Then::new(), |t| load(at, *t));
    let mut found = vec![];
    for f in FOLDERS {
        walk(base, &base.join(f), 0, &old, &mut found);
    }
    let files = at.join("files");
    if std::fs::create_dir_all(&files).is_err() || std::fs::create_dir_all(at.join("days")).is_err() {
        return false;
    }
    let mut then = Then::new();
    for (p, path, size, time) in found {
        if let Some(w) = old.get(&p).filter(|w| w.size == size && w.time == time) {
            then.insert(p, w.clone());
            continue;
        }
        let Some((id, size)) = sum(&path) else { continue };
        let to = files.join(&id);
        if !to.exists() {
            let new = files.join(format!("{}.new", id));
            if std::fs::copy(&path, &new).is_err() || std::fs::rename(&new, &to).is_err() {
                let _ = std::fs::remove_file(&new);
                continue;
            }
        }
        then.insert(p, Was { id, size, time });
    }
    let same = old.len() == then.len() && old.iter().zip(&then).all(|(a, b)| a.0 == b.0 && a.1.id == b.1.id);
    if same {
        return false;
    }
    let new = at.join("days.new");
    std::fs::write(&new, write_then(&then)).is_ok() && std::fs::rename(&new, at.join("days").join(now.to_string())).is_ok()
}

/// Which ones stay: all of the last two days, one of each day for two months,
/// one of each week for a year.
pub fn stay(v: &[u64], now: u64) -> Vec<u64> {
    let mut had = HashSet::new();
    v.iter().rev().copied().filter(|t| {
        let old = now.saturating_sub(*t);
        match old / 86400 {
            0..=1 => true,
            2..=61 => had.insert((0, t / 86400)),
            62..=370 => had.insert((1, t / (7 * 86400))),
            _ => false,
        }
    }).collect()
}
fn thin(at: &Path, now: u64) {
    let all = times(at);
    let keep = stay(&all, now);
    if keep.len() == all.len() {
        return;
    }
    for t in all.iter().filter(|t| !keep.contains(t)) {
        let _ = std::fs::remove_file(at.join("days").join(t.to_string()));
    }
    // and the files that only those had
    let used: HashSet<String> = keep.iter().flat_map(|t| load(at, *t).into_values().map(|w| w.id)).collect();
    for e in std::fs::read_dir(at.join("files")).into_iter().flatten().flatten() {
        if !used.contains(&*e.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
/// How much of the disk is free, in percent.
fn free(p: &Path) -> u32 {
    let out = Command::new("df").args(["-P", "-k"]).arg(p).stderr(Stdio::null()).output().ok();
    let t = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let v: Vec<u64> = t.lines().last().unwrap_or("").split_whitespace().filter_map(|w| w.parse().ok()).collect();
    if v.len() < 3 { 100 } else { (v[2] * 100 / v[0].max(1)) as u32 }
}

static BUSY: AtomicBool = AtomicBool::new(false);
/// Called now and then by the desktop: once an hour, aside, and not on a disk
/// that is nearly full.
pub fn hourly() {
    let at = store();
    let now = secs();
    if times(&at).last().is_some_and(|t| now < t + 3500) || BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        if free(&home()) >= 8 {
            keep(&at, &home(), now);
        }
        thin(&at, now);
        BUSY.store(false, Ordering::Relaxed);
    });
}

// --- the window ---------------------------------------------------------------------------------------
#[derive(Clone, PartialEq, Debug)]
enum Point {
    Kept(u64),
    /// A day of Backup: its id there.
    Backup(u64, String),
}
impl Point {
    fn time(&self) -> u64 {
        match self { Point::Kept(t) | Point::Backup(t, _) => *t }
    }
}
#[derive(Clone, PartialEq, Debug)]
struct Item {
    name: String,
    dir: bool,
    was: Option<Was>,
    /// 0 as it is now, 1 changed since, 2 gone since
    since: u8,
}
enum Shown {
    Nothing,
    Text(Vec<String>),
    Pic(Picture),
}
enum News {
    Points(Vec<Point>),
    Then(Point, Then),
    Back(Result<PathBuf, String>),
}

pub struct Rewind {
    at: PathBuf,
    points: Vec<Point>,
    /// Which one; as many as there are: now.
    here: usize,
    dir: String,
    then: Then,
    items: Vec<Item>,
    sel: Option<usize>,
    top: i32,
    rows: i32,
    shown: Shown,
    drag: bool,
    said: String,
    backup: u8,
    known: HashMap<u64, Then>,
    news: (std::sync::mpsc::Sender<News>, Receiver<News>),
    asks: Vec<Ask>,
    began: Instant,
}
const ROW: i32 = 40;
const FOOT: i32 = 92;
const HEAD: i32 = 74;
const SIDE: i32 = 236;

fn tm(t: u64) -> Tm {
    sys::at(t as i64)
}
/// "Today, 14:00", "Tuesday 22 December, 09:00"
fn when(t: u64, now: u64) -> String {
    let (a, b) = (tm(t), tm(now));
    let day = |x: &Tm| (x.year, x.month, x.day);
    let clock = format!("{:02}:{:02}", a.hour, a.min);
    let y = tm(now.saturating_sub(86400));
    if day(&a) == day(&b) {
        format!("Today, {}", clock)
    } else if day(&a) == day(&y) {
        format!("Yesterday, {}", clock)
    } else {
        const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        let year = if a.year != b.year { format!(" {}", 1900 + a.year) } else { String::new() };
        format!("{} {} {}{}, {}", DAYS[a.weekday as usize % 7], a.day, MONTHS[a.month as usize % 12], year, clock)
    }
}

impl Rewind {
    pub fn new(path: Option<&Path>) -> Rewind {
        Rewind::on(store(), path)
    }
    fn on(at: PathBuf, path: Option<&Path>) -> Rewind {
        let points: Vec<Point> = times(&at).into_iter().map(Point::Kept).collect();
        let rel = path.and_then(|p| p.strip_prefix(home()).ok()).map(|p| p.to_string_lossy().into_owned()).filter(|p| FOLDERS.iter().any(|f| p == f || p.starts_with(&format!("{}/", f))));
        let mut r = Rewind { at, here: points.len(), points, dir: String::new(), then: Then::new(), items: vec![], sel: None, top: 0, rows: 1, shown: Shown::Nothing, drag: false, said: String::new(), backup: 0, known: HashMap::new(), news: channel(), asks: vec![], began: Instant::now() };
        // a file: its folder, with the newest version before what it is now
        if let Some(p) = rel {
            let file = !home().join(&p).is_dir();
            r.dir = if file { p.rsplit_once('/').map_or(String::new(), |d| d.0.to_string()) } else { p.clone() };
            r.go(r.points.len());
            if file {
                r.earlier(&p);
            }
        } else {
            r.go(r.points.len());
        }
        r
    }
    /// The last time this file was different from now.
    fn earlier(&mut self, p: &str) {
        let now = sum(&home().join(p)).map(|s| s.0);
        for i in (0..self.points.len()).rev() {
            let Point::Kept(t) = self.points[i] else { continue };
            if load(&self.at, t).get(p).is_some_and(|w| Some(&w.id) != now.as_ref()) {
                self.go(i);
                let name = p.rsplit('/').next().unwrap_or(p);
                if let Some(k) = self.items.iter().position(|x| x.name == name) {
                    self.choose(Some(k));
                }
                return;
            }
        }
        self.said = "There is no earlier version of that file yet.".into();
    }
    fn go(&mut self, i: usize) {
        self.here = i.min(self.points.len());
        self.said.clear();
        let name = self.sel.and_then(|k| self.items.get(k)).map(|k| k.name.clone());
        self.then = match self.points.get(self.here) {
            None => {
                let mut v = vec![];
                for f in FOLDERS {
                    walk(&home(), &home().join(f), 0, &Then::new(), &mut v);
                }
                v.into_iter().map(|(p, _, size, time)| (p, Was { id: String::new(), size, time })).collect()
            }
            Some(Point::Kept(t)) => load(&self.at, *t),
            Some(p @ Point::Backup(t, id)) => match self.known.get(t) {
                Some(k) => k.clone(),
                None => {
                    self.said = "Looking into the backup…".into();
                    let (tx, p, id) = (self.news.0.clone(), p.clone(), id.clone());
                    std::thread::spawn(move || tx.send(News::Then(p, backup_files(&id))));
                    Then::new()
                }
            },
        };
        self.fill();
        let k = name.and_then(|n| self.items.iter().position(|i| i.name == n));
        self.choose(k);
    }
    /// What is in the folder at that time.
    fn fill(&mut self) {
        let start = if self.dir.is_empty() { String::new() } else { format!("{}/", self.dir) };
        let past = self.here < self.points.len();
        let mut dirs: BTreeMap<String, bool> = BTreeMap::new();
        let mut files = vec![];
        if self.dir.is_empty() {
            for f in FOLDERS.iter().filter(|f| home().join(f).is_dir()) {
                dirs.insert(f.to_string(), true);
            }
        }
        for (p, w) in &self.then {
            let Some(rest) = p.strip_prefix(&start) else { continue };
            match rest.split_once('/') {
                Some((d, _)) => {
                    let there = home().join(&start).join(d).is_dir();
                    dirs.insert(d.to_string(), there);
                }
                None => {
                    let m = std::fs::metadata(home().join(p)).ok().filter(|m| m.is_file());
                    let time = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
                    let since = match m { None => 2, Some(m) if m.len() != w.size => 1,
                        // (saved again, but is it different?)
                        Some(_) if past && time != w.time && (w.id.is_empty() || sum(&home().join(p)).is_none_or(|s| s.0 != w.id)) => 1,
                        _ => 0 };
                    files.push(Item { name: rest.into(), dir: false, was: Some(w.clone()), since: if past { since } else { 0 } });
                }
            }
        }
        self.items = dirs.into_iter().map(|(name, there)| Item { name, dir: true, was: None, since: if there || !past { 0 } else { 2 } }).collect();
        files.sort_by_key(|f| f.name.to_lowercase());
        self.items.extend(files);
        self.top = 0;
    }
    fn path(&self, i: &Item) -> String {
        if self.dir.is_empty() { i.name.clone() } else { format!("{}/{}", self.dir, i.name) }
    }
    /// Where the file of that time can be read, if it is at hand.
    fn blob(&self, i: &Item) -> Option<PathBuf> {
        match self.points.get(self.here) {
            None => Some(home().join(self.path(i))),
            Some(Point::Kept(_)) => i.was.as_ref().map(|w| self.at.join("files").join(&w.id)),
            _ => None,
        }
    }
    fn choose(&mut self, i: Option<usize>) {
        self.sel = i;
        self.shown = Shown::Nothing;
        let Some(k) = i.and_then(|i| self.items.get(i)).filter(|k| !k.dir).cloned() else { return };
        let Some(p) = self.blob(&k) else { return };
        if icons::file_kind(&k.name, false) == "image" {
            if let Some(v) = decode(&p, SIDE - 28, 190) {
                self.shown = Shown::Pic(v);
            }
        } else {
            let mut b = vec![0u8; 3000];
            let n = std::fs::File::open(&p).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
            b.truncate(n);
            if !b.contains(&0) {
                let t = String::from_utf8_lossy(&b).replace('\t', "  ");
                self.shown = Shown::Text(t.lines().take(11).map(String::from).collect());
            }
        }
    }
    fn enter(&mut self, i: usize) {
        let Some(k) = self.items.get(i).cloned() else { return };
        if k.dir {
            self.dir = self.path(&k);
            self.fill();
            self.choose(None);
        } else if let Some(p) = self.blob(&k) {
            // (a copy: what is kept is not to be changed)
            let to = std::env::temp_dir().join(format!("rewind-{}", sys::uid()));
            let _ = std::fs::create_dir_all(&to);
            let to = to.join(&k.name);
            if std::fs::copy(&p, &to).is_ok() {
                self.asks.push(Ask::Open(to, false));
            }
        }
    }
    fn up(&mut self) {
        let from = self.dir.rsplit('/').next().unwrap_or("").to_string();
        self.dir = self.dir.rsplit_once('/').map_or(String::new(), |d| d.0.to_string());
        self.fill();
        let k = self.items.iter().position(|i| i.name == from);
        self.choose(k);
    }
    /// Bring the chosen one back: to its place, or next to what is there now.
    fn back(&mut self) {
        let (Some(k), Some(p)) = (self.sel.and_then(|i| self.items.get(i)).cloned(), self.points.get(self.here).cloned()) else { return };
        let path = self.path(&k);
        let start = format!("{}/", path);
        let which: Vec<(String, Was)> = self.then.iter().filter(|(q, _)| **q == path || k.dir && q.starts_with(&start)).map(|(q, w)| (q.clone(), w.clone())).collect();
        let day = tm(p.time());
        let mark = format!("{} {}", day.day, &MONTHS[day.month as usize % 12][..3]);
        match p {
            Point::Kept(_) => {
                let r = bring(&self.at.join("files"), &home(), &which, &mark);
                self.told(r);
            }
            Point::Backup(_, id) => {
                self.said = "Fetching it from the backup…".into();
                let tx = self.news.0.clone();
                std::thread::spawn(move || {
                    let dir = std::env::temp_dir().join(format!("rewind-back-{}", std::process::id()));
                    let full = home().join(&path);
                    let ok = Command::new("/usr/lib/kilobyte/kb-backup").args(["restic", "restore", &id, "--target"]).arg(&dir).arg("--include").arg(&full).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
                    let mut got = Err("The backup did not give it back.".to_string());
                    if ok {
                        got = Err("It is not in that backup.".into());
                        for (q, _) in &which {
                            let from = dir.join(home().strip_prefix("/").unwrap_or(&home())).join(q);
                            if from.is_file() {
                                got = place(&from, &home().join(q), &mark).map_err(|e| e.to_string());
                            }
                        }
                    }
                    let _ = std::fs::remove_dir_all(&dir);
                    tx.send(News::Back(got))
                });
            }
        }
    }
    fn told(&mut self, r: Result<PathBuf, String>) {
        match r {
            Ok(p) => {
                let n = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                self.said = format!("{} is back.", n);
                self.asks.push(Ask::Tell("Rewind".into(), format!("{} is back.", n)));
                let k = self.sel;
                self.fill();
                self.sel = k;
            }
            Err(e) => self.said = e,
        }
    }
    fn look_in_backup(&mut self) {
        if self.backup > 0 {
            return;
        }
        self.backup = 1;
        self.said = "Asking the backup which days it has…".into();
        let tx = self.news.0.clone();
        std::thread::spawn(move || tx.send(News::Points(backup_days())));
    }
    fn slider(r: Rect) -> Rect {
        Rect::new(r.x + 60, r.bottom() - 56, r.w - 120, 34)
    }
    fn knob(&self, r: Rect, i: usize) -> i32 {
        let s = Rewind::slider(r);
        s.x + 8 + (s.w - 16) * i as i32 / self.points.len().max(1) as i32
    }
    fn list(r: Rect) -> Rect {
        Rect::new(r.x + 14, r.y + HEAD + 40, r.w - SIDE - 36, r.h - HEAD - FOOT - 46)
    }
    fn side(r: Rect) -> Rect {
        Rect::new(r.right() - SIDE - 8, r.y + HEAD + 10, SIDE - 6, r.h - HEAD - FOOT - 16)
    }
    fn button_box(r: Rect) -> Rect {
        let s = Rewind::side(r);
        Rect::new(s.x + 10, s.bottom() - 42, s.w - 20, 32)
    }
    fn backup_box(r: Rect) -> Rect {
        Rect::new(r.right() - 178, r.y + 22, 164, 30)
    }
    fn up_box(r: Rect) -> Rect {
        Rect::new(r.x + 14, r.y + HEAD + 8, 32, 26)
    }
    fn has_backup() -> bool {
        crate::look::kilobyte_setting("backup/conf").is_some()
    }
    fn at_pointer(&mut self, x: i32, r: Rect) {
        let s = Rewind::slider(r);
        let n = self.points.len() as i32;
        let i = ((x - s.x - 8).clamp(0, s.w - 16) * n * 2 + s.w - 16) / (2 * (s.w - 16)).max(1);
        if i as usize != self.here {
            self.go(i as usize);
        }
    }
}

/// Files from the store to their places. The last one's path.
fn bring(files: &Path, base: &Path, which: &[(String, Was)], mark: &str) -> Result<PathBuf, String> {
    let mut last = Err("There is nothing to bring back.".to_string());
    for (p, w) in which {
        last = place(&files.join(&w.id), &base.join(p), mark).map_err(|e| e.to_string());
        if last.is_err() {
            break;
        }
    }
    last
}
/// Copy it there; when something else is there already, next to it with the day
/// in its name. What is there is never overwritten.
fn place(from: &Path, to: &Path, mark: &str) -> std::io::Result<PathBuf> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut p = to.to_path_buf();
    let mut n = 1;
    while p.exists() {
        if p == to && sum(&p) == sum(from) {
            return Ok(p);
        }
        let (stem, ext) = (to.file_stem().unwrap_or_default().to_string_lossy().into_owned(), to.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())));
        p = to.with_file_name(if n == 1 { format!("{} ({}){}", stem, mark, ext) } else { format!("{} ({}, {}){}", stem, mark, n, ext) });
        n += 1;
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
    std::io::copy(&mut std::fs::File::open(from)?, &mut f)?;
    f.flush()?;
    Ok(p)
}

fn restic(args: &[&str]) -> String {
    let o = Command::new("/usr/lib/kilobyte/kb-backup").arg("restic").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output();
    o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}
fn backup_days() -> Vec<Point> {
    match Json::parse(restic(&["snapshots", "--json"]).trim()) {
        Some(Json::List(v)) => v.iter().filter_map(|s| Some(Point::Backup(stamp(&s.get("time").text())?, s.get("id").text()))).filter(|p| matches!(p, Point::Backup(_, i) if !i.is_empty() && i.bytes().all(|b| b.is_ascii_hexdigit()))).collect(),
        _ => vec![],
    }
}
/// "2026-12-24T08:10:11.123+01:00" as seconds since 1970.
fn stamp(s: &str) -> Option<u64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let (y2, m2) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = y2 * 365 + y2.div_euclid(4) - y2.div_euclid(100) + y2.div_euclid(400) + (m2 * 153 + 2) / 5 + d - 1 - 719468;
    let rest = s.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match rest.as_bytes().first() {
        Some(c @ (b'+' | b'-')) => (rest.get(1..3)?.parse::<i64>().ok()? * 3600 + rest.get(4..6)?.parse::<i64>().ok()? * 60) * if *c == b'+' { 1 } else { -1 },
        _ => 0,
    };
    u64::try_from(days * 86400 + h * 3600 + mi * 60 + se - off).ok()
}
fn backup_files(id: &str) -> Then {
    let h = format!("{}/", home().display());
    restic(&["ls", id, "--json"]).lines().filter_map(Json::parse).filter(|j| j.get("type").text() == "file").filter_map(|j| {
        let p = j.get("path").text().strip_prefix(&h)?.to_string();
        Some((p, Was { id: String::new(), size: j.get("size").int().max(0) as u64, time: stamp(&j.get("mtime").text()).unwrap_or(0) * 1000 }))
    }).filter(|(p, _)| !p.split('/').any(|k| k.starts_with('.') || k.is_empty())).collect()
}

impl Native for Rewind {
    fn title(&self) -> String {
        "Rewind".into()
    }
    fn size(&self) -> (i32, i32) {
        (820, 560)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let now = secs();
        let past = self.points.get(self.here).map(|p| p.time());
        // the sky of that hour, and where the sun or the moon stood
        let t = tm(past.unwrap_or(now));
        let hour = t.hour as f32 + t.min as f32 / 60.0;
        let day = ((hour - 13.0).abs() < 7.0) as i32;
        let light = (1.0 - ((hour - 13.0) / 7.5).powi(2)).clamp(0.0, 1.0);
        for y in 0..HEAD {
            let night = mix(0x0d1030, 0x2b2558, (y * 256 / HEAD) as u32);
            let noon = mix(0x4a86d8, 0xa9d8ef, (y * 256 / HEAD) as u32);
            c.fill(Rect::new(r.x, r.y + y, r.w, 1), mix(night, noon, (light * 256.0) as u32));
        }
        let part = if day == 1 { (hour - 6.0) / 14.0 } else { ((hour + 4.0) % 24.0) / 10.0 };
        let (bx, by) = (r.x + r.w / 2 + ((part - 0.5) * 300.0) as i32, r.y + 50 - ((part * std::f32::consts::PI).sin() * 34.0) as i32);
        c.round(Rect::new(bx - 9, by - 9, 18, 18), 9, if day == 1 { 0xffe08a } else { 0xe8ecf8 });
        c.fill(Rect::new(r.x, r.y + HEAD, r.w, 1), l.line);
        let title = past.map_or("Now".to_string(), |t| when(t, now));
        let n = if text_width(&title) * 2 < r.w - 220 { 2 } else { 1 };
        c.text_big(r.x + 19, r.y + 13, &title, 0x10122a, n);
        c.text_big(r.x + 18, r.y + 12, &title, 0xffffff, n);
        let sub = match past {
            None if self.points.is_empty() => "Versions of your files will be kept from now on, once an hour".to_string(),
            None => "Pull the slider to the left to go back in time".into(),
            Some(_) => match self.items.iter().filter(|i| i.since == 2).count() { 0 => "Your files as they were then".into(), 1 => "One thing here is gone today".into(), n => format!("{} things here are gone today", n) },
        };
        c.text(r.x + 19, r.y + 49, &sub, 0x10122a);
        c.text(r.x + 18, r.y + 48, &sub, 0xffffff);
        if Rewind::has_backup() && self.backup < 2 {
            button(c, Rewind::backup_box(r), if self.backup == 1 { "Looking…" } else { "Look in Backup, too" }, l, false);
        }
        // where
        if !self.dir.is_empty() {
            button(c, Rewind::up_box(r), "↑", l, false);
        }
        c.text_fit(r.x + if self.dir.is_empty() { 18 } else { 56 }, r.y + HEAD + 12, r.w - SIDE - 90, &if self.dir.is_empty() { crate::words::home().to_string() } else { format!("{} / {}", crate::words::home(), self.dir.replace('/', " / ")) }, l.dim);
        let b = Rewind::list(r);
        well(c, b, l);
        self.rows = ((b.h - 8) / ROW).max(1);
        self.top = self.top.clamp(0, (self.items.len() as i32 - self.rows).max(0));
        let old = c.push_clip(b.inset(2));
        for (k, i) in self.items.iter().enumerate().skip(self.top as usize).take(self.rows as usize) {
            let q = Rect::new(b.x + 4, b.y + 4 + (k as i32 - self.top) * ROW, b.w - 20, ROW - 2);
            let on = self.sel == Some(k);
            if on {
                c.chip(q, l.accent);
            }
            let (ink, dim) = if on { (l.on_accent, l.on_accent) } else { (l.text, l.dim) };
            icons::draw(c, q.x + 6, q.y + 3, 2, icons::file_kind(&i.name, i.dir), "", "");
            let note = match i.since { 1 => "changed since", 2 => "gone today", _ => "" };
            let w = text_width(note);
            crate::words::raw(|| c.text_fit(q.x + 46, q.y + 3, q.w - 70 - w, &i.name, ink));
            let more = i.was.as_ref().map_or("Folder".to_string(), |w| format!("{}, {}", size_text(w.size), when(w.time / 1000, now)));
            c.text_fit(q.x + 46, q.y + 19, q.w - 70 - w, &more, dim);
            if !note.is_empty() {
                let t = Rect::new(q.right() - w - 18, q.y + 10, w + 14, 19);
                c.chip(t, if i.since == 2 { 0xe0455a } else { 0xf5c542 });
                c.text(t.x + 7, t.y + 2, note, if i.since == 2 { 0xffffff } else { 0x2a1d10 });
            }
        }
        if self.items.is_empty() {
            c.text_center(Rect::new(b.x, b.y + b.h / 2 - 10, b.w, 18), if self.said.is_empty() { "This folder was empty." } else { &self.said }, l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 11, b.y + 4, 7, b.h - 8), self.top, self.rows, self.items.len() as i32, l);
        // the chosen one
        let s = Rewind::side(r);
        c.chip_line(s, mix(l.panel, l.text, 50), mix(l.panel, l.text, 12));
        match self.sel.and_then(|i| self.items.get(i)) {
            Some(i) => {
                crate::words::raw(|| c.text_fit(s.x + 12, s.y + 10, s.w - 24, &i.name, l.text));
                let p = Rect::new(s.x + 10, s.y + 34, s.w - 20, s.h - 88);
                match &self.shown {
                    Shown::Pic((w, h, px)) => {
                        let (tw, th) = if *w <= p.w && *h <= p.h { (*w, *h) } else { let k = (p.w as f32 / *w as f32).min(p.h as f32 / *h as f32); ((*w as f32 * k) as i32, (*h as f32 * k) as i32) };
                        c.stretch(px, *w, *h, Rect::new(p.x + (p.w - tw) / 2, p.y + (p.h - th) / 2, tw, th));
                    }
                    Shown::Text(t) => {
                        c.fill(p, 0xfdfbf4);
                        for (k, x) in t.iter().enumerate().take((p.h / 17).max(0) as usize) {
                            c.text(p.x + 8, p.y + 5 + 17 * k as i32, &fit(x, p.w - 16), 0x2a2634);
                        }
                    }
                    Shown::Nothing => icons::draw(c, p.x + p.w / 2 - 32, p.y + p.h / 2 - 32, 4, icons::file_kind(&i.name, i.dir), "", ""),
                }
                if past.is_some() {
                    button(c, Rewind::button_box(r), if i.since == 1 { "Bring this version back" } else { "Bring it back" }, l, true);
                } else {
                    c.text_center(Rewind::button_box(r), "This is how it is now", l.dim);
                }
            }
            None => {
                icons::draw(c, s.x + s.w / 2 - 32, s.y + 50, 4, "mb:rewind", "", "");
                for (k, t) in ["Choose a file to see", "how it was, and to", "bring it back."].iter().enumerate() {
                    c.text_center(Rect::new(s.x, s.y + 136 + 18 * k as i32, s.w, 18), t, l.dim);
                }
            }
        }
        // the slider: a mark for every time there is something of
        let q = Rewind::slider(r);
        c.fill(Rect::new(r.x, r.bottom() - FOOT + 4, r.w, 1), mix(l.panel, l.text, 40));
        c.round(Rect::new(q.x, q.y + 13, q.w, 8), 4, mix(l.panel, l.text, 45));
        for (i, p) in self.points.iter().enumerate() {
            let x = self.knob(r, i);
            c.fill(Rect::new(x - 1, q.y + 8, 2, 18), if matches!(p, Point::Backup(..)) { 0x5cb85c } else { mix(l.panel, l.text, 120) });
        }
        let x = self.knob(r, self.here);
        c.round(Rect::new(q.x, q.y + 13, x - q.x, 8), 4, l.accent);
        c.round(Rect::new(x - 11, q.y + 5, 22, 24), 8, l.line);
        c.round(Rect::new(x - 10, q.y + 6, 20, 22), 7, l.accent);
        button(c, Rect::new(r.x + 14, q.y, 34, 34), "«", l, false);
        button(c, Rect::new(r.right() - 48, q.y, 34, 34), "»", l, false);
        let first = self.points.first().map_or(String::new(), |p| when(p.time(), now));
        c.text_fit(q.x, q.bottom() + 1, q.w / 2, &first, l.dim);
        c.text(q.right() - text_width("Now"), q.bottom() + 1, "Now", l.dim);
        if !self.said.is_empty() && !self.items.is_empty() {
            c.text_center(Rect::new(q.x, q.y - 26, q.w, 18), &self.said, l.accent);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        let n = self.items.len();
        match k.sym {
            Sym::Left => self.go(self.here.saturating_sub(1)),
            Sym::Right => self.go(self.here + 1),
            Sym::Home => self.go(0),
            Sym::End => self.go(self.points.len()),
            Sym::Down if n > 0 => self.choose(Some(self.sel.map_or(0, |i| (i + 1).min(n - 1)))),
            Sym::Up if n > 0 => self.choose(Some(self.sel.map_or(0, |i| i.saturating_sub(1)))),
            Sym::Enter => {
                if let Some(i) = self.sel {
                    self.enter(i);
                }
            }
            Sym::Backspace if !self.dir.is_empty() => self.up(),
            Sym::Char('b' | 'r') => self.back(),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        if let Some(i) = self.sel {
            self.top = self.top.min(i as i32).max(i as i32 + 1 - self.rows);
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let r = Rect::new(0, 0, r.w, r.h);
        match m {
            Mouse::Wheel(n) if y < r.h - FOOT => self.top += n,
            Mouse::Wheel(n) => self.go((self.here as i32 + n).max(0) as usize),
            Mouse::Move if self.drag => self.at_pointer(x, r),
            Mouse::Up(_) => {
                self.drag = false;
                return false;
            }
            Mouse::Down(1 | 3) | Mouse::Double => {
                let q = Rewind::slider(r);
                if q.contains(x, y) {
                    self.drag = true;
                    self.at_pointer(x, r);
                } else if y >= q.y && y < q.bottom() {
                    self.go(if x < q.x { self.here.saturating_sub(1) } else { self.here + 1 });
                } else if Rewind::has_backup() && Rewind::backup_box(r).contains(x, y) {
                    self.look_in_backup();
                } else if !self.dir.is_empty() && Rewind::up_box(r).contains(x, y) {
                    self.up();
                } else if self.sel.is_some() && Rewind::button_box(r).contains(x, y) {
                    self.back();
                } else {
                    let b = Rewind::list(r);
                    if b.contains(x, y) {
                        let i = (self.top + (y - b.y - 4).div_euclid(ROW)) as usize;
                        if i >= self.items.len() {
                            self.choose(None);
                        } else if m == Mouse::Double || self.sel == Some(i) && self.items[i].dir {
                            self.enter(i);
                        } else {
                            self.choose(Some(i));
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let mut new = false;
        while let Ok(n) = self.news.1.try_recv() {
            new = true;
            match n {
                News::Points(v) => {
                    self.backup = 2;
                    self.said = if v.is_empty() { "The backup cannot be reached. Is its stick plugged in?".into() } else { format!("{} days of Backup were added, in green.", v.len()) };
                    let said = self.said.clone();
                    if v.is_empty() {
                        self.backup = 0;
                    }
                    let now = self.points.get(self.here).cloned();
                    self.points.extend(v);
                    self.points.sort_by_key(|p| p.time());
                    self.here = now.and_then(|n| self.points.iter().position(|p| *p == n)).unwrap_or(self.points.len());
                    self.said = said;
                }
                News::Then(p, t) => {
                    self.known.insert(p.time(), t);
                    if self.points.get(self.here) == Some(&p) {
                        self.go(self.here);
                    }
                }
                News::Back(r) => self.told(r),
            }
        }
        // (the very first version is made right after the desktop has started)
        if self.points.is_empty() && self.began.elapsed() > Duration::from_secs(3) {
            self.began = Instant::now();
            let v: Vec<Point> = times(&self.at).into_iter().map(Point::Kept).collect();
            if !v.is_empty() {
                self.here = v.len();
                self.points = v;
                new = true;
            }
        }
        new
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, p: &Path) -> bool {
        let at = self.at.clone();
        *self = Rewind::on(at, Some(p));
        true
    }
    fn dump(&self) -> String {
        format!("{} of {} in {:?}: {:?} chosen {:?} {}", self.here, self.points.len(), self.dir, self.items.iter().map(|i| format!("{}{}", i.name, ["", "*", "!"][i.since as usize])).collect::<Vec<_>>(), self.sel, self.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place_for(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mb-rewind-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home/Documents/Letters")).unwrap();
        d
    }

    #[test]
    fn versions_are_kept_and_come_back() {
        let d = place_for("a");
        let (at, h) = (d.join("store"), d.join("home"));
        let f = h.join("Documents/Letters/tea.txt");
        std::fs::write(&f, "first").unwrap();
        std::fs::write(h.join("Documents/.secret"), "x").unwrap();
        assert!(keep(&at, &h, 1000) && !keep(&at, &h, 2000));
        std::fs::write(&f, "the second").unwrap();
        assert!(keep(&at, &h, 3000));
        std::fs::remove_file(&f).unwrap();
        assert!(keep(&at, &h, 4000));
        assert_eq!(times(&at), [1000, 3000, 4000]);
        let old = load(&at, 1000);
        assert_eq!(old.keys().collect::<Vec<_>>(), ["Documents/Letters/tea.txt"]);
        assert!(load(&at, 4000).is_empty());
        // back to its place, and never over something else
        let all = |t| load(&at, t).into_iter().collect::<Vec<_>>();
        let p = bring(&at.join("files"), &h, &all(1000), "24 Dec").unwrap();
        assert!(p == f && std::fs::read_to_string(&f).unwrap() == "first");
        assert_eq!(bring(&at.join("files"), &h, &all(1000), "24 Dec").unwrap(), f);
        let p = bring(&at.join("files"), &h, &all(3000), "24 Dec").unwrap();
        assert_eq!(p.file_name().unwrap(), "tea (24 Dec).txt");
        assert_eq!((std::fs::read_to_string(&f).unwrap().as_str(), std::fs::read_to_string(&p).unwrap().as_str()), ("first", "the second"));
        std::fs::write(&p, "mine").unwrap();
        assert_eq!(bring(&at.join("files"), &h, &all(3000), "24 Dec").unwrap().file_name().unwrap(), "tea (24 Dec, 2).txt");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn old_ones_become_fewer() {
        let now = 1000 * 86400;
        let v: Vec<u64> = (0..24 * 800).map(|h| now - h * 3600).rev().collect();
        let s = stay(&v, now);
        assert!(s.iter().filter(|t| now - **t < 2 * 86400).count() == 48, "{}", s.len());
        assert!((48 + 58..48 + 64 + 48).contains(&s.len()), "{}", s.len());
        assert!(stay(&s, now).len() == s.len());
        let d = place_for("b");
        let (at, h) = (d.join("store"), d.join("home"));
        let f = h.join("Documents/a.txt");
        for (t, x) in [(100, "one"), (now - 100, "two"), (now, "three")] {
            std::fs::write(&f, x).unwrap();
            assert!(keep(&at, &h, t));
            std::thread::sleep(Duration::from_millis(12));
        }
        thin(&at, now);
        assert_eq!((times(&at).len(), std::fs::read_dir(at.join("files")).unwrap().count()), (2, 2));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_leaves_the_home_folder() {
        for p in ["../x", "/etc/passwd", "Documents/../../x", "a//b", ""] {
            assert!(read_then(&format!("ab\t1\t2\t{}\n", p)).is_empty(), "{}", p);
        }
        assert_eq!(read_then("ab\t1\t2\tDocuments/a b.txt\n").len(), 1);
        assert!(read_then("../ab\t1\t2\tDocuments/a\n").is_empty());
    }

    #[test]
    fn times_of_backups_are_understood() {
        assert_eq!(stamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(stamp("2026-12-24T08:10:11.123456+01:00"), Some(1798096211));
        assert_eq!(stamp("nonsense"), None);
    }
}
