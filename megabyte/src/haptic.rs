//! What you feel on the trackpad of a Mac (Force Touch): its clicks, taps and
//! buzzes written as patterns, and what the desktop lets you feel. Settings >
//! Haptics says how, the program Haptics plays them and makes new ones.
//!
//! Asahi's driver hid-apple-actuator gives the trackpad Linux's force feedback
//! (FF_HAPTIC on its /dev/input/event…) with three waves: a press, a release
//! and a deep click, each 0 to 100 percent strong. One wave is one short knock;
//! everything longer is made here from many of them, with pauses: a buzz is a
//! knock every 25 ms. As long as one wave is loaded the trackpad stops clicking
//! by itself ("host mode"): only then can its click be lighter or firmer, and
//! the desktop plays it at every press. Without waves loaded (and whenever
//! Megabyte is not on the screen, or ends) it clicks by itself again.
use crate::look::{home, Settings};
use crate::sys;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Press,
    Release,
    Deep,
}
impl Wave {
    /// Its usage on HID's page of haptics (only the low half counts).
    fn usage(self) -> u16 {
        match self {
            Wave::Press => 0x1006,
            Wave::Release => 0x1007,
            Wave::Deep => 0x2001,
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

/// One knock, `at` milliseconds after the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    pub at: u32,
    pub wave: Wave,
    pub strength: u8,
}

/// A step of a pattern as it is written.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Knock(Wave, u8),
    Wait(u32),
    /// Knocks for so long, from one strength to another.
    Buzz(u32, u8, u8),
}

/// The longest a pattern may be, and how many knocks it may have.
const LONGEST: u32 = 60_000;
const MOST: usize = 6000;

/// The ones that come with it: name and pattern.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("Tap", "tap"),
    ("Double tap", "tap, wait 90, tap"),
    ("Deep click", "deep"),
    ("Soft", "soft 60"),
    ("Heartbeat", "4x[tap 100, wait 140, tap 50, wait 650]"),
    ("Buzz", "buzz 400"),
    ("Long buzz", "buzz 1500 80"),
    ("Rising", "ramp 1500 5 100"),
    ("Fading", "ramp 1500 100 5"),
    ("Engine", "ramp 600 10 60, buzz 1200 60, ramp 600 60 10"),
    ("Knock knock", "tap, wait 170, tap, wait 600, deep"),
    ("Purr", "16x[buzz 70 35, wait 70]"),
    ("Rain", "10x[tap 25, wait 70, tap 50, wait 140, soft 30, wait 90]"),
    ("Countdown", "tap 40, wait 900, tap 60, wait 900, tap 80, wait 900, buzz 500"),
    ("Alarm", "5x[buzz 250, wait 250]"),
    ("SOS", "3x[tap, wait 150], wait 250, 3x[buzz 350, wait 150], wait 250, 3x[tap, wait 150]"),
];

/// What a pattern says, step by step. Words: tap, soft, deep (with a strength
/// in percent), wait MS, buzz MS [STRENGTH], ramp MS FROM TO, and N x [ … ] for
/// N times. Commas or spaces between them; "ms" and "%" may stand after numbers.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let spaced = text.replace('[', " [ ").replace(']', " ] ").replace(',', " ").replace('(', " [ ").replace(')', " ] ");
    let words: Vec<String> = spaced.split_whitespace().map(str::to_lowercase).collect();
    let mut at = 0;
    let v = steps(&words, &mut at, 0)?;
    if at < words.len() {
        return Err("a ] too many".into());
    }
    if v.is_empty() {
        return Err("Write what to feel, for example: tap, wait 100, buzz 300".into());
    }
    let len = length(&v);
    if len > LONGEST {
        return Err(format!("That is {} seconds long: one minute at most", len / 1000));
    }
    Ok(v)
}

