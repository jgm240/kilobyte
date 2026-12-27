//! Install Megabyte: the live system copied onto the computer's disk, asked
//! with pictures. The work is done by the installer the text-mode system has
//! too (kilobyte-install, through kb-root and only on the live system): it
//! says what can be chosen ("--plan") and takes the answers ("--answers"),
//! and writes how far it is to /run/kilobyte-install.progress.
use crate::edit::Field;
use crate::gfx::{mix, text_width, wrap, Canvas, Rect};
use crate::keys::{Key, Sym};
use crate::look::Look;
use crate::natives::{button, meter, well, Ask, Mouse, Native};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

const KB_ROOT: &str = "/usr/lib/kilobyte/kb-root";
const PROGRESS: &str = "/run/kilobyte-install.progress";
const LOG: &str = "/var/log/kilobyte-install.log";
const STEPS: [&str; 5] = ["Welcome", "Where", "You", "Keyboard and time", "Install"];
const SIDE: i32 = 196;
const GB: u64 = 1 << 30;

/// The keyboards of the installer (setup-questions.sh): layout and name.
pub const KEYBOARDS: [(&str, &str); 26] = [
    ("us", "English (US)"), ("gb", "English (UK)"), ("de", "German"), ("at", "German (Austria)"), ("ch", "Swiss"), ("fr", "French"),
    ("be", "Belgian"), ("es", "Spanish"), ("pt", "Portuguese"), ("br", "Portuguese (Brazil)"), ("it", "Italian"), ("nl", "Dutch"),
    ("dk", "Danish"), ("no", "Norwegian"), ("se", "Swedish"), ("fi", "Finnish"), ("pl", "Polish"), ("cz", "Czech"), ("hu", "Hungarian"),
    ("tr", "Turkish"), ("ru", "Russian"), ("ua", "Ukrainian"), ("gr", "Greek"), ("jp", "Japanese"), ("latam", "Spanish (Latin America)"),
    ("ca", "Canadian (French)"),
];

/// Where it can go.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A whole disk, erased: device, bytes, what it is.
    Disk(String, u64, String),
    /// Next to Windows 9x: its drive, its disk, size, used, the least and the most for Megabyte.
    Windows(String, String, u64, u64, u64, u64),
    /// A Mac's free space: "FIRST:SECTORS", bytes.
    Space(String, u64),
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub places: Vec<Place>,
    pub keymap: String,
    pub tz: String,
    pub host: String,
    /// Why it cannot be installed (not the live system, a Mac without room...).
    pub fail: Option<String>,
}

/// What `kilobyte-install --plan` says.
pub fn parse_plan(text: &str) -> Plan {
    let mut p = Plan::default();
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match f[0] {
            "keymap" => p.keymap = f.get(1).unwrap_or(&"").to_string(),
            "tz" => p.tz = f.get(1).unwrap_or(&"").to_string(),
            "host" => p.host = f.get(1).unwrap_or(&"").to_string(),
            "disk" if f.len() >= 5 => {
                let what = format!("{} {}", if f[3] == "-" { "" } else { f[3] }, f[4]).trim().to_string();
                p.places.push(Place::Disk(f[1].into(), n(2), what));
            }
            "windows" if f.len() >= 7 => p.places.insert(0, Place::Windows(f[1].into(), f[2].into(), n(3), n(4), n(5), n(6))),
            "space" if f.len() >= 3 => p.places.push(Place::Space(f[1].into(), n(2))),
            "fail" => p.fail = Some(f.get(1).unwrap_or(&"").to_string()),
            _ => {}
        }
    }
    if p.fail.is_none() && p.places.is_empty() && !text.is_empty() {
        p.fail = Some("There is no disk to install on: Megabyte needs at least 4 GB that are not the stick it runs from.".into());
    }
    p
}

