//! The sounds of the desktop: windows, messages, sticks and discs, the start and
//! the end, games. All of them made here, no recordings: each is a little tune
//! (or a noise), and every sound set plays it on another instrument.
use crate::games::Dice;
use crate::look::Settings;
use crate::voice::{fade, finish, put, rush, struck, Rng, DT, RATE};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const SETS: [(&str, &str); 6] = [("bells", "Bells"), ("wood", "Wood"), ("glass", "Glass"), ("harp", "Harp"), ("chip", "Old computer"), ("space", "Space")];

/// When (seconds), which note (half tones from A at 440 Hz), how long it may
/// sound, how loud.
type Notes = &'static [(f32, i32, f32, f32)];
pub struct Tune {
    pub id: &'static str,
    /// Which of the switches in Settings it hangs on.
    pub group: &'static str,
    notes: Notes,
    /// A noise with it: when, seconds, from and to (Hz), how loud.
    air: &'static [(f32, f32, f32, f32, f32)],
    loud: f32,
}
const fn tune(id: &'static str, group: &'static str, loud: f32, notes: Notes, air: &'static [(f32, f32, f32, f32, f32)]) -> Tune {
    Tune { id, group, notes, air, loud }
}

pub const TUNES: &[Tune] = &[
    // the computer
    tune("start", "snd_start", 0.5, &[(0.0, -21, 2.4, 0.7), (0.0, -9, 2.2, 0.5), (0.16, -2, 2.0, 0.6), (0.32, 3, 1.9, 0.65), (0.48, 7, 1.8, 0.7), (0.72, 10, 1.8, 0.75), (1.0, 15, 2.2, 0.9), (1.02, 7, 2.0, 0.4), (1.04, 3, 2.0, 0.35)], &[(0.0, 1.1, 300.0, 2600.0, 0.05)]),
    tune("shutdown", "snd_start", 0.45, &[(0.0, 15, 1.2, 0.8), (0.2, 10, 1.2, 0.7), (0.4, 7, 1.3, 0.65), (0.62, 3, 1.6, 0.6), (0.9, -9, 2.0, 0.7), (0.92, -2, 1.9, 0.4)], &[(0.7, 1.0, 1800.0, 200.0, 0.05)]),
    tune("restart", "snd_start", 0.42, &[(0.0, 10, 0.9, 0.7), (0.17, 3, 0.9, 0.6), (0.36, 10, 1.4, 0.8), (0.38, 15, 1.4, 0.5)], &[]),
    tune("login", "snd_start", 0.36, &[(0.0, 3, 0.8, 0.6), (0.12, 7, 0.9, 0.7), (0.24, 10, 1.2, 0.8), (0.26, 15, 1.2, 0.35)], &[]),
    tune("logout", "snd_start", 0.34, &[(0.0, 10, 0.8, 0.7), (0.13, 7, 0.9, 0.6), (0.27, 3, 1.3, 0.7)], &[]),
    tune("lock", "snd_start", 0.3, &[(0.0, 8, 0.25, 0.7), (0.09, 1, 0.6, 0.8)], &[(0.0, 0.03, 2600.0, 1600.0, 0.5)]),
    tune("unlock", "snd_start", 0.3, &[(0.0, 1, 0.25, 0.7), (0.09, 8, 0.6, 0.8)], &[(0.0, 0.03, 1600.0, 2600.0, 0.5)]),
    tune("wrong", "snd_start", 0.3, &[(0.0, -5, 0.3, 0.8), (0.15, -6, 0.5, 0.9)], &[]),
    // windows
    tune("open", "snd_windows", 0.15, &[(0.0, 7, 0.2, 0.6), (0.045, 14, 0.35, 0.7)], &[]),
    tune("close", "snd_windows", 0.14, &[(0.0, 14, 0.2, 0.6), (0.045, 7, 0.35, 0.7)], &[]),
    tune("down", "snd_windows", 0.13, &[(0.0, 12, 0.15, 0.5), (0.04, 7, 0.15, 0.5), (0.08, 2, 0.3, 0.6)], &[]),
    tune("up", "snd_windows", 0.13, &[(0.0, 2, 0.15, 0.5), (0.04, 7, 0.15, 0.5), (0.08, 12, 0.3, 0.6)], &[]),
    tune("large", "snd_windows", 0.13, &[(0.0, 2, 0.4, 0.5), (0.03, 9, 0.4, 0.5), (0.06, 14, 0.4, 0.5)], &[]),
    tune("small", "snd_windows", 0.13, &[(0.0, 14, 0.3, 0.5), (0.03, 9, 0.3, 0.5), (0.06, 2, 0.4, 0.5)], &[]),
    tune("snap", "snd_windows", 0.15, &[(0.0, 0, 0.12, 0.6)], &[(0.0, 0.02, 2200.0, 1200.0, 0.6)]),
    tune("space", "snd_windows", 0.13, &[(0.0, 4, 0.2, 0.5), (0.05, 9, 0.3, 0.6)], &[(0.0, 0.16, 700.0, 2400.0, 0.12)]),
    tune("menu", "snd_windows", 0.08, &[(0.0, 14, 0.12, 0.6)], &[]),
    tune("programs", "snd_windows", 0.12, &[(0.0, 2, 0.2, 0.5), (0.04, 9, 0.35, 0.6)], &[]),
    // messages
    tune("note", "chime", 0.2, &[(0.0, 12, 0.5, 0.7), (0.12, 17, 0.8, 0.8)], &[]),
    tune("important", "chime", 0.34, &[(0.0, 10, 0.4, 0.9), (0.16, 10, 0.4, 0.9), (0.34, 15, 0.9, 1.0)], &[]),
    tune("question", "chime", 0.22, &[(0.0, 5, 0.4, 0.7), (0.13, 12, 0.7, 0.8)], &[]),
    tune("error", "chime", 0.27, &[(0.0, 0, 0.4, 0.9), (0.02, -6, 0.5, 0.7)], &[]),
    tune("mail", "chime", 0.24, &[(0.0, 10, 0.4, 0.7), (0.1, 14, 0.4, 0.7), (0.2, 17, 0.4, 0.7), (0.34, 22, 0.9, 0.8)], &[]),
    tune("message", "chime", 0.22, &[(0.0, 17, 0.25, 0.7), (0.08, 12, 0.25, 0.6), (0.16, 19, 0.6, 0.8)], &[]),
    tune("done", "chime", 0.24, &[(0.0, 5, 0.4, 0.6), (0.09, 9, 0.4, 0.6), (0.18, 12, 0.5, 0.7), (0.3, 17, 1.0, 0.8)], &[]),
    tune("timer", "chime", 0.4, &[(0.0, 15, 0.3, 0.9), (0.14, 15, 0.3, 0.9), (0.28, 15, 0.3, 0.9), (0.7, 15, 0.3, 0.9), (0.84, 15, 0.3, 0.9), (0.98, 15, 0.6, 1.0)], &[]),
    // what is plugged in
    tune("plug", "snd_devices", 0.26, &[(0.0, 0, 0.3, 0.7), (0.11, 7, 0.7, 0.9)], &[(0.0, 0.025, 1500.0, 2500.0, 0.5)]),
    tune("unplug", "snd_devices", 0.24, &[(0.0, 7, 0.3, 0.8), (0.11, 0, 0.7, 0.8)], &[(0.0, 0.025, 2500.0, 1500.0, 0.5)]),
    tune("disc", "snd_devices", 0.24, &[(0.35, 3, 0.4, 0.6), (0.46, 10, 0.8, 0.8)], &[(0.0, 0.5, 300.0, 1800.0, 0.22)]),
    tune("power", "snd_devices", 0.24, &[(0.0, -2, 0.4, 0.7), (0.1, 5, 0.4, 0.7), (0.2, 10, 0.9, 0.9)], &[]),
    tune("battery", "snd_devices", 0.2, &[(0.0, 10, 0.4, 0.7), (0.12, 5, 0.7, 0.7)], &[]),
    tune("low", "snd_devices", 0.4, &[(0.0, 3, 0.4, 0.9), (0.2, -2, 0.4, 0.9), (0.4, -9, 0.9, 1.0)], &[]),
    tune("network", "snd_devices", 0.2, &[(0.0, 9, 0.3, 0.6), (0.09, 14, 0.3, 0.6), (0.18, 21, 0.7, 0.7)], &[]),
    // what one does
    tune("shot", "snd_acts", 0.32, &[], &[(0.0, 0.028, 3800.0, 1800.0, 1.0), (0.075, 0.04, 2400.0, 1100.0, 0.9)]),
    tune("trash", "snd_acts", 0.24, &[], &[(0.0, 0.05, 2600.0, 1700.0, 0.8), (0.06, 0.04, 3300.0, 2100.0, 0.7), (0.12, 0.05, 1900.0, 1300.0, 0.8), (0.2, 0.07, 900.0, 500.0, 0.6)]),
    tune("empty", "snd_acts", 0.3, &[], &[(0.0, 0.06, 2600.0, 1700.0, 0.7), (0.07, 0.05, 3400.0, 2000.0, 0.8), (0.14, 0.07, 1800.0, 1200.0, 0.9), (0.23, 0.05, 2900.0, 1900.0, 0.7), (0.3, 0.1, 1500.0, 700.0, 0.9), (0.42, 0.16, 700.0, 300.0, 0.7)]),
    tune("back", "snd_acts", 0.2, &[(0.0, 2, 0.2, 0.6), (0.06, 6, 0.2, 0.6), (0.12, 9, 0.5, 0.7)], &[]),
    tune("copy", "snd_acts", 0.1, &[(0.0, 14, 0.1, 0.6), (0.05, 14, 0.15, 0.5)], &[]),
    tune("volume", "snd_acts", 0.2, &[(0.0, 10, 0.2, 0.8)], &[]),
    tune("switch", "snd_acts", 0.12, &[(0.0, 9, 0.1, 0.7)], &[(0.0, 0.012, 2600.0, 1800.0, 0.5)]),
    // games
    tune("win", "snd_games", 0.32, &[(0.0, 3, 0.3, 0.7), (0.11, 7, 0.3, 0.7), (0.22, 10, 0.3, 0.7), (0.33, 15, 0.5, 0.9), (0.5, 10, 0.3, 0.6), (0.61, 15, 1.2, 1.0), (0.63, 19, 1.2, 0.5)], &[]),
    tune("lose", "snd_games", 0.28, &[(0.0, 3, 0.4, 0.8), (0.2, 2, 0.4, 0.8), (0.4, 1, 0.4, 0.8), (0.6, 0, 1.0, 0.9)], &[]),
    tune("move", "snd_games", 0.14, &[(0.0, 2, 0.1, 0.8)], &[(0.0, 0.012, 1500.0, 1000.0, 0.5)]),
    tune("point", "snd_games", 0.18, &[(0.0, 14, 0.15, 0.7), (0.06, 19, 0.35, 0.8)], &[]),
    tune("bump", "snd_games", 0.2, &[(0.0, -12, 0.2, 0.9)], &[(0.0, 0.03, 500.0, 250.0, 0.5)]),
    tune("deal", "snd_games", 0.16, &[], &[(0.0, 0.045, 3600.0, 2000.0, 0.9)]),
];

