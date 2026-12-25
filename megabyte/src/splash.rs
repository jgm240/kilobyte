//! The picture while the computer starts: night turns to morning over hills of
//! pixels, blocks fall into place and become Megabyte's sign. It runs by
//! itself (`megabyte --splash`, as root) until the desktop takes the screen.
//!
//!   /run/megabyte-splash/on     it is running
//!   /run/megabyte-splash/done   made by the desktop: end, keep the picture
//!   /run/megabyte-splash/text   made by whoever needs the text console: end
//!                               and show it
use crate::console::Screen;
use crate::gfx::{mix, modern, set_modern, text_width, Canvas, Color, Rect, BAYER};
use crate::look::{hash, Look, LOOKS, MODERN};
use crate::sys;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};

const DIR: &str = "/run/megabyte-splash";
const KDSETMODE: u64 = 0x4B3A;
/// Longer than this, and whoever sits there should see what is wrong.
const PATIENCE: Duration = Duration::from_secs(100);

/// At least this many seconds of it are shown: until its name is there.
const SHOWN: f32 = 4.2;

const SIGN: [&str; 6] = ["##...##", "###.###", "#######", "##.#.##", "##...##", "##...##"];

/// The picture `t` seconds after the start. The same time gives the same
/// picture, so one that is started again goes on where the last one was.
pub fn frame(c: &mut Canvas, t: f32) {
    if modern() {
        return calm(c, t);
    }
    let l: &Look = &LOOKS[0];
    let (w, h) = (c.w, c.h);
    let all = c.all();
    c.set_clip(all);
    // the night, a little lighter with every second
    let dawn = (t / 9.0).clamp(0.0, 1.0);
    let ease = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    for y in 0..h {
        for x in 0..w {
            let v = y as f32 / h as f32 * 4.0 * (0.45 + 0.55 * ease(dawn));
            let dot = BAYER[(y >> 1 & 3) as usize][(x >> 1 & 3) as usize] as f32 / 16.0;
            let v = (v * 5.0 + dot).floor() / 5.0;
            let i = (v as usize).min(3);
            let p = mix(l.sky[i], l.sky[i + 1], ((v - i as f32).clamp(0.0, 1.0) * 256.0) as u32);
            c.px[(y * w + x) as usize] = mix(mix(p, 0x05040c, 150), p, (40.0 + 216.0 * ease(dawn)) as u32);
        }
    }
    for i in 0..90 {
        let (x, y) = ((hash(i, 1) % w.max(1) as u32) as i32, (hash(i, 2) % (h as u32 * 6 / 10).max(1)) as i32);
        let blink = ((t * (0.8 + (i % 5) as f32 * 0.35) + i as f32).sin() + 1.0) / 2.0;
        let a = (blink * 210.0 * (1.0 - 0.75 * dawn)) as u32;
        c.shade(Rect::new(x & !1, y & !1, 2, 2), l.glow, a);
    }
    // the sun comes up behind the hills
    let r = h * 17 / 100;
    let (sx, sy) = (w / 2, h * 97 / 100 - (h as f32 * 0.25 * ease(t / 7.0)) as i32);
    for y in -r..=r {
        let half = (((r * r - y * y) as f32).sqrt()) as i32 & !1;
        let cut = y > r / 6 && (y - r / 6) % (r / 5).max(3) < 1 + (y - r / 6) / 8;
        if !cut {
            c.fill(Rect::new(sx - half, sy + y, 2 * half, 1), l.glow);
        }
    }
    for k in 0..3 {
        let body = [l.hills[0], l.hills[1], l.hills[2]][k as usize];
        let body = mix(mix(body, 0x05040c, 120), body, (256.0 * ease(dawn)) as u32);
        for x in (0..w).step_by(2) {
            let u = x as f32 / h as f32 + k as f32 * 2.7;
            let wave = (u * (3.1 + k as f32)).sin() * 0.05 + (u * (7.3 - k as f32)).sin() * 0.025 + (u * 17.0).sin() * 0.008;
            let top = (h as f32 * (0.76 + 0.075 * k as f32 - wave)) as i32 & !1;
            c.fill(Rect::new(x, top, 2, h - top), body);
            c.fill(Rect::new(x, top, 2, 2), mix(body, l.sky[4], (110.0 * dawn) as u32));
        }
    }
    // the sign: its blocks fall one by one, from the bottom row up
    let n = (h / 26).max(4) & !1;
    let (x0, y0) = (w / 2 - n * 7 / 2, h * 27 / 100 - n * 3);
    let mut order = 0;
    let mut last = 0.0f32;
    for row in (0..6).rev() {
        for (col, _) in SIGN[row].chars().enumerate().filter(|(_, ch)| *ch == '#') {
            let start = 0.35 + order as f32 * 0.052 + (hash(col as i32, row as i32) % 100) as f32 * 0.001;
            order += 1;
            let fall = 0.5;
            last = last.max(start + fall);
            let f = ((t - start) / fall).clamp(0.0, 1.0);
            if f <= 0.0 {
                continue;
            }
            // (with a small hop where it lands)
            let hop = if t > start + fall { (1.0 - (t - start - fall) / 0.16).clamp(0.0, 1.0) } else { 0.0 };
            let y = y0 + row as i32 * n;
            let y = y - ((1.0 - f * f) * (y + n) as f32) as i32 - (hop * (1.0 - hop) * 4.0 * n as f32 * 0.22) as i32;
            let q = Rect::new(x0 + col as i32 * n, y, n, n);
            // a gleam runs over it now and then
            let gleam = ((t - last - 0.2).rem_euclid(3.2) * 9.0 - (col as f32 + row as f32 * 0.7)).abs();
            let base = if row > 2 { l.glow } else { l.accent };
            let face: Color = if t > last && gleam < 1.4 { mix(base, 0xffffff, ((1.4 - gleam) * 120.0) as u32) } else { base };
            c.fill(q.shift(n / 5, n / 5), mix(l.line, l.sky[1], 60));
            c.fill(q, mix(face, l.line, 110));
            c.fill(Rect::new(q.x, q.y, n - 1, n - 1), face);
            c.fill(Rect::new(q.x, q.y, n - 1, (n / 8).max(1)), mix(face, 0xffffff, 110));
            c.fill(Rect::new(q.x, q.y, (n / 8).max(1), n - 1), mix(face, 0xffffff, 60));
        }
    }
    // then its name, letter by letter
    let big = (h / 190).max(1);
    let name = "Megabyte";
    let wide = text_width(name) * big;
    let y = y0 + n * 6 + h / 28;
    let mut x = w / 2 - wide / 2;
    for (i, ch) in name.chars().enumerate() {
        let f = ease((t - last - 0.1 - i as f32 * 0.06) / 0.3);
        let s = ch.to_string();
        if f > 0.0 {
            let up = ((1.0 - f) * 10.0 * big as f32) as i32;
            c.text_big(x + big, y + up + big, &s, l.line, big);
            c.text_big(x, y + up, &s, mix(l.sky[1], 0xffffff, (f * 256.0) as u32), big);
        }
        x += text_width(&s) * big + big;
    }
    // and blocks that run while it is being got ready
    let k = (h / 90).max(3);
    let y = h * 91 / 100;
    for i in 0..9 {
        let p = (t * 7.0 - i as f32).rem_euclid(13.0);
        let glow = (1.0 - p / 4.0).clamp(0.0, 1.0) * ease((t - 1.0) / 0.6);
        let q = Rect::new(w / 2 + (i * 2 - 9) * k + k / 2, y, k, k);
        c.fill(q, mix(l.hills[0], l.accent, (glow * 256.0) as u32));
    }
}