fn number(w: Option<&String>) -> Option<u32> {
    let w = w?;
    let w = w.trim_end_matches('%').trim_end_matches("ms");
    w.parse::<f32>().ok().filter(|n| *n >= 0.0 && *n < 1e7).map(|n| n.round() as u32)
}

fn steps(words: &[String], at: &mut usize, depth: usize) -> Result<Vec<Step>, String> {
    let mut out = vec![];
    while *at < words.len() {
        let w = words[*at].as_str();
        *at += 1;
        let strength = |at: &mut usize| -> u8 {
            match number(words.get(*at)) {
                Some(n) => {
                    *at += 1;
                    n.min(100) as u8
                }
                None => 100,
            }
        };
        match w {
            "]" if depth > 0 => return Ok(out),
            "]" => return Err("a ] too many".into()),
            "tap" | "click" | "press" => out.push(Step::Knock(Wave::Press, strength(at))),
            "soft" | "release" => out.push(Step::Knock(Wave::Release, strength(at))),
            "deep" => out.push(Step::Knock(Wave::Deep, strength(at))),
            "[" => return Err("a [ needs a number before it: 3x[tap, wait 100]".into()),
            "wait" | "rest" | "pause" => {
                let n = number(words.get(*at)).ok_or("wait for how long? For example: wait 100")?;
                *at += 1;
                out.push(Step::Wait(n));
            }
            "buzz" => {
                let ms = number(words.get(*at)).ok_or("buzz for how long? For example: buzz 300")?;
                *at += 1;
                let s = strength(at);
                out.push(Step::Buzz(ms, s, s));
            }
            "ramp" => {
                let n: Vec<u32> = (0..3).filter_map(|k| number(words.get(*at + k))).collect();
                if n.len() < 3 {
                    return Err("ramp needs how long, from and to: ramp 1000 10 100".into());
                }
                *at += 3;
                out.push(Step::Buzz(n[0], n[1].min(100) as u8, n[2].min(100) as u8));
            }
            _ => {
                // N x [ … ], 3x[ … ], 3 [ … ], repeat 3 [ … ]
                let n = if w == "repeat" {
                    let n = number(words.get(*at)).ok_or("repeat how often? For example: repeat 3 [tap, wait 100]")?;
                    *at += 1;
                    n
                } else {
                    let digits = w.trim_end_matches(|c: char| !c.is_ascii_digit());
                    let tail = &w[digits.len()..];
                    match digits.parse::<u32>() {
                        Ok(n) if tail.is_empty() || tail == "x" || tail == "×" || tail == "times" => n,
                        _ => return Err(format!("\"{}\": what is that? Words: tap, soft, deep, wait, buzz, ramp, 3x[ ]", words[*at - 1])),
                    }
                };
                if words.get(*at).is_some_and(|x| x == "x" || x == "times") {
                    *at += 1;
                }
                if words.get(*at).map(String::as_str) != Some("[") {
                    return Err(format!("{} times what? Put it in brackets: {}x[tap, wait 100]", n, n));
                }
                *at += 1;
                if depth > 8 {
                    return Err("too many brackets in brackets".into());
                }
                let inner = steps(words, at, depth + 1)?;
                if words.get(*at - 1).map(String::as_str) != Some("]") {
                    return Err("a [ without its ]".into());
                }
                let one = length(&inner).max(1);
                for _ in 0..n.min(LONGEST / one + 1).min(1000) {
                    out.extend(inner.iter().cloned());
                }
            }
        }
    }
    if depth > 0 {
        return Err("a [ without its ]".into());
    }
    Ok(out)
}

/// How long one knock is felt, for the picture and for what follows it.
pub const KNOCK: u32 = 20;

/// How long it takes, in milliseconds.
pub fn length(v: &[Step]) -> u32 {
    v.iter().fold(0u32, |n, s| n.saturating_add(match s { Step::Knock(..) => KNOCK, Step::Wait(ms) | Step::Buzz(ms, ..) => *ms }))
}