/// One note of an instrument.
fn note(set: &str, hz: f32, long: f32, r: &mut Rng) -> Vec<f32> {
    let n = (long * RATE as f32) as usize;
    // (low ones die away more slowly)
    let k = (440.0 / hz).powf(0.35);
    match set {
        "wood" => struck(&[(hz, 0.055 * k, 1.0), (hz * 3.93, 0.018 * k, 0.45), (hz * 9.2, 0.006, 0.2)], 0.03, 0.18, r),
        "glass" => struck(&[(hz * 2.0, (long * 0.24).min(0.5) * k, 0.8), (hz * 5.42, (long * 0.13).min(0.22), 0.3), (hz * 2.006, (long * 0.24).min(0.5) * k, 0.4), (hz * 8.9, 0.05, 0.12)], 0.0, 0.05, r),
        "chip" => {
            // a square wave that gets quieter in steps, as in a console of old
            let mut p = 0.0f32;
            let mut x: Vec<f32> = (0..n.min(RATE)).map(|i| {
                let t = i as f32 * DT;
                p = (p + hz * DT).fract();
                let level = ((1.0 - t / long.min(1.0)) * 8.0).ceil() / 8.0;
                (if p < 0.25 + 0.25 * (t < 0.03) as i32 as f32 { 0.6 } else { -0.6 }) * level.max(0.0)
            }).collect();
            fade(&mut x, 0.001, 0.004);
            x
        }
        "harp" => {
            // a string: what is in it goes round and round and gets duller
            let len = (RATE as f32 / hz) as usize;
            let mut s: Vec<f32> = (0..len.max(2)).map(|_| r.next()).collect();
            for _ in 0..2 {
                let last = s[s.len() - 1];
                s.iter_mut().fold(last, |a, v| { let old = *v; *v = (a + old) / 2.0; old });
            }
            let mean = s.iter().sum::<f32>() / s.len() as f32;
            s.iter_mut().for_each(|v| *v -= mean);
            let (len, keep) = (s.len(), 0.5f32.powf(1.0 / (hz * (long * 0.32).max(0.05))));
            let mut x: Vec<f32> = Vec::with_capacity(n);
            for i in 0..n {
                let j = i % len;
                x.push(s[j]);
                s[j] = (s[j] * 0.62 + s[(j + 1) % len] * 0.38) * keep;
            }
            fade(&mut x, 0.0005, 0.03);
            x
        }
        "space" => {
            // two voices that swim against each other, soft at both ends
            let n = ((long * 1.15 + 0.12) * RATE as f32) as usize;
            let (mut a, mut b) = (0.0f32, 0.0f32);
            let mut x: Vec<f32> = (0..n).map(|i| {
                let t = i as f32 * DT;
                let bend = 1.0 + 0.10 * (-t / 0.03).exp();
                a += std::f32::consts::TAU * hz * bend * DT;
                b += std::f32::consts::TAU * hz * 1.006 * bend * DT;
                ((a + 0.9 * (-t / 0.25).exp() * (a * 2.0).sin()).sin() + 0.8 * b.sin()) * (-t / (long * 0.38)).exp() * 0.5
            }).collect();
            fade(&mut x, 0.012, 0.06);
            x
        }
        _ => struck(&[(hz, (long * 0.22).min(0.6) * k, 1.0), (hz * 2.0, (long * 0.15).min(0.3), 0.28), (hz * 4.08, 0.07, 0.22), (hz * 6.3, 0.02, 0.1)], 0.0, 0.03, r),
    }
}

