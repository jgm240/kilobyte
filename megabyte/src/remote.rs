//! Other computers in a window: Windows, or Linux with xrdp, through RDP
//! (py/rdp.py and FreeRDP), Kilobyte and everything else with SSH in a terminal
//! (apps/remote). Computers are remembered, passwords are not.
use crate::edit::Field;
use crate::gfx::{fit, mix, text_width, wrap, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym, SHIFT};
use crate::look::{config, home, Look};
use crate::natives::{button, Ask, Mouse, Native};
use crate::wire::{answer, ask, helper, Job};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const SIDE: i32 = 210;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Kind {
    /// Windows, or Linux with xrdp.
    #[default]
    Desk,
    /// Kilobyte, or anything with SSH.
    Shell,
}
#[derive(Clone, PartialEq, Debug)]
struct Computer {
    kind: Kind,
    name: String,
    address: String,
    user: String,
    domain: String,
    sound: bool,
    clip: bool,
    /// The folder "Exchange" is seen there, too.
    folder: bool,
    full: bool,
    /// The SHA-256 of its certificate, "old" if it has none.
    seal: String,
}
impl Default for Computer {
    fn default() -> Computer {
        Computer { kind: Kind::Desk, name: String::new(), address: String::new(), user: String::new(), domain: String::new(), sound: true, clip: true, folder: false, full: false, seal: String::new() }
    }
}
impl Computer {
    fn read(l: &str) -> Option<Computer> {
        let v: Vec<&str> = l.split('\t').collect();
        (v.len() >= 7 && !v[2].is_empty()).then(|| Computer {
            kind: if v[0] == "ssh" { Kind::Shell } else { Kind::Desk },
            name: v[1].into(), address: v[2].into(), user: v[3].into(), domain: v[4].into(),
            sound: v[5].contains('s'), clip: v[5].contains('c'), folder: v[5].contains('f'), full: v[5].contains('w'), seal: v[6].into(),
        })
    }
    fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ").trim().to_string();
        let flags: String = [(self.sound, 's'), (self.clip, 'c'), (self.folder, 'f'), (self.full, 'w')].iter().filter(|f| f.0).map(|f| f.1).collect();
        [if self.kind == Kind::Shell { "ssh" } else { "rdp" }.to_string(), clean(&self.name), clean(&self.address), clean(&self.user), clean(&self.domain), flags, clean(&self.seal)].join("\t")
    }
    fn title(&self) -> String {
        if self.name.trim().is_empty() { self.address.trim().to_string() } else { self.name.trim().to_string() }
    }
    /// What FreeRDP is told, a line each.
    fn arguments(&self, password: &str, folder: &Path) -> String {
        let mut v = vec![format!("/v:{}", self.address.trim()), format!("/u:{}", self.user.trim()), format!("/p:{}", password), format!("/title:{}", self.title())];
        if !self.domain.trim().is_empty() {
            v.push(format!("/d:{}", self.domain.trim()));
        }
        // (whoever has another certificate is refused, and nothing asked)
        v.extend(match self.seal.as_str() {
            "old" => vec!["/cert:deny".to_string(), "/sec:rdp".into()],
            s => vec![format!("/cert:deny,fingerprint:sha256:{}", colons(s))],
        });
        // (the desktop's own keys go on working)
        v.extend(["/wm-class:mb-remote", "-grab-keyboard", "+auto-reconnect", "/auto-reconnect-max-retries:5", "/network:auto", "/log-level:WARN"].map(String::from));
        v.extend(if self.full { vec!["/f".to_string()] } else { vec!["/size:80%".into(), "+dynamic-resolution".into()] });
        v.push(if self.clip { "+clipboard" } else { "-clipboard" }.into());
        if self.sound {
            v.push("/sound:sys:alsa".into());
        }
        if self.folder {
            v.push(format!("/drive:Exchange,{}", folder.display()));
        }
        // (a line is an argument)
        v.iter().map(|a| a.replace(['\n', '\r'], "") + "\n").collect()
    }
}
/// "8afa…" as "8a:fa:…"
fn colons(s: &str) -> String {
    s.as_bytes().chunks(2).map(|b| String::from_utf8_lossy(b).into_owned()).collect::<Vec<_>>().join(":")
}
fn list() -> PathBuf {
    home().join(".local/share/megabyte/computers")
}
/// Those of the text program: user@host, one per line.
fn shells() -> PathBuf {
    config().join("kilobyte/remote-hosts")
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    See(usize),
    New,
    Kind(Kind),
    Field(usize),
    Sound,
    Clip,
    Folder,
    Full,
    Connect,
    Screen,
    Forget,
    Trust,
    Not,
}
/// Something to decide before the password is sent anywhere.
struct Doubt {
    seal: String,
    name: String,
    changed: bool,
}