/// Every knock with its time. `strength` (percent) is how strong all of it
/// is; a buzz knocks every `every` milliseconds.
pub fn pulses(v: &[Step], strength: u8, every: u32) -> Vec<Pulse> {
    let every = every.clamp(8, 200);
    let scale = |s: u8| ((s as u32 * strength.min(100) as u32 + 50) / 100) as u8;
    let mut out = vec![];
    let mut t = 0u32;
    for s in v {
        if out.len() >= MOST {
            break;
        }
        match *s {
            Step::Knock(wave, s) => {
                out.push(Pulse { at: t, wave, strength: scale(s) });
                t += KNOCK;
            }
            Step::Wait(ms) => t += ms,
            Step::Buzz(ms, from, to) => {
                let n = (ms / every).max(1);
                for k in 0..n {
                    let s = from as i32 + (to as i32 - from as i32) * k as i32 / (n as i32 - 1).max(1);
                    out.push(Pulse { at: t + k * every, wave: Wave::Press, strength: scale(s as u8) });
                }
                t += ms;
            }
        }
    }
    out.retain(|p| p.strength > 0);
    out.truncate(MOST);
    out
}

// --- the patterns one made -------------------------------------------------------------
fn own_file() -> std::path::PathBuf {
    home().join(".config/megabyte/haptics")
}

/// Name and pattern, as "Name = pattern" lines.
pub fn own() -> Vec<(String, String)> {
    read_own(&own_file())
}
pub fn keep_own(v: &[(String, String)]) -> std::io::Result<()> {
    write_own(&own_file(), v)
}
pub fn read_own(f: &std::path::Path) -> Vec<(String, String)> {
    std::fs::read_to_string(f)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(n, p)| (n.trim().to_string(), p.trim().to_string())))
        .filter(|(n, p)| !n.is_empty() && !p.is_empty() && !n.starts_with('#'))
        .collect()
}

pub fn write_own(f: &std::path::Path, v: &[(String, String)]) -> std::io::Result<()> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    let text: String = v.iter().map(|(n, p)| format!("{} = {}\n", n.replace('=', "-").trim(), p.replace('\n', " "))).collect();
    std::fs::write(f, text)
}

// --- what the desktop lets you feel ------------------------------------------------------
/// How the trackpad clicks: None as it does by itself, Some(0) not at all.
fn click_strength(v: &str) -> Option<u8> {
    match v {
        "off" => Some(0),
        "light" => Some(30),
        "medium" => Some(60),
        "firm" => Some(100),
        _ => None,
    }
}

/// A desktop sound's feel (tones.rs): which ones come with "some", the rest
/// with "all".
const EVENTS: &[(&str, &str, bool)] = &[
    ("error", "tap 70, wait 80, tap 70", true),
    ("important", "deep", true),
    ("low", "3x[tap 60, wait 140]", true),
    ("note", "tap 45", true),
    ("mail", "tap 40, wait 110, tap 70", true),
    ("question", "soft 70", true),
    ("lock", "deep 60", false),
    ("unlock", "tap 40", false),
    ("open", "soft 30", false),
    ("close", "soft 25", false),
    ("menu", "soft 20", false),
    ("bump", "tap 50", false),
    ("volume", "tap 25", false),
    ("shot", "tap 80", false),
    ("trash", "deep 50", false),
    ("empty", "deep 70", false),
    ("plug", "tap 50, wait 90, tap 50", false),
    ("unplug", "tap 50", false),
    ("win", "ramp 400 20 100", false),
    ("lose", "ramp 400 80 10", false),
];

struct How {
    strength: u8,
    every: u32,
    events: String,
    quiet: bool,
}
static HOW: Mutex<Option<How>> = Mutex::new(None);

/// What Settings say about haptics.
pub fn listen(s: &Settings) {
    let get = |k: &str| s.get(k, crate::tune::usual(k));
    let how = How { strength: get("haptic_strength").parse().unwrap_or(80), every: get("haptic_rate").parse().unwrap_or(25), events: get("haptic_events"), quiet: get("quiet") == "1" };
    if let Ok(mut h) = HOW.lock() {
        *h = Some(how);
    }
    send(Cmd::Click(click_strength(&get("haptic_click"))));
}

