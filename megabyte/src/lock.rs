//! The lock screen: the wallpaper gone dark, a large clock, and the password
//! of whoever locked it. unix_chkpwd checks it, the helper PAM itself uses.
use crate::edit::Field;
use crate::gfx::{corner, modern, text_width, Canvas, Rect};
use crate::keys::{Key, Sym, CTRL};
use crate::look::Look;
use crate::natives::MONTHS;
use crate::sys;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

pub struct Lock {
    field: Field,
    user: String,
    message: &'static str,
    since: Instant,
    checking: Option<Receiver<bool>>,
    /// After a wrong one: no new try before this.
    not_before: Instant,
    /// Who waits for it to be opened.
    reply: Option<UnixStream>,
    pub open: bool,
    blink: bool,
}

fn helper() -> Option<&'static str> {
    ["/usr/sbin/unix_chkpwd", "/sbin/unix_chkpwd"].into_iter().find(|p| Path::new(p).exists())
}

fn right(user: &str, password: &str) -> bool {
    // (nothing to check with: nobody is locked out)
    let Some(h) = helper() else { return true };
    let run = Command::new(h).args([user, "nullok"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut p) = run else { return false };
    if let Some(mut i) = p.stdin.take() {
        let _ = i.write_all(password.as_bytes()).and_then(|_| i.write_all(&[0]));
    }
    p.wait().is_ok_and(|s| s.success())
}

fn user() -> String {
    let id = Command::new("id").arg("-un").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if id.is_empty() { std::env::var("USER").unwrap_or_default() } else { id }
}

impl Lock {
    pub fn new(reply: Option<UnixStream>) -> Lock {
        let now = Instant::now();
        Lock { field: Field { hidden: true, ..Default::default() }, user: user(), message: "", since: now, checking: None, not_before: now, reply, open: false, blink: true }
    }

    pub fn key(&mut self, k: &Key) {
        if self.checking.is_some() || Instant::now() < self.not_before {
            return;
        }
        match k.sym {
            Sym::Enter => {
                let (tx, rx) = channel();
                let (u, p) = (self.user.clone(), self.field.get());
                self.checking = Some(rx);
                std::thread::spawn(move || tx.send(right(&u, &p)));
            }
            Sym::Esc => self.field = Field { hidden: true, ..Default::default() },
            Sym::Char(_) if k.mods & CTRL != 0 && k.sym != Sym::Char('u') => {}
            _ => {
                if self.field.text.len() < 200 || !matches!(k.sym, Sym::Char(_)) {
                    self.field.key(k);
                }
                self.message = "";
            }
        }
    }

    /// Whether it has to be drawn again.
    pub fn tick(&mut self) -> bool {
        if let Some(r) = self.checking.as_ref().and_then(|c| c.try_recv().ok()) {
            self.checking = None;
            self.field = Field { hidden: true, ..Default::default() };
            if r {
                self.open = true;
                if let Some(mut s) = self.reply.take() {
                    let _ = s.write_all(b"0\n");
                }
            } else {
                self.message = "That is not the password";
                self.since = Instant::now();
                self.not_before = Instant::now() + Duration::from_millis(1500);
            }
            return true;
        }
        if !self.message.is_empty() && self.since.elapsed() > Duration::from_secs(5) {
            self.message = "";
            return true;
        }
        let blink = sys::now().sec % 2 == 0;
        std::mem::replace(&mut self.blink, blink) != blink
    }

    pub fn draw(&self, c: &mut Canvas, wall: &Canvas, l: &Look, status: &[String; 5]) {
        let all = Rect::new(0, 0, c.w, c.h);
        c.blit(&wall.px, wall.w, wall.h, 0, 0);
        if modern() {
            return self.draw_modern(c, l, status);
        }
        c.shade(all, l.line, 120);
        // and darker still towards the bottom
        for i in 0..32 {
            let y = all.h / 2 + all.h * i / 64;
            c.shade(Rect::new(0, y, all.w, all.h / 2 + all.h * (i + 1) / 64 - y), l.line, i as u32 * 5);
        }
        let (white, dim) = (0xffffff, 0xd8d3e6);
        let t = sys::now();
        let n = (all.w / 130).clamp(4, 14);
        let hour = if crate::look::twelve() { (t.hour + 11) % 12 + 1 } else { t.hour };
        let time = format!("{:02}{}{:02}", hour, if self.blink { ":" } else { " " }, t.min);
        // (the colon keeps its room while it is away)
        let cw = |s: &str| text_width(s) * n + n;
        let wide = cw(&format!("{:02}", hour)) + cw(":") + cw(&format!("{:02}", t.min)) - n;
        let y = all.h * 15 / 100;
        let mut x = (all.w - wide) / 2;
        for ch in time.chars() {
            let w = if ch == ' ' { cw(":") } else { cw(&ch.to_string()) };
            c.text_big(x + n / 2, y + n / 2, &ch.to_string(), l.line, n);
            c.text_big(x, y, &ch.to_string(), white, n);
            x += w;
        }
        let day = format!("{}, {} {}", DAYS[t.weekday.clamp(0, 6) as usize], t.day, MONTHS[t.month.clamp(0, 11) as usize]);
        let y = y + 16 * n + 6;
        c.text_big((all.w - text_width(&day) * 2) / 2, y, &day, dim, 2);

        // who it is, and the password
        let k = Rect::new((all.w - 320) / 2, (all.h * 60 / 100).max(y + 50), 320, 168);
        c.shadow(k, corner(k), 6, l.line);
        c.chip_line(k, l.line, l.panel);
        let r = corner(k).max(2);
        c.fill(Rect::new(k.x + r, k.y + 2, k.w - 2 * r, 1), l.edge);
        crate::face::draw(c, Rect::new(k.x + 14, k.y + 14, 50, 50), &self.user, l);
        c.text_big(k.x + 74, k.y + 18, &crate::gfx::fit(&self.user, 110), l.text, 2);
        c.text(k.x + 75, k.y + 48, "Locked", l.dim);
        let f = Rect::new(k.x + 18, k.y + 78, k.w - 36, 32);
        self.field.draw(c, f, l, self.checking.is_none());
        if self.field.text.is_empty() {
            c.text(f.x + 14, f.y + 8, "Password", l.dim);
        }
        let (m, col) = if self.checking.is_some() { ("One moment…", l.dim) } else if self.message.is_empty() { ("Press Enter to unlock", l.dim) } else { (self.message, l.accent) };
        c.text_center(Rect::new(k.x, f.bottom() + 16, k.w, 18), m, col);
        let bat = status[1].trim_end_matches('+');
        if !bat.is_empty() {
            let s = format!("Battery {}{}", bat, if status[1].ends_with('+') { ", charging" } else { "" });
            c.text(all.w - text_width(&s) - 18, all.h - 30, &s, dim);
        }
    }

    /// A quiet one: the time at the lower left, the way in in the middle.
    fn draw_modern(&self, c: &mut Canvas, l: &Look, status: &[String; 5]) {
        let all = Rect::new(0, 0, c.w, c.h);
        c.shade(all, 0x07090c, 105);
        let t = sys::now();
        let hour = if crate::look::twelve() { (t.hour + 11) % 12 + 1 } else { t.hour };
        let n = (all.w / 260).clamp(2, 6);
        let y = all.h - 16 * n - 62;
        c.text_big(40, y, &format!("{:02}:{:02}", hour, t.min), 0xffffff, n);
        let day = format!("{}, {} {}", DAYS[t.weekday.clamp(0, 6) as usize], t.day, MONTHS[t.month.clamp(0, 11) as usize]);
        c.text(42, y + 16 * n + 6, &day, 0xe6eaf0);
        let (x, y) = (all.w / 2, (all.h - 260) / 2);
        crate::face::draw(c, Rect::new(x - 48, y, 96, 96), &self.user, l);
        let name = crate::gfx::fit(&self.user, 200);
        c.text_big(x - text_width(&name), y + 108, &name, 0xffffff, 2);
        let f = Rect::new(x - 140, y + 156, 280, 32);
        self.field.draw(c, f, l, self.checking.is_none());
        if self.field.text.is_empty() {
            c.text(f.x + 14, f.y + 8, "Password", l.dim);
        }
        let m = if self.checking.is_some() { "One moment…" } else if self.message.is_empty() { "Enter unlocks" } else { self.message };
        c.text_center(Rect::new(0, f.bottom() + 14, all.w, 18), m, 0xe6eaf0);
        let bat = status[1].trim_end_matches('+');
        if !bat.is_empty() {
            let s = format!("Battery {}{}", bat, if status[1].ends_with('+') { ", charging" } else { "" });
            c.text(all.w - text_width(&s) - 24, all.h - 40, &s, 0xe6eaf0);
        }
    }

    pub fn dump(&self) -> String {
        format!("[Locked] {}\n{}", self.user, self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::LOOKS;

    #[test]
    fn it_opens_when_the_check_says_so() {
        let mut k = Lock::new(None);
        for s in ["s", "ctrl+c", "x", "backspace"] {
            k.key(&Key::parse(s).unwrap());
        }
        assert_eq!(k.field.get(), "s");
        let (tx, rx) = channel();
        k.checking = Some(rx);
        k.tick();
        tx.send(false).unwrap();
        assert!(k.tick() && !k.open && !k.message.is_empty() && k.field.text.is_empty());
        // too soon for another one
        k.key(&Key::parse("a").unwrap());
        assert!(k.field.text.is_empty());
        for (w, h) in [(640, 400), (1920, 1080)] {
            k.draw(&mut Canvas::new(w, h), &Canvas::new(w, h), &LOOKS[0], &Default::default());
        }
        let (tx, rx) = channel();
        k.checking = Some(rx);
        tx.send(true).unwrap();
        assert!(k.tick() && k.open);
    }
}
