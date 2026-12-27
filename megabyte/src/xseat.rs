//! The desktop as a window on an X server: on top of another desktop, over the
//! network, or as a session of its own (nobody else there who looks after the
//! windows: then it fills the screen). The picture is drawn into memory
//! (console.rs) and sent from there; keys and mouse come from the X server.
use crate::console::{Input, Screen};
use crate::font::accented;
use crate::gfx::Rect;
use crate::keys::{Extra, Key, Mods, Sym, ALT, CTRL, SHIFT, SUPER};
use crate::x11::{u16_at, u32_at, Id, X, ATOM};
use crate::wm::Wm;
use std::collections::VecDeque;
use std::rc::Rc;
use std::io;

/// How it should look on the X server.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    /// The whole screen if nobody looks after windows there, else a window.
    Usual,
    Window(i32, i32),
    Full,
}

pub struct Seat {
    pub x: X,
    pub win: Id,
    gc: Id,
    pub screen: Screen,
    dead: Option<char>,
    /// Which keys are down (a held one is let go and pressed again and again).
    held: Vec<u8>,
    full: bool,
    /// What the desktop is told next.
    pub resized: Option<(i32, i32)>,
    pub closed: bool,
    pub copied: Option<String>,
    pub clip: String,
    /// What was copied is a password.
    pub secret: bool,
    /// A picture that others may have, and those who are getting it in pieces:
    /// window, property, kind, the picture, how far.
    png: Option<Rc<Vec<u8>>>,
    gives: Vec<(u32, u32, u32, Rc<Vec<u8>>, usize)>,
    /// The windows of the others, if they are ours to look after.
    pub wm: Wm,
}

/// "host:3.1" -> host, display.
pub fn display(s: &str) -> Option<(String, u32)> {
    let (host, n) = s.rsplit_once(':')?;
    Some((host.trim_end_matches(':').to_string(), n.split('.').next()?.parse().ok()?))
}

impl Seat {
    pub fn open(how: How) -> io::Result<Seat> {
        let name = std::env::var("DISPLAY").unwrap_or_default();
        let (host, n) = display(&name).ok_or_else(|| io::Error::other(format!("DISPLAY is \"{}\"", name)))?;
        let mut x = X::join(&host, n)?;
        if !matches!(x.depth, 16 | 24 | 30 | 32) {
            return Err(io::Error::other(format!("that X screen has {} bits a pixel", x.depth)));
        }
        let root = x.place(x.root).unwrap_or([0, 0, 1280, 800]);
        let (rw, rh) = (root[2], root[3]);
        let alone = x.numbers(x.root, "_NET_SUPPORTING_WM_CHECK").is_empty();
        let full = match how { How::Usual => alone, How::Full => true, How::Window(..) => false };
        let (w, h) = match how {
            _ if full => (rw, rh),
            How::Window(w, h) => (w, h),
            _ => (1280.min(rw * 9 / 10), 800.min(rh * 9 / 10)),
        };
        let (w, h) = (w.clamp(320, 16000), h.clamp(240, 16000));
        let win = x.id();
        // keys, buttons, the pointer, whether it is seen, its size, the focus
        let mask = 1 | 2 | 4 | 8 | 0x20 | 0x40 | 0x8000 | 0x20000 | 0x200000;
        let r = x.root;
        x.request(1, 0, &[win, r, 0, w as u32 | (h as u32) << 16, 1 << 16, 0, 2 | 0x800, 0, mask]);
        let gc = x.id();
        x.request(55, 0, &[gc, win, 0]);
        let (utf8, title) = (x.atom("UTF8_STRING")?, x.atom("_NET_WM_NAME")?);
        x.set_text(win, title, utf8, b"Megabyte");
        x.set_text(win, 39, 31, b"Megabyte"); // WM_NAME, STRING
        x.set_text(win, 67, 31, b"megabyte\0Megabyte\0"); // WM_CLASS
        let del = x.atom("WM_DELETE_WINDOW")?;
        x.set(win, "WM_PROTOCOLS", ATOM, &[del])?;
        if full && !alone {
            let f = x.atom("_NET_WM_STATE_FULLSCREEN")?;
            x.set(win, "_NET_WM_STATE", ATOM, &[f])?;
        }
        let logo = logo_icon();
        x.set(win, "_NET_WM_ICON", 6, &logo)?;
        x.map(win);
        if alone {
            x.focus(win);
        }
        x.flush()?;
        let bpp = x.bpp as usize;
        let mut s = Seat { x, win, gc, screen: Screen::memory(w, h, bpp), dead: None, held: vec![], full, resized: None, closed: false, copied: None, clip: String::new(), secret: false, png: None, gives: vec![], wm: Wm::default() };
        if alone && full {
            s.look_after()?;
        }
        Ok(s)
    }

