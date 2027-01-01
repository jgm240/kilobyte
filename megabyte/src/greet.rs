//! The login screen, for computers where nobody is logged in by itself:
//! `megabyte --login FILE`, run as root by kb-login in place of the text login.
//! It only finds out who it is and whether the password is right, and writes
//! the name into FILE; the session itself is started by agetty and login, as
//! with the automatic login.
use crate::console::{Console, Input, Inputs, Screen};
use crate::edit::Field;
use crate::gfx::{corner, fit, Canvas, Color, Rect};
use crate::keys::{Key, Sym, ALT, CTRL};
use crate::look::{Look, LOOKS};
use crate::natives::button;
use crate::sys::{self, PollFd, POLLIN};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// What kb-login does next: FILE has the name; the text login, because it
/// cannot run here (or was asked for).
const IN: i32 = 0;
const NOT_HERE: i32 = 3;
const TEXT: i32 = 5;

const O_NOFOLLOW: i32 = if cfg!(any(target_arch = "x86", target_arch = "x86_64")) { 0o400000 } else { 0o100000 };
const O_NONBLOCK: i32 = 0o4000;
/// So many people fit on the screen as pictures; others type their name.
const MOST: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub login: String,
    pub name: String,
    pub home: PathBuf,
}

/// Who can log in here: the people in /etc/passwd, with a real shell.
pub fn people(passwd: &str) -> Vec<Person> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let [login, _, id, _, name, home, shell] = f[..] else { return None };
            let id: u32 = id.parse().ok()?;
            let real = (1000..60000).contains(&id) && !shell.ends_with("/nologin") && !shell.ends_with("/false");
            let name = name.split(',').next().unwrap_or("").trim();
            real.then(|| Person { login: login.into(), name: if name.is_empty() { login } else { name }.into(), home: home.into() })
        })
        .collect()
}

/// Somebody's own picture. Their folder is theirs, and we are root: only a
/// plain file of the right size is read, never what a link or a pipe leads to.
fn face(home: &Path) -> Option<Vec<Color>> {
    let f = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(home.join(".local/share/megabyte/face.ppm")).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > 40_000 {
        return None;
    }
    let mut d = vec![];
    f.take(40_000).read_to_end(&mut d).ok()?;
    crate::face::parse(&d)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Person(usize),
    Other,
    Name,
    Password,
    Go,
    Restart,
    Off,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    In,
    Text,
}

pub struct Greeter {
    people: Vec<(Person, Option<Vec<Color>>)>,
    /// None: somebody who types the name.
    who: Option<usize>,
    name: Field,
    password: Field,
    at_name: bool,
    message: &'static str,
    since: Instant,
    checking: Option<Receiver<bool>>,
    not_before: Instant,
    wrong: u32,
    /// Restart or turn off: asked once more.
    sure: Option<Hit>,
    pointer: (i32, i32),
    host: String,
    size: (i32, i32),
    end: Option<End>,
    blink: bool,
    check: fn(&str, &str) -> bool,
    run: fn(&str),
}

fn secret() -> Field {
    Field { hidden: true, ..Default::default() }
}

impl Greeter {
    fn new(people: Vec<(Person, Option<Vec<Color>>)>, last: &str, host: String, size: (i32, i32)) -> Greeter {
        let now = Instant::now();
        let who = if people.is_empty() { None } else { Some(people.iter().position(|p| p.0.login == last).unwrap_or(0)) };
        let who = who.map(|w| if w < MOST { w } else { 0 });
        Greeter {
            people, who, name: Field::default(), password: secret(), at_name: who.is_none(), message: "", since: now, checking: None, not_before: now, wrong: 0,
            sure: None, pointer: (size.0 / 2, size.1 * 85 / 100), host, size, end: None, blink: true, check: crate::lock::may_log_in,
            run: |what| { let _ = std::process::Command::new("systemctl").arg(what).spawn(); },
        }
    }