pub fn size_text(b: u64) -> String {
    if b >= 100 * GB { format!("{} GB", b / GB) } else { format!("{:.1} GB", b as f64 / GB as f64) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field4 {
    User,
    Pass,
    Again,
    Host,
}

enum Work {
    Asking(Receiver<String>),
    /// The installer runs: since when, and what it said at the end.
    Running(Instant, Receiver<String>),
}

pub struct Setup {
    step: usize,
    plan: Option<Plan>,
    place: usize,
    /// Next to Windows: how much for Megabyte.
    room: u64,
    user: Field,
    pass: Field,
    again: Field,
    host: Field,
    auto: bool,
    focus: Field4,
    keymap: usize,
    tz: String,
    tz_find: Field,
    zones: Vec<String>,
    tz_top: usize,
    said: String,
    work: Option<Work>,
    progress: (i32, String),
    done: Option<Result<(), String>>,
    asks: Vec<Ask>,
    spots: Vec<(Rect, String)>,
    /// Where its inside was drawn last.
    origin: (i32, i32),
}

impl Setup {
    pub fn new() -> Setup {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let out = Command::new("sudo").args(["-n", KB_ROOT, "install", "plan"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
            let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            let _ = tx.send(if text.trim().is_empty() { "fail\tStart the computer from the Megabyte USB stick or DVD to install it.".into() } else { text });
        });
        let mut s = Setup::empty();
        s.work = Some(Work::Asking(rx));
        s
    }
    fn empty() -> Setup {
        Setup {
            step: 0,
            plan: None,
            place: 0,
            room: 0,
            user: Field::default(),
            pass: Field { hidden: true, ..Field::default() },
            again: Field { hidden: true, ..Field::default() },
            host: Field::new("megabyte"),
            auto: false,
            focus: Field4::User,
            keymap: 0,
            tz: "UTC".into(),
            tz_find: Field::default(),
            zones: zones(),
            tz_top: 0,
            said: String::new(),
            work: None,
            progress: (0, String::new()),
            done: None,
            asks: vec![],
            spots: vec![],
            origin: (0, 0),
        }
    }
    /// With a plan that is known already (the tests).
    #[cfg(test)]
    pub fn with_plan(text: &str) -> Setup {
        let mut s = Setup::empty();
        s.take_plan(parse_plan(text));
        s
    }
    fn take_plan(&mut self, p: Plan) {
        self.keymap = KEYBOARDS.iter().position(|k| k.0 == p.keymap).unwrap_or(0);
        if !p.tz.is_empty() {
            self.tz = p.tz.clone();
        }
        self.tz_top = self.zones.iter().position(|z| *z == self.tz).unwrap_or(0).saturating_sub(3);
        if !p.host.is_empty() {
            self.host = Field::new(&p.host);
            self.host.all = false;
        }
        if let Some(Place::Windows(_, _, _, _, least, most)) = p.places.first() {
            self.room = (16 * GB).clamp(*least, *most);
        }
        self.plan = Some(p);
    }

    fn place(&self) -> Option<&Place> {
        self.plan.as_ref()?.places.get(self.place)
    }

    /// What is wrong on this page, if anything.
    fn check(&self) -> Option<String> {
        match self.step {
            1 => self.place().is_none().then(|| "Choose where Megabyte goes.".to_string()),
            2 => {
                let (u, p, h) = (self.user.get(), self.pass.get(), self.host.get());
                let ok_user = u.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && u.len() <= 32 && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
                let ok_host = !h.is_empty() && h.len() <= 63 && !h.starts_with('-') && !h.ends_with('-') && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
                if !ok_user {
                    Some("Your user name: lower case letters and digits, a letter first (such as \"ada\").".into())
                } else if ["root", "daemon", "bin", "sys", "user", "nobody", "messagebus"].contains(&u.as_str()) {
                    Some(format!("\"{}\" belongs to the system. Choose another name.", u))
                } else if p.is_empty() {
                    Some("Choose a password.".into())
                } else if p != self.again.get() {
                    Some("The two passwords are not the same.".into())
                } else if !ok_host {
                    Some("The computer's name: letters, digits and dashes.".into())
                } else {
                    None
                }
            }
            3 => (!self.zones.is_empty() && !self.zones.contains(&self.tz) && self.tz != "UTC").then(|| "Choose a time zone.".to_string()),
            _ => None,
        }
    }

    /// The answers for kilobyte-install --answers.
    pub fn answers(&self) -> String {
        let mut v = vec![];
        match self.place() {
            Some(Place::Disk(d, ..)) => v.extend([("MODE", "disk".to_string()), ("DISK", d.clone())]),
            Some(Place::Windows(..)) => v.extend([("MODE", "alongside".to_string()), ("KB_SIZE", self.room.to_string())]),
            Some(Place::Space(s, _)) => v.extend([("MODE", "apple".to_string()), ("APPLE_SPACE", s.clone())]),
            None => {}
        }
        v.extend([
            ("KEYMAP", KEYBOARDS[self.keymap].0.to_string()),
            ("TZONE", self.tz.clone()),
            ("HOST", self.host.get()),
            ("NAME", self.user.get()),
            ("PW1", self.pass.get().replace('\n', "")),
            ("AUTOLOGIN", if self.auto { "yes" } else { "no" }.to_string()),
        ]);
        v.iter().map(|(k, x)| format!("{}={}\n", k, x)).collect()
    }

    fn next(&mut self) {
        if let Some(why) = self.check() {
            self.said = why;
            return;
        }
        self.said.clear();
        if self.step == 4 {
            return self.install();
        }
        self.step += 1;
    }
    fn back(&mut self) {
        if self.step > 0 && self.step < 5 {
            self.step -= 1;
            self.said.clear();
        }
    }

    fn install(&mut self) {
        let answers = self.answers();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let child = Command::new("sudo").args(["-n", KB_ROOT, "install", "answers"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let said = match child {
                Ok(mut c) => {
                    if let Some(mut i) = c.stdin.take() {
                        let _ = i.write_all(answers.as_bytes());
                    }
                    c.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
                }
                Err(e) => format!("fail\t{}", e),
            };
            let _ = tx.send(said);
        });
        let _ = std::fs::remove_file(PROGRESS);
        self.progress = (0, "Starting…".into());
        self.work = Some(Work::Running(Instant::now(), rx));
        self.step = 5;
    }

    /// What the installer says at the end.
    fn finished(&mut self, said: &str) {
        let last = said.lines().rev().find(|l| l.starts_with("ok") || l.starts_with("fail")).unwrap_or("fail\tit ended without a word");
        self.done = Some(match last.split_once('\t') {
            Some(("ok", _)) => Ok(()),
            Some((_, why)) => Err(megabyte_words(why)),
            None => Err("it ended without a word".into()),
        });
        self.step = 6;
    }

    fn field(&mut self, f: Field4) -> &mut Field {
        match f {
            Field4::User => &mut self.user,
            Field4::Pass => &mut self.pass,
            Field4::Again => &mut self.again,
            Field4::Host => &mut self.host,
        }
    }
    fn shown_zones(&self) -> Vec<&String> {
        let q = self.tz_find.get().to_lowercase().replace(' ', "_");
        self.zones.iter().filter(|z| q.is_empty() || z.to_lowercase().contains(&q)).collect()
    }
}

/// The installer's words are those of Kilobyte.
fn megabyte_words(s: &str) -> String {
    s.replace("Kilobyte", "Megabyte")
}

/// The time zones there are: Region/City.
fn zones() -> Vec<String> {
    let base = std::path::Path::new("/usr/share/zoneinfo");
    let mut v = vec![];
    for region in ["Africa", "America", "Antarctica", "Asia", "Atlantic", "Australia", "Europe", "Indian", "Pacific"] {
        let mut stack = vec![base.join(region)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    v.push(rel.display().to_string());
                }
            }
        }
    }
    v.sort();
    v.push("UTC".into());
    v
}