    /// Send what was drawn.
    pub fn flush(&mut self) -> io::Result<()> {
        let Some((r, px, stride, bpp)) = self.screen.changed() else { return self.x.flush() };
        let row = r.w as usize * bpp / 8;
        let padded = row.div_ceil(4) * 4;
        // (a request holds a quarter of a megabyte)
        let rows = (200_000 / padded).clamp(1, r.h.max(1) as usize);
        let mut parts = vec![];
        for y in (0..r.h as usize).step_by(rows) {
            let n = rows.min(r.h as usize - y);
            let mut d = Vec::with_capacity(n * padded);
            for k in y..y + n {
                let at = (r.y as usize + k) * stride + r.x as usize * bpp / 8;
                d.extend_from_slice(&px[at..at + row]);
                d.resize(d.len().div_ceil(padded) * padded, 0);
            }
            parts.push((Rect::new(r.x, r.y + y as i32, r.w, n as i32), d));
        }
        for (r, d) in parts {
            self.x.picture(self.win, self.gc, r, &d);
            self.x.flush()?;
        }
        Ok(())
    }

    /// F11 or Ctrl+Alt+Enter: the whole screen, and back.
    fn toggle_full(&mut self) -> io::Result<()> {
        if self.wm.on {
            return Ok(());
        }
        self.full = !self.full;
        let f = self.x.atom("_NET_WM_STATE_FULLSCREEN")?;
        let (win, on) = (self.win, self.full as u32);
        self.x.ask_wm(win, "_NET_WM_STATE", [on, f, 0, 1, 0])
    }