pub struct Remote {
    all: Vec<Computer>,
    /// Which one is shown; None: a new one.
    at: Option<usize>,
    now: Computer,
    /// Address, user, password, company, name.
    fields: [Field; 5],
    focus: usize,
    probe: Option<Job>,
    file: Option<Job>,
    doubt: Option<Doubt>,
    message: String,
    good: bool,
    hits: Vec<(Rect, Act)>,
    asks: Vec<Ask>,
}

impl Remote {
    pub fn new(path: Option<&Path>) -> Remote {
        let mut all: Vec<Computer> = std::fs::read_to_string(list()).unwrap_or_default().lines().filter_map(Computer::read).collect();
        for l in std::fs::read_to_string(shells()).unwrap_or_default().lines() {
            if let Some((u, a)) = l.trim().split_once('@') {
                if !all.iter().any(|c| c.kind == Kind::Shell && c.user == u && c.address == a) {
                    all.push(Computer { kind: Kind::Shell, user: u.into(), address: a.into(), ..Default::default() });
                }
            }
        }
        let mut r = Remote { all, at: None, now: Computer::default(), fields: Default::default(), focus: 0, probe: None, file: None, doubt: None, message: String::new(), good: false, hits: vec![], asks: vec![] };
        r.see(if r.all.is_empty() { None } else { Some(0) });
        if let Some(p) = path {
            r.open(p);
        }
        r
    }
    fn see(&mut self, i: Option<usize>) {
        (self.at, self.doubt, self.probe) = (i, None, None);
        self.message.clear();
        self.now = i.and_then(|i| self.all.get(i).cloned()).unwrap_or_default();
        self.show();
    }
    fn show(&mut self) {
        let c = &self.now;
        let end = |t: &str| {
            let mut f = Field::new(t);
            f.all = false;
            f
        };
        self.fields = [end(&c.address), end(&c.user), Field { hidden: true, ..Default::default() }, end(&c.domain), end(&c.name)];
        self.focus = if c.address.is_empty() { 0 } else if c.user.is_empty() { 1 } else { 2 };
        if c.kind == Kind::Shell {
            self.focus = self.focus.min(1);
        }
    }
    /// What is in the fields goes into the computer.
    fn take(&mut self) {
        let [a, u, _, d, n] = &self.fields;
        let address = a.get().trim().to_string();
        if address != self.now.address {
            // (another computer, another certificate)
            self.now.seal.clear();
        }
        (self.now.address, self.now.user, self.now.domain, self.now.name) = (address, u.get().trim().into(), d.get().trim().into(), n.get().trim().into());
        // COMPANY\ann
        if self.now.kind == Kind::Desk && self.now.domain.is_empty() {
            if let Some((d, u)) = self.now.user.clone().split_once('\\') {
                (self.now.domain, self.now.user) = (d.into(), u.into());
                (self.fields[3], self.fields[1]) = (Field::new(d), Field::new(u));
            }
        }
    }
    fn save(&mut self) {
        if self.now.address.is_empty() {
            return;
        }
        let same = |c: &Computer| c.kind == self.now.kind && c.address == self.now.address && c.user == self.now.user;
        let i = self.at.or_else(|| self.all.iter().position(same));
        match i {
            Some(i) => self.all[i] = self.now.clone(),
            None => self.all.push(self.now.clone()),
        }
        self.at = i.or(Some(self.all.len() - 1));
        self.write();
    }
    fn write(&self) {
        if cfg!(test) {
            return;
        }
        if let Some(d) = list().parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(list(), self.all.iter().map(|c| c.line() + "\n").collect::<String>());
        // (the text program reads its own list)
        let _ = std::fs::create_dir_all(config().join("kilobyte"));
        let _ = std::fs::write(shells(), self.all.iter().filter(|c| c.kind == Kind::Shell).map(|c| format!("{}@{}\n", c.user, c.address)).collect::<String>());
    }
    fn tell(&mut self, t: &str) {
        (self.message, self.good) = (t.into(), false);
    }
    fn connect(&mut self) {
        self.take();
        self.doubt = None;
        if self.now.address.is_empty() || self.now.user.is_empty() {
            self.focus = if self.now.address.is_empty() { 0 } else { 1 };
            return self.tell(if self.now.address.is_empty() { "Which computer? Type its name or address." } else { "Type the name you log in with at that computer." });
        }
        if self.now.kind == Kind::Shell {
            return self.shell("kilobyte");
        }
        if self.fields[2].text.is_empty() {
            self.focus = 2;
            return self.tell("Type your password for that computer. (It does not let anybody in from far away without one.)");
        }
        self.message.clear();
        self.probe = Some(ask("rdp.py", &["probe", &self.now.address]));
    }
    fn shell(&mut self, what: &str) {
        self.take();
        let to = format!("{}@{}", self.now.user, self.now.address);
        let ok = |s: &str| !s.is_empty() && !s.starts_with('-') && !s.contains(char::is_whitespace);
        if !ok(&self.now.user) || !ok(&self.now.address) {
            return self.tell("A name and an address without spaces are needed.");
        }
        self.save();
        self.asks.push(Ask::Run("Remote".into(), self.now.title(), vec!["/usr/lib/kilobyte/apps/remote".into(), "--to".into(), to, what.into()]));
    }
    /// It answered: is it the one it was the last time?
    fn answered(&mut self, a: Result<String, String>) {
        let t = match a {
            Ok(t) => t,
            Err(e) => return self.tell(&e),
        };
        let v: Vec<&str> = t.trim_end_matches('\n').split('\t').collect();
        let seal = match v[..] {
            ["old", ..] => "old".to_string(),
            ["tls", s, ..] if s.len() == 64 => s.to_string(),
            _ => return self.tell("The computer said something that makes no sense."),
        };
        if seal == self.now.seal {
            return self.go();
        }
        self.doubt = Some(Doubt { seal, name: v.get(2).unwrap_or(&"").to_string(), changed: !self.now.seal.is_empty() });
    }
    /// Start FreeRDP; it gets the password in a file only we can read, which is gone at once.
    fn go(&mut self) {
        self.save();
        let folder = home().join("Exchange");
        if self.now.folder {
            let _ = std::fs::create_dir_all(&folder);
        }
        let text = self.now.arguments(&self.fields[2].get(), &folder);
        match secret(&text) {
            Ok(f) => {
                let argv = vec!["python3".into(), helper("rdp.py").display().to_string(), "run".into(), f.display().to_string()];
                self.asks.push(Ask::Window("mb:remote".into(), self.now.title(), argv));
                (self.message, self.good) = (format!("{} opens in a window of its own.", self.now.title()), true);
            }
            Err(e) => self.tell(&format!("It did not work: {}", e)),
        }
    }
    fn act(&mut self, a: Act) {
        match a {
            Act::See(i) => self.see(Some(i)),
            Act::New => self.see(None),
            Act::Kind(k) => {
                self.take();
                (self.now.kind, self.message) = (k, String::new());
                self.focus = self.focus.min(if k == Kind::Shell { 1 } else { 4 });
            }
            Act::Field(i) => self.focus = i,
            Act::Sound => self.now.sound = !self.now.sound,
            Act::Clip => self.now.clip = !self.now.clip,
            Act::Folder => self.now.folder = !self.now.folder,
            Act::Full => self.now.full = !self.now.full,
            Act::Connect => self.connect(),
            Act::Screen => self.shell("shell"),
            Act::Forget => {
                if let Some(i) = self.at.filter(|i| *i < self.all.len()) {
                    self.all.remove(i);
                    self.write();
                    self.see(if self.all.is_empty() { None } else { Some(0) });
                }
            }
            Act::Trust => {
                if let Some(d) = self.doubt.take() {
                    self.now.seal = d.seal;
                    self.go();
                }
            }
            Act::Not => self.doubt = None,
        }
    }
    /// The fields of this kind, in the order of the Tab key.
    fn order(&self) -> &'static [usize] {
        if self.now.kind == Kind::Shell { &[0, 1, 4] } else { &[0, 1, 2, 3, 4] }
    }
    fn draw_doubt(&mut self, c: &mut Canvas, q: Rect, r: Rect, l: &Look) {
        let Some(d) = &self.doubt else { return };
        let (title, t) = if d.changed {
            ("This is not the computer it was", "Its certificate is another one than the last time. That happens when the computer was set up anew. But it can also be somebody who pretends to be it, to get your password. If nobody told you about a change, do not go on, and ask whoever looks after it.")
        } else if d.seal == "old" {
            ("This connection is poorly protected", "The computer cannot prove who it is, and others in the network might read along, also your password. Only go on in a network you trust, such as the one at home.")
        } else {
            ("The first time with this computer", "It has a certificate, and from now on it has to show the same one each time. If you want to be quite sure, compare these numbers with those of the computer. At home, that is usually not necessary.")
        };
        let bad = d.changed || d.seal == "old";
        let mut y = q.y + 16;
        if bad {
            c.fill(Rect::new(q.x, q.y, 5, q.h), 0xe0503a);
        }
        c.text_big(q.x + 18, y, &fit(title, (q.w - 30) / 2), l.text, 2);
        y += 44;
        for s in wrap(t, q.w - 40) {
            c.text(q.x + 18, y, &s, l.text);
            y += 19;
        }
        y += 10;
        if !d.name.is_empty() {
            crate::words::raw(|| c.text_fit(q.x + 18, y, q.w - 36, &format!("It calls itself: {}", d.name), l.dim));
            y += 22;
        }
        if d.seal.len() == 64 {
            for half in [&d.seal[..32], &d.seal[32..]] {
                c.text_fit(q.x + 18, y, q.w - 36, &colons(half), l.dim);
                y += 19;
            }
        }
        y += 14;
        let mut x = q.x + 18;
        for (t, a) in [(if d.changed { "Do not connect" } else { "Cancel" }, Act::Not), (if d.changed { "It was changed, connect" } else { "Connect" }, Act::Trust)] {
            let b = Rect::new(x, y, text_width(t) + 28, 30);
            button(c, b, t, l, (a == Act::Not) == bad);
            self.hits.push((b.shift(-r.x, -r.y), a));
            x = b.right() + 8;
        }
    }
}