/// 16 bits, one channel; `volume` from 0 to 100.
pub fn sound(set: &str, id: &str, volume: i32) -> Vec<u8> {
    let Some(t) = TUNES.iter().find(|t| t.id == id) else { return vec![] };
    let mut r = Rng(Dice::new());
    let mut out = vec![];
    for (when, tone, long, loud) in t.notes {
        // (wood and glass sound best a little lower or not as high)
        let tone = tone + match set { "wood" => 5, "glass" => 0, "chip" => 0, "harp" => -5, _ => 0 };
        let x = note(set, 440.0 * 2f32.powf(tone as f32 / 12.0), *long, &mut r);
        put(&mut out, *when, &x, *loud);
    }
    for (when, long, from, to, loud) in t.air {
        const LOUD: &[(f32, f32)] = &[(0.0, 0.2), (0.12, 1.0), (1.0, 0.0)];
        // (the pitch moves in three steps: curves are for constants)
        let mut x = vec![];
        for k in 0..3 {
            let hz = from + (to - from) * k as f32 / 2.0;
            let mut y = rush(long * 0.5, LOUD, hz_of(hz), hz * 0.8, &mut r);
            y.iter_mut().for_each(|v| *v *= 3.0);
            put(&mut x, long * 0.25 * k as f32, &y, 1.0 - 0.2 * k as f32);
        }
        put(&mut out, *when, &x, *loud);
    }
    let room = match set { "chip" => 0.0, "space" | "glass" => 1.6, "wood" => 0.7, _ => 1.1 };
    finish(out, t.loud * volume.clamp(0, 100) as f32 / 100.0, room)
}
/// The nearest of a few steady pitches.
fn hz_of(hz: f32) -> &'static [(f32, f32)] {
    const STEPS: [&[(f32, f32)]; 9] = [&[(0.0, 250.0)], &[(0.0, 400.0)], &[(0.0, 650.0)], &[(0.0, 1000.0)], &[(0.0, 1450.0)], &[(0.0, 1950.0)], &[(0.0, 2500.0)], &[(0.0, 3100.0)], &[(0.0, 3800.0)]];
    STEPS.iter().min_by(|a, b| (a[0].1 - hz).abs().total_cmp(&(b[0].1 - hz).abs())).copied().unwrap_or(STEPS[0])
}