    fn login(&self) -> String {
        match self.who {
            Some(w) => self.people[w].0.login.clone(),
            None => self.name.get().trim().to_string(),
        }
    }

    fn shown(&self) -> usize {
        self.people.len().min(MOST)
    }

    /// Where everything is; the same for drawing and for clicks.
    fn places(&self) -> Vec<(Hit, Rect)> {
        let (w, h) = self.size;
        let mut v = vec![];
        let n = self.shown() as i32 + 1;
        let tile = 104.min((w - 20) / n);
        let k = self.card();
        let x0 = (w - n * tile) / 2;
        for i in 0..n {
            let r = Rect::new(x0 + i * tile, k.y - 112, tile - 8, 98);
            v.push((if i == n - 1 { Hit::Other } else { Hit::Person(i as usize) }, r));
        }
        let mut y = k.y + 56;
        if self.who.is_none() {
            v.push((Hit::Name, Rect::new(k.x + 18, y, k.w - 36, 32)));
            y += 40;
        }
        v.push((Hit::Password, Rect::new(k.x + 18, y, k.w - 36 - 86, 32)));
        v.push((Hit::Go, Rect::new(k.right() - 18 - 78, y, 78, 32)));
        let mut x = w - 16;
        for (hit, wide) in [(Hit::Off, 100), (Hit::Restart, 84), (Hit::Text, 100)] {
            x -= wide;
            v.push((hit, Rect::new(x, h - 42, wide - 8, 28)));
        }
        v
    }

    fn card(&self) -> Rect {
        let (w, h) = self.size;
        let tall = if self.who.is_none() { 170 } else { 130 };
        let y = (h * 56 / 100).max(230).min(h - 180 - 46);
        Rect::new((w - 340) / 2, y, 340, tall)
    }

    fn choose(&mut self, who: Option<usize>) {
        if self.who != who {
            self.password = secret();
            self.message = "";
        }
        (self.who, self.at_name) = (who, who.is_none() && self.name.text.is_empty());
    }

    fn go(&mut self) {
        let who = self.login();
        if who.is_empty() || who.starts_with('-') || who.chars().any(|c| c.is_whitespace() || c.is_control() || c == ':' || c == '/') {
            self.at_name = self.who.is_none();
            return;
        }
        if self.checking.is_some() || Instant::now() < self.not_before {
            return;
        }
        let (tx, rx) = channel();
        let (check, p) = (self.check, self.password.get());
        self.checking = Some(rx);
        std::thread::spawn(move || tx.send(check(&who, &p)));
    }

    fn act(&mut self, hit: Hit) {
        if self.checking.is_some() {
            return;
        }
        let sure = self.sure.take();
        match hit {
            Hit::Person(i) => self.choose(Some(i)),
            Hit::Other => self.choose(None),
            Hit::Name => self.at_name = true,
            Hit::Password => self.at_name = false,
            Hit::Go => self.go(),
            Hit::Text => self.end = Some(End::Text),
            Hit::Restart | Hit::Off if sure == Some(hit) => (self.run)(if hit == Hit::Off { "poweroff" } else { "reboot" }),
            Hit::Restart | Hit::Off => self.sure = Some(hit),
        }
    }

    pub fn key(&mut self, k: &Key) {
        if self.checking.is_some() {
            return;
        }
        self.sure = None;
        let n = self.shown();
        match k.sym {
            Sym::Enter if self.who.is_none() && self.at_name => self.at_name = self.name.text.is_empty(),
            Sym::Enter => self.go(),
            Sym::Esc => self.password = secret(),
            Sym::Tab if self.who.is_none() => self.at_name = !self.at_name,
            // (one after the other, then "Somebody else")
            Sym::Left | Sym::Right if self.password.text.is_empty() && !(self.at_name && !self.name.text.is_empty()) => {
                let at = self.who.unwrap_or(n) as i32 + if k.sym == Sym::Right { 1 } else { -1 };
                let at = at.rem_euclid(n as i32 + 1) as usize;
                self.choose((at < n).then_some(at));
            }
            Sym::Char(_) if k.mods & (CTRL | ALT) != 0 && k.sym != Sym::Char('u') => {}
            _ => {
                let f = if self.at_name { &mut self.name } else { &mut self.password };
                if f.text.len() < 200 || !matches!(k.sym, Sym::Char(_)) {
                    f.key(k);
                }
                self.message = "";
            }
        }
    }

