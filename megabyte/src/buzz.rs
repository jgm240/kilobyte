//! The program Haptics: taps and buzzes on the trackpad of a Mac. It plays the
//! patterns that come with it and those one writes oneself, draws each one as
//! knocks in time, and has a pad that buzzes while the mouse button is held
//! (higher is stronger, further right quicker). See haptic.rs.
use crate::edit::Field;
use crate::gfx::{mix, Canvas, Rect};
use crate::haptic::{self, Pulse, Wave};
use crate::keys::{Key, Sym, CTRL};
use crate::look::{Look, Settings};
use crate::natives::{button, well, Ask, Mouse, Native};
use std::time::Instant;

const LIST_W: i32 = 220;
const ROW: i32 = 26;
/// Buzz speeds: a knock every so many milliseconds.
pub const RATES: [(&str, &str); 3] = [("40", "Slow"), ("25", "Normal"), ("15", "Fast")];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Focus {
    Name,
    Pattern,
}

pub struct Haptics {
    own: Vec<(String, String)>,
    /// Which one is chosen: in the list of those that come with it (false) or one's own.
    sel: (bool, usize),
    name: Field,
    pattern: Field,
    focus: Focus,
    said: String,
    /// What is played, since when, how long.
    playing: Option<(Vec<Pulse>, Instant, u32)>,
    strength: u8,
    every: u32,
    /// The pad is held: where.
    pad: Option<(i32, i32)>,
    top: i32,
    there: bool,
    asks: Vec<Ask>,
    spots: Spots,
}

/// Where things were drawn last.
#[derive(Default)]
struct Spots {
    list: Rect,
    name: Rect,
    pattern: Rect,
    picture: Rect,
    buttons: Vec<(Rect, &'static str)>,
    strength: Rect,
    rates: Vec<Rect>,
    pad: Rect,
}

impl Haptics {
    pub fn new(s: &Settings) -> Haptics {
        let get = |k: &str| s.get(k, crate::tune::usual(k));
        let mut h = Haptics {
            own: haptic::own(),
            sel: (false, 0),
            name: Field::default(),
            pattern: Field::default(),
            focus: Focus::Pattern,
            said: String::new(),
            playing: None,
            strength: get("haptic_strength").parse().unwrap_or(80),
            every: get("haptic_rate").parse().unwrap_or(25),
            pad: None,
            top: 0,
            there: haptic::present(),
            asks: vec![],
            spots: Spots::default(),
        };
        h.choose(false, 0);
        h
    }

    fn rows(&self) -> Vec<(bool, usize, String)> {
        let mut v: Vec<(bool, usize, String)> = haptic::BUILT_IN.iter().enumerate().map(|(i, (n, _))| (false, i, n.to_string())).collect();
        v.extend(self.own.iter().enumerate().map(|(i, (n, _))| (true, i, n.clone())));
        v
    }

    fn choose(&mut self, own: bool, i: usize) {
        let (n, p) = if own {
            match self.own.get(i) {
                Some((n, p)) => (n.clone(), p.clone()),
                None => return,
            }
        } else {
            let (n, p) = haptic::BUILT_IN[i.min(haptic::BUILT_IN.len() - 1)];
            (n.to_string(), p.to_string())
        };
        self.sel = (own, i);
        self.name = Field::new(&n);
        self.pattern = Field::new(&p);
        self.name.all = false;
        self.pattern.all = false;
        self.said.clear();
    }

    /// The pattern of the field, as knocks.
    fn pulses(&self) -> Result<(Vec<Pulse>, u32), String> {
        let v = haptic::parse(&self.pattern.get())?;
        Ok((haptic::pulses(&v, self.strength, self.every), haptic::length(&v)))
    }

    fn play(&mut self) {
        match self.pulses() {
            Ok((p, len)) => {
                if self.there {
                    let _ = haptic::play(&self.pattern.get());
                }
                self.said = if self.there { format!("{:.1} seconds", len as f32 / 1000.0) } else { "(only to look at: there is no trackpad here to feel it)".into() };
                self.playing = Some((p, Instant::now(), len));
            }
            Err(e) => self.said = e,
        }
    }

    fn stop(&mut self) {
        haptic::stop();
        self.playing = None;
    }