fn how() -> (u8, u32) {
    HOW.lock().ok().and_then(|h| h.as_ref().map(|h| (h.strength, h.every))).unwrap_or((80, 25))
}

/// A desktop sound (tones.rs) is felt, too, if Settings want that.
pub fn feel(event: &str) {
    let Some(&(_, pattern, some)) = EVENTS.iter().find(|e| e.0 == event) else { return };
    let wanted = HOW.lock().ok().is_some_and(|h| h.as_ref().is_some_and(|h| (h.events == "all" || (h.events == "some" && some)) && !(h.quiet && matches!(event, "note" | "mail"))));
    if wanted && present() {
        let _ = play(pattern);
    }
}

/// Play a pattern as Settings say (how strong, how quick a buzz); how long it takes.
pub fn play(text: &str) -> Result<u32, String> {
    let v = parse(text)?;
    let (strength, every) = how();
    send(Cmd::Play(pulses(&v, strength, every)));
    Ok(length(&v))
}
pub fn stop() {
    send(Cmd::Play(vec![]));
}
/// A buzz for as long as it is held (the pad of the program): strength in percent.
pub fn hold(buzz: Option<(u8, u32)>) {
    send(Cmd::Hold(buzz));
}
/// Megabyte's console is shown (true) or another one (false).
pub fn shown(on: bool) {
    send(Cmd::Away(!on));
}
/// The trackpad was pressed or let go (console.rs, from the device itself).
pub fn pressed(node: &str, down: bool) {
    if FOUND.lock().ok().is_some_and(|f| f.as_ref().is_some_and(|f| f.0 == node)) {
        if down {
            if let Ok(mut t) = PRESSED.lock() {
                *t = Some(Instant::now());
            }
        }
        send(Cmd::Button(down));
    }
}
/// Whether the trackpad was pressed since then (that it still reports clicks).
pub fn pressed_since(t: Instant) -> bool {
    PRESSED.lock().ok().and_then(|p| *p).is_some_and(|p| p >= t)
}
static PRESSED: Mutex<Option<Instant>> = Mutex::new(None);
/// Softness changed (the driver reads it for every wave): load them again.
pub fn fresh() {
    send(Cmd::Fresh);
}

// --- the trackpad ----------------------------------------------------------------------
/// The device that has haptics: its name in /dev/input, and when it was looked for.
static FOUND: Mutex<Option<(String, Instant)>> = Mutex::new(None);
static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);

const EV_FF: u16 = 0x15;
const FF_HAPTIC: usize = 0x4f;
/// _IOW('E', 0x80, struct ff_effect) and _IOW('E', 0x81, int); struct
/// ff_effect has 48 bytes on 64-bit machines.
const EVIOCSFF: u64 = 0x4030_4580;
const EVIOCRMFF: u64 = 0x4004_4581;
fn eviocgbit(ev: u16, len: usize) -> u64 {
    2 << 30 | (len as u64) << 16 | 0x4500 | (0x20 + ev as u64)
}

/// The trackpad with haptics, opened for writing.
fn open() -> Option<(String, OwnedFd)> {
    let mut names: Vec<String> = std::fs::read_dir("/dev/input").ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("event")).collect();
    names.sort();
    for n in names {
        let Ok(fd) = sys::open_rw(&format!("/dev/input/{}", n)) else { continue };
        let mut bits = [0u8; 16];
        if sys::ioctl_ref(fd.as_raw_fd(), eviocgbit(EV_FF, bits.len()), &mut bits).is_ok() && bits[FF_HAPTIC / 8] >> (FF_HAPTIC % 8) & 1 == 1 {
            return Some((n, fd));
        }
    }
    None
}

