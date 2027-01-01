//! Pets that visit: from one Megabyte computer to another on the same network,
//! with a few words and, if one likes, a file. Only while it is switched on
//! (Settings > Desktop pet > Visits); nothing is asked of anybody on the Internet.
use crate::apps::{answered, asking, Asking};
use crate::edit::Field;
use crate::gfx::{mix, wrap, Canvas, Rect};
use crate::json::{quote, Json};
use crate::keys::{Key, Sym};
use crate::look::{home, kilobyte_setting, Look, Settings};
use crate::natives::{button, size_text, Ask, Mouse, Native};
use crate::pets::{self, KINDS};
use crate::phone::{secret, tidy};
use crate::sys;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PORT: u16 = 47475;
const LARGEST: u64 = 100 << 20;
/// So many animals from elsewhere at once.
pub const GUESTS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    addr: SocketAddr,
}
/// What an animal looks like, on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Traveller {
    pub kind: String,
    pub coat: usize,
    pub name: String,
    pub size: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// Somebody's animal is here: which visit, from whom (id, name), what it says and brings.
    Guest(String, String, String, Traveller, String, Option<PathBuf>),
    /// One's own has left for this person.
    Left(String, String),
    /// And is back: how often it was stroked and fed.
    Home(String, String, i64, i64),
    Failed(String),
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    people: Mutex<Vec<(Person, Instant)>>,
    news: Mutex<Vec<News>>,
    /// How many guests there are, and when somebody last came.
    guests: Mutex<(usize, Vec<Instant>)>,
    /// Where one's own animals are: visit, person.
    away: Mutex<Vec<(String, String)>>,
    id: String,
    name: String,
    port: u16,
}
static NET: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// Text from the network, without anything odd in it.
fn clean(t: &str, most: usize) -> String {
    t.chars().filter(|c| !c.is_control() && !('\u{202a}'..='\u{202e}').contains(c) && !('\u{2066}'..='\u{2069}').contains(c)).take(most).collect::<String>().trim().to_string()
}
fn word(t: &str) -> bool {
    (8..=32).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric())
}
fn my_name() -> String {
    let n = kilobyte_setting("messenger/name").filter(|n| !n.is_empty()).unwrap_or_else(|| std::env::var("USER").unwrap_or_default());
    let mut c = n.chars();
    let n = c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str());
    let n = clean(&n, 24);
    if n.is_empty() { "Somebody".into() } else { n }
}
fn everywhere() -> Vec<String> {
    let o = std::process::Command::new("ip").args(["-o", "-4", "addr"]).stderr(std::process::Stdio::null()).output();
    let t = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut v: Vec<String> = t.lines().filter_map(|l| l.split(" brd ").nth(1)?.split(' ').next().map(String::from)).filter(|a| a.parse::<std::net::Ipv4Addr>().is_ok()).collect();
    v.push("255.255.255.255".into());
    v.dedup();
    v
}

