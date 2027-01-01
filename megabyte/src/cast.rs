//! Wireless screens (Miracast): this screen on a television or projector, or
//! that of a telephone or another computer here. py/cast.py does the work, in
//! the background: closing this window does not end what is shown.
use crate::edit::Field;
use crate::gfx::{fit, mix, text_width, wrap, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::{home, Look};
use crate::natives::{button, Ask, Mouse, Native};
use crate::wire::{answer, ask, Job};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Which side: we send (true) or receive.
    Side(bool),
    Look,
    Choose(usize),
    Field(usize),
    Sound,
    Sharp,
    Connect,
    Stop,
    Wait,
    May(bool),
}
#[derive(Clone, PartialEq, Debug)]
struct Screen {
    wifi: bool,
    address: String,
    name: String,
}
/// What goes on, as cast.py says it.
#[derive(Clone, PartialEq, Debug)]
enum State {
    Off(String),
    Busy(String),
    On { name: String, how: String },
    Waiting { name: String, wifi: bool, after: String },
    Asks(String),
    Shows { file: String, name: String },
}
impl State {
    fn read(line: &str) -> State {
        let v: Vec<&str> = line.trim_end_matches('\n').split('\t').collect();
        let get = |i: usize| v.get(i).unwrap_or(&"").to_string();
        match v[0] {
            "busy" => State::Busy(get(1)),
            "on" => State::On { name: get(1), how: get(2) },
            "waiting" => State::Waiting { name: get(1), wifi: get(2) == "wifi", after: get(3) },
            "ask" => State::Asks(get(1)),
            "show" => State::Shows { file: get(1), name: get(2) },
            _ => State::Off(get(1)),
        }
    }
}

fn folder() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".cache")).join("kb-cast")
}

pub struct Cast {
    send: bool,
    all: Vec<Screen>,
    /// Why there is no Wi-Fi Direct here.
    no_wifi: String,
    at: Option<usize>,
    /// An address, and the number some screens show.
    fields: [Field; 2],
    focus: usize,
    pin: bool,
    sound: bool,
    sharp: bool,
    look: Option<Job>,
    looked: Option<Instant>,
    job: Option<Job>,
    state: State,
    read: Instant,
    /// The picture that already has a window.
    opened: String,
    message: String,
    hits: Vec<(Rect, Act)>,
    asks: Vec<Ask>,
}

