//! Calm: rain, the sea, a fire and more, mixed as one likes, to work, read or
//! fall asleep by. The sounds come from tones.rs (no recordings).
use crate::gfx::{mix, Canvas, Rect};
use crate::keys::{Key, Sym};
use crate::look::{config, Look};
use crate::natives::{button, Mouse, Native};
use crate::tones::{Nature, CALM};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

const N: usize = CALM.len();
/// Ready mixtures.
const MIXES: [(&str, [u32; N]); 5] = [
    ("Rainy day", [80, 0, 25, 0, 0, 0, 0, 45, 0, 0]),
    ("At the sea", [0, 85, 20, 0, 0, 0, 0, 0, 0, 0]),
    ("Campfire", [0, 0, 10, 85, 0, 55, 0, 0, 0, 0]),
    ("Morning", [0, 0, 10, 0, 60, 0, 75, 0, 0, 0]),
    ("Sleep", [0, 0, 0, 0, 0, 0, 0, 0, 45, 60]),
];
const STOPS: [(&str, u64); 4] = [("Go on", 0), ("15 min", 15), ("30 min", 30), ("1 hour", 60)];
const ROW: i32 = 33;

pub struct Calm {
    level: Arc<[AtomicU32; N]>,
    /// The thread that plays ends when this is set.
    end: Option<Arc<AtomicBool>>,
    silent: Arc<AtomicBool>,
    stop: usize,
    since: Instant,
    drag: Option<usize>,
    sel: usize,
    began: Instant,
}

fn file() -> std::path::PathBuf {
    config().join("megabyte/calm")
}

impl Calm {
    pub fn new() -> Calm {
        let kept: Vec<u32> = std::fs::read_to_string(file()).unwrap_or_default().split_whitespace().filter_map(|v| v.parse().ok()).collect();
        let level = Arc::new(std::array::from_fn(|i| AtomicU32::new(kept.get(i).copied().unwrap_or(MIXES[0].1[i]).min(100))));
        Calm { level, end: None, silent: Default::default(), stop: 0, since: Instant::now(), drag: None, sel: 0, began: Instant::now() }
    }
    fn plays(&self) -> bool {
        self.end.is_some()
    }
    fn go(&mut self) {
        if let Some(e) = self.end.take() {
            e.store(true, Relaxed);
            return;
        }
        self.since = Instant::now();
        let end = Arc::new(AtomicBool::new(false));
        self.silent.store(false, Relaxed);
        let (level, over, silent) = (self.level.clone(), end.clone(), self.silent.clone());
        self.end = Some(end);
        std::thread::spawn(move || {
            let rate = crate::voice::RATE.to_string();
            let p = Command::new("aplay").args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "1", "-r", &rate, "--buffer-time=400000", "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            let Ok(mut p) = p else { return silent.store(true, Relaxed) };
            let Some(mut to) = p.stdin.take() else { return };
            let (mut n, mut fade) = (Nature::default(), 1.0f32);
            loop {
                let want: [f32; N] = std::array::from_fn(|i| (level[i].load(Relaxed) as f32 / 100.0).powf(1.6));
                let mut d = Vec::with_capacity(4096);
                for _ in 0..2048 {
                    if over.load(Relaxed) {
                        fade = (fade - 1.0 / 11000.0).max(0.0);
                    }
                    d.extend(((n.next(&want) * fade * 24000.0) as i16).to_le_bytes());
                }
                if to.write_all(&d).is_err() {
                    silent.store(!over.load(Relaxed), Relaxed);
                    break;
                }
                if fade <= 0.0 {
                    break;
                }
            }
            drop(to);
            let _ = p.wait();
        });
    }
    fn set(&mut self, i: usize, v: i32) {
        self.level[i].store(v.clamp(0, 100) as u32, Relaxed);
    }
    fn keep(&self) {
        let _ = std::fs::create_dir_all(config().join("megabyte"));
        let _ = std::fs::write(file(), self.level.iter().map(|v| v.load(Relaxed).to_string()).collect::<Vec<_>>().join(" ") + "\n");
    }
    fn mixes(r: Rect, i: i32) -> Rect {
        let w = (r.w - 32 - 4 * 6) / 5;
        Rect::new(16 + i * (w + 6), 14, w, 30)
    }
    fn slider(r: Rect, i: i32) -> Rect {
        Rect::new(130, 62 + i * ROW, r.w - 130 - 66, 24)
    }
    fn stops(r: Rect, i: i32) -> Rect {
        Rect::new(r.w - 16 - (4 - i) * 74, r.h - 46, 70, 32)
    }
    const PLAY: Rect = Rect::new(16, 0, 110, 32);
    fn slide(&mut self, i: usize, x: i32, r: Rect) {
        let s = Calm::slider(r, i as i32);
        self.set(i, (x - s.x - 8) * 100 / (s.w - 16).max(1));
    }
}
impl Drop for Calm {
    fn drop(&mut self) {
        if let Some(e) = &self.end {
            e.store(true, Relaxed);
        }
    }
}