/// A new file for a password: only for this user, and in memory if possible.
fn secret(text: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(|| home().join(".cache/megabyte-remote"));
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir);
    let mut b = [0u8; 12];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    let p = dir.join(format!("mb-remote-{}", b.iter().map(|b| format!("{:02x}", b)).collect::<String>()));
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&p)?.write_all(text.as_bytes())?;
    Ok(p)
}

impl Native for Remote {
    fn title(&self) -> String {
        "Remote Computer".into()
    }
    fn size(&self) -> (i32, i32) {
        (720, 520)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let old = c.push_clip(r);
        c.fill(r, l.well);
        self.hits.clear();
        let side = if r.w < 520 { 47 } else { SIDE };
        let s = Rect::new(r.x, r.y, side, r.h);
        c.fill(s, l.panel);
        c.fill(Rect::new(s.right() - 1, s.y, 1, s.h), mix(l.panel, l.line, 140));
        let rows = std::iter::once(None).chain((0..self.all.len()).map(Some));
        for (n, i) in rows.enumerate() {
            let b = Rect::new(s.x + 6, s.y + 8 + n as i32 * 42, s.w - 13, 38);
            if b.y > s.bottom() {
                break;
            }
            let on = self.at == i;
            if on {
                c.chip(b, l.accent);
            }
            let (ink, dim) = if on { (l.on_accent, l.on_accent) } else { (l.text, l.dim) };
            match i.map(|i| &self.all[i]) {
                None => {
                    c.text_big(b.x + 12, b.y + 3, "+", ink, 2);
                    c.text_fit(b.x + 40, b.y + 11, b.w - 46, "Another computer", ink);
                }
                Some(k) => {
                    icons::draw(c, b.x + 11, b.y + 11, 1, if k.kind == Kind::Shell { "Terminal" } else { "Remote" }, "", "");
                    crate::words::raw(|| c.text_fit(b.x + 40, b.y + 3, b.w - 46, &k.title(), ink));
                    crate::words::raw(|| c.text_fit(b.x + 40, b.y + 19, b.w - 46, &format!("{}{}", k.user, if k.name.is_empty() { String::new() } else { format!(", {}", k.address) }), dim));
                }
            }
            self.hits.push((b.shift(-r.x, -r.y), i.map_or(Act::New, Act::See)));
        }
        let q = Rect::new(r.x + side, r.y, r.w - side, r.h);
        c.push_clip(q);
        if self.doubt.is_some() {
            self.draw_doubt(c, q, r, l);
            c.set_clip(old);
            return;
        }
        let mut y = q.y + 14;
        let mut x = q.x + 16;
        for (t, k) in [("Windows, or xrdp", Kind::Desk), ("Megabyte, Linux or SSH", Kind::Shell)] {
            let b = Rect::new(x, y, text_width(t) + 24, 28);
            button(c, b, t, l, self.now.kind == k);
            self.hits.push((b.shift(-r.x, -r.y), Act::Kind(k)));
            x = b.right() + 6;
        }
        y += 44;
        let names = ["Computer", "User name", "Password", "Company", "Call it"];
        let hints = ["Its name or address, such as 192.168.1.20", "", "It is not saved", "Only if they told you a domain", "As you like"];
        for i in self.order() {
            c.text(q.x + 18, y + 7, names[*i], l.text);
            let f = Rect::new(q.x + 110, y, (q.w - 128).min(340), 30);
            self.fields[*i].draw(c, f, l, self.focus == *i);
            if self.fields[*i].text.is_empty() {
                c.text_fit(f.x + 14, f.y + 7, f.w - 24, hints[*i], mix(l.well, l.dim, 150));
            }
            self.hits.push((f.shift(-r.x, -r.y), Act::Field(*i)));
            y += 38;
        }
        y += 6;
        if self.now.kind == Kind::Desk {
            for (t, on, a) in [
                ("Hear its sound here", self.now.sound, Act::Sound),
                ("Copy and paste between both computers", self.now.clip, Act::Clip),
                ("Exchange files: my folder Exchange can be opened there", self.now.folder, Act::Folder),
                ("Use the whole screen (Ctrl+Alt+Enter: a window again)", self.now.full, Act::Full),
            ] {
                let b = Rect::new(q.x + 18, y + 2, 18, 18);
                c.chip(b, mix(l.well, l.text, 90));
                c.chip_in(b, 2, if on { l.accent } else { l.well });
                if on {
                    c.text(b.x + 5, b.y + 1, "✓", l.on_accent);
                }
                c.text_fit(b.right() + 10, y + 3, q.w - 60, t, l.text);
                self.hits.push((Rect::new(b.x, y, q.w - 30, 23).shift(-r.x, -r.y), a));
                y += 25;
            }
            y += 8;
        }
        let mut v = vec![(if self.probe.is_some() { "Looking for it…" } else if self.now.kind == Kind::Desk { "Connect" } else { "Its programs" }, Act::Connect)];
        if self.now.kind == Kind::Shell {
            v.push(("Its command line", Act::Screen));
        }
        if self.at.is_some() {
            v.push(("Forget it", Act::Forget));
        }
        let mut x = q.x + 18;
        for (t, a) in v {
            let b = Rect::new(x, y, text_width(t) + 32, 32);
            button(c, b, t, l, a == Act::Connect);
            self.hits.push((b.shift(-r.x, -r.y), a));
            x = b.right() + 8;
        }
        y += 44;
        let t = if !self.message.is_empty() {
            self.message.as_str()
        } else if self.now.kind == Kind::Desk {
            "On Windows, Remote Desktop has to be switched on in its settings first (System, Remote Desktop). Windows Home does not have it."
        } else {
            "On a Kilobyte or Megabyte computer, switch on \"Remote login\" in its settings first."
        };
        let ink = if self.message.is_empty() || self.good { l.dim } else { l.accent };
        for s in wrap(t, q.w - 36) {
            c.text(q.x + 18, y, &s, ink);
            y += 18;
        }
        c.set_clip(old);
    }
    fn key(&mut self, k: &Key) -> bool {
        if self.doubt.is_some() {
            // (Enter says no where that is the safe answer)
            match k.sym {
                Sym::Esc => self.act(Act::Not),
                Sym::Enter => self.act(if self.doubt.as_ref().is_some_and(|d| d.changed || d.seal == "old") { Act::Not } else { Act::Trust }),
                _ => return false,
            }
            return true;
        }
        match k.sym {
            Sym::Enter => {
                if self.probe.is_none() {
                    self.connect();
                }
            }
            Sym::Tab | Sym::Down | Sym::Up => {
                let v = self.order();
                let back = k.sym == Sym::Up || k.mods & SHIFT != 0;
                let i = v.iter().position(|i| *i == self.focus).unwrap_or(0);
                self.focus = v[(i + if back { v.len() - 1 } else { 1 }) % v.len()];
            }
            Sym::Esc if self.probe.is_some() => self.probe = None,
            _ => return self.fields[self.focus].key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let Some((q, a)) = self.hits.iter().rev().find(|(q, _)| q.contains(x, y)).copied() else { return false };
        match (m, a) {
            (_, Act::Field(i)) => {
                self.focus = i;
                self.fields[i].click(x - q.x - 8, q.w);
            }
            (Mouse::Double, Act::See(_)) => self.connect(),
            (Mouse::Double, Act::Connect | Act::Trust | Act::Forget | Act::Screen) => {}
            _ => self.act(a),
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        if self.doubt.is_none() {
            self.fields[self.focus].insert(t.trim_end_matches(['\n', '\r']));
        }
        true
    }
    /// A file of the kind .rdp, as companies hand them out.
    fn open(&mut self, p: &Path) -> bool {
        self.see(None);
        self.file = Some(ask("rdp.py", &["read", &p.display().to_string()]));
        true
    }
    fn tick(&mut self) -> bool {
        let mut again = false;
        if let Some(a) = answer(&mut self.probe) {
            self.answered(a);
            again = true;
        }
        if let Some(a) = answer(&mut self.file) {
            match a {
                Ok(t) => {
                    let get = |k: &str| t.lines().filter_map(|l| l.split_once('\t')).find(|(n, _)| *n == k).map_or(String::new(), |(_, v)| v.to_string());
                    let (address, user) = (get("address"), get("user"));
                    match self.all.iter().position(|c| c.kind == Kind::Desk && c.address == address && (user.is_empty() || c.user == user)) {
                        Some(i) => self.see(Some(i)),
                        None => {
                            self.now = Computer { address, user, domain: get("domain"), ..Default::default() };
                            self.show();
                        }
                    }
                    if !get("gateway").is_empty() {
                        self.tell("This computer is behind a gateway of its company, which this program cannot use yet.");
                    }
                }
                Err(e) => self.tell(&e),
            }
            again = true;
        }
        again
    }
    fn lively(&self) -> bool {
        self.probe.is_some() || self.file.is_some()
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        // (never the password)
        format!("{} computers, {:?} {}\n{}\n{}", self.all.len(), self.now.kind, self.now.title(), self.doubt.as_ref().map_or("", |d| if d.changed { "changed" } else if d.seal == "old" { "old" } else { "first time" }), self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seal(c: char) -> String {
        c.to_string().repeat(64)
    }
    fn window() -> Remote {
        let mut r = Remote::new(None);
        r.all = vec![Computer { name: "Office".into(), address: "10.0.0.5".into(), user: "ann".into(), seal: seal('a'), ..Default::default() }];
        r.see(Some(0));
        r.fields[2].insert("p w");
        r
    }
    fn window_asked(r: &mut Remote) -> Vec<String> {
        r.asks().into_iter().find_map(|a| match a { Ask::Window(_, _, v) => Some(v), _ => None }).unwrap_or_default()
    }

    #[test]
    fn lines_go_there_and_back() {
        let c = Computer { name: "A\tb".into(), address: "h:3390".into(), user: "ann".into(), domain: "CORP".into(), folder: true, sound: false, seal: "old".into(), ..Default::default() };
        let d = Computer::read(&c.line()).unwrap();
        assert_eq!((d.name.as_str(), d.sound, d.clip, d.folder, d.full), ("A b", false, true, true, false));
        assert_eq!((d.address, d.domain, d.seal), (c.address, c.domain, c.seal));
        assert!(Computer::read("rdp\t\t\t\t\t\t").is_none());
    }

    #[test]
    fn what_freerdp_is_told() {
        let mut c = Computer { address: "h".into(), user: "ann".into(), seal: seal('b'), ..Default::default() };
        let t = c.arguments("x\n/cert:ignore", Path::new("/home/ann/Exchange"));
        let v: Vec<&str> = t.lines().collect();
        // (a password cannot become an argument of its own)
        assert!(v.contains(&"/p:x/cert:ignore") && !v.contains(&"/cert:ignore"));
        assert!(v.iter().any(|a| a.starts_with("/cert:deny,fingerprint:sha256:bb:bb:")) && v.contains(&"-grab-keyboard") && !t.contains("/drive"));
        (c.seal, c.folder, c.full, c.clip) = ("old".into(), true, true, false);
        let t = c.arguments("x", Path::new("/home/ann/Exchange"));
        for a in ["/cert:deny", "/sec:rdp", "/drive:Exchange,/home/ann/Exchange", "/f", "-clipboard"] {
            assert!(t.lines().any(|l| l == a), "{}", a);
        }
        assert!(!t.contains("/size"));
    }

    #[test]
    fn nobody_gets_the_password_who_is_not_who_he_was() {
        let mut r = window();
        r.answered(Ok(format!("tls\t{}\toffice\n", seal('c'))));
        assert!(r.doubt.as_ref().unwrap().changed && r.asks().is_empty());
        // Enter is no here
        r.key(&Key::parse("enter").unwrap());
        assert!(r.doubt.is_none() && window_asked(&mut r).is_empty());
        assert_eq!(r.now.seal, seal('a'));
        // the same as always: it goes on, and the password is in a file only
        r.answered(Ok(format!("tls\t{}\toffice\n", seal('a'))));
        let v = window_asked(&mut r);
        assert_eq!(v[2], "run");
        assert!(!v.join(" ").contains("p w"));
        let f = Path::new(&v[3]);
        let mode = std::os::unix::fs::PermissionsExt::mode(&f.metadata().unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
        assert!(std::fs::read_to_string(f).unwrap().contains("/p:p w\n"));
        std::fs::remove_file(f).unwrap();
        // a new one: asked once, then known
        r.see(None);
        r.fields[0].insert("new.example");
        r.fields[1].insert("CORP\\ben");
        r.fields[2].insert("x");
        r.take();
        assert_eq!((r.now.user.as_str(), r.now.domain.as_str()), ("ben", "CORP"));
        r.answered(Ok(format!("tls\t{}\t\n", seal('d'))));
        assert!(!r.doubt.as_ref().unwrap().changed);
        r.act(Act::Trust);
        std::fs::remove_file(&window_asked(&mut r)[3]).unwrap();
        assert_eq!((r.all.len(), r.all[1].seal.clone()), (2, seal('d')));
        // another address is another computer
        r.fields[0].insert("x");
        r.take();
        assert!(r.now.seal.is_empty());
        assert!(!r.dump().contains("p w"));
    }

    #[test]
    fn it_draws_at_every_size() {
        let mut r = window();
        for (a, b) in [(720, 520), (300, 200), (1600, 1000), (90, 40)] {
            for k in [Kind::Desk, Kind::Shell] {
                r.now.kind = k;
                r.doubt = None;
                r.draw(&mut Canvas::new(a, b), Rect::new(0, 0, a, b), &crate::look::LOOKS[0]);
                r.doubt = Some(Doubt { seal: seal('e'), name: "x".into(), changed: k == Kind::Desk });
                r.draw(&mut Canvas::new(a, b), Rect::new(0, 0, a, b), &crate::look::LOOKS[1]);
            }
        }
    }
}