impl Cast {
    pub fn new() -> Cast {
        let mut c = Cast {
            send: true, all: vec![], no_wifi: String::new(), at: None, fields: Default::default(), focus: 0, pin: false, sound: true, sharp: false,
            look: None, looked: None, job: None, state: State::Off(String::new()), read: Instant::now(), opened: String::new(), message: String::new(), hits: vec![], asks: vec![],
        };
        if !cfg!(test) {
            // (asked once: it knows whether that one still runs)
            c.job = Some(ask("cast.py", &["status"]));
        }
        c
    }
    fn free(&self) -> bool {
        matches!(self.state, State::Off(_))
    }
    fn search(&mut self) {
        if self.look.is_none() && self.free() {
            (self.look, self.looked) = (Some(ask("cast.py", &["find", "8"])), Some(Instant::now()));
        }
    }
    fn found(&mut self, t: &str) {
        let was = self.at.and_then(|i| self.all.get(i)).cloned();
        self.no_wifi.clear();
        self.all.clear();
        for l in t.lines() {
            match l.split('\t').collect::<Vec<_>>()[..] {
                ["!", _, why] => self.no_wifi = why.into(),
                [how @ ("wifi" | "lan"), a, n] => self.all.push(Screen { wifi: how == "wifi", address: a.into(), name: n.into() }),
                _ => {}
            }
        }
        self.at = was.and_then(|w| self.all.iter().position(|s| s.wifi == w.wifi && s.address == w.address));
    }
    fn now(&mut self, s: State) {
        if s == self.state {
            return;
        }
        match &s {
            State::Off(why) => {
                self.message = why.clone();
                // "It shows a number: type it in here"
                if why.contains("a number") {
                    (self.pin, self.focus) = (true, 1);
                    self.fields[1] = Field::default();
                }
            }
            State::On { .. } => self.send = true,
            State::Waiting { .. } | State::Asks(_) => self.send = false,
            State::Shows { file, name } => {
                self.send = false;
                if self.opened != *file {
                    self.opened = file.clone();
                    self.asks.push(Ask::Window("mb:cast".into(), name.clone(), player(file, name)));
                }
            }
            State::Busy(_) => {}
        }
        if !matches!(s, State::Shows { .. }) {
            self.opened.clear();
        }
        if !matches!(s, State::Off(_)) {
            self.message.clear();
        }
        self.state = s;
    }
    fn tell(&mut self, t: &str) {
        self.message = t.into();
    }
    fn connect(&mut self) {
        let typed = self.fields[0].get().trim().to_string();
        let s = match self.at.and_then(|i| self.all.get(i)) {
            Some(s) => s.clone(),
            None if !typed.is_empty() && !typed.starts_with('-') && !typed.contains(char::is_whitespace) => Screen { wifi: false, address: typed.clone(), name: typed },
            None => return self.tell("Choose a screen, or type the address of one."),
        };
        let pin = self.fields[1].get().trim().to_string();
        let mut v = vec!["send".to_string(), if s.wifi { "wifi" } else { "lan" }.into(), s.address, s.name.clone()];
        v.push(format!("quality={}", if self.sharp { "1080" } else { "auto" }));
        v.push(format!("sound={}", self.sound as u8));
        if self.pin && s.wifi && !pin.is_empty() {
            if !(pin.len() == 4 || pin.len() == 8) || !pin.chars().all(|c| c.is_ascii_digit()) {
                self.focus = 1;
                return self.tell("The number has 4 or 8 digits.");
            }
            v.push(format!("pin={}", pin));
        }
        self.message.clear();
        self.look = None;
        self.state = State::Busy(s.name);
        self.go(&v.iter().map(String::as_str).collect::<Vec<_>>());
    }
    fn go(&mut self, v: &[&str]) {
        #[cfg(test)]
        let job = Job::ready(&v.join("|"));
        #[cfg(not(test))]
        let job = ask("cast.py", v);
        self.job = Some(job);
    }
    fn act(&mut self, a: Act) {
        match a {
            Act::Side(s) => {
                // (nobody waits on the page that is not seen)
                if s && matches!(self.state, State::Waiting { .. }) {
                    self.go(&["stop"]);
                }
                if self.free() || s {
                    self.send = s;
                    self.message.clear();
                }
            }
            Act::Look => self.search(),
            Act::Choose(i) => {
                (self.at, self.pin) = (Some(i), false);
                self.message.clear();
            }
            Act::Field(i) => {
                self.focus = i;
                if i == 0 {
                    self.at = None;
                }
            }
            Act::Sound => self.sound = !self.sound,
            Act::Sharp => self.sharp = !self.sharp,
            Act::Connect => self.connect(),
            Act::Stop => self.go(&["stop"]),
            Act::Wait => {
                self.look = None;
                self.go(&["receive"]);
            }
            Act::May(y) => self.go(&["answer", if y { "yes" } else { "no" }]),
        }
    }
    /// Buttons in a row; the first is the usual one.
    fn row(&mut self, c: &mut Canvas, x: i32, y: i32, r: Rect, l: &Look, v: &[(&str, Act)]) {
        let mut x = x;
        for (i, (t, a)) in v.iter().enumerate() {
            let b = Rect::new(x, y, text_width(t) + 32, 32);
            button(c, b, t, l, i == 0);
            self.hits.push((b.shift(-r.x, -r.y), *a));
            x = b.right() + 8;
        }
    }
    /// Something large in the middle: a picture, a line, and more words.
    fn large(&self, c: &mut Canvas, q: Rect, l: &Look, title: &str, words: &str) -> i32 {
        let mut y = q.y + 26;
        icons::draw(c, q.x + (q.w - 64) / 2, y, 4, "mb:cast", "", "");
        y += 82;
        let t = fit(title, (q.w - 24) / 2);
        c.text_big(q.x + (q.w - text_width(&t) * 2) / 2, y, &t, l.text, 2);
        y += 44;
        for s in wrap(words, (q.w - 60).min(460)) {
            c.text(q.x + (q.w - text_width(&s)) / 2, y, &s, l.dim);
            y += 19;
        }
        y + 16
    }
    fn draw_send(&mut self, c: &mut Canvas, q: Rect, r: Rect, l: &Look) {
        let mut y = q.y + 4;
        let looking = self.look.is_some();
        c.text(q.x + 18, y + 7, if looking { "Looking for screens…" } else { "Screens nearby" }, l.text);
        if !looking {
            let t = "Look again";
            let b = Rect::new(q.right() - text_width(t) - 42, y, text_width(t) + 24, 28);
            button(c, b, t, l, false);
            self.hits.push((b.shift(-r.x, -r.y), Act::Look));
        }
        y += 36;
        let room = ((q.bottom() - y - 220) / 40).clamp(1, 8) as usize;
        if self.all.is_empty() {
            let t = if looking {
                "Switch the television or projector to wireless pictures. It is often called \"Screen Mirroring\", \"Screen Share\" or \"Miracast\", in the menu for the inputs."
            } else if !self.no_wifi.is_empty() {
                self.no_wifi.as_str()
            } else {
                "None was found. Is it switched to wireless pictures? Some show themselves only while that page is open there."
            };
            for s in wrap(t, q.w - 36).iter().take(3) {
                c.text(q.x + 18, y, s, l.dim);
                y += 19;
            }
            y += 6;
        }
        for (i, s) in self.all.iter().enumerate().take(room) {
            let b = Rect::new(q.x + 16, y, q.w - 32, 36);
            let on = self.at == Some(i);
            c.chip(b, if on { l.accent } else { mix(l.well, l.text, 26) });
            let ink = if on { l.on_accent } else { l.text };
            icons::draw(c, b.x + 10, b.y + 10, 1, "mb:cast", "", "");
            crate::words::raw(|| c.text_fit(b.x + 38, b.y + 10, b.w - 150, &s.name, ink));
            let t = if s.wifi { "Wi-Fi" } else { "Network" };
            c.text(b.right() - text_width(t) - 12, b.y + 10, t, if on { ink } else { l.dim });
            self.hits.push((b.shift(-r.x, -r.y), Act::Choose(i)));
            y += 40;
        }
        y += 6;
        let labels = ["Or its address", "Its number"];
        let hints = ["Such as 192.168.1.30, for a Windows computer", "The one it shows"];
        for i in 0..if self.pin { 2 } else { 1 } {
            c.text(q.x + 18, y + 7, labels[i], l.text);
            let f = Rect::new(q.x + 126, y, (q.w - 144).min(340), 30);
            self.fields[i].draw(c, f, l, self.focus == i);
            if self.fields[i].text.is_empty() {
                c.text_fit(f.x + 14, f.y + 7, f.w - 24, hints[i], mix(l.well, l.dim, 150));
            }
            self.hits.push((f.shift(-r.x, -r.y), Act::Field(i)));
            y += 36;
        }
        y += 4;
        for (t, on, a) in [("Sound comes from there, too", self.sound, Act::Sound), ("Sharper (1920 × 1080), if both are fast enough", self.sharp, Act::Sharp)] {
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
        self.row(c, q.x + 18, y, r, l, &[("Show my screen there", Act::Connect)]);
        y += 42;
        let (t, ink) = if self.message.is_empty() { ("Everything on this screen is seen there, also messages. On the home network the picture is not encrypted.", l.dim) } else { (self.message.as_str(), l.accent) };
        for s in wrap(t, q.w - 36) {
            c.text(q.x + 18, y, &s, ink);
            y += 18;
        }
    }
}

/// What plays the pipe: at once, without collecting anything first.
fn player(file: &str, name: &str) -> Vec<String> {
    let name: String = name.chars().filter(|c| !c.is_control() && *c != '$').collect();
    ["mpv", "--no-config", "--profile=low-latency", "--cache=no", "--demuxer-lavf-format=mpegts", "--force-window=immediate", "--no-osc", "--osd-level=0", "--idle=no", "--no-input-default-bindings", "--hwdec=no", "--ao=alsa", "--autofit-larger=90%x90%"]
        .iter()
        .map(|s| s.to_string())
        .chain([format!("--title={}", name), "--".into(), file.into()])
        .collect()
}

impl Native for Cast {
    fn title(&self) -> String {
        "Wireless Screen".into()
    }
    fn size(&self) -> (i32, i32) {
        (580, 500)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let old = c.push_clip(r);
        c.fill(r, l.well);
        self.hits.clear();
        let mut x = r.x + 16;
        for (t, s) in [("Show my screen", true), ("Show another one here", false)] {
            let b = Rect::new(x, r.y + 12, text_width(t) + 24, 28);
            button(c, b, t, l, self.send == s);
            self.hits.push((b.shift(-r.x, -r.y), Act::Side(s)));
            x = b.right() + 6;
        }
        let q = Rect::new(r.x, r.y + 52, r.w, r.h - 52);
        let middle = |n: i32| q.x + (q.w - n) / 2;
        match self.state.clone() {
            State::Busy(name) => {
                let t = if name.is_empty() { "One moment…".to_string() } else { format!("Connecting: {}", name) };
                let y = self.large(c, q, l, &t, "This can take half a minute. Some screens ask there first, with a remote control or a mouse.");
                self.row(c, middle(text_width("Cancel") + 32), y, r, l, &[("Cancel", Act::Stop)]);
            }
            State::On { name, how } => {
                let y = self.large(c, q, l, &name, &format!("Your screen is seen there ({}). Programs that were already playing something keep their sound here until you start them again.\n\nYou may close this window. Open it again to end this.", how));
                self.row(c, middle(text_width("Stop showing") + 32), y, r, l, &[("Stop showing", Act::Stop)]);
            }
            State::Asks(name) => {
                let y = self.large(c, q, l, &name, "wants to show its screen here, in a window. Do you know who that is?");
                let w = text_width("Yes, show it") + text_width("No") + 72;
                self.row(c, middle(w), y, r, l, &[("Yes, show it", Act::May(true)), ("No", Act::May(false))]);
            }
            State::Shows { name, .. } => {
                let y = self.large(c, q, l, &name, "is shown in a window of its own. Closing that window ends it.");
                self.row(c, middle(text_width("Stop") + 32), y, r, l, &[("Stop", Act::Stop)]);
            }
            State::Waiting { name, wifi, after } => {
                let how = if wifi {
                    "Now choose this computer on the other device. Android: \"Cast\" or \"Smart View\" in the quick settings. Windows: the Windows key and K. Another Megabyte: Wireless Screen."
                } else {
                    "This computer has no Wi-Fi that can do this, so only devices in the same network find it. Windows: the Windows key and K. Another Megabyte: Wireless Screen. Telephones mostly need the Wi-Fi."
                };
                let words = if after.is_empty() { how.to_string() } else { format!("{}\n\n{}", after, how) };
                let y = self.large(c, q, l, &format!("Waiting as {}", name), &words);
                self.row(c, middle(text_width("Stop waiting") + 32), y, r, l, &[("Stop waiting", Act::Stop)]);
            }
            State::Off(_) if self.send => self.draw_send(c, q, r, l),
            State::Off(_) => {
                let words = "The screen of a telephone, a tablet or another computer in a window here. While this computer waits, others nearby can see its name. You are asked before anything is shown.\n\nWorks with Android telephones that have Miracast, with Windows and with Megabyte. Not with iPhones.";
                let words = if self.message.is_empty() { words.to_string() } else { format!("{}\n\n{}", self.message, words) };
                let y = self.large(c, q, l, "Show another screen here", &words);
                self.row(c, middle(text_width("Wait for a screen") + 32), y, r, l, &[("Wait for a screen", Act::Wait)]);
            }
        }
        c.set_clip(old);
    }
    fn key(&mut self, k: &Key) -> bool {
        match (&self.state, k.sym) {
            (State::Asks(_), Sym::Enter) => {}          // (that wants a click, or Tab would be needed)
            (State::Asks(_), Sym::Esc) => self.act(Act::May(false)),
            (State::Off(_), Sym::Enter) => self.act(if self.send { Act::Connect } else { Act::Wait }),
            (State::Off(_), Sym::Down | Sym::Up) if self.send && !self.all.is_empty() => {
                let n = self.all.len() as i32;
                let i = self.at.map_or(if k.sym == Sym::Down { 0 } else { n - 1 }, |i| (i as i32 + if k.sym == Sym::Down { 1 } else { n - 1 }) % n);
                self.at = Some(i as usize);
            }
            (State::Off(_), Sym::Tab) if self.send && self.pin => self.focus = 1 - self.focus,
            (State::Off(_), _) if self.send => {
                let used = self.fields[self.focus].key(k);
                if used && self.focus == 0 {
                    self.at = None;
                }
                return used;
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let Some((q, a)) = self.hits.iter().rev().find(|(q, _)| q.contains(x, y)).copied() else { return false };
        match (m, a) {
            (Mouse::Double, Act::Choose(i)) => {
                self.at = Some(i);
                self.connect();
            }
            // (the second click of two does not change it back, or say yes)
            (Mouse::Double, a) if !matches!(a, Act::Field(_) | Act::Sound | Act::Sharp) => {}
            (_, Act::Field(i)) => {
                self.act(a);
                self.fields[i].click(x - q.x - 8, q.w);
            }
            _ => self.act(a),
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        if self.send && self.free() {
            self.fields[self.focus].insert(t.trim());
        }
        true
    }
    fn tick(&mut self) -> bool {
        let mut again = false;
        if let Some(a) = answer(&mut self.look) {
            match a {
                Ok(t) => self.found(&t),
                Err(e) => self.message = e,
            }
            again = true;
        }
        if let Some(a) = answer(&mut self.job) {
            match a {
                Ok(t) if t.contains('\t') => self.now(State::read(&t)),
                Ok(_) => {}
                Err(e) => {
                    self.state = State::Off(String::new());
                    self.message = e;
                }
            }
            again = true;
            self.read = Instant::now() - Duration::from_secs(1);
        }
        if !cfg!(test) && self.job.is_none() && self.read.elapsed() > Duration::from_millis(250) {
            self.read = Instant::now();
            if let Ok(t) = std::fs::read_to_string(folder().join("status")) {
                let s = State::read(&t);
                // (it may have been killed: then it cannot say so)
                let there = std::fs::read_to_string(folder().join("pid")).ok().is_some_and(|p| std::path::Path::new("/proc").join(p.trim()).exists());
                let s = if there || matches!(s, State::Off(_) | State::Busy(_)) { s } else { State::Off("It ended unexpectedly.".into()) };
                if s != self.state {
                    self.now(s);
                    again = true;
                }
            }
            if self.send && self.free() && self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(25)) {
                self.search();
                again = true;
            }
        }
        again
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("{:?}\n{:?} at {:?}\n{}", self.state, self.all, self.at, self.message)
    }
}

impl Drop for Cast {
    /// Nobody can say yes any more: do not go on waiting. What is shown goes on.
    fn drop(&mut self) {
        if !cfg!(test) && matches!(self.state, State::Waiting { .. } | State::Asks(_)) {
            let _ = ask("cast.py", &["stop"]);
        }
        if !cfg!(test) && matches!(self.state, State::Shows { .. }) {
            let _ = std::fs::write(folder().join("last"), "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(c: &mut Cast) -> String {
        let t = answer(&mut c.job).and_then(|r| r.ok()).unwrap_or_default();
        c.tick();
        t
    }

    #[test]
    fn a_screen_is_chosen() {
        let mut c = Cast::new();
        c.connect();
        assert!(c.job.is_none() && c.message.contains("Choose"));
        c.found("wifi\t02:00:00:00:01:00\tLiving room\nlan\t192.168.1.30\tOffice\n!\tlan\tx\nrubbish\n");
        assert_eq!((c.all.len(), c.no_wifi.as_str()), (2, "x"));
        c.act(Act::Choose(0));
        c.connect();
        assert_eq!(said(&mut c), "send|wifi|02:00:00:00:01:00|Living room|quality=auto|sound=1");
        assert_eq!(c.state, State::Busy("Living room".into()));
        // it wants a number: the same one again, with it
        c.now(State::read("off\tIt shows a number: type it in here, then connect again.\n"));
        assert!(c.pin && c.focus == 1);
        c.fields[1].insert("12a");
        c.connect();
        assert!(c.job.is_none() && c.message.contains("digits"));
        c.fields[1] = Field::default();
        c.fields[1].insert("12345670");
        (c.sound, c.sharp) = (false, true);
        c.connect();
        assert_eq!(said(&mut c), "send|wifi|02:00:00:00:01:00|Living room|quality=1080|sound=0|pin=12345670");
        // the list is new, the choice stays
        c.found("wifi\t02:00:00:00:09:00\tA\nwifi\t02:00:00:00:01:00\tLiving room\n");
        assert_eq!(c.at, Some(1));
        // an address instead of it; nothing that could be an option
        c.now(State::Off(String::new()));
        c.act(Act::Field(0));
        c.fields[0].insert("--help");
        c.connect();
        assert!(c.job.is_none());
        c.fields[0] = Field::default();
        c.fields[0].insert("10.0.0.9");
        c.pin = false;
        c.connect();
        assert_eq!(said(&mut c), "send|lan|10.0.0.9|10.0.0.9|quality=1080|sound=0");
    }

    #[test]
    fn nothing_is_shown_without_a_click() {
        let mut c = Cast::new();
        c.act(Act::Side(false));
        c.act(Act::Wait);
        assert_eq!(said(&mut c), "receive");
        c.now(State::read("waiting\tMegabyte\twifi\t\n"));
        c.now(State::read("ask\tPhone\n"));
        // whoever just types something does not allow it
        c.key(&Key::parse("enter").unwrap());
        assert!(c.job.is_none());
        c.draw(&mut Canvas::new(580, 500), Rect::new(0, 0, 580, 500), &crate::look::LOOKS[0]);
        let yes = c.hits.iter().find(|h| h.1 == Act::May(true)).unwrap().0;
        c.mouse(Mouse::Double, yes.x + 5, yes.y + 5, Rect::new(0, 0, 580, 500));
        assert!(c.job.is_none());
        c.mouse(Mouse::Down(1), yes.x + 5, yes.y + 5, Rect::new(0, 0, 580, 500));
        assert_eq!(said(&mut c), "answer|yes");
        // a window for it, once
        for _ in 0..2 {
            c.now(State::read("show\t/run/x/picture.ts\t--Phone\n"));
        }
        let a = c.asks();
        assert_eq!(a.len(), 1);
        let Ask::Window(_, name, v) = &a[0] else { panic!() };
        assert_eq!((name.as_str(), v[0].as_str(), v.last().unwrap().as_str()), ("--Phone", "mpv", "/run/x/picture.ts"));
        assert!(v.contains(&"--title=--Phone".to_string()) && v[v.len() - 2] == "--");
        // and for the next one again
        c.now(State::read("waiting\tMegabyte\twifi\tPhone ended it.\n"));
        c.now(State::read("show\t/run/x/picture.ts\tPhone\n"));
        assert_eq!(c.asks().len(), 1);
        // on the other page nobody waits
        c.now(State::read("waiting\tMegabyte\twifi\t\n"));
        c.act(Act::Side(true));
        assert_eq!(said(&mut c), "stop");
    }

    #[test]
    fn it_draws_at_every_size() {
        let mut c = Cast::new();
        for t in ["off\tIt is gone.", "busy\tTV", "on\tTV\t1280 × 720", "waiting\tM\twifi\t", "waiting\tM\tlan\tIt ended.", "ask\tPhone", "show\tf\tPhone"] {
            c.now(State::read(t));
            for (a, b) in [(580, 500), (300, 200), (1600, 1000), (90, 40)] {
                for side in [true, false] {
                    c.send = side;
                    c.found(if a == 300 { "" } else { "wifi\t1\tA television with a really very long name that does not fit\nlan\t2\tB\n" });
                    c.pin = side;
                    c.draw(&mut Canvas::new(a, b), Rect::new(0, 0, a, b), &crate::look::LOOKS[(a % 2) as usize]);
                }
            }
        }
    }
}