impl Native for Setup {
    fn title(&self) -> String {
        "Install Megabyte".into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 540)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        self.spots.clear();
        self.origin = (r.x, r.y);
        c.fill(r, l.panel);
        // the steps at the side
        let side = Rect::new(r.x, r.y, SIDE, r.h);
        c.fill(side, mix(l.panel, l.accent, 22));
        c.fill(Rect::new(side.right(), r.y, 1, r.h), mix(l.panel, l.accent, 70));
        crate::icons::logo(c, side.x + 24, side.y + 26, 5, [l.accent, mix(l.accent, 0xffe3a3, 150)]);
        c.text_big(side.x + 72, side.y + 26, "Megabyte", l.text, 1);
        c.text(side.x + 72, side.y + 44, "Setup", l.dim);
        let now = self.step.min(4);
        for (i, s) in STEPS.iter().enumerate() {
            let y = side.y + 110 + i as i32 * 38;
            let (dot, ink) = if i < now { (l.accent, l.text) } else if i == now { (l.accent, l.text) } else { (mix(l.panel, l.dim, 120), l.dim) };
            let d = Rect::new(side.x + 24, y + 2, 14, 14);
            if i <= now {
                c.round(d, 7, dot);
            } else {
                c.round(d, 7, mix(l.panel, l.dim, 90));
                c.round(d.inset(2), 5, mix(l.panel, l.accent, 22));
            }
            if i < now {
                // (a tick)
                c.fill(Rect::new(d.x + 3, d.y + 7, 2, 2), l.on_accent);
                c.fill(Rect::new(d.x + 5, d.y + 9, 2, 2), l.on_accent);
                c.fill(Rect::new(d.x + 7, d.y + 7, 2, 2), l.on_accent);
                c.fill(Rect::new(d.x + 9, d.y + 5, 2, 2), l.on_accent);
            }
            if i + 1 < STEPS.len() {
                c.fill(Rect::new(d.x + 6, d.bottom() + 3, 2, 18), if i < now { l.accent } else { mix(l.panel, l.dim, 70) });
            }
            c.text(side.x + 50, y + 2, s, ink);
        }
        // the page
        let p = Rect::new(side.right() + 28, r.y + 26, r.right() - side.right() - 56, r.h - 100);
        let head = |c: &mut Canvas, t: &str, sub: &str| {
            c.text_big(p.x, p.y, t, l.text, 2);
            let mut y = p.y + 42;
            for line in wrap(sub, p.w) {
                c.text(p.x, y, &line, l.dim);
                y += 18;
            }
            y + 14
        };
        if self.plan.is_none() {
            head(c, "One moment…", "Megabyte looks at this computer's disks.");
            return;
        }
        if let Some(why) = self.plan.as_ref().and_then(|p| p.fail.clone()) {
            let y = head(c, "Megabyte cannot be installed here", &megabyte_words(&why));
            let b = Rect::new(p.x, y + 10, 120, 32);
            button(c, b, "Close", l, true);
            self.spots.push((b, "close".into()));
            return;
        }
        match self.step {
            0 => {
                let y = head(c, "Welcome", "Setup copies Megabyte from this stick onto the computer's disk. It asks a few questions first; nothing is changed until you press Install.");
                for (i, t) in ["It takes a few minutes.", "What you set up here (Wi-Fi, keyboard, colours) comes along.", "Afterwards the computer starts Megabyte by itself, without the stick."].iter().enumerate() {
                    let yy = y + i as i32 * 30;
                    c.round(Rect::new(p.x, yy + 3, 10, 10), 5, l.accent);
                    c.text_fit(p.x + 20, yy, p.w - 20, t, l.text);
                }
            }
            1 => {
                let y = head(c, "Where should Megabyte go?", "");
                let places = self.plan.as_ref().map(|p| p.places.clone()).unwrap_or_default();
                let mut yy = y;
                for (i, pl) in places.iter().enumerate() {
                    let (t, sub, warn) = match pl {
                        Place::Disk(d, b, what) => (format!("The whole disk {}", d.trim_start_matches("/dev/")), format!("{}, {}: everything on it is erased", size_text(*b), what), true),
                        Place::Windows(part, _, size, used, ..) => ("Next to Windows".to_string(), format!("{} is {} ({} used); at every start you choose", part.trim_start_matches("/dev/"), size_text(*size), size_text(*used)), false),
                        Place::Space(_, b) => ("Free space next to macOS".to_string(), format!("{}; macOS and its files stay as they are", size_text(*b)), false),
                    };
                    let q = Rect::new(p.x, yy, p.w, 54);
                    let on = i == self.place;
                    c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                    c.chip_in(q, if on { 2 } else { 1 }, if on { mix(l.panel, l.accent, 40) } else { l.panel });
                    crate::icons::draw(c, q.x + 12, q.y + 11, 2, match pl { Place::Disk(..) => "Install", Place::Windows(..) => "OpenX", Place::Space(..) => "mb:files" }, "", "system");
                    c.text_fit(q.x + 56, q.y + 11, q.w - 66, &t, l.text);
                    c.text_fit(q.x + 56, q.y + 29, q.w - 66, &sub, if warn && on { mix(l.text, 0xe0455a, 160) } else { l.dim });
                    self.spots.push((q, format!("place:{}", i)));
                    yy += 62;
                    if on {
                        if let Place::Windows(_, _, size, _, least, most) = pl {
                            let m = Rect::new(p.x + 16, yy, p.w - 32, 22);
                            meter(c, m, ((self.room - least) / (GB / 4)) as i32, ((most - least) / (GB / 4)).max(1) as i32, l);
                            self.spots.push((m, "room".into()));
                            c.text_fit(p.x + 16, yy + 28, p.w - 32, &format!("{} for Megabyte, {} stay for Windows", size_text(self.room), size_text(size.saturating_sub(self.room))), l.dim);
                            yy += 56;
                        }
                    }
                }
            }
            2 => {
                let y = head(c, "You", "Your account on this computer. You are its administrator.");
                let rows: [(&str, Field4); 4] = [("User name", Field4::User), ("Password", Field4::Pass), ("Again", Field4::Again), ("Computer name", Field4::Host)];
                for (i, (label, f)) in rows.iter().enumerate() {
                    let yy = y + i as i32 * 44;
                    c.text(p.x, yy + 8, label, l.dim);
                    let q = Rect::new(p.x + 130, yy, p.w - 130, 30);
                    let active = self.focus == *f;
                    match f {
                        Field4::User => self.user.draw(c, q, l, active),
                        Field4::Pass => self.pass.draw(c, q, l, active),
                        Field4::Again => self.again.draw(c, q, l, active),
                        Field4::Host => self.host.draw(c, q, l, active),
                    }
                    self.spots.push((q, format!("field:{}", i)));
                }
                let q = Rect::new(p.x, y + 4 * 44 + 6, p.w, 30);
                let sw = Rect::new(q.x, q.y + 4, 40, 22);
                c.round(sw, 11, if self.auto { l.accent } else { mix(l.panel, l.dim, 110) });
                c.round(Rect::new(if self.auto { sw.right() - 20 } else { sw.x + 2 }, sw.y + 2, 18, 18), 9, 0xffffff);
                c.text(q.x + 52, q.y + 8, "Log in by itself when the computer starts", l.text);
                self.spots.push((q, "auto".into()));
            }
            3 => {
                let y = head(c, "Keyboard and time", "");
                let half = (p.w - 16) / 2;
                c.text(p.x, y, "Keyboard", l.dim);
                let y = y + 20;
                let kb = Rect::new(p.x, y, half, p.bottom() - y);
                well(c, kb, l);
                let rows = (kb.h - 8) / 24;
                let top = (self.keymap as i32 - rows / 2).clamp(0, (KEYBOARDS.len() as i32 - rows).max(0)) as usize;
                for (i, (_, n)) in KEYBOARDS.iter().enumerate().skip(top).take(rows as usize) {
                    let q = Rect::new(kb.x + 4, kb.y + 4 + (i - top) as i32 * 24, kb.w - 8, 22);
                    if i == self.keymap {
                        c.chip(q, l.accent);
                    }
                    c.text_fit(q.x + 8, q.y + 4, q.w - 12, n, if i == self.keymap { l.on_accent } else { l.text });
                    self.spots.push((q, format!("kb:{}", i)));
                }
                let tx = p.x + half + 16;
                c.text_fit(tx, y - 20, half, &format!("Time zone: {}", self.tz.replace('_', " ")), l.dim);
                let f = Rect::new(tx, y, half, 28);
                self.tz_find.draw(c, f, l, true);
                if self.tz_find.text.is_empty() {
                    c.text(f.x + 8, f.y + 7, "Find a city", mix(l.dim, l.well, 80));
                }
                let list = Rect::new(tx, f.bottom() + 6, half, p.bottom() - f.bottom() - 6);
                well(c, list, l);
                let rows = ((list.h - 8) / 22) as usize;
                let shown: Vec<String> = self.shown_zones().into_iter().cloned().collect();
                self.tz_top = self.tz_top.min(shown.len().saturating_sub(rows));
                for (i, z) in shown.iter().enumerate().skip(self.tz_top).take(rows) {
                    let q = Rect::new(list.x + 4, list.y + 4 + (i - self.tz_top) as i32 * 22, list.w - 8, 20);
                    let on = *z == self.tz;
                    if on {
                        c.chip(q, l.accent);
                    }
                    c.text_fit(q.x + 8, q.y + 3, q.w - 12, &z.replace('_', " "), if on { l.on_accent } else { l.text });
                    self.spots.push((q, format!("tz:{}", z)));
                }
            }
            4 => {
                let y = head(c, "Ready to install", "");
                let place = match self.place() {
                    Some(Place::Disk(d, b, w)) => format!("The whole disk {} ({}, {})", d.trim_start_matches("/dev/"), size_text(*b), w),
                    Some(Place::Windows(..)) => format!("{} next to Windows", size_text(self.room)),
                    Some(Place::Space(_, b)) => format!("{} of free space next to macOS", size_text(*b)),
                    None => String::new(),
                };
                let lines = [("Where", place), ("You", format!("{}{}", self.user.get(), if self.auto { ", logged in by itself" } else { "" })), ("Computer", self.host.get()), ("Keyboard", KEYBOARDS[self.keymap].1.to_string()), ("Time zone", self.tz.replace('_', " "))];
                for (i, (k, v)) in lines.iter().enumerate() {
                    let yy = y + i as i32 * 28;
                    c.text(p.x, yy, k, l.dim);
                    c.text_fit(p.x + 110, yy, p.w - 110, v, l.text);
                }
                let warn = match self.place() {
                    Some(Place::Disk(d, ..)) => format!("Everything on {} is erased. Copy what you need to keep elsewhere first.", d.trim_start_matches("/dev/")),
                    Some(Place::Windows(..)) => "Windows' drive is made smaller; its files stay. Resizing is never without risk: copy what you cannot lose first.".into(),
                    _ => "One new partition is made in the free space. Nothing else is changed.".into(),
                };
                let box_ = Rect::new(p.x, y + 150, p.w, 58);
                c.chip(box_, mix(l.panel, 0xe0455a, 60));
                for (i, line) in wrap(&warn, box_.w - 24).iter().take(2).enumerate() {
                    c.text(box_.x + 12, box_.y + 12 + i as i32 * 18, line, l.text);
                }
            }
            5 => {
                let y = head(c, "Installing Megabyte", "This takes a few minutes. The computer can be used meanwhile, but do not switch it off.");
                let m = Rect::new(p.x, y + 10, p.w, 26);
                meter(c, m, self.progress.0, 100, l);
                c.text_fit(p.x, y + 48, p.w - 50, &megabyte_words(&self.progress.1), l.dim);
                c.text(p.right() - text_width(&format!("{}%", self.progress.0)), y + 48, &format!("{}%", self.progress.0), l.text);
            }
            _ => match &self.done {
                Some(Ok(())) => {
                    let y = head(c, "Megabyte is installed", "Take out the USB stick or DVD, then start the computer again. Log in with the password you chose.");
                    for (i, (t, id)) in [("Restart now", "restart"), ("Later", "close")].iter().enumerate() {
                        let b = Rect::new(p.x + i as i32 * 140, y + 10, 130, 32);
                        button(c, b, t, l, i == 0);
                        self.spots.push((b, id.to_string()));
                    }
                }
                Some(Err(why)) => {
                    let y = head(c, "Megabyte could not be installed", &format!("{}. Nothing more was changed after that.", why));
                    for (i, (t, id)) in [("Show the log", "log"), ("Close", "close")].iter().enumerate() {
                        let b = Rect::new(p.x + i as i32 * 140, y + 10, 130, 32);
                        button(c, b, t, l, false);
                        self.spots.push((b, id.to_string()));
                    }
                }
                None => {}
            },
        }
        // what is wrong, and the way on
        if self.step < 5 {
            let by = r.bottom() - 52;
            c.fill(Rect::new(side.right() + 1, by - 12, r.right() - side.right() - 1, 1), mix(l.panel, l.text, 30));
            if !self.said.is_empty() {
                c.text_fit(p.x, by + 8, p.w - 250, &self.said, mix(l.text, 0xe0455a, 170));
            }
            let next = Rect::new(r.right() - 28 - 120, by, 120, 32);
            button(c, next, if self.step == 4 { "Install" } else { "Continue" }, l, true);
            self.spots.push((next, "next".into()));
            if self.step > 0 {
                let b = Rect::new(next.x - 110, by, 100, 32);
                button(c, b, "Back", l, false);
                self.spots.push((b, "back".into()));
            }
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if self.step >= 5 {
            return false;
        }
        match (self.step, k.sym) {
            (_, Sym::Enter) => self.next(),
            (_, Sym::Esc) => self.back(),
            (1, Sym::Up) => self.place = self.place.saturating_sub(1),
            (1, Sym::Down) => self.place = (self.place + 1).min(self.plan.as_ref().map_or(0, |p| p.places.len().saturating_sub(1))),
            (2, Sym::Tab) | (2, Sym::Down) => {
                self.focus = match self.focus { Field4::User => Field4::Pass, Field4::Pass => Field4::Again, Field4::Again => Field4::Host, Field4::Host => Field4::User };
            }
            (2, Sym::Up) => {
                self.focus = match self.focus { Field4::User => Field4::Host, Field4::Pass => Field4::User, Field4::Again => Field4::Pass, Field4::Host => Field4::Again };
            }
            (2, _) => {
                let f = self.focus;
                if !self.field(f).key(k) {
                    return false;
                }
                self.said.clear();
            }
            (3, Sym::Up) => self.keymap = self.keymap.saturating_sub(1),
            (3, Sym::Down) => self.keymap = (self.keymap + 1).min(KEYBOARDS.len() - 1),
            (3, _) => {
                if !self.tz_find.key(k) {
                    return false;
                }
                self.tz_top = 0;
                // (one that is found is chosen)
                if let Some(z) = self.shown_zones().first().map(|z| z.to_string()) {
                    self.tz = z;
                }
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        // (the spots are where they were drawn)
        let _ = r;
        let (x, y) = (x + self.origin.0, y + self.origin.1);
        if let Mouse::Wheel(n) = m {
            if self.step == 3 {
                self.tz_top = (self.tz_top as i32 + n).max(0) as usize;
                return true;
            }
            return false;
        }
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let Some((q, id)) = self.spots.iter().find(|(q, _)| q.contains(x, y)).cloned() else { return false };
        match id.split_once(':') {
            Some(("place", i)) => {
                self.place = i.parse().unwrap_or(0);
                self.said.clear();
                if m == Mouse::Double {
                    self.next();
                }
            }
            Some(("field", i)) => {
                self.focus = [Field4::User, Field4::Pass, Field4::Again, Field4::Host][i.parse::<usize>().unwrap_or(0).min(3)];
                let f = self.focus;
                self.field(f).click(x - q.x, q.w);
            }
            Some(("kb", i)) => self.keymap = i.parse().unwrap_or(0),
            Some(("tz", z)) => self.tz = z.to_string(),
            _ => match id.as_str() {
                "next" => self.next(),
                "back" => self.back(),
                "auto" => self.auto = !self.auto,
                "room" => {
                    if let Some(Place::Windows(_, _, _, _, least, most)) = self.place().cloned() {
                        let part = (x - q.x).clamp(0, q.w) as u64 * (most - least) / q.w.max(1) as u64;
                        self.room = (least + part / (GB / 4) * (GB / 4)).clamp(least, most);
                    }
                }
                "restart" => self.asks.push(Ask::Start("Restart".into())),
                "log" => self.asks.push(Ask::Open(LOG.into(), false)),
                "close" => self.asks.push(Ask::Close),
                _ => return false,
            },
        }
        true
    }
    fn tick(&mut self) -> bool {
        match self.work.take() {
            Some(Work::Asking(rx)) => match rx.try_recv() {
                Ok(t) => {
                    self.take_plan(parse_plan(&t));
                    true
                }
                Err(_) => {
                    self.work = Some(Work::Asking(rx));
                    false
                }
            },
            Some(Work::Running(since, rx)) => {
                if let Ok(t) = std::fs::read_to_string(PROGRESS) {
                    if let Some((n, w)) = t.trim().split_once(' ') {
                        self.progress = (n.parse().unwrap_or(self.progress.0), w.to_string());
                    }
                }
                match rx.try_recv() {
                    Ok(said) => self.finished(&said),
                    Err(_) => self.work = Some(Work::Running(since, rx)),
                }
                true
            }
            None => false,
        }
    }
    fn lively(&self) -> bool {
        matches!(self.work, Some(Work::Running(..)))
    }
    fn closing(&mut self) -> bool {
        // (the disk is being written: it has to finish)
        if self.lively() {
            self.said = "Setup has to finish first.".into();
            return false;
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("step {} {} {}", self.step, STEPS.get(self.step).unwrap_or(&""), self.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "keymap\tde\ntz\tEurope/Vienna\nhost\tmegabyte\nwindows\t/dev/sda1\t/dev/sda\t21474836480\t4294967296\t3221225472\t16106127360\ndisk\t/dev/sda\t64424509440\tsata\tWDC Blue\ndisk\t/dev/nvme0n1\t512110190592\t-\tSamsung SSD\n";

    #[test]
    fn the_plan_is_read() {
        let p = parse_plan(PLAN);
        assert_eq!((p.keymap.as_str(), p.tz.as_str(), p.places.len()), ("de", "Europe/Vienna", 3));
        assert!(matches!(&p.places[0], Place::Windows(part, disk, _, _, least, _) if part == "/dev/sda1" && disk == "/dev/sda" && *least == 3 * GB));
        assert_eq!(p.places[2], Place::Disk("/dev/nvme0n1".into(), 512110190592, "Samsung SSD".into()));
        assert!(parse_plan("fail\tnot running from the live medium\n").fail.is_some());
        assert!(parse_plan("keymap\tus\n").fail.is_some(), "(no disk)");
        assert_eq!(size_text(3 * GB / 2), "1.5 GB");
    }

    #[test]
    fn one_goes_through_and_installs() {
        let mut s = Setup::with_plan(PLAN);
        let mut c = Canvas::new(780, 540);
        let r = Rect::new(0, 0, 780, 540);
        let l = &crate::look::LOOKS[0];
        let press = |s: &mut Setup, c: &mut Canvas, id: &str| {
            s.draw(c, r, l);
            let q = s.spots.iter().find(|(_, i)| i == id).unwrap_or_else(|| panic!("{} on step {}", id, s.step)).0;
            s.mouse(Mouse::Down(1), q.x + 3, q.y + 3, r);
        };
        assert_eq!(s.keymap, 2, "(German, as the live system has it)");
        press(&mut s, &mut c, "next");
        // the whole second disk
        press(&mut s, &mut c, "place:2");
        press(&mut s, &mut c, "next");
        assert_eq!(s.step, 2);
        // what is wrong is said, and nothing goes on
        s.user = Field::new("Ada");
        press(&mut s, &mut c, "next");
        assert!(s.step == 2 && s.said.contains("lower case"));
        s.user = Field::new("ada");
        s.pass = Field::new("pw");
        s.again = Field::new("px");
        s.next();
        assert!(s.said.contains("not the same"));
        s.again = Field::new("pw");
        press(&mut s, &mut c, "auto");
        s.next();
        assert_eq!(s.step, 3);
        s.draw(&mut c, r, l);
        s.next();
        assert_eq!(s.step, 4);
        let a = s.answers();
        for want in ["MODE=disk\n", "DISK=/dev/nvme0n1\n", "KEYMAP=de\n", "TZONE=Europe/Vienna\n", "HOST=megabyte\n", "NAME=ada\n", "PW1=pw\n", "AUTOLOGIN=yes\n"] {
            assert!(a.contains(want), "{}: {}", want, a);
        }
        // back and to Windows: the room for Megabyte
        s.step = 1;
        press(&mut s, &mut c, "place:0");
        assert!(s.answers().contains("MODE=alongside\nKB_SIZE=16106127360\n"));
        s.draw(&mut c, r, l);
        let m = s.spots.iter().find(|(_, i)| i == "room").unwrap().0;
        s.mouse(Mouse::Down(1), m.x, m.y + 3, r);
        assert_eq!(s.room, 3 * GB);
        // the installer's answer
        s.step = 5;
        s.finished("ok\t/dev/sda\n");
        assert_eq!((s.step, s.done.clone()), (6, Some(Ok(()))));
        s.draw(&mut c, r, l);
        press(&mut s, &mut c, "restart");
        assert_eq!(s.asks(), vec![Ask::Start("Restart".into())]);
        s.finished("fail\tKilobyte could not copy the files\n");
        assert_eq!(s.done, Some(Err("Megabyte could not copy the files".into())));
    }

    /// (pictures of every page: MB_SHOT=folder)
    #[test]
    fn pages_in_pictures() {
        let Some(dir) = std::env::var_os("MB_SHOT") else { return };
        let mut s = Setup::with_plan(PLAN);
        s.user = Field::new("ada");
        s.pass = Field { hidden: true, ..Field::new("secret") };
        s.again = Field { hidden: true, ..Field::new("secret") };
        let mut c = Canvas::new(780, 540);
        for step in 0..7 {
            s.step = step;
            if step == 5 {
                s.progress = (42, "Copying files... (1210 of 2890 MB)".into());
            }
            if step == 6 {
                s.done = Some(Ok(()));
            }
            s.draw(&mut c, Rect::new(0, 0, 780, 540), &crate::look::LOOKS[0]);
            crate::png::save(&std::path::Path::new(&dir).join(format!("setup{}.png", step)), &c.px, 780, 540).unwrap();
        }
    }

    #[test]
    fn not_on_the_live_system() {
        let mut s = Setup::with_plan("fail\tnot running from the live medium\n");
        let mut c = Canvas::new(780, 540);
        s.draw(&mut c, Rect::new(0, 0, 780, 540), &crate::look::LOOKS[0]);
        assert!(s.spots.iter().any(|(_, i)| i == "close"));
    }
}