impl Native for Calm {
    fn title(&self) -> String {
        "Calm".into()
    }
    fn size(&self) -> (i32, i32) {
        (520, 62 + N as i32 * ROW + 62)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let now: [u32; N] = std::array::from_fn(|i| self.level[i].load(Relaxed));
        for (i, (t, v)) in MIXES.iter().enumerate() {
            button(c, Calm::mixes(r, i as i32).shift(r.x, r.y), t, l, *v == now);
        }
        let t = self.began.elapsed().as_secs_f32();
        for (i, (_, name)) in CALM.iter().enumerate() {
            let s = Calm::slider(r, i as i32).shift(r.x, r.y);
            let on = now[i] > 0;
            c.text(r.x + 18, s.y + 4, name, if i == self.sel { l.accent } else if on { l.text } else { l.dim });
            let k = Rect::new(s.x + 8, s.y + 9, s.w - 16, 6);
            c.round(k, 2, mix(l.panel, l.text, 70));
            let x = k.w * now[i] as i32 / 100;
            // (what sounds moves a little)
            for d in (0..x).step_by(4) {
                let up = if self.plays() { ((t * 3.0 + d as f32 * 0.09 + i as f32).sin() * 3.0) as i32 } else { 0 };
                c.fill(Rect::new(k.x + d, k.y + 1 + up, 3, 4), mix(l.accent, l.glow, (d * 256 / k.w.max(1)) as u32));
            }
            c.round(Rect::new(k.x + x - 8, k.y - 6, 18, 18), 8, if on { l.accent } else { mix(l.panel, l.text, 110) });
            c.text(s.right() + 10, s.y + 4, &format!("{}", now[i]), l.dim);
        }
        let p = Rect { y: r.h - 46, ..Calm::PLAY };
        button(c, p.shift(r.x, r.y), if self.plays() { "Stop" } else { "Play" }, l, true);
        for (i, (t, _)) in STOPS.iter().enumerate() {
            button(c, Calm::stops(r, i as i32).shift(r.x, r.y), t, l, i == self.stop);
        }
        if self.silent.load(Relaxed) {
            c.text_fit(r.x + 136, r.bottom() - 38, r.w - 450, "No sound card", l.dim);
        } else if self.plays() && self.stop > 0 {
            let left = (STOPS[self.stop].1 * 60).saturating_sub(self.since.elapsed().as_secs());
            c.text(r.x + 136, r.bottom() - 38, &format!("{}:{:02}", left / 60, left % 60), l.dim);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        let v = self.level[self.sel].load(Relaxed) as i32;
        match k.sym {
            Sym::Up => self.sel = self.sel.saturating_sub(1),
            Sym::Down | Sym::Tab => self.sel = (self.sel + 1).min(N - 1),
            Sym::Left => self.set(self.sel, v - 5),
            Sym::Right => self.set(self.sel, v + 5),
            Sym::Char(' ') | Sym::Enter => self.go(),
            _ => return false,
        }
        self.keep();
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Move => match self.drag {
                Some(i) => self.slide(i, x, r),
                None => return false,
            },
            Mouse::Up(_) => {
                if self.drag.take().is_some() {
                    self.keep();
                }
            }
            Mouse::Down(1) | Mouse::Double => {
                if let Some(i) = (0..N).find(|i| Calm::slider(r, *i as i32).contains(x, y)) {
                    (self.sel, self.drag) = (i, Some(i));
                    self.slide(i, x, r);
                } else if let Some(i) = (0..MIXES.len()).find(|i| Calm::mixes(r, *i as i32).contains(x, y)) {
                    (0..N).for_each(|k| self.set(k, MIXES[i].1[k] as i32));
                    self.keep();
                    if !self.plays() {
                        self.go();
                    }
                } else if let Some(i) = (0..STOPS.len()).find(|i| Calm::stops(r, *i as i32).contains(x, y)) {
                    (self.stop, self.since) = (i, Instant::now());
                } else if (Rect { y: r.h - 46, ..Calm::PLAY }).contains(x, y) {
                    self.go();
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.plays() && self.stop > 0 && self.since.elapsed() > Duration::from_secs(STOPS[self.stop].1 * 60) {
            self.go();
        }
        if self.silent.load(Relaxed) {
            self.end = None;
        }
        self.plays()
    }
    fn lively(&self) -> bool {
        self.plays()
    }
    fn dump(&self) -> String {
        self.level.iter().map(|v| v.load(Relaxed).to_string()).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_mixed_with_mouse_and_keys() {
        let mut c = Calm::new();
        let r = Rect::new(0, 0, 520, 454);
        c.draw(&mut Canvas::new(520, 454), r, &crate::look::LOOKS[0]);
        let s = Calm::slider(r, 3);
        c.mouse(Mouse::Down(1), s.right() - 8, s.y + 5, r);
        c.mouse(Mouse::Move, s.right() + 90, s.y + 5, r);
        c.mouse(Mouse::Up(1), 0, 0, r);
        assert_eq!(c.level[3].load(Relaxed), 100);
        c.key(&Key::parse("left").unwrap());
        assert_eq!(c.level[3].load(Relaxed), 95);
        assert!(!c.tick());
    }
}