    /// Whether it has to be drawn again.
    fn tick(&mut self) -> bool {
        if let Some(ok) = self.checking.as_ref().and_then(|c| c.try_recv().ok()) {
            self.checking = None;
            self.password = secret();
            if ok {
                self.end = Some(End::In);
            } else {
                // (longer after every one, so that guessing takes for ever)
                self.wrong += 1;
                self.since = Instant::now();
                self.not_before = self.since + Duration::from_millis(1500 * self.wrong.min(6) as u64);
                self.message = if self.who.is_some() { "That is not the password" } else { "The name or the password is wrong" };
            }
            return true;
        }
        if !self.message.is_empty() && self.since.elapsed() > Duration::from_secs(9) {
            self.message = "";
            return true;
        }
        let blink = sys::now().sec % 2 == 0;
        std::mem::replace(&mut self.blink, blink) != blink
    }

    fn input(&mut self, i: Input) {
        match i {
            Input::Key(k) => self.key(&k),
            Input::Move(x, y) => self.pointer = (x, y),
            Input::Button(1, true) => {
                let (x, y) = self.pointer;
                match self.places().into_iter().find(|(_, r)| r.contains(x, y)) {
                    Some((hit, _)) => self.act(hit),
                    None => self.sure = None,
                }
            }
            _ => {}
        }
    }

    fn draw(&self, c: &mut Canvas, wall: &Canvas, l: &Look) {
        crate::lock::backdrop(c, wall, l, self.blink, if self.size.1 < 460 { -1 } else { self.size.1 * 9 / 100 });
        let k = self.card();
        c.shadow(k, corner(k), 6, l.line);
        c.chip_line(k, l.line, l.panel);
        let (white, dim) = (0xffffff, 0xd8d3e6);
        let title = self.who.map_or("Who is it?".to_string(), |w| format!("Hello, {}", self.people[w].0.name));
        c.text_big(k.x + 18, k.y + 14, &fit(&title, 150), l.text, 2);
        let ready = self.checking.is_none();
        for (hit, r) in self.places() {
            match hit {
                Hit::Person(_) | Hit::Other => {
                    let on = match hit { Hit::Person(i) => self.who == Some(i), _ => self.who.is_none() };
                    if on {
                        c.chip_line(r, l.accent, l.panel);
                    }
                    let (name, px) = match hit { Hit::Person(i) => (self.people[i].0.name.as_str(), self.people[i].1.as_deref()), _ => ("Somebody else", None) };
                    let sign = if hit == Hit::Other { "?" } else { name };
                    crate::face::round_picture(c, Rect::new(r.x + (r.w - 56) / 2, r.y + 10, 56, 56), px, sign, l);
                    crate::words::raw(|| c.text_center(Rect::new(r.x + 2, r.y + 72, r.w - 4, 18), name, if on { l.text } else { white }));
                }
                Hit::Name | Hit::Password => {
                    let (f, hint, here) = if hit == Hit::Name { (&self.name, "Name", self.at_name) } else { (&self.password, "Password", !self.at_name) };
                    f.draw(c, r, l, here && ready);
                    if f.text.is_empty() {
                        c.text(r.x + 14, r.y + 8, hint, l.dim);
                    }
                }
                Hit::Go => button(c, r, "Log in", l, true),
                Hit::Restart | Hit::Off | Hit::Text => {
                    let sure = self.sure == Some(hit);
                    let word = match hit { _ if sure => "Sure?", Hit::Restart => "Restart", Hit::Off => "Turn off", _ => "Text login" };
                    button(c, r, word, l, sure);
                }
            }
        }
        let (m, col) = if !ready {
            ("One moment...", l.dim)
        } else if self.message.is_empty() {
            // (as the lock screen says it)
            (if self.who.is_some() || !self.at_name { "Press Enter to log in" } else { "" }, l.dim)
        } else {
            (self.message, l.accent)
        };
        c.text_center(Rect::new(k.x, k.bottom() - 32, k.w, 18), m, col);
        c.text(18, self.size.1 - 34, &self.host, dim);
    }