// --- when they are heard -----------------------------------------------------------------
struct How {
    set: String,
    volume: i32,
    groups: Vec<&'static str>,
    last: Option<(&'static str, Instant)>,
}
/// None until a desktop runs: tests and small helpers make no noise.
static HOW: Mutex<Option<How>> = Mutex::new(None);
pub const GROUPS: [&str; 6] = ["snd_start", "snd_windows", "chime", "snd_devices", "snd_acts", "snd_games"];

/// What Settings say about sounds.
pub fn listen(s: &Settings) {
    let get = |k: &str| s.get(k, crate::tune::usual(k));
    // (Kilobyte's own switch counts as well)
    let off = std::path::Path::new("/etc/kilobyte/sounds-off").exists() || crate::look::kilobyte_setting("sounds-off").is_some();
    let on = get("sounds") == "1" && !off;
    let groups = GROUPS.into_iter().filter(|g| on && get(g) == "1").collect();
    if let Ok(mut h) = HOW.lock() {
        *h = Some(How { set: get("sound_set"), volume: get("sound_loud").parse().unwrap_or(70), groups, last: None });
    }
}

/// Make this sound, if it is wanted.
pub fn play(id: &'static str) {
    static BUSY: AtomicUsize = AtomicUsize::new(0);
    crate::haptic::feel(id);
    let Ok(mut h) = HOW.lock() else { return };
    let Some(h) = h.as_mut() else { return };
    let Some(t) = TUNES.iter().find(|t| t.id == id) else { return };
    // (one thing often brings another: a window that closes shows the next one)
    let soon = h.last.is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(if t.group == "snd_windows" { 160 } else { 30 }));
    if soon || !h.groups.contains(&t.group) || BUSY.load(Relaxed) > 3 {
        return;
    }
    h.last = Some((t.id, Instant::now()));
    let (set, volume) = (h.set.clone(), h.volume);
    BUSY.fetch_add(1, Relaxed);
    std::thread::spawn(move || {
        crate::more::hear(&sound(&set, id, volume));
        BUSY.fetch_sub(1, Relaxed);
    });
}