/// The one of the modern style: the sign, its name, and a ring of dots.
fn calm(c: &mut Canvas, t: f32) {
    let l = &MODERN[1];
    let (w, h) = (c.w, c.h);
    c.set_clip(Rect::new(0, 0, w, h));
    let ease = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    for y in 0..h {
        let p = mix(0x0a0c10, l.sky[1], (y as f32 / h as f32 * 150.0) as u32);
        c.fill(Rect::new(0, y, w, 1), p);
    }
    let ground = c.get(w / 2, h * 38 / 100);
    let n = (h / 36).max(3);
    let (x0, y0) = (w / 2 - n * 7 / 2, h * 36 / 100 - n * 3);
    for (row, s) in SIGN.iter().enumerate() {
        for (col, _) in s.chars().enumerate().filter(|(_, ch)| *ch == '#') {
            let f = ease((t - 0.2 - (col + row) as f32 * 0.05) / 0.5);
            c.fill(Rect::new(x0 + col as i32 * n, y0 + row as i32 * n, n, n), mix(ground, 0xffffff, (f * 256.0) as u32));
        }
    }
    let big = (h / 260).max(1);
    let f = ease((t - 1.0) / 0.6);
    let name = "Megabyte";
    c.text_big(w / 2 - text_width(name) * big / 2, y0 + n * 6 + h / 22, name, mix(ground, 0xffffff, (f * 240.0) as u32), big);
    let r = (h / 26).max(6) as f32;
    let (x, y) = (w as f32 / 2.0, h as f32 * 0.76);
    for i in 0..5 {
        // each dot runs round, quick at the top and slow at the bottom
        let p = (t * 0.55 - i as f32 * 0.055).max(0.0);
        let k = p.fract();
        let a = (k + 0.12 * (k * std::f32::consts::TAU).sin()) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let s = (h / 130).max(2);
        let seen = ease((t - 0.8 - i as f32 * 0.1) / 0.3);
        c.round(Rect::new((x + r * a.cos()) as i32 - s / 2, (y + r * a.sin()) as i32 - s / 2, s, s), s / 2, mix(c.get(x as i32, y as i32), 0xffffff, (seen * 235.0) as u32));
    }
}

fn uptime() -> f32 {
    std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next()?.parse().ok()).unwrap_or(0.0)
}