    fn dump(&self) -> String {
        format!("[Login] {} ({} others)\n{}", self.login(), self.people.len(), self.message)
    }
}

/// `megabyte --login FILE`
pub fn run(file: &str) -> i32 {
    if sys::uid() != 0 {
        eprintln!("megabyte: the login screen is for root (kb-login starts it)");
        return NOT_HERE;
    }
    if !crate::lock::can_check() {
        eprintln!("megabyte: there is nothing to check passwords with");
        return NOT_HERE;
    }
    crate::splash::end();
    let (mut con, mut screen) = match Console::open().and_then(|c| Screen::open().map(|s| (c, s))) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("megabyte: no screen for pixels here: {}", e);
            return NOT_HERE;
        }
    };
    screen.set_scale(0);
    let (w, h) = screen.size();
    let mut inputs = Inputs::new(con.keymap(), w, h);
    inputs.look();
    // (a keyboard may take a moment)
    let since = Instant::now();
    while !inputs.any() && since.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(500));
        inputs.look();
    }
    if !inputs.any() {
        con.text();
        eprintln!("megabyte: there is no keyboard");
        return NOT_HERE;
    }
    let Ok(signals) = sys::catch(&[sys::SIGTERM, sys::SIGHUP, sys::SIGINT, sys::SIGQUIT, sys::SIG_LEAVE, sys::SIG_ENTER]) else {
        con.text();
        return NOT_HERE;
    };
    if let Err(e) = con.graphics() {
        con.text();
        eprintln!("megabyte: {}", e);
        return NOT_HERE;
    }
    let here = people(&std::fs::read_to_string("/etc/passwd").unwrap_or_default());
    let here = here.into_iter().map(|p| { let f = face(&p.home); (p, f) }).collect();
    let last = std::fs::read_to_string("/var/lib/kilobyte/last-login").unwrap_or_default();
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim().to_string();
    let mut g = Greeter::new(here, last.trim(), host, (w, h));
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(&mut g, &mut con, &mut screen, &mut inputs, signals.as_raw_fd())));
    inputs.grab(false);
    con.text();
    print!("\x1b[0m\x1b[2J\x1b[H");
    match end {
        Ok(Some(End::In)) if std::fs::write(file, g.login()).is_ok() => IN,
        Ok(Some(End::Text)) => TEXT,
        _ => NOT_HERE,
    }
}