    fn save(&mut self) {
        if let Err(e) = haptic::parse(&self.pattern.get()) {
            self.said = e;
            return;
        }
        let mut name = self.name.get().trim().replace('=', "-");
        if name.is_empty() {
            name = "Mine".into();
        }
        // (the names of those that come with it stay theirs)
        if haptic::BUILT_IN.iter().any(|(n, _)| *n == name) {
            name = format!("{} (mine)", name);
        }
        let p = self.pattern.get().trim().to_string();
        match self.own.iter().position(|(n, _)| *n == name) {
            Some(i) => self.own[i].1 = p,
            None => self.own.push((name.clone(), p)),
        }
        self.said = match haptic::keep_own(&self.own) {
            Ok(()) => format!("Kept as \"{}\"", name),
            Err(e) => format!("Not kept: {}", e),
        };
        let i = self.own.iter().position(|(n, _)| *n == name).unwrap_or(0);
        let said = std::mem::take(&mut self.said);
        self.choose(true, i);
        self.said = said;
    }

    fn delete(&mut self) {
        let (own, i) = self.sel;
        if !own || i >= self.own.len() {
            self.said = "Only your own can be deleted".into();
            return;
        }
        let (n, _) = self.own.remove(i);
        let _ = haptic::keep_own(&self.own);
        if self.own.is_empty() {
            self.choose(false, 0);
        } else {
            self.choose(true, i.min(self.own.len() - 1));
        }
        self.said = format!("\"{}\" is gone", n);
    }

    fn step(&mut self, by: i32) {
        let rows = self.rows();
        let at = rows.iter().position(|(o, i, _)| (*o, *i) == self.sel).unwrap_or(0) as i32;
        let n = (at + by).clamp(0, rows.len() as i32 - 1) as usize;
        let (o, i, _) = rows[n];
        self.choose(o, i);
    }

    fn set_strength(&mut self, x: i32) {
        let r = self.spots.strength;
        let n = (10 + (x - r.x) * 90 / r.w.max(1)).clamp(10, 100);
        let n = ((n + 5) / 10 * 10) as u8;
        if n != self.strength {
            self.strength = n;
            self.asks.push(Ask::Set("haptic_strength", n.to_string()));
        }
    }

    /// The pad: strength from below (10) to the top (100), a knock every 60
    /// ms at the left to every 10 at the right.
    fn pad_buzz(&self, x: i32, y: i32) -> (u8, u32) {
        let r = self.spots.pad;
        let s = 100 - (y - r.y).clamp(0, r.h) * 90 / r.h.max(1);
        let every = 60 - (x - r.x).clamp(0, r.w) * 50 / r.w.max(1);
        (s as u8, every as u32)
    }
}

/// The knocks as bars in time: a deep click is wide, a release pale.
pub fn picture(c: &mut Canvas, r: Rect, p: &[Pulse], len: u32, at: Option<u32>, l: &Look) {
    well(c, r, l);
    let i = r.inset(6);
    let len = len.max(1) as i64;
    let base = i.bottom() - 14;
    c.fill(Rect::new(i.x, base, i.w, 1), mix(l.well, l.dim, 90));
    for q in p {
        let x = i.x + (q.at as i64 * (i.w - 4) as i64 / len) as i32;
        let h = (q.strength as i32 * (base - i.y - 2) / 100).max(2);
        let (w, col) = match q.wave {
            Wave::Press => (2, l.accent),
            Wave::Release => (2, mix(l.accent, l.well, 120)),
            Wave::Deep => (5, mix(l.accent, l.text, 120)),
        };
        c.fill(Rect::new(x, base - h, w, h), col);
    }
    // seconds below
    let secs = len as f32 / 1000.0;
    let mark = if secs > 20.0 { 5.0 } else if secs > 6.0 { 2.0 } else if secs > 1.5 { 0.5 } else { 0.1 };
    let mut t = 0.0f32;
    let mut n = 0;
    while t <= secs + 0.0001 && n < 60 {
        let x = i.x + (t * 1000.0 / len as f32 * (i.w - 4) as f32) as i32;
        c.fill(Rect::new(x, base + 1, 1, 3), l.dim);
        if n % 2 == 0 {
            c.text(x + 2, base + 1, &format!("{}", (t * 10.0).round() / 10.0), mix(l.dim, l.well, 60));
        }
        t += mark;
        n += 1;
    }
    if let Some(at) = at {
        let x = i.x + (at as i64 * (i.w - 4) as i64 / len) as i32;
        c.fill(Rect::new(x, i.y, 1, base - i.y), l.text);
    }
}

impl Native for Haptics {
    fn title(&self) -> String {
        "Haptics".into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 560)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        self.spots.buttons.clear();
        self.spots.rates.clear();
        // the list
        let list = Rect::new(r.x, r.y, LIST_W, r.h);
        self.spots.list = list;
        c.fill(list, mix(l.panel, l.well, 120));
        c.fill(Rect::new(list.right(), r.y, 1, r.h), l.line);
        let old = c.push_clip(list);
        let mut y = r.y + 8 - self.top;
        let mut own_head = false;
        for (o, i, n) in self.rows() {
            if o && !own_head {
                own_head = true;
                y += 6;
                c.text(list.x + 12, y + 5, "Yours", l.dim);
                y += ROW;
            }
            let row = Rect::new(list.x + 6, y, LIST_W - 12, ROW - 2);
            if (o, i) == self.sel {
                c.chip(row, l.accent);
            }
            c.text_fit(row.x + 8, row.y + 5, row.w - 12, &n, if (o, i) == self.sel { l.on_accent } else { l.text });
            y += ROW;
        }
        if !own_head {
            c.text(list.x + 12, y + 11, "Yours: write one", l.dim);
            c.text(list.x + 12, y + 29, "and press Keep", l.dim);
        }
        c.set_clip(old);