/// Whether this computer has a trackpad with haptics (looked for once a minute).
pub fn present() -> bool {
    if let Ok(f) = FOUND.lock() {
        if f.is_some() {
            return true;
        }
    }
    let mut l = match LOOKED.lock() {
        Ok(l) => l,
        Err(_) => return false,
    };
    if l.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return false;
    }
    *l = Some(Instant::now());
    drop(l);
    let found = open().map(|(n, _)| n);
    if let (Some(n), Ok(mut f)) = (found.clone(), FOUND.lock()) {
        *f = Some((n, Instant::now()));
    }
    found.is_some()
}

/// What can be done with the waves: the real trackpad, or a test's notebook.
pub trait Motor {
    /// Load a wave this strong (as `id`, or as a new one): its id.
    fn load(&mut self, id: i16, wave: Wave, strength: u8) -> Option<i16>;
    fn knock(&mut self, id: i16);
    fn unload(&mut self, id: i16);
}

struct Trackpad(OwnedFd);
impl Motor for Trackpad {
    fn load(&mut self, id: i16, wave: Wave, strength: u8) -> Option<i16> {
        let mut e = [0u8; 48];
        e[0..2].copy_from_slice(&0x4fu16.to_ne_bytes()); // FF_HAPTIC
        e[2..4].copy_from_slice(&id.to_ne_bytes());
        e[16..18].copy_from_slice(&wave.usage().to_ne_bytes());
        e[22..24].copy_from_slice(&(strength.min(100) as u16).to_ne_bytes());
        sys::ioctl_ref(self.0.as_raw_fd(), EVIOCSFF, &mut e).ok()?;
        Some(i16::from_ne_bytes([e[2], e[3]]))
    }
    fn knock(&mut self, id: i16) {
        // struct input_event: the time (two longs, left out), type, code, value
        let t = 2 * std::mem::size_of::<std::ffi::c_long>();
        let mut ev = vec![0u8; t + 8];
        ev[t..t + 2].copy_from_slice(&EV_FF.to_ne_bytes());
        ev[t + 2..t + 4].copy_from_slice(&(id as u16).to_ne_bytes());
        ev[t + 4..t + 8].copy_from_slice(&1i32.to_ne_bytes());
        let _ = sys::write_some(self.0.as_raw_fd(), &ev);
    }
    fn unload(&mut self, id: i16) {
        let _ = sys::ioctl_int(self.0.as_raw_fd(), EVIOCRMFF, id as i32);
    }
}

enum Cmd {
    Play(Vec<Pulse>),
    Hold(Option<(u8, u32)>),
    Click(Option<u8>),
    Button(bool),
    Away(bool),
    Fresh,
}

static TX: Mutex<Option<Sender<Cmd>>> = Mutex::new(None);