fn show(g: &mut Greeter, con: &mut Console, screen: &mut Screen, inputs: &mut Inputs, signals: i32) -> Option<End> {
    let l = &LOOKS[0];
    let (w, h) = screen.size();
    let wall = crate::look::wallpaper("hills", l, w, h);
    let mut c = Canvas::new(w, h);
    inputs.grab(true);
    let mut again = true;
    loop {
        again |= g.tick();
        if g.end.is_some() {
            return g.end;
        }
        if again && con.active {
            g.draw(&mut c, &wall, l);
            crate::desk::arrow(&mut c, g.pointer.0, g.pointer.1, 1);
            screen.show(&c, Rect::new(0, 0, w, h));
            screen.flush();
            again = false;
        }
        inputs.look();
        let mut fds = vec![PollFd { fd: signals, events: POLLIN, revents: 0 }];
        fds.extend(inputs.fds().into_iter().map(|fd| PollFd { fd, events: POLLIN, revents: 0 }));
        sys::wait_for(&mut fds, if g.checking.is_some() { 30 } else { 250 });
        if fds[0].revents != 0 {
            let mut b = [0u8; 32];
            let n = sys::read_some(signals, &mut b).unwrap_or(0);
            for s in &b[..n] {
                match *s as i32 {
                    sys::SIG_LEAVE => {
                        inputs.grab(false);
                        screen.ours(false);
                        con.leave();
                    }
                    sys::SIG_ENTER => {
                        con.enter();
                        screen.ours(true);
                        crate::discard(inputs);
                        inputs.grab(true);
                        again = true;
                    }
                    sys::SIGINT | sys::SIGQUIT => {}
                    _ => return None,
                }
            }
        }
        let ready: Vec<i32> = fds[1..].iter().filter(|f| f.revents != 0).map(|f| f.fd).collect();
        for e in inputs.read(&ready) {
            // (what is typed on another console is not ours)
            if !con.active {
                continue;
            }
            again = true;
            match e {
                Input::Key(k) if matches!(k.sym, Sym::F(_)) && k.mods & (CTRL | ALT) == CTRL | ALT => {
                    if let Sym::F(n) = k.sym {
                        con.switch(n as i32);
                    }
                }
                e => g.input(e),
            }
        }
    }
}