pub fn on() -> bool {
    lock(&NET).is_some()
}
pub fn start() {
    let mut n = lock(&NET);
    if n.is_none() {
        *n = open(PORT, None);
    }
}
pub fn stop() {
    if let Some(s) = lock(&NET).take() {
        s.stop.store(true, Ordering::Relaxed);
    }
}
pub fn people() -> Vec<Person> {
    lock(&NET).as_ref().map_or(vec![], |s| lock(&s.people).iter().map(|p| p.0.clone()).collect())
}
pub fn news() -> Vec<News> {
    lock(&NET).as_ref().map_or(vec![], |s| std::mem::take(&mut *lock(&s.news)))
}
/// How many guests are here now.
pub fn guests(n: usize) {
    if let Some(s) = lock(&NET).as_ref() {
        lock(&s.guests).0 = n;
    }
}
/// One's own animal goes to this person.
pub fn send(to: &Person, t: &Traveller, note: &str, file: Option<PathBuf>) {
    let Some(s) = lock(&NET).clone() else { return };
    let (to, t, note) = (to.clone(), t.clone(), note.to_string());
    std::thread::spawn(move || {
        let n = go(&s, &to, &t, &note, file.as_deref());
        lock(&s.news).push(n);
    });
}
/// A guest goes home again.
pub fn back(to: &str, visit: &str, strokes: i64, treats: i64) {
    let Some(s) = lock(&NET).clone() else { return };
    let line = format!(r#"{{"type": "home", "from": {}, "visit": {}, "strokes": {}, "treats": {}}}"#, quote(&s.id), quote(visit), strokes, treats);
    let p = lock(&s.people).iter().find(|p| p.0.id == to).map(|p| p.0.clone());
    std::thread::spawn(move || {
        if let Some(mut c) = p.and_then(|p| TcpStream::connect_timeout(&p.addr, Duration::from_secs(5)).ok()) {
            let _ = writeln!(c, "{}", line);
        }
    });
}

/// `only`: for the tests, tell just this address.
fn open(port: u16, only: Option<SocketAddr>) -> Option<Arc<Shared>> {
    let tcp = TcpListener::bind("0.0.0.0:0").ok()?;
    tcp.set_nonblocking(true).ok()?;
    let udp = UdpSocket::bind(("0.0.0.0", port)).ok()?;
    let _ = udp.set_broadcast(true);
    udp.set_read_timeout(Some(Duration::from_millis(400))).ok()?;
    let s = Arc::new(Shared { id: secret(16), name: my_name(), port: tcp.local_addr().ok()?.port(), ..Shared::default() });
    if !word(&s.id) {
        return None;
    }
    let a = s.clone();
    std::thread::spawn(move || {
        let hello = |kind: &str| format!(r#"{{"mb": 1, "kind": "{}", "id": {}, "name": {}, "port": {}}}"#, kind, quote(&a.id), quote(&a.name), a.port);
        let tell = |kind: &str| match only {
            Some(o) => { let _ = udp.send_to(hello(kind).as_bytes(), o); }
            None => for b in everywhere() { let _ = udp.send_to(hello(kind).as_bytes(), (b.as_str(), PORT)); },
        };
        let mut next = Instant::now();
        let mut b = [0u8; 2048];
        while !a.stop.load(Ordering::Relaxed) {
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_secs(10);
                tell("here");
                lock(&a.people).retain(|p| p.1.elapsed() < Duration::from_secs(35));
            }
            let Ok((n, from)) = udp.recv_from(&mut b) else { continue };
            let Some(j) = std::str::from_utf8(&b[..n]).ok().and_then(Json::parse) else { continue };
            let (id, p) = (j.get("id").text(), j.get("port").int());
            if j.get("mb").int() != 1 || id == a.id || !word(&id) || !(1..65536).contains(&p) {
                continue;
            }
            let mut v = lock(&a.people);
            let was = v.iter().position(|q| q.0.id == id);
            if j.get("kind").text() == "bye" {
                was.map(|i| v.remove(i));
                continue;
            }
            let name = clean(&j.get("name").text(), 24);
            let q = Person { id, name: if name.is_empty() { "Somebody".into() } else { name }, addr: SocketAddr::new(from.ip(), p as u16) };
            match was {
                Some(i) => v[i] = (q, Instant::now()),
                None if v.len() < 60 => {
                    v.push((q, Instant::now()));
                    drop(v);
                    // (so that they see us at once, too)
                    let _ = udp.send_to(hello("here").as_bytes(), from);
                }
                None => {}
            }
        }
        tell("bye");
    });
    let a = s.clone();
    std::thread::spawn(move || {
        while !a.stop.load(Ordering::Relaxed) {
            match tcp.accept() {
                Ok((c, from)) => {
                    let _ = c.set_nonblocking(false);
                    let a = a.clone();
                    std::thread::spawn(move || {
                        let _ = arrive(&a, c, from);
                    });
                }
                Err(_) => std::thread::sleep(Duration::from_millis(80)),
            }
        }
    });
    Some(s)
}

fn go(s: &Shared, to: &Person, t: &Traveller, note: &str, file: Option<&Path>) -> News {
    let size = file.and_then(|f| std::fs::metadata(f).ok()).filter(|m| m.is_file()).map_or(0, |m| m.len());
    let name = file.filter(|_| size > 0).and_then(|f| f.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned());
    if size > LARGEST {
        return News::Failed("That file is too heavy to carry: at most 100 MB.".into());
    }
    let visit = secret(12);
    let line = format!(
        r#"{{"type": "visit", "from": {}, "visit": {}, "kind": {}, "coat": {}, "pet": {}, "big": {}, "note": {}, "file": {}, "size": {}}}"#,
        quote(&s.id), quote(&visit), quote(&t.kind), t.coat, quote(&t.name), t.size, quote(&clean(note, 160)), quote(&name), size
    );
    let run = || -> std::io::Result<String> {
        let mut c = TcpStream::connect_timeout(&to.addr, Duration::from_secs(6))?;
        c.set_read_timeout(Some(Duration::from_secs(15)))?;
        c.set_write_timeout(Some(Duration::from_secs(15)))?;
        writeln!(c, "{}", line)?;
        let mut r = BufReader::new(c.try_clone()?);
        let mut a = String::new();
        r.by_ref().take(64).read_line(&mut a)?;
        if a.trim() == "ok" && size > 0 {
            if let Some(f) = file {
                std::io::copy(&mut std::fs::File::open(f)?.take(size), &mut c)?;
            }
            a.clear();
            r.by_ref().take(64).read_line(&mut a)?;
        }
        Ok(a.trim().into())
    };
    match run().as_deref() {
        Ok("ok") => {
            lock(&s.away).push((visit.clone(), to.id.clone()));
            News::Left(visit, to.name.clone())
        }
        Ok("full") => News::Failed(format!("There are so many guests at {}'s already. Try again later.", to.name)),
        _ => News::Failed(format!("The way to {} is closed just now.", to.name)),
    }
}

fn waiting() -> PathBuf {
    std::env::temp_dir().join(format!("megabyte-visits-{}", sys::uid()))
}
fn arrive(s: &Shared, mut c: TcpStream, from: SocketAddr) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(20)))?;
    c.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut r = BufReader::new(c.try_clone()?);
    let mut l = String::new();
    r.by_ref().take(8192).read_line(&mut l)?;
    let Some(j) = Json::parse(l.trim()) else { return Ok(()) };
    let id = j.get("from").text();
    // only from somebody who said hello from that address
    let Some(who) = lock(&s.people).iter().find(|p| p.0.id == id && p.0.addr.ip() == from.ip()).map(|p| p.0.name.clone()) else { return Ok(()) };
    let visit = j.get("visit").text();
    if !word(&visit) {
        return Ok(());
    }
    if j.get("type").text() == "home" {
        let mut v = lock(&s.away);
        if let Some(i) = v.iter().position(|a| a.0 == visit && a.1 == id) {
            v.remove(i);
            lock(&s.news).push(News::Home(visit, who, j.get("strokes").int().clamp(0, 9999), j.get("treats").int().clamp(0, 9999)));
        }
        return Ok(());
    }
    let kind = j.get("kind").text();
    if j.get("type").text() != "visit" || !KINDS.iter().any(|k| k.id == kind) {
        return Ok(());
    }
    {
        let mut g = lock(&s.guests);
        g.1.retain(|t| t.elapsed() < Duration::from_secs(60));
        if g.0 >= GUESTS || g.1.len() >= 6 {
            drop(g);
            return writeln!(c, "full");
        }
        g.1.push(Instant::now());
        g.0 += 1;
    }
    let size = j.get("size").int().max(0) as u64;
    let name = tidy(&j.get("file").text());
    let mut file = None;
    let mut get = || -> std::io::Result<()> {
        if size > LARGEST {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        writeln!(c, "ok")?;
        if size > 0 {
            // it waits outside until somebody wants it
            let d = waiting().join(&visit);
            sys::private(|| std::fs::create_dir_all(&d))?;
            let p = d.join(&name);
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
            if std::io::copy(&mut r.by_ref().take(size), &mut f)? != size {
                let _ = std::fs::remove_dir_all(&d);
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            file = Some(p);
            writeln!(c, "ok")?;
        }
        Ok(())
    };
    if let Err(e) = get() {
        lock(&s.guests).0 -= 1;
        return Err(e);
    }
    let t = Traveller { kind, coat: j.get("coat").int().clamp(0, 9) as usize, name: Some(clean(&j.get("pet").text(), 18)).filter(|n| !n.is_empty()).unwrap_or("Somebody".into()), size: j.get("big").int().clamp(2, 6) as i32 };
    lock(&s.news).push(News::Guest(visit, id, who, t, clean(&j.get("note").text(), 160), file));
    Ok(())
}
/// What a guest brought, into Documents/Received.
pub fn take(p: &Path) -> Option<PathBuf> {
    let to = home().join("Documents/Received");
    std::fs::create_dir_all(&to).ok()?;
    let to = crate::phone::unused(&to, &p.file_name()?.to_string_lossy());
    std::fs::copy(p, &to).ok()?;
    refuse(p);
    Some(to)
}
pub fn refuse(p: &Path) {
    if let Some(d) = p.parent().filter(|d| d.starts_with(waiting()) && *d != waiting()) {
        let _ = std::fs::remove_dir_all(d);
    }
}

// --- the window: whom to visit ------------------------------------------------------------------------
pub struct Visit {
    people: Vec<Person>,
    to: Option<String>,
    note: Field,
    file: Option<PathBuf>,
    on: bool,
    pet: Option<Traveller>,
    ask: Option<Asking>,
    asks: Vec<Ask>,
    looked: Instant,
}
const ROW: i32 = 40;

impl Visit {
    pub fn new(s: &Settings) -> Visit {
        Visit { people: people(), to: None, note: Field::default(), file: None, on: on(), pet: pets::traveller(s), ask: None, asks: vec![], looked: Instant::now() }
    }
    fn row(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + 18, r.y + 84 + i as i32 * ROW, 280, ROW - 6)
    }
    fn note_box(r: Rect) -> Rect {
        Rect::new(r.x + 320, r.y + 104, r.w - 338, 34)
    }
    fn file_box(r: Rect) -> Rect {
        Rect::new(r.x + 320, r.y + 158, r.w - 338, 32)
    }
    fn send_box(r: Rect) -> Rect {
        Rect::new(r.x + 320, r.bottom() - 54, r.w - 338, 36)
    }
    fn middle(r: Rect) -> Rect {
        Rect::new(r.x + r.w / 2 - 130, r.y + 200, 260, 38)
    }
    fn go(&mut self) {
        let (Some(p), Some(t)) = (self.people.iter().find(|p| Some(&p.id) == self.to.as_ref()), &self.pet) else { return };
        send(p, t, &self.note.get(), self.file.take());
        self.asks.push(Ask::Close);
    }
    fn done(&mut self) {
        if let Some((_, 0, t)) = answered(&mut self.ask) {
            self.file = Some(PathBuf::from(t.trim())).filter(|p| p.is_file());
        }
    }
}
impl Native for Visit {
    fn title(&self) -> String {
        "Visit Somebody".into()
    }
    fn size(&self) -> (i32, i32) {
        (640, 380)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let name = self.pet.as_ref().map_or("Your pet".to_string(), |p| p.name.clone());
        c.fill(Rect::new(r.x, r.y, r.w, 62), mix(l.panel, l.accent, 26));
        if let Some(k) = self.pet.as_ref().and_then(|p| KINDS.iter().find(|k| k.id == p.kind).map(|k| (k, p.coat))) {
            pets::picture(c, r.x + 16, r.y + 12, 3, k.0, k.1, 1, true);
        }
        c.text_big(r.x + 78, r.y + 8, &format!("{} goes visiting", name), l.text, 2);
        c.text(r.x + 79, r.y + 42, "To another Megabyte computer in this network, with a few words from you", l.dim);
        let tell = |c: &mut Canvas, t: &str| wrap(t, r.w - 120).iter().enumerate().for_each(|(i, t)| c.text_center(Rect::new(r.x, r.y + 110 + 18 * i as i32, r.w, 18), t, l.text));
        if self.pet.is_none() {
            tell(c, "You have no pet yet. Choose one first.");
            return button(c, Visit::middle(r), "Desktop pet…", l, true);
        }
        if !self.on {
            tell(c, "Visits are switched off. When they are on, other Megabyte computers in this network see your first name, and their pets may come to you.");
            return button(c, Visit::middle(r), "Switch visits on", l, true);
        }
        if self.people.is_empty() {
            tell(c, "Nobody else is there at the moment. The other computer needs Megabyte, the same network, and visits switched on, too: Settings, Desktop pet.");
        }
        for (i, p) in self.people.iter().enumerate().take(7) {
            let q = Visit::row(i, r);
            button(c, q, &p.name, l, Some(&p.id) == self.to.as_ref());
        }
        if !self.people.is_empty() {
            let q = Visit::note_box(r);
            c.text(q.x, q.y - 20, "What should it say?", l.dim);
            self.note.draw(c, q, l, true);
            button(c, Visit::file_box(r), "Give it a file to carry…", l, false);
            if let Some(f) = &self.file {
                let n = std::fs::metadata(f).map_or(0, |m| m.len());
                crate::words::raw(|| c.text_fit(q.x, r.y + 198, q.w, &format!("{}, {}", f.file_name().unwrap_or_default().to_string_lossy(), size_text(n)), l.accent));
            }
            button(c, Visit::send_box(r), "Off you go!", l, self.to.is_some());
        }
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let u = a.form.key(k);
            self.done();
            return u;
        }
        match k.sym {
            Sym::Esc => self.asks.push(Ask::Close),
            Sym::Enter => self.go(),
            Sym::Up | Sym::Down if !self.people.is_empty() => {
                let n = self.people.len();
                let i = self.people.iter().position(|p| Some(&p.id) == self.to.as_ref()).map_or(0, |i| (i + if k.sym == Sym::Down { 1 } else { n - 1 }) % n);
                self.to = Some(self.people[i].id.clone());
            }
            _ => return self.note.text.len() < 160 && self.note.key(k) || matches!(k.sym, Sym::Backspace) && self.note.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let u = a.form.mouse(m, x, y, r);
            self.done();
            return u;
        }
        let r = Rect::new(0, 0, r.w, r.h);
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if self.pet.is_none() || !self.on {
            if Visit::middle(r).contains(x, y) {
                if self.pet.is_none() {
                    self.asks.extend([Ask::Start("Settings:Pet".into()), Ask::Close]);
                } else {
                    self.on = true;
                    self.asks.push(Ask::Set("pet_visits", "1".into()));
                }
            }
            return true;
        }
        if let Some(i) = (0..self.people.len().min(7)).find(|i| Visit::row(*i, r).contains(x, y)) {
            self.to = Some(self.people[i].id.clone());
        } else if self.people.is_empty() {
        } else if Visit::file_box(r).contains(x, y) {
            self.ask = asking("file", &["--title", "What should it carry?", "--fselect", &format!("{}/", home().display()), "12", "60"]);
        } else if Visit::send_box(r).contains(x, y) {
            self.go();
        } else if Visit::note_box(r).contains(x, y) {
            self.note.click(x - Visit::note_box(r).x, Visit::note_box(r).w);
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.looked.elapsed() < Duration::from_millis(700) {
            return self.ask.as_mut().is_some_and(|a| a.form.tick());
        }
        self.looked = Instant::now();
        let now = people();
        let new = now != self.people;
        self.people = now;
        if self.to.is_none() && self.people.len() == 1 {
            self.to = Some(self.people[0].id.clone());
            return true;
        }
        new
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("{} {:?} {:?}", self.on, self.people.iter().map(|p| &p.name).collect::<Vec<_>>(), self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait<T>(mut f: impl FnMut() -> Option<T>) -> T {
        for _ in 0..100 {
            if let Some(t) = f() {
                return t;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        panic!("nothing came");
    }

    #[test]
    fn there_and_back_again() {
        let _one = crate::natives::tests_home();
        let (pa, pb) = (42000 + std::process::id() as u16 % 9000, 52000 + std::process::id() as u16 % 9000);
        let at = |p: u16| -> SocketAddr { format!("127.0.0.1:{}", p).parse().unwrap() };
        let (a, b) = (open(pa, Some(at(pb))).unwrap(), open(pb, Some(at(pa))).unwrap());
        let b_there = wait(|| lock(&a.people).first().map(|p| p.0.clone()));
        wait(|| lock(&b.people).first().map(|p| p.0.clone()));
        let t = Traveller { kind: "fox".into(), coat: 1, name: "Ember\u{202e}".into(), size: 4 };
        let f = home().join("cake.txt");
        std::fs::write(&f, "butter").unwrap();
        let News::Left(visit, _) = go(&a, &b_there, &t, "Tea\nat four?", Some(&f)) else { panic!() };
        let n = wait(|| lock(&b.news).pop());
        let News::Guest(v, from, _, who, note, Some(p)) = n else { panic!("{:?}", n) };
        assert!(v == visit && from == a.id && who.name == "Ember" && who.kind == "fox" && note == "Teaat four?");
        let p = take(&p).unwrap();
        assert!(p.ends_with("Documents/Received/cake.txt") && std::fs::read_to_string(p).unwrap() == "butter");
        // home again, once
        let line = format!(r#"{{"type": "home", "from": {}, "visit": {}, "strokes": 3, "treats": 1}}"#, quote(&b.id), quote(&visit));
        for _ in 0..2 {
            writeln!(TcpStream::connect(at(a.port)).unwrap(), "{}", line).unwrap();
        }
        assert!(matches!(wait(|| lock(&a.news).pop()), News::Home(v, _, 3, 1) if v == visit));
        std::thread::sleep(Duration::from_millis(200));
        assert!(lock(&a.news).is_empty() && lock(&a.away).is_empty());
        // a full house, a stranger, and nonsense
        lock(&b.guests).0 = GUESTS;
        assert!(matches!(go(&a, &b_there, &t, "", None), News::Failed(_)));
        lock(&b.guests).0 = 0;
        for l in [r#"{"type": "visit", "from": "aaaaaaaaaaaa", "visit": "bbbbbbbbbbbb", "kind": "cat"}"#.to_string(), "nonsense".into(), format!(r#"{{"type": "visit", "from": {}, "visit": "../../../x", "kind": "cat"}}"#, quote(&a.id)), format!(r#"{{"type": "visit", "from": {}, "visit": "bbbbbbbbbbbb", "kind": "dragon"}}"#, quote(&a.id))] {
            let _ = writeln!(TcpStream::connect(at(b.port)).unwrap(), "{}", l);
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(lock(&b.news).is_empty(), "{:?}", lock(&b.news));
        a.stop.store(true, Ordering::Relaxed);
        b.stop.store(true, Ordering::Relaxed);
    }
}