/// Which screen there is: another driver may take it over while we run.
fn which() -> String {
    ["name", "virtual_size", "stride"].iter().map(|f| std::fs::read_to_string(format!("/sys/class/graphics/fb0/{}", f)).unwrap_or_default()).collect()
}

/// When this start's animation began, in seconds of uptime.
fn began() -> f32 {
    let f = Path::new(DIR).join("began");
    if let Some(t) = std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse().ok()) {
        return t;
    }
    let t = uptime();
    let _ = std::fs::write(f, format!("{:.2}\n", t));
    t
}

pub fn run() -> i32 {
    use std::os::unix::fs::PermissionsExt;
    let dir = Path::new(DIR);
    let _ = std::fs::create_dir_all(dir);
    // (the desktop, which is not root, may ask for the end)
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o1777));
    let (done, text, on) = (dir.join("done"), dir.join("text"), dir.join("on"));
    if done.exists() || text.exists() {
        return 0;
    }
    let Ok(tty) = sys::open_rw("/dev/tty1") else { return 1 };
    let Ok(signals) = sys::catch(&[sys::SIGTERM, sys::SIGINT, sys::SIGHUP]) else { return 1 };
    let _ = std::fs::remove_file(dir.join("again"));
    let _ = std::fs::write(&on, format!("{}\n", std::process::id()));
    set_modern(std::fs::read_to_string("/etc/kilobyte/splash").map_or(true, |t| t.trim() != "classic"));
    let start = began();
    let since = Instant::now();
    let mut screen: Option<Screen> = None;
    let mut seen = String::new();
    let (mut small, mut old) = (Canvas::new(1, 1), vec![]);
    let mut looked = Instant::now() - Duration::from_secs(9);
    let keep = loop {
        // (systemd and login put the console back to text now and then)
        let _ = sys::ioctl_int(tty.as_raw_fd(), KDSETMODE, 1);
        if looked.elapsed() > Duration::from_millis(250) {
            looked = Instant::now();
            // (a new driver clears the screen after it said that it is there:
            // all of the picture again now and then, not only what is new)
            old.clear();
            let now = which();
            if screen.is_none() || now != seen {
                drop(screen.take());
                seen = now;
                screen = Screen::open().ok();
                old.clear();
            }
        }
        if let Some(s) = &mut screen {
            // drawn at about 400 lines and shown as large as fits
            s.scale = (s.full().1 / 400).max(1);
            let (w, h) = s.size();
            if (small.w, small.h) != (w, h) {
                small = Canvas::new(w, h);
                old.clear();
            }
            frame(&mut small, uptime() - start);
            // only the lines that are new
            for y in (0..h).step_by(8) {
                let band = Rect::new(0, y, w, 8.min(h - y));
                let (a, b) = ((y * w) as usize, (band.bottom() * w) as usize);
                if old.len() != small.px.len() || old[a..b] != small.px[a..b] {
                    s.show(&small, band);
                }
            }
            old.clone_from(&small.px);
            s.flush();
        }
        if done.exists() {
            break true;
        }
        if text.exists() || since.elapsed() > PATIENCE {
            break false;
        }
        let mut fd = [sys::PollFd { fd: signals.as_raw_fd(), events: sys::POLLIN, revents: 0 }];
        if sys::wait_for(&mut fd, 45) {
            // told to end: from the start-up files (another one goes on), or for the text
            break dir.join("again").exists();
        }
    };
    drop(screen);
    if !keep {
        let _ = sys::ioctl_int(tty.as_raw_fd(), KDSETMODE, 0);
    }
    let _ = std::fs::remove_file(on);
    0
}

/// The desktop is here: the picture ends, and the screen is ours.
pub fn end() {
    let dir = Path::new(DIR);
    if dir.join("on").exists() {
        // (on a fast computer it would be gone before the sign is complete)
        let began: f32 = std::fs::read_to_string(dir.join("began")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0.0);
        let left = SHOWN - (uptime() - began);
        if left > 0.0 {
            std::thread::sleep(Duration::from_secs_f32(left.min(SHOWN)));
        }
        let _ = std::fs::write(dir.join("done"), "");
        let until = Instant::now() + Duration::from_millis(1500);
        while dir.join("on").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_drawn_at_any_time_and_size() {
        for (w, h) in [(1, 1), (640, 400), (1024, 480), (300, 700)] {
            for t in [0.0, 0.4, 1.7, 3.0, 9.0, 77.7] {
                frame(&mut Canvas::new(w, h), t);
            }
        }
        let (mut a, mut b) = (Canvas::new(320, 200), Canvas::new(320, 200));
        frame(&mut a, 2.0);
        frame(&mut b, 2.0);
        assert!(a.px == b.px);
        frame(&mut b, 3.0);
        assert!(a.px != b.px);
        set_modern(true);
        for (w, h) in [(1, 1), (640, 400), (300, 700)] {
            for t in [0.0, 0.4, 1.7, 77.7] {
                frame(&mut Canvas::new(w, h), t);
            }
        }
    }
}