    /// What happened since the last time.
    pub fn events(&mut self) -> io::Result<Vec<Input>> {
        let mut out = vec![];
        let mut q: VecDeque<Vec<u8>> = self.x.packets()?.into();
        while let Some(p) = q.pop_front() {
            // (a piece was taken: the next one)
            if p[0] & 0x7f == 28 && p[16] == 1 && self.give_more(u32_at(&p, 4), u32_at(&p, 8)) {
                continue;
            }
            if self.wm_event(&p)? {
                continue;
            }
            let (code, when, state) = (p[1], u32_at(&p, 4), u16_at(&p, 28));
            let at = (u16_at(&p, 24) as i16 as i32 / self.screen.scale, u16_at(&p, 26) as i16 as i32 / self.screen.scale);
            match p[0] & 0x7f {
                2 => {
                    let again = self.held.contains(&code);
                    if !again {
                        self.held.push(code);
                    }
                    self.key(code, state, again, &mut out)?;
                }
                3 => {
                    // (a held key: "let go" and "pressed" at the same moment)
                    if q.front().is_some_and(|n| n[0] & 0x7f == 2 && n[1] == code && u32_at(n, 4).wrapping_sub(when) < 3) {
                        continue;
                    }
                    self.held.retain(|c| *c != code);
                    match self.sym(code, 0) {
                        Sym::None | Sym::Dead(_) => {}
                        s => out.push(Input::Released(s)),
                    }
                }
                4 => {
                    out.push(Input::Move(at.0, at.1));
                    match code {
                        1..=3 => out.push(Input::Button(code, true)),
                        4 => out.push(Input::Wheel(-3)),
                        5 => out.push(Input::Wheel(3)),
                        _ => {}
                    }
                }
                5 if code <= 3 => out.extend([Input::Move(at.0, at.1), Input::Button(code, false)]),
                6 => {
                    if let Some(Input::Move(x, y)) = out.last_mut() {
                        (*x, *y) = at;
                    } else {
                        out.push(Input::Move(at.0, at.1));
                    }
                }
                // (the pointer goes to a program's window)
                8 => out.push(Input::Move(at.0, at.1)),
                // (a key of ours that was pressed there is no change)
                9 | 10 if matches!(p[8], 1 | 2) => {}
                9 => self.ask_clip()?,
                10 => {
                    self.held.clear();
                    out.push(Input::Released(Sym::None));
                }
                12 => self.screen.again(Rect::new(u16_at(&p, 8) as i32, u16_at(&p, 10) as i32, u16_at(&p, 12) as i32, u16_at(&p, 14) as i32)),
                22 => {
                    let (w, h) = (u16_at(&p, 20) as i32, u16_at(&p, 22) as i32);
                    if u32_at(&p, 8) == self.win && (w, h) != self.screen.full() && w > 0 && h > 0 {
                        self.resized = Some((w, h));
                    }
                }
                33 => {
                    let del = self.x.atom("WM_DELETE_WINDOW")?;
                    self.closed |= u32_at(&p, 12) == del;
                }
                30 => {
                    let clip = self.clip.clone();
                    match self.png.clone() {
                        Some(d) => self.give_picture(&p, d)?,
                        None => self.x.give_clip(&p, &clip)?,
                    }
                }
                31 if u32_at(&p, 20) != 0 => {
                    let (me, prop, utf8) = (self.x.me, u32_at(&p, 20), self.x.atom("UTF8_STRING")?);
                    let (kind, b) = self.x.get(me, prop, true)?;
                    if prop == self.x.atom("MEGABYTE_SECRET")? {
                        self.secret = b.starts_with(b"secret");
                        continue;
                    }
                    let t = String::from_utf8_lossy(&b).into_owned();
                    if kind == utf8 && !t.is_empty() && t != self.clip {
                        self.clip.clone_from(&t);
                        self.copied = Some(t);
                    }
                }
                34 => {
                    self.x.read_keys()?;
                    if self.wm.on {
                        self.grab_keys();
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// Something was copied on the desktop: the others may have it, too.
    pub fn offer(&mut self, t: &str) {
        if t != self.clip && !t.is_empty() {
            (self.clip, self.png) = (t.to_string(), None);
            let _ = self.x.own_clip();
        }
    }
    /// The same with a picture.
    pub fn offer_picture(&mut self, d: Option<&Rc<Vec<u8>>>) {
        let Some(d) = d else { return };
        if !self.png.as_ref().is_some_and(|p| Rc::ptr_eq(p, d)) {
            (self.png, self.clip) = (Some(d.clone()), String::new());
            let _ = self.x.own_clip();
        }
    }
    pub fn ask_clip(&mut self) -> io::Result<()> {
        // (somebody else copied something)
        (self.secret, self.png) = (false, None);
        self.x.ask_secret()?;
        self.x.ask_clip()
    }
    fn give_picture(&mut self, e: &[u8], d: Rc<Vec<u8>>) -> io::Result<()> {
        let (who, target, prop) = (u32_at(e, 12), u32_at(e, 20), u32_at(e, 24));
        let (png, targets, incr) = (self.x.atom("image/png")?, self.x.atom("TARGETS")?, self.x.atom("INCR")?);
        let prop = if prop == 0 { target } else { prop };
        if target == targets {
            self.x.request(18, 0, &[who, prop, ATOM, 32, 2, targets, png]);
        } else if target != png {
            self.x.told_clip(e, 0);
            return Ok(());
        } else if d.len() < 200_000 {
            self.x.set_text(who, prop, png, &d);
        } else {
            // in pieces: each one when the last was taken
            self.x.request(2, 0, &[who, 0x800, 0x400000 | 0x20000]);
            self.x.request(18, 0, &[who, prop, incr, 32, 1, d.len() as u32]);
            self.gives.retain(|g| (g.0, g.1) != (who, prop));
            self.gives.push((who, prop, png, d, 0));
        }
        self.x.told_clip(e, prop);
        Ok(())
    }
    fn give_more(&mut self, who: u32, prop: u32) -> bool {
        let Some(i) = self.gives.iter().position(|g| (g.0, g.1) == (who, prop)) else { return false };
        let (_, _, kind, d, at) = &mut self.gives[i];
        let end = (*at + 200_000).min(d.len());
        let (kind, piece) = (*kind, d[*at..end].to_vec());
        *at = end;
        self.x.set_text(who, prop, kind, &piece);
        // (an empty one is the end)
        if piece.is_empty() {
            self.gives.remove(i);
        }
        true
    }
    /// The screen as it is, with the windows of all programs.
    pub fn picture(&mut self, c: &crate::gfx::Canvas) -> crate::gfx::Canvas {
        if self.wm.on {
            let (w, h) = self.screen.full();
            let root = self.x.root;
            if let Ok(px) = self.x.look(root, Rect::new(0, 0, w, h)) {
                let mut o = crate::gfx::Canvas::new(w, h);
                if px.len() == o.px.len() {
                    o.px = px;
                    return o;
                }
            }
        }
        self.screen.picture(c)
    }

    fn key(&mut self, code: u8, state: u16, again: bool, out: &mut Vec<Input>) -> io::Result<()> {
        let mut mods: Mods = 0;
        for (bit, m) in [(1, SHIFT), (4, CTRL), (8, ALT), (64, SUPER)] {
            if state & bit != 0 {
                mods |= m;
            }
        }
        let sym = self.sym(code, state);
        match sym {
            Sym::None => return Ok(()),
            Sym::F(11) if mods == 0 && !again => return self.toggle_full(),
            Sym::Enter if mods == CTRL | ALT && !again => return self.toggle_full(),
            Sym::Super if again => return Ok(()),
            Sym::Super => mods |= SUPER,
            Sym::Alt => return Ok(()),
            _ => {}
        }
        let sym = match (sym, self.dead) {
            (Sym::Dead(a), Some(b)) => {
                self.dead = None;
                if a != b { return Ok(()) } else { Sym::Char(a) }
            }
            (Sym::Dead(a), None) => {
                self.dead = Some(a);
                return Ok(());
            }
            (Sym::Char(c), Some(a)) => {
                self.dead = None;
                match accented(a, c) {
                    Some(r) => Sym::Char(r),
                    None => {
                        out.push(Input::Key(Key { sym: Sym::Char(a), mods: 0, repeat: false }));
                        if c == ' ' {
                            return Ok(());
                        }
                        Sym::Char(c)
                    }
                }
            }
            (s, _) => s,
        };
        out.push(Input::Key(Key { sym, mods, repeat: again }));
        Ok(())
    }

    /// What a key means, with the Shift and other keys of `state`.
    fn sym(&self, code: u8, state: u16) -> Sym {
        let all = self.x.meanings(code);
        let at = |i: usize| all.get(i).copied().unwrap_or(0);
        let shift = state & 1 != 0;
        // two for every layout, then those with AltGr (as XKB puts them)
        let group = if state >> 13 & 3 != 0 && at(2) != 0 { 2 } else { 0 };
        if state & 0x80 != 0 {
            let i = if group == 2 { 6 } else { 4 };
            let v = if shift && at(i + 1) != 0 { at(i + 1) } else { at(i) };
            // (some servers have them right after the first two)
            let v = if v == 0 && group == 0 { if shift && at(3) != 0 { at(3) } else { at(2) } } else { v };
            if v != 0 {
                return meaning(v);
            }
        }
        let (low, high) = (at(group), if at(group + 1) != 0 { at(group + 1) } else { at(group) });
        // the number pad
        if (0xff80..=0xffbd).contains(&high) || (0xff80..=0xffbd).contains(&low) {
            return meaning(if (state & 16 != 0) != shift { high } else { low });
        }
        let s = meaning(if shift { high } else { low });
        match s {
            Sym::Char(c) if state & 2 != 0 && c.is_alphabetic() => {
                let turned = if shift { c.to_lowercase().next() } else { c.to_uppercase().next() };
                Sym::Char(turned.unwrap_or(c))
            }
            s => s,
        }
    }
}

/// The desktop's sign for whoever lists the windows.
fn logo_icon() -> Vec<u32> {
    let n = 48;
    let mut c = crate::gfx::Canvas::new(n, n);
    let ground = crate::look::LOOKS[0].panel;
    c.fill(c.all(), ground);
    crate::icons::logo(&mut c, 7, 9, 5, [crate::look::LOOKS[0].accent, crate::look::LOOKS[0].glow]);
    let mut v = vec![n as u32, n as u32];
    v.extend(c.px.iter().map(|p| p | 0xff000000));
    v
}

/// An X number for a key as ours: the other way round than `x11::keysym`.
pub fn meaning(v: u32) -> Sym {
    const CYR: &str = "юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ";
    const CYR2: &str = "ђѓёєѕіїјљњћќґўџ ЂЃЁЄЅІЇЈЉЊЋЌҐЎЏ";
    const LATIN2: &str = "Ą˘Ł¤ĽŚ§¨ŠŞŤŹ\u{ad}ŽŻ°ą˛ł´ľśˇ¸šşťź˝žżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";
    const GREEK: &str = "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣ ΤΥΦΧΨΩ       αβγδεζηθικλμνξοπρσςτυφχψω";
    let nth = |s: &str, i: u32| s.chars().nth(i as usize).filter(|c| *c != ' ').map_or(Sym::None, Sym::Char);
    match v {
        0x20..=0x7e | 0xa0..=0xff => Sym::Char(char::from_u32(v).unwrap_or(' ')),
        0x0100_0100..=0x0110_ffff => char::from_u32(v & 0xff_ffff).map_or(Sym::None, Sym::Char),
        0x1a1..=0x1ff => nth(LATIN2, v - 0x1a1),
        0x6a1..=0x6bf => nth(CYR2, v - 0x6a1),
        0x6c0..=0x6ff => nth(CYR, v - 0x6c0),
        0x7c1..=0x7f9 => nth(GREEK, v - 0x7c1),
        0x20ac => Sym::Char('€'),
        0xaa9 => Sym::Char('—'),
        0xaaa => Sym::Char('–'),
        0xaae => Sym::Char('…'),
        0xad0 => Sym::Char('‘'),
        0xad1 => Sym::Char('’'),
        0xad2 => Sym::Char('“'),
        0xad3 => Sym::Char('”'),
        0xafe => Sym::Char('„'),
        // dead keys: with the signs that keys.rs has for them
        0xfe50 => Sym::Dead('`'),
        0xfe51 => Sym::Dead('\''),
        0xfe52 => Sym::Dead('^'),
        0xfe53 => Sym::Dead('~'),
        0xfe57 => Sym::Dead('"'),
        0xfe58 => Sym::Dead('°'),
        0xfe5a => Sym::Dead('ˇ'),
        0xfe5b => Sym::Dead(','),
        0xff08 => Sym::Backspace,
        0xff09 | 0xfe20 | 0xff89 => Sym::Tab,
        0xff0d | 0xff8d => Sym::Enter,
        0xff1b => Sym::Esc,
        0xff50 | 0xff95 => Sym::Home,
        0xff51 | 0xff96 => Sym::Left,
        0xff52 | 0xff97 => Sym::Up,
        0xff53 | 0xff98 => Sym::Right,
        0xff54 | 0xff99 => Sym::Down,
        0xff55 | 0xff9a => Sym::PageUp,
        0xff56 | 0xff9b => Sym::PageDown,
        0xff57 | 0xff9c => Sym::End,
        // (with Shift it is the other meaning of the same key)
        0xff61 | 0xff15 => Sym::Print,
        0xff63 | 0xff9e => Sym::Insert,
        0xffff | 0xff9f => Sym::Delete,
        0xffaa..=0xffb9 => Sym::Char(b"*+,-./0123456789"[(v - 0xffaa) as usize] as char),
        0xffbd => Sym::Char('='),
        0xffbe..=0xffc9 => Sym::F((v - 0xffbd) as u8),
        0xffe9 | 0xffea => Sym::Alt,
        0xffeb | 0xffec => Sym::Super,
        0x1008_ff11 => Sym::VolumeDown,
        0x1008_ff12 => Sym::Mute,
        0x1008_ff13 => Sym::VolumeUp,
        0x1008_ff02 => Sym::Extra(Extra::Brighter),
        0x1008_ff03 => Sym::Extra(Extra::Dimmer),
        0x1008_ff05 => Sym::Extra(Extra::KeysBrighter),
        0x1008_ff06 => Sym::Extra(Extra::KeysDimmer),
        0x1008_ff4a => Sym::Extra(Extra::Windows),
        0x1008_ff1b => Sym::Extra(Extra::Search),
        0x1008_ffb2 => Sym::Extra(Extra::Speak),
        0x1008_ff2f => Sym::Extra(Extra::Quiet),
        0x1008_ff16 => Sym::Extra(Extra::Before),
        0x1008_ff14 => Sym::Extra(Extra::Play),
        0x1008_ff17 => Sym::Extra(Extra::Next),
        _ => Sym::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::x11::keysym;

    #[test]
    fn displays_and_keys() {
        assert_eq!(display(":0"), Some((String::new(), 0)));
        assert_eq!(display("localhost:10.0"), Some(("localhost".into(), 10)));
        assert_eq!(display("unix:3.1"), Some(("unix".into(), 3)));
        assert!(display("").is_none() && display("x").is_none() && display(":a").is_none());
        // both ways
        for s in [Sym::Enter, Sym::Backspace, Sym::Tab, Sym::Esc, Sym::Up, Sym::Down, Sym::Left, Sym::Right, Sym::Home, Sym::End, Sym::PageUp, Sym::PageDown, Sym::Insert, Sym::Delete, Sym::F(1), Sym::F(12), Sym::Char('a'), Sym::Char('é'), Sym::Char('Ω'), Sym::Char('я')] {
            assert_eq!(meaning(keysym(s).unwrap()), s);
        }
        for (v, c) in [(0x1b3, 'ł'), (0x1ff, '˙'), (0x1e8, 'č'), (0x6c1, 'а'), (0x6ff, 'Ъ'), (0x6a3, 'ё'), (0x6b3, 'Ё'), (0x7e1, 'α'), (0x7f9, 'ω'), (0x7d9, 'Ω'), (0xffb7, '7'), (0xffab, '+')] {
            assert_eq!(meaning(v), Sym::Char(c), "{:x}", v);
        }
        assert_eq!(accented('"', 'u'), Some('ü'));
        for (v, e) in [(0x1008_ff02, Extra::Brighter), (0x1008_ff4a, Extra::Windows), (0x1008_ffb2, Extra::Speak), (0x1008_ff2f, Extra::Quiet), (0x1008_ff14, Extra::Play)] {
            assert_eq!(meaning(v), Sym::Extra(e), "{:x}", v);
        }
        assert_eq!(accented('\'', 'e'), Some('é'));
        assert_eq!(accented('ˇ', 'c'), Some('č'));
        assert_eq!(accented('^', 'x'), None);
    }
}