/// `megabyte --sound NAME`: the start and the end, when no desktop is there. It
/// comes back when it was heard.
pub fn alone(id: &str) -> i32 {
    let s = Settings::load();
    listen(&s);
    let Some(t) = TUNES.iter().find(|t| t.id == id) else {
        eprintln!("sounds: {}", TUNES.iter().map(|t| t.id).collect::<Vec<_>>().join(" "));
        return 2;
    };
    let how = HOW.lock().ok().and_then(|h| h.as_ref().filter(|h| h.groups.contains(&t.group)).map(|h| (h.set.clone(), h.volume)));
    if let Some((set, volume)) = how {
        crate::more::hear(&sound(&set, id, volume));
    }
    0
}

// --- sounds to rest by --------------------------------------------------------------------
/// What can be mixed in the program Calm.
pub const CALM: [(&str, &str); 10] = [("rain", "Rain"), ("sea", "Sea"), ("wind", "Wind"), ("fire", "Fire"), ("brook", "Brook"), ("night", "Crickets"), ("birds", "Birds"), ("storm", "Thunder"), ("train", "Night train"), ("hum", "Soft hum")];

/// All of them at once, each as loud as it is wanted.
pub struct Nature {
    r: Rng,
    t: f64,
    low: [f32; 24],
    /// Things that sound for a while: which, since when, how high, how loud.
    now: Vec<(usize, f64, f32, f32)>,
    level: [f32; CALM.len()],
}
impl Default for Nature {
    fn default() -> Self {
        Nature { r: Rng(Dice::new()), t: 0.0, low: [0.0; 24], now: vec![], level: [0.0; CALM.len()] }
    }
}
impl Nature {
    fn lp(&mut self, i: usize, x: f32, hz: f32) -> f32 {
        let k = 1.0 - (-std::f32::consts::TAU * hz * DT).exp();
        self.low[i] += (x - self.low[i]) * k;
        self.low[i]
    }
    /// How far a slow, never quite regular swell is: 0 to 1.
    fn swell(&self, every: f64, off: f64) -> f32 {
        let t = self.t / every + off;
        let v = (t * std::f64::consts::TAU).sin() * 0.6 + (t * std::f64::consts::TAU * 0.618).sin() * 0.4;
        (v * 0.5 + 0.5) as f32
    }
    pub fn next(&mut self, want: &[f32; CALM.len()]) -> f32 {
        let dt = 1.0 / RATE as f64;
        self.t += dt;
        for i in 0..CALM.len() {
            self.level[i] += (want[i] - self.level[i]) * 0.00015;
        }
        let v = self.level;
        let (w, w2) = (self.r.next(), self.r.next());
        let mut y = 0.0;
        let chance = |r: &mut Rng, a_second: f32| (r.next() * 0.5 + 0.5) < a_second * DT;
        if v[0] > 0.001 {
            // rain: a bright rustle and single drops
            let hiss = w - self.lp(0, w, 900.0);
            let hiss = self.lp(1, hiss, 6500.0);
            if chance(&mut self.r, 26.0) {
                let (a, b) = (self.r.next().abs(), self.r.next().abs());
                self.now.push((0, self.t, 1400.0 + 2600.0 * a, 0.05 + 0.10 * b));
            }
            y += v[0] * hiss * 0.20 * (0.85 + 0.3 * self.swell(13.0, 0.2));
        }
        if v[1] > 0.001 {
            // the sea: waves that come in, break and run back
            let s = self.swell(9.0, 0.0);
            let brown = self.lp(2, w, 260.0);
            let foam = w2 - self.lp(3, w2, 700.0 + 1500.0 * s);
            y += v[1] * (brown * 1.7 * (0.35 + s) + foam * 0.20 * s * s * s);
        }
        if v[2] > 0.001 {
            let s = self.swell(7.0, 0.4) * 0.6 + self.swell(2.9, 0.1) * 0.4;
            let a = self.lp(4, w, 260.0 + 620.0 * s);
            let b = self.lp(5, a, 260.0 + 620.0 * s);
            y += v[2] * (b - self.lp(6, b, 110.0)) * (0.5 + 2.6 * s * s);
        }
        if v[3] > 0.001 {
            let brown = self.lp(7, w, 130.0);
            if chance(&mut self.r, 9.0) {
                let (a, b) = (self.r.next().abs(), self.r.next().abs());
                self.now.push((3, self.t, 900.0 + 3800.0 * a, 0.10 + 0.5 * b * b * b));
            }
            y += v[3] * brown * 1.5 * (0.7 + 0.5 * self.swell(1.7, 0.3));
        }
        if v[4] > 0.001 {
            // a brook: bubbles, many and small
            let base = self.lp(8, w, 1500.0);
            if chance(&mut self.r, 46.0) {
                let (a, b) = (self.r.next().abs(), self.r.next().abs());
                self.now.push((4, self.t, 380.0 + 1100.0 * a * a, 0.03 + 0.09 * b));
            }
            y += v[4] * (base - self.lp(9, base, 420.0)) * 0.16;
        }
        if v[5] > 0.001 {
            // crickets: three of them, each with its own beat
            for (k, (hz, beat, off)) in [(4150.0f64, 0.92, 0.0), (4480.0, 1.13, 0.37), (3890.0, 1.31, 0.71)].into_iter().enumerate() {
                let p = (self.t / beat + off).fract();
                if p < 0.36 {
                    let trill = ((p / 0.36 * 9.0).fract() * std::f64::consts::PI).sin().max(0.0);
                    y += v[5] * ((self.t * hz * std::f64::consts::TAU).sin() * trill * trill * [0.055, 0.035, 0.02][k]) as f32;
                }
            }
            y += v[5] * self.lp(10, w, 300.0) * 0.10;
        }
        if v[6] > 0.001 && chance(&mut self.r, 1.15) {
            let (a, b) = (self.r.next().abs(), self.r.next().abs());
            self.now.push((6 + 100 * (1 + (a * 3.99) as usize), self.t, 2100.0 + 2300.0 * b, 0.05 + 0.07 * a));
        }
        if v[7] > 0.001 {
            if chance(&mut self.r, 0.07) {
                let a = self.r.next().abs();
                self.now.push((7, self.t, 60.0 + 70.0 * a, 0.7 + 0.5 * a));
            }
            y += v[7] * self.lp(11, w, 220.0) * 0.25;
        }
        if v[8] > 0.001 {
            // the wheels over the joints of the rails: two and two
            let p = (self.t % 1.5) as f32;
            let knock = [0.0f32, 0.13, 0.62, 0.75].iter().map(|a| if p > *a { (-(p - a) / 0.035).exp() } else { 0.0 }).sum::<f32>();
            let roll = self.lp(12, w, 170.0);
            y += v[8] * (roll * 1.5 + self.lp(13, w2, 420.0) * knock * 1.7);
        }
        if v[9] > 0.001 {
            let a = self.lp(14, w, 200.0);
            y += v[9] * self.lp(15, a, 260.0) * 2.0;
        }
        // single things
        let (t, mut add) = (self.t, 0.0);
        let mut thunder = 0.0f32;
        self.now.retain(|(what, since, hz, loud)| {
            let a = (t - since) as f32;
            let tone = |hz: f32| (a * hz * std::f32::consts::TAU).sin();
            match what % 100 {
                0 => { add += v[0] * tone(*hz) * (-a / 0.006).exp() * loud; a < 0.05 }
                3 => { add += v[3] * w * (-a / 0.004).exp() * loud * (0.5 + hz / 6000.0); a < 0.04 }
                4 => { add += v[4] * tone(hz * (1.0 + a * 6.0)) * (a / 0.004).min(1.0) * (-a / 0.022).exp() * loud; a < 0.16 }
                6 => {
                    // four songs
                    let (long, f) = match what / 100 {
                        1 => (0.9, hz * (1.0 + 0.12 * (a * 60.0).sin())),
                        2 => (0.36, hz * (1.25 - a * 0.9)),
                        3 => (0.8, if (a * 5.0) as i32 % 2 == 0 { *hz } else { hz * 0.79 }),
                        _ => (0.55, hz * (0.85 + a * 0.6)),
                    };
                    let beat = match what / 100 { 1 => 1.0, 2 => 1.0, 3 => ((a * 5.0).fract() * 3.14).sin(), _ => ((a * 11.0).fract() * 3.14).sin() };
                    add += v[6] * (a * f * std::f32::consts::TAU).sin() * beat * (a * 3.14 / long).sin().max(0.0) * loud;
                    a < long
                }
                _ => {
                    thunder += loud * (a / 0.25).min(1.0) * (-a / 1.9).exp() * (0.6 + 0.4 * (a * 7.0 + hz).sin() * (a * 3.1).sin());
                    a < 9.0
                }
            }
        });
        if thunder > 0.0 {
            y += v[7] * self.lp(16, w2, 95.0) * thunder * 5.0;
        }
        let y = y + add;
        (y * 1.1).tanh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_in_every_set() {
        for (set, _) in SETS {
            for t in TUNES {
                let d = sound(set, t.id, 100);
                let x: Vec<f32> = d.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                let peak = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                let long = x.len() as f32 / RATE as f32;
                assert!((t.loud * 0.8..t.loud * 1.1 + 0.02).contains(&peak), "{} {}: {}", set, t.id, peak);
                assert!((0.1..5.0).contains(&long), "{} {}: {} s", set, t.id, long);
                assert!(x[x.len() - 1].abs() < 0.01, "{} {}", set, t.id);
                assert!(GROUPS.contains(&t.group), "{}", t.id);
            }
        }
        assert!(sound("bells", "no such", 100).is_empty());
        for g in GROUPS.into_iter().chain(["sounds", "sound_set", "sound_loud"]) {
            assert!(!crate::tune::usual(g).is_empty(), "{}", g);
        }
    }

    #[test]
    fn nature_is_neither_silent_nor_too_loud() {
        for i in 0..CALM.len() {
            let (mut n, mut want) = (Nature::default(), [0.0; CALM.len()]);
            want[i] = 1.0;
            let x: Vec<f32> = (0..RATE * 12).map(|_| n.next(&want)).collect();
            let late = &x[RATE * 2..];
            let power = (late.iter().map(|v| v * v).sum::<f32>() / late.len() as f32).sqrt();
            // (thunder may take its time)
            assert!(power > if i == 7 { 0.0005 } else { 0.003 } && power < 0.4 && late.iter().all(|v| v.is_finite()), "{}: {}", CALM[i].0, power);
        }
    }
}