        // the chosen one
        let x = list.right() + 16;
        let w = r.right() - 16 - x;
        let mut y = r.y + 12;
        if !self.there {
            let b = Rect::new(x, y, w, 40);
            c.chip(b, mix(l.panel, l.accent, 40));
            c.text_fit(b.x + 10, b.y + 4, b.w - 20, "This computer has no trackpad that can be felt like this.", l.text);
            c.text_fit(b.x + 10, b.y + 21, b.w - 20, "Macs with a Force Touch trackpad have one. Here you can write and look.", l.dim);
            y += 50;
        }
        c.text(x, y + 7, "Name", l.dim);
        self.spots.name = Rect::new(x + 70, y, w - 70, 28);
        self.name.draw(c, self.spots.name, l, self.focus == Focus::Name);
        y += 36;
        c.text(x, y + 7, "Pattern", l.dim);
        self.spots.pattern = Rect::new(x + 70, y, w - 70, 28);
        self.pattern.draw(c, self.spots.pattern, l, self.focus == Focus::Pattern);
        y += 36;
        let pic = Rect::new(x, y, w, 110);
        self.spots.picture = pic;
        match self.pulses() {
            Ok((p, len)) => {
                let at = self.playing.as_ref().map(|(_, t, _)| t.elapsed().as_millis() as u32).filter(|a| *a <= len);
                picture(c, pic, &p, len, at, l);
            }
            Err(e) => {
                well(c, pic, l);
                c.text_fit(pic.x + 12, pic.y + 46, pic.w - 24, &e, l.dim);
            }
        }
        y += 118;
        c.text_fit(x, y, w, &self.said, l.dim);
        y += 22;
        let mut bx = x;
        for (label, id, on) in [("Play", "play", true), ("Stop", "stop", false), ("Keep", "keep", false), ("Delete", "delete", false)] {
            if id == "delete" && !self.sel.0 {
                continue;
            }
            let b = Rect::new(bx, y, 96, 30);
            button(c, b, label, l, on);
            self.spots.buttons.push((b, id));
            bx += 104;
        }
        y += 44;
        // how strong, how quick
        c.text(x, y + 7, "Strength", l.dim);
        let s = Rect::new(x + 76, y + 4, (w - 76 - 52 - 44 - 3 * 64).clamp(80, 200), 22);
        self.spots.strength = s;
        well(c, s, l);
        let part = (self.strength as i32 - 10) * (s.w - 8) / 90;
        c.fill(Rect::new(s.x + 4, s.y + 4, part.max(2), s.h - 8), l.accent);
        c.text(s.right() + 8, y + 7, &format!("{}%", self.strength), l.text);
        let mut rx = s.right() + 52;
        c.text(rx, y + 7, "Buzz", l.dim);
        rx += 42;
        for (v, n) in RATES {
            let b = Rect::new(rx, y + 2, 60, 26);
            button(c, b, n, l, self.every.to_string() == v);
            self.spots.rates.push(b);
            rx += 64;
        }
        y += 40;
        // the pad
        let pad = Rect::new(x, y, w, (r.bottom() - 40 - y).max(40));
        self.spots.pad = pad;
        let face = if self.pad.is_some() { mix(l.well, l.accent, 70) } else { l.well };
        c.chip(pad, mix(face, l.text, 40));
        c.chip_in(pad, 1, face);
        match self.pad {
            Some((px, py)) => {
                let (s, every) = self.pad_buzz(px, py);
                let d = 10 + s as i32 / 5;
                c.round(Rect::new(px - d, py - d, 2 * d, 2 * d), d, l.accent);
                c.text_center(Rect::new(pad.x, pad.bottom() - 22, pad.w, 18), &format!("{}%, a knock every {} ms", s, every), l.text);
            }
            None => {
                c.text_center(Rect::new(pad.x, pad.y + pad.h / 2 - 18, pad.w, 18), "Hold the mouse button here and move:", l.dim);
                c.text_center(Rect::new(pad.x, pad.y + pad.h / 2, pad.w, 18), "higher is stronger, further right is quicker", l.dim);
            }
        }
        c.text_fit(x, r.bottom() - 28, w, "tap, soft, deep [%]  ·  wait MS  ·  buzz MS [%]  ·  ramp MS FROM TO  ·  3x[ … ]", mix(l.dim, l.panel, 60));
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter => self.play(),
            Sym::Esc => self.stop(),
            Sym::Tab => self.focus = if self.focus == Focus::Name { Focus::Pattern } else { Focus::Name },
            Sym::Char('s') if k.mods & CTRL != 0 => self.save(),
            Sym::Up if k.mods & CTRL != 0 => self.step(-1),
            Sym::Down if k.mods & CTRL != 0 => self.step(1),
            Sym::PageUp => self.step(-1),
            Sym::PageDown => self.step(1),
            _ => {
                let f = if self.focus == Focus::Name { &mut self.name } else { &mut self.pattern };
                if !f.key(k) {
                    return false;
                }
                self.said.clear();
            }
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        // (the spots are where they were drawn: from the window's top left)
        let (x, y) = (x + self.spots.list.x, y + self.spots.list.y);
        let _ = r;
        match m {
            Mouse::Down(1) | Mouse::Double => {
                if self.spots.list.contains(x, y) {
                    let mut yy = self.spots.list.y + 8 - self.top;
                    let mut own_head = false;
                    for (o, i, _) in self.rows() {
                        if o && !own_head {
                            own_head = true;
                            yy += 6 + ROW;
                        }
                        if y >= yy && y < yy + ROW {
                            self.choose(o, i);
                            if m == Mouse::Double {
                                self.play();
                            }
                            return true;
                        }
                        yy += ROW;
                    }
                    return false;
                }
                if self.spots.name.contains(x, y) {
                    self.focus = Focus::Name;
                    self.name.click(x - self.spots.name.x, self.spots.name.w);
                    return true;
                }
                if self.spots.pattern.contains(x, y) {
                    self.focus = Focus::Pattern;
                    self.pattern.click(x - self.spots.pattern.x, self.spots.pattern.w);
                    return true;
                }
                if let Some(&(_, id)) = self.spots.buttons.iter().find(|(b, _)| b.contains(x, y)) {
                    match id {
                        "play" => self.play(),
                        "stop" => self.stop(),
                        "keep" => self.save(),
                        _ => self.delete(),
                    }
                    return true;
                }
                if self.spots.strength.inset(-4).contains(x, y) {
                    self.set_strength(x);
                    return true;
                }
                if let Some(k) = self.spots.rates.iter().position(|b| b.contains(x, y)) {
                    let v = RATES[k].0;
                    self.every = v.parse().unwrap_or(25);
                    self.asks.push(Ask::Set("haptic_rate", v.to_string()));
                    return true;
                }
                if self.spots.pad.contains(x, y) && m == Mouse::Down(1) {
                    self.pad = Some((x, y));
                    haptic::hold(Some(self.pad_buzz(x, y)));
                    return true;
                }
                if self.spots.picture.contains(x, y) {
                    self.play();
                    return true;
                }
                false
            }
            Mouse::Move => {
                if self.pad.is_some() {
                    let p = self.spots.pad;
                    let (x, y) = (x.clamp(p.x, p.right() - 1), y.clamp(p.y, p.bottom() - 1));
                    self.pad = Some((x, y));
                    haptic::hold(Some(self.pad_buzz(x, y)));
                    return true;
                }
                false
            }
            Mouse::Up(1) => {
                if self.pad.take().is_some() {
                    haptic::hold(None);
                    return true;
                }
                false
            }
            Mouse::Wheel(n) if self.spots.list.contains(x, y) => {
                let all = (self.rows().len() as i32 + 2) * ROW + 20;
                self.top = (self.top + n * ROW).clamp(0, (all - self.spots.list.h).max(0));
                true
            }
            _ => false,
        }
    }
    fn tick(&mut self) -> bool {
        if let Some((_, t, len)) = &self.playing {
            if t.elapsed().as_millis() as u32 > *len + 200 {
                self.playing = None;
            }
            return true;
        }
        false
    }
    fn lively(&self) -> bool {
        self.playing.is_some() || self.pad.is_some()
    }
    fn closing(&mut self) -> bool {
        haptic::hold(None);
        haptic::stop();
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        let f = if self.focus == Focus::Name { &mut self.name } else { &mut self.pattern };
        f.insert(&t.replace('\n', " "));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Canvas;

    #[test]
    fn one_writes_plays_and_keeps_a_pattern() {
        let s = Settings::load();
        let mut h = Haptics::new(&s);
        assert!(!h.there, "(no trackpad in a test)");
        let mut c = Canvas::new(780, 560);
        let r = Rect::new(0, 0, 780, 560);
        let l = &crate::look::LOOKS[0];
        h.draw(&mut c, r, l);
        // the second one in the list
        h.mouse(Mouse::Down(1), 40, 8 + ROW + 5, r);
        assert_eq!(h.name.get(), "Double tap");
        // a pattern of one's own
        h.mouse(Mouse::Down(1), h.spots.pattern.x + 5 - r.x, h.spots.pattern.y + 5, r);
        assert_eq!(h.focus, Focus::Pattern);
        h.pattern = Field::new("hop");
        h.key(&Key::plain(Sym::Enter));
        assert!(h.said.contains("hop") && h.playing.is_none());
        h.pattern = Field::new("2x[tap 60, wait 50], buzz 200");
        h.key(&Key::plain(Sym::Enter));
        let (p, _, len) = h.playing.clone().unwrap();
        assert_eq!(len, 2 * (haptic::KNOCK + 50) + 200);
        assert!(p.len() > 5 && p[0].strength == 48, "{:?}", p[0]); // (60% of 80%)
        h.draw(&mut c, r, l);
        // strength and speed are settings of the desktop
        let st = h.spots.strength;
        h.mouse(Mouse::Down(1), st.right() - 1, st.y + 5, r);
        assert_eq!(h.strength, 100);
        let b = h.spots.rates[2];
        h.mouse(Mouse::Down(1), b.x + 3, b.y + 3, r);
        assert_eq!(h.asks(), vec![Ask::Set("haptic_strength", "100".into()), Ask::Set("haptic_rate", "15".into())]);
        // the pad: higher is stronger, right is quicker
        let pad = h.spots.pad;
        assert_eq!(h.pad_buzz(pad.x, pad.y), (100, 60));
        assert_eq!(h.pad_buzz(pad.right(), pad.bottom()), (10, 10));
        h.mouse(Mouse::Down(1), pad.x + 10, pad.y + 10, r);
        assert!(h.pad.is_some() && h.lively());
        h.mouse(Mouse::Up(1), pad.x + 10, pad.y + 10, r);
        assert!(h.pad.is_none());
        // (a picture of it, to look at: MB_SHOT=folder)
        if let Some(d) = std::env::var_os("MB_SHOT") {
            h.choose(false, 4);
            h.play();
            h.pad = Some((pad.x + pad.w * 2 / 3, pad.y + pad.h / 3));
            h.draw(&mut c, r, l);
            crate::png::save(&std::path::Path::new(&d).join("haptics.png"), &c.px, 780, 560).unwrap();
        }
    }

    #[test]
    fn own_ones_are_kept_and_deleted() {
        let mut h = Haptics::new(&Settings::load());
        h.own.clear();
        let f = std::env::temp_dir().join(format!("mb-haptics-{}", std::process::id()));
        // (as keep_own writes them, into a file of the test)
        h.own.push(("Mine".into(), "tap".into()));
        let text: String = h.own.iter().map(|(n, p)| format!("{} = {}\n", n, p)).collect();
        std::fs::write(&f, text).unwrap();
        assert_eq!(haptic::read_own(&f), vec![("Mine".to_string(), "tap".to_string())]);
        haptic::write_own(&f, &[("a=b".into(), "deep 50".into()), ("x".into(), "wait 10, tap".into())]).unwrap();
        assert_eq!(haptic::read_own(&f), vec![("a-b".to_string(), "deep 50".to_string()), ("x".to_string(), "wait 10, tap".to_string())]);
        let _ = std::fs::remove_file(&f);
        // the names of those that come with it stay theirs; only one's own can go
        h.choose(false, 0);
        h.delete();
        assert!(h.said.contains("Only your own"));
    }
}