fn send(c: Cmd) {
    let Ok(mut tx) = TX.lock() else { return };
    if tx.is_none() {
        // (tests and computers without such a trackpad start nothing)
        if cfg!(test) || !present() {
            return;
        }
        let (t, rx) = channel();
        std::thread::spawn(move || {
            let mut p = Player::new();
            let mut motor: Option<Trackpad> = None;
            loop {
                let wait = p.next_in();
                let c = match wait {
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(d) => rx.recv_timeout(d),
                };
                match c {
                    Ok(c) => p.take(c),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                if motor.is_none() && p.wants_motor() {
                    motor = open().map(|(_, fd)| Trackpad(fd));
                }
                if let Some(m) = motor.as_mut() {
                    p.run(m, Instant::now());
                }
                // (closed, the driver unloads every wave: the trackpad clicks by itself)
                if !p.wants_motor() && p.loaded.iter().all(Option::is_none) {
                    motor = None;
                }
            }
        });
        *tx = Some(t);
    }
    if let Some(t) = tx.as_ref() {
        let _ = t.send(c);
    }
}

/// Which knocks come when, and what is loaded in the trackpad.
pub struct Player {
    pulses: Vec<Pulse>,
    start: Instant,
    next: usize,
    hold: Option<(u8, u32)>,
    held_last: Option<Instant>,
    click: Option<u8>,
    away: bool,
    buttons: Vec<bool>,
    /// For each wave: its id and how strong it is loaded.
    loaded: [Option<(i16, u8)>; 3],
    idle: Option<Instant>,
}

impl Player {
    pub fn new() -> Player {
        Player { pulses: vec![], start: Instant::now(), next: 0, hold: None, held_last: None, click: None, away: false, buttons: vec![], loaded: [None; 3], idle: None }
    }
    fn take(&mut self, c: Cmd) {
        match c {
            Cmd::Play(v) => {
                (self.pulses, self.next, self.start) = (v, 0, Instant::now());
            }
            Cmd::Hold(h) => self.hold = h,
            Cmd::Click(c) => self.click = c,
            Cmd::Button(down) => self.buttons.push(down),
            Cmd::Away(a) => {
                self.away = a;
                if a {
                    self.pulses.clear();
                    self.hold = None;
                }
            }
            Cmd::Fresh => self.loaded.iter_mut().flatten().for_each(|l| l.1 = 255),
        }
    }
    fn busy(&self) -> bool {
        !self.away && (self.next < self.pulses.len() || self.hold.is_some())
    }
    /// Whether the trackpad has to be opened (or stay so).
    fn wants_motor(&self) -> bool {
        self.busy() || (!self.away && self.click.is_some()) || !self.buttons.is_empty() || self.loaded.iter().any(Option::is_some)
    }
    /// How long until something is to be done.
    fn next_in(&self) -> Option<Duration> {
        if self.away && self.loaded.iter().all(Option::is_none) {
            return None;
        }
        let mut d: Option<Duration> = None;
        let mut soon = |x: Duration| d = Some(d.map_or(x, |d| d.min(x)));
        if let Some(p) = self.pulses.get(self.next).filter(|_| !self.away) {
            soon((self.start + Duration::from_millis(p.at as u64)).saturating_duration_since(Instant::now()));
        }
        if let Some((_, every)) = self.hold.filter(|_| !self.away) {
            soon(self.held_last.map_or(Duration::ZERO, |t| (t + Duration::from_millis(every as u64)).saturating_duration_since(Instant::now())));
        }
        if let Some(t) = self.idle {
            soon((t + Duration::from_millis(400)).saturating_duration_since(Instant::now()));
        }
        d
    }
    /// One knock of this wave.
    fn knock(&mut self, m: &mut dyn Motor, wave: Wave, strength: u8) {
        if strength == 0 {
            return;
        }
        let slot = &mut self.loaded[wave.index()];
        let id = match *slot {
            Some((id, s)) if s == strength => Some(id),
            Some((id, _)) => m.load(id, wave, strength),
            None => m.load(-1, wave, strength),
        };
        match id {
            Some(id) => {
                *slot = Some((id, strength));
                m.knock(id);
            }
            None => *slot = None,
        }
    }
    /// Everything that is due by `now`.
    pub fn run(&mut self, m: &mut dyn Motor, now: Instant) {
        let buttons = std::mem::take(&mut self.buttons);
        match self.click.filter(|_| !self.away) {
            // its own click is off while the desktop clicks for it: a wave
            // stays loaded, even for a silent one
            Some(s) => {
                if self.loaded[0].is_none() {
                    if let Some(id) = m.load(-1, Wave::Press, s.max(1)) {
                        self.loaded[0] = Some((id, s.max(1)));
                    }
                }
                for down in buttons {
                    self.knock(m, if down { Wave::Press } else { Wave::Release }, s);
                }
            }
            None => {}
        }
        if !self.away {
            while let Some(p) = self.pulses.get(self.next) {
                if self.start + Duration::from_millis(p.at as u64) > now {
                    break;
                }
                let p = *p;
                self.knock(m, p.wave, p.strength);
                self.next += 1;
            }
            if let Some((s, every)) = self.hold {
                if self.held_last.is_none_or(|t| now >= t + Duration::from_millis(every as u64)) {
                    self.knock(m, Wave::Press, s);
                    self.held_last = Some(now);
                }
            } else {
                self.held_last = None;
            }
        }
        // done: after a short while everything goes, so the trackpad clicks
        // by itself again (unless the desktop clicks for it)
        let keep = !self.away && self.click.is_some();
        if self.busy() || keep {
            self.idle = None;
        } else if self.loaded.iter().any(Option::is_some) {
            let since = *self.idle.get_or_insert(now);
            if self.away || now.duration_since(since) >= Duration::from_millis(400) {
                for l in self.loaded.iter_mut() {
                    if let Some((id, _)) = l.take() {
                        m.unload(id);
                    }
                }
                self.idle = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_are_read() {
        assert_eq!(parse("tap").unwrap(), vec![Step::Knock(Wave::Press, 100)]);
        assert_eq!(parse("Tap 40%, wait 100ms, deep 80 soft").unwrap(), vec![Step::Knock(Wave::Press, 40), Step::Wait(100), Step::Knock(Wave::Deep, 80), Step::Knock(Wave::Release, 100)]);
        assert_eq!(parse("buzz 300 70, ramp 500 10 90").unwrap(), vec![Step::Buzz(300, 70, 70), Step::Buzz(500, 10, 90)]);
        // repeats, also inside each other
        let v = parse("3x[tap, wait 100]").unwrap();
        assert_eq!(v.len(), 6);
        assert_eq!(parse("2 x [tap, 2x[wait 10]]").unwrap().len(), 6);
        assert_eq!(parse("repeat 2 (tap)").unwrap().len(), 2);
        assert_eq!(length(&parse("tap, wait 100, buzz 300").unwrap()), KNOCK + 400);
        // what is wrong is said
        for bad in ["", "hop", "wait", "buzz", "ramp 100 5", "3x tap", "3x[tap", "tap]", "[tap]", "1000x[buzz 1000]"] {
            assert!(parse(bad).is_err(), "{}", bad);
        }
        assert!(parse("hop").unwrap_err().contains("hop"));
        // every one that comes with it can be read, and none is too long
        for (n, p) in BUILT_IN {
            let v = parse(p).unwrap_or_else(|e| panic!("{}: {}", n, e));
            assert!(length(&v) <= 10_000, "{}", n);
        }
    }

    #[test]
    fn knocks_have_their_times() {
        let v = parse("tap 50, wait 100, buzz 100 40, ramp 100 0 100").unwrap();
        let p = pulses(&v, 100, 25);
        assert_eq!(p[0], Pulse { at: 0, wave: Wave::Press, strength: 50 });
        // the buzz: a knock every 25 ms from 120 on
        let buzz: Vec<u32> = p.iter().filter(|p| p.at >= 120 && p.at < 220).map(|p| p.at).collect();
        assert_eq!(buzz, vec![120, 145, 170, 195]);
        // the ramp rises (and a strength of 0 is left out)
        let ramp: Vec<u8> = p.iter().filter(|p| p.at >= 220).map(|p| p.strength).collect();
        assert!(ramp.windows(2).all(|w| w[0] < w[1]) && *ramp.last().unwrap() == 100 && ramp.len() == 3);
        // how strong all of it is
        assert_eq!(pulses(&v, 50, 25)[0].strength, 25);
    }

    /// A trackpad that writes down what it is told.
    #[derive(Default)]
    struct Book {
        said: Vec<String>,
        next: i16,
        loaded: Vec<i16>,
    }
    impl Motor for Book {
        fn load(&mut self, id: i16, wave: Wave, strength: u8) -> Option<i16> {
            let id = if id < 0 {
                self.next += 1;
                self.loaded.push(self.next);
                self.next
            } else {
                id
            };
            self.said.push(format!("load {} {:?} {}", id, wave, strength));
            Some(id)
        }
        fn knock(&mut self, id: i16) {
            self.said.push(format!("knock {}", id));
        }
        fn unload(&mut self, id: i16) {
            self.loaded.retain(|x| *x != id);
            self.said.push(format!("unload {}", id));
        }
    }

    #[test]
    fn the_trackpad_gets_its_click_back() {
        let mut p = Player::new();
        let mut m = Book::default();
        let t0 = Instant::now();
        p.take(Cmd::Play(pulses(&parse("tap 50, wait 100, tap 50, tap 90").unwrap(), 100, 25)));
        p.start = t0;
        p.run(&mut m, t0);
        assert_eq!(m.said, ["load 1 Press 50", "knock 1"]);
        p.run(&mut m, t0 + Duration::from_millis(150));
        // the same strength again needs no loading; another one does
        assert_eq!(m.said[2..], ["knock 1", "load 1 Press 90", "knock 1"]);
        // done: a moment later the wave goes and the trackpad clicks by itself
        p.run(&mut m, t0 + Duration::from_millis(200));
        assert!(m.loaded == [1]);
        p.run(&mut m, t0 + Duration::from_millis(700));
        assert!(m.loaded.is_empty() && m.said.last().unwrap() == "unload 1");
        assert_eq!(p.next_in(), None);
    }

    #[test]
    fn the_desktop_can_click_for_the_trackpad() {
        let mut p = Player::new();
        let mut m = Book::default();
        let t0 = Instant::now();
        // a light click: one wave stays loaded, and every press is felt
        p.take(Cmd::Click(Some(30)));
        p.run(&mut m, t0);
        assert_eq!(m.loaded, [1]);
        p.take(Cmd::Button(true));
        p.take(Cmd::Button(false));
        p.run(&mut m, t0 + Duration::from_millis(10));
        assert_eq!(m.said[1..], ["knock 1", "load 2 Release 30", "knock 2"]);
        p.run(&mut m, t0 + Duration::from_secs(5));
        assert_eq!(m.loaded.len(), 2, "it stays");
        // another console: the trackpad clicks by itself at once
        p.take(Cmd::Away(true));
        p.take(Cmd::Button(true));
        p.run(&mut m, t0 + Duration::from_secs(6));
        assert!(m.loaded.is_empty() && !m.said.iter().rev().take(2).any(|s| s.starts_with("knock")));
        // back, and then the trackpad's own click again
        p.take(Cmd::Away(false));
        p.run(&mut m, t0 + Duration::from_secs(7));
        assert_eq!(m.loaded.len(), 1);
        p.take(Cmd::Click(None));
        p.run(&mut m, t0 + Duration::from_secs(8));
        p.run(&mut m, t0 + Duration::from_secs(9));
        assert!(m.loaded.is_empty());
        // silent: a wave is loaded but nothing is played
        p.take(Cmd::Click(Some(0)));
        p.take(Cmd::Button(true));
        let before = m.said.iter().filter(|s| s.starts_with("knock")).count();
        p.run(&mut m, t0 + Duration::from_secs(10));
        assert_eq!(m.loaded.len(), 1);
        assert_eq!(m.said.iter().filter(|s| s.starts_with("knock")).count(), before);
    }

    #[test]
    fn a_held_buzz_goes_on() {
        let mut p = Player::new();
        let mut m = Book::default();
        let t0 = Instant::now();
        p.take(Cmd::Hold(Some((60, 20))));
        for k in 0..5 {
            p.run(&mut m, t0 + Duration::from_millis(k * 20));
        }
        assert_eq!(m.said.iter().filter(|s| s.starts_with("knock")).count(), 5);
        p.take(Cmd::Hold(None));
        p.run(&mut m, t0 + Duration::from_millis(120));
        p.run(&mut m, t0 + Duration::from_millis(600));
        assert!(m.loaded.is_empty());
    }
}