/// For tests: `megabyte --login-picture FILE.png WIDTH HEIGHT PASSWD KEYS...`
pub fn picture(args: &[String]) -> i32 {
    let [file, w, h, passwd, keys @ ..] = args else { return 2 };
    let (Ok(w), Ok(h)) = (w.parse(), h.parse()) else { return 2 };
    let here = people(&std::fs::read_to_string(passwd).unwrap_or_default()).into_iter().map(|p| { let f = face(&p.home); (p, f) }).collect();
    let mut g = Greeter::new(here, "", "megabyte".into(), (w, h));
    g.check = |_, p| p == "right";
    g.run = |_| {};
    for k in keys.iter().filter_map(|k| Key::parse(k)) {
        g.key(&k);
        while g.checking.is_some() {
            std::thread::sleep(Duration::from_millis(5));
            g.tick();
        }
    }
    let mut c = Canvas::new(w, h);
    g.draw(&mut c, &crate::look::wallpaper("hills", &LOOKS[0], w, h), &LOOKS[0]);
    crate::desk::arrow(&mut c, g.pointer.0, g.pointer.1, 1);
    println!("{}\n{:?}", g.dump(), g.end);
    i32::from(crate::png::save(Path::new(file), &c.px, w, h).is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\nann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/bash\nbob:x:1001:1001::/home/bob:/bin/bash\ndaemon:x:1:1::/:/usr/sbin/nologin\nbbs:x:1002:1002::/x:/usr/sbin/nologin\nnobody:x:65534:65534::/:/bin/bash\n";

    fn greeter(last: &str) -> Greeter {
        let mut g = Greeter::new(people(PASSWD).into_iter().map(|p| (p, None)).collect(), last, "here".into(), (1024, 768));
        g.check = |u, p| (u, p) == ("ann", "right") || (u, p) == ("CORP\\eve", "right");
        g.run = |_| {};
        g
    }
    fn typed(g: &mut Greeter, t: &str) {
        t.chars().for_each(|c| g.key(&Key::plain(Sym::Char(c))));
    }
    fn enter(g: &mut Greeter) {
        g.key(&Key::plain(Sym::Enter));
        for _ in 0..400 {
            if g.checking.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            g.tick();
        }
    }

    #[test]
    fn who_is_here() {
        let p = people(PASSWD);
        assert_eq!(p.iter().map(|p| (p.login.as_str(), p.name.as_str())).collect::<Vec<_>>(), [("ann", "Ann Lee"), ("bob", "bob")]);
        assert_eq!((greeter("bob").login(), greeter("gone").login()), ("bob".into(), "ann".into()));
    }

    #[test]
    fn only_the_right_password() {
        let mut g = greeter("");
        typed(&mut g, "wrong");
        enter(&mut g);
        assert!(g.end.is_none() && !g.message.is_empty() && g.password.text.is_empty());
        // too soon for another one
        typed(&mut g, "right");
        enter(&mut g);
        assert!(g.end.is_none() && g.checking.is_none());
        g.not_before = Instant::now();
        enter(&mut g);
        assert_eq!((g.end, g.login()), (Some(End::In), "ann".into()));
        // with bob it is another one
        let mut g = greeter("");
        g.key(&Key::plain(Sym::Right));
        typed(&mut g, "right");
        enter(&mut g);
        assert_eq!((g.end, g.login()), (None, "bob".into()));
    }

    #[test]
    fn somebody_who_types_the_name() {
        let mut g = greeter("");
        typed(&mut g, "secret");
        g.act(Hit::Other);
        assert!(g.password.text.is_empty());
        enter(&mut g);
        assert!(g.at_name && g.checking.is_none());
        typed(&mut g, "CORP\\eve");
        enter(&mut g);
        assert!(!g.at_name);
        typed(&mut g, "right");
        enter(&mut g);
        assert_eq!((g.end, g.login()), (Some(End::In), "CORP\\eve".into()));
        for bad in ["-froot", "a b", "a:b", "../x"] {
            let mut g = greeter("");
            g.act(Hit::Other);
            typed(&mut g, bad);
            g.at_name = false;
            g.check = |_, _| true;
            enter(&mut g);
            assert!(g.end.is_none(), "{}", bad);
        }
    }

    #[test]
    fn turning_off_asks_first() {
        static DID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
        let mut g = greeter("");
        g.run = |w| DID.lock().unwrap().push(w.into());
        g.act(Hit::Off);
        g.act(Hit::Restart);
        assert!(DID.lock().unwrap().is_empty());
        g.act(Hit::Restart);
        assert_eq!(*DID.lock().unwrap(), ["reboot"]);
        g.act(Hit::Text);
        assert_eq!(g.end, Some(End::Text));
    }

    #[test]
    fn everything_has_room() {
        for (w, h) in [(640, 400), (640, 480), (800, 600), (1024, 768), (1920, 1080), (720, 1280)] {
            for who in [Some(0), None] {
                for n in [0, 1, 2, 9] {
                    let p = Person { login: "ann".into(), name: "A very long name indeed".into(), home: "/".into() };
                    let mut g = Greeter::new(vec![(p, None); n], "", "here".into(), (w, h));
                    g.choose(who.filter(|_| n > 0));
                    let v = g.places();
                    for (i, (a, r)) in v.iter().enumerate() {
                        assert!(r.x >= 0 && r.y >= 0 && r.right() <= w && r.bottom() <= h, "{:?} {:?} on {}x{}", a, r, w, h);
                        assert!(v[..i].iter().all(|(_, o)| o.and(*r).empty()), "{:?} on {}x{}", a, w, h);
                    }
                    g.draw(&mut Canvas::new(w, h), &Canvas::new(w, h), &LOOKS[0]);
                }
            }
        }
    }

    #[test]
    fn a_picture_that_is_none_is_left_alone() {
        let d = std::env::temp_dir().join(format!("mb-greet-{}", std::process::id()));
        let f = d.join(".local/share/megabyte/face.ppm");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(d.join("real"), [b"P6\n96 96\n255\n".to_vec(), vec![7; 96 * 96 * 3]].concat()).unwrap();
        std::fs::copy(d.join("real"), &f).unwrap();
        assert!(face(&d).is_some());
        std::fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink(d.join("real"), &f).unwrap();
        assert!(face(&d).is_none());
        std::fs::remove_file(&f).unwrap();
        if std::process::Command::new("mkfifo").arg(&f).status().is_ok_and(|s| s.success()) {
            assert!(face(&d).is_none());
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
