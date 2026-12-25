//! A window: its frame, and in it either a terminal with a text-mode program
//! or one of the desktop's own programs.
use crate::gfx::{Canvas, Color, corner, mix, modern, Rect, shadow_box};
use crate::icons;
use crate::keys::Key;
use crate::look::Look;
use crate::natives::Native;
use crate::sys::{self, Map, Pty};
use crate::term::{self, index_colour, Cell, Paint, Term};
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;

pub const CELL_W: i32 = 8;
pub const CELL_H: i32 = 16;
pub const TITLE_H: i32 = 30;
/// Frame around the inside: left, top, right, bottom.
pub const FRAME: (i32, i32, i32, i32) = (1, TITLE_H + 1, 1, 1);
pub const SHADOW: i32 = 6;
/// The room around the text of a terminal.
pub const PAD: (i32, i32) = (6, 4);

/// Real pixels drawn into a terminal window by its program (py/fbwin.py): a
/// file both have in memory. 16 numbers, then the pixels (blue, green, red, 0).
///   0 "MBPX"   1 counts up with every picture   2-5 x, y, w, h of the picture
///   6 pixels a row   7 rows   8, 9 where the pointer is (we write that)
pub struct Pixels {
    map: Map,
    seq: u32,
    pub pid: u32,
}

impl Pixels {
    pub fn open(path: &str, pid: u32) -> Option<Pixels> {
        let f = sys::open_rw(path).ok()?;
        let len = std::fs::metadata(path).ok()?.len() as usize;
        let map = Map::new(f.as_raw_fd(), len, true).ok()?;
        (map.u32(0) == u32::from_le_bytes(*b"MBPX")).then_some(Pixels { map, seq: 0, pid })
    }
    /// Where a new picture is, if there is one.
    pub fn fresh(&mut self) -> Option<Rect> {
        let s = self.map.u32(4);
        (s != std::mem::replace(&mut self.seq, s)).then(|| self.rect())
    }
    fn rect(&self) -> Rect {
        let v = |i: usize| self.map.u32(i * 4).min(20000) as i32;
        Rect::new(v(2), v(3), v(4), v(5))
    }
    pub fn pointer(&mut self, x: i32, y: i32) {
        self.map.write(32, &(x as u32).to_le_bytes());
        self.map.write(36, &(y as u32).to_le_bytes());
    }
    fn draw(&self, c: &mut Canvas, inside: Rect) {
        let r = self.rect();
        let v = r.shift(inside.x, inside.y).and(inside).and(c.clip());
        let stride = self.map.u32(24).min(20000) as usize;
        let mut row = vec![0u8; v.w as usize * 4];
        for y in v.y..v.bottom() {
            let at = 64 + ((y - inside.y) as usize * stride + (v.x - inside.x) as usize) * 4;
            if !self.map.read(at, &mut row) {
                return;
            }
            let i = (y * c.w + v.x) as usize;
            for (p, b) in c.px[i..].iter_mut().zip(row.chunks_exact(4)) {
                *p = u32::from_le_bytes([b[0], b[1], b[2], 0]);
            }
        }
    }
}

/// A form or another of the desktop's own programs in a terminal's place, for
/// the program that runs in it.
pub struct Over {
    pub native: Box<dyn Native>,
    /// Who waits for the answer; none: it was given.
    pub reply: Option<UnixStream>,
    pub pid: u32,
}

impl Over {
    pub fn answer(&mut self, code: i32, text: &str) {
        if let Some(mut s) = self.reply.take() {
            let _ = s.write_all(format!("{}\n{}", code, text).as_bytes());
        }
    }
}

pub struct TermView {
    pub over: Option<Over>,
    /// Something was printed (until then the window is just empty).
    pub seen: bool,
    pub term: Term,
    pub pty: Option<Pty>,
    out: Vec<u8>,
    /// Lines scrolled back.
    pub up: usize,
    /// Marked text: from and to (row, column).
    pub sel: Option<((usize, usize), (usize, usize))>,
    pub pix: Option<Pixels>,
    /// The program was seen to end, or its terminal closed.
    pub ended: bool,
}

impl TermView {
    pub fn new(argv: &[String], env: &[(String, String)], cwd: Option<&str>, cols: i32, rows: i32) -> TermView {
        let (cols, rows) = (cols.max(2), rows.max(1));
        let gone = ["KILOBYTE", "KB_APP_WINDOW", "NCURSES_GPM_TERMS", "KB_FULL_SCREEN"];
        let mut term = Term::new(cols as usize, rows as usize);
        let pty = Pty::spawn(argv, env, &gone, cwd, cols as u16, rows as u16);
        if let Err(e) = &pty {
            term.feed(format!("\r\n  {} could not be started: {}\r\n", argv.first().map_or("", |s| s), e).as_bytes());
        }
        TermView { over: None, seen: true,  term, pty: pty.ok(), out: vec![], up: 0, sel: None, pix: None, ended: false }
    }

    pub fn fd(&self) -> Option<RawFd> {
        self.pty.as_ref().filter(|_| !self.ended).map(|p| p.fd.as_raw_fd())
    }

    /// Take in what the program wrote; at most `most` bytes, so that one busy
    /// program does not hold up the desktop.
    pub fn read(&mut self, most: usize) {
        let Some(fd) = self.fd() else { return };
        let mut buf = [0u8; 16384];
        let mut n = 0;
        while n < most {
            match sys::read_some(fd, &mut buf) {
                Some(0) => break,
                Some(k) => {
                    n += k;
                    self.term.feed(&buf[..k]);
                }
                None => {
                    self.ended = true;
                    break;
                }
            }
        }
        if n > 0 {
            self.sel = None;
            let r = std::mem::take(&mut self.term.reply);
            self.send(&r);
        }
    }

    pub fn send(&mut self, d: &[u8]) {
        self.out.extend_from_slice(d);
        self.flush();
    }

    pub fn flush(&mut self) {
        let Some(fd) = self.fd() else { return self.out.clear() };
        while !self.out.is_empty() {
            match sys::write_some(fd, &self.out) {
                Ok(0) => break,
                Ok(n) => {
                    self.out.drain(..n);
                }
                Err(_) => return self.out.clear(),
            }
        }
        if self.out.len() > 1 << 20 {
            self.out.clear(); // (a program that never reads)
        }
    }

    pub fn key(&mut self, k: &Key) {
        self.up = 0;
        self.sel = None;
        let b = k.bytes(self.term.app_keys);
        self.send(&b);
    }

    pub fn paste(&mut self, t: &str) {
        let t = t.replace("\r\n", "\n").replace('\n', "\r").replace('\x1b', "");
        self.up = 0;
        if self.term.paste_marks {
            self.send(format!("\x1b[200~{}\x1b[201~", t).as_bytes());
        } else {
            self.send(t.as_bytes());
        }
    }

    /// Tell the program about the mouse: button 1-3, 4 and 5 for the wheel.
    pub fn mouse(&mut self, button: u8, down: bool, moving: bool, col: i32, row: i32) {
        let (col, row) = (col.clamp(0, self.term.cols as i32 - 1) + 1, row.clamp(0, self.term.rows as i32 - 1) + 1);
        let b = match button {
            0 => 3,
            4 | 5 => 60 + button as i32,
            b => b as i32 - 1,
        } + if moving { 32 } else { 0 };
        let s = if self.term.mouse_sgr {
            format!("\x1b[<{};{};{}{}", b, col, row, if down { 'M' } else { 'm' }).into_bytes()
        } else {
            let b = if down { b } else { 3 };
            vec![0x1b, b'[', b'M', 32 + b as u8, (32 + col).min(255) as u8, (32 + row).min(255) as u8]
        };
        self.send(&s);
    }

    pub fn resize(&mut self, cols: i32, rows: i32) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        if (cols as usize, rows as usize) != (self.term.cols, self.term.rows) {
            self.term.resize(cols as usize, rows as usize);
            self.sel = None;
            if let Some(p) = &self.pty {
                p.resize(cols as u16, rows as u16);
            }
        }
    }

    pub fn colours(&self, theme: &[u32; 16]) -> [u32; 16] {
        self.term.palette.unwrap_or(if self.term.true_colours { term::VGA_COLOURS } else { *theme })
    }

    pub fn draw(&self, c: &mut Canvas, r: Rect, theme: &[u32; 16], active: bool) {
        let pal = self.colours(theme);
        let (cols, rows) = (self.term.cols as i32, self.term.rows as i32);
        // What is left over at the right and at the bottom.
        c.fill(Rect::new(r.x + cols * CELL_W, r.y, r.w - cols * CELL_W, r.h), pal[0]);
        c.fill(Rect::new(r.x, r.y + rows * CELL_H, r.w, r.h - rows * CELL_H), pal[0]);
        let v = c.clip().and(r);
        if v.empty() {
            return;
        }
        let sel = self.sel.map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
        let (cx, cy) = self.term.cursor();
        for y in ((v.y - r.y) / CELL_H).max(0)..((v.bottom() - r.y + CELL_H - 1) / CELL_H).min(rows) {
            let line = self.term.row(y as usize, self.up);
            for x in ((v.x - r.x) / CELL_W).max(0)..((v.right() - r.x + CELL_W - 1) / CELL_W).min(cols) {
                let Some(cell) = line.get(x as usize) else { break };
                let (mut fg, mut bg) = cell_colours(cell, &pal);
                let at = (y as usize, x as usize);
                if sel.is_some_and(|(a, b)| a <= at && at <= b) {
                    std::mem::swap(&mut fg, &mut bg);
                }
                let here = self.up == 0 && self.term.cursor_on && (x as usize, y as usize) == (cx, cy) && !self.ended;
                if here && active {
                    std::mem::swap(&mut fg, &mut bg);
                    if fg == bg {
                        bg = !fg & 0xffffff;
                    }
                }
                let (px, py) = (r.x + x * CELL_W, r.y + y * CELL_H);
                if matches!(cell.ch, ' ' | '\0') {
                    c.fill(Rect::new(px, py, CELL_W, CELL_H), bg);
                } else {
                    c.cell(px, py, cell.ch, fg, Some(bg), false);
                }
                if cell.attr & term::UNDERLINE != 0 {
                    c.fill(Rect::new(px, py + 14, CELL_W, 1), fg);
                }
                if cell.attr & term::STRIKE != 0 {
                    c.fill(Rect::new(px, py + 8, CELL_W, 1), fg);
                }
                if here && !active {
                    c.frame(Rect::new(px, py, CELL_W, CELL_H), 1, fg);
                }
            }
        }
        if self.up > 0 {
            // where in the history this is
            let all = self.term.back.len() as i32 + rows;
            let h = (r.h * rows / all).max(8);
            let y = r.y + (r.h - h) * (self.term.back.len() as i32 - self.up as i32) / (all - rows).max(1);
            c.fill(Rect::new(r.right() - 5, r.y, 5, r.h), mix(pal[0], pal[7], 60));
            c.fill(Rect::new(r.right() - 5, y, 5, h), pal[7]);
        }
        if let Some(p) = &self.pix {
            p.draw(c, r);
        }
    }
}

fn cell_colours(cell: &Cell, pal: &[u32; 16]) -> (Color, Color) {
    let bold = cell.attr & term::BOLD != 0;
    let mut fg = match cell.fg {
        Paint::Default => pal[if bold { 15 } else { 7 }],
        Paint::Index(i) if i < 8 && bold => pal[i as usize + 8],
        Paint::Index(i) => index_colour(i, pal),
        Paint::Rgb(c) => c,
    };
    let mut bg = match cell.bg {
        Paint::Default => pal[0],
        Paint::Index(i) => index_colour(i, pal),
        Paint::Rgb(c) => c,
    };
    if cell.attr & term::REVERSE != 0 {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.attr & term::DIM != 0 {
        fg = mix(fg, bg, 110);
    }
    if cell.attr & term::HIDDEN != 0 {
        fg = bg;
    }
    (fg, bg)
}

pub enum Body {
    Term(Box<TermView>),
    Native(Box<dyn Native>),
}

pub struct Window {
    /// The page of Settings that is shown.
    pub page: Option<String>,
    /// (programs know their window by it: KB_WIN)
    pub id: u32,
    /// Which program it is, for its icon and its place in the rail.
    pub app: String,
    pub sign: String,
    pub cat: String,
    pub title: String,
    pub rect: Rect,
    /// Its place before it was maximised or put at a side.
    pub restore: Option<Rect>,
    pub minimised: bool,
    pub space: usize,
    pub body: Body,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Close,
    Max,
    Min,
    Title,
    /// Edges: 1 left, 2 right, 4 top, 8 bottom.
    Edge(u8),
    Inside,
}

pub fn outer(w: i32, h: i32) -> (i32, i32) {
    (w + FRAME.0 + FRAME.2, h + FRAME.1 + FRAME.3)
}

impl Window {
    /// Where its program draws. Text keeps a little away from the frame.
    pub fn inside(&self) -> Rect {
        let r = self.whole();
        match &self.body {
            Body::Term(t) if t.over.is_none() => Rect::new(r.x + PAD.0, r.y + PAD.1, r.w - 2 * PAD.0, r.h - 2 * PAD.1),
            _ => r,
        }
    }
    fn whole(&self) -> Rect {
        let r = self.rect;
        Rect::new(r.x + FRAME.0, r.y + FRAME.1, r.w - FRAME.0 - FRAME.2, r.h - FRAME.1 - FRAME.3)
    }
    pub fn with_shadow(&self) -> Rect {
        shadow_box(self.rect, SHADOW)
    }
    fn button(&self, i: i32) -> Rect {
        if modern() {
            return Rect::new(self.rect.right() - 1 - 46 * (i + 1), self.rect.y + 1, 46, TITLE_H);
        }
        Rect::new(self.rect.right() - 6 - 28 * (i + 1), self.rect.y + 5, 26, 22)
    }

    pub fn part(&self, x: i32, y: i32) -> Option<Part> {
        let r = self.rect;
        if !Rect::new(r.x - 3, r.y - 2, r.w + 6, r.h + 6).contains(x, y) {
            return None;
        }
        for (i, p) in [Part::Close, Part::Max, Part::Min].iter().enumerate() {
            if self.button(i as i32).contains(x, y) {
                return Some(*p);
            }
        }
        let far = 14;
        let mut e = 0;
        if x < r.x + 3 {
            e |= 1;
        }
        if x >= r.right() - 3 {
            e |= 2;
        }
        if y < r.y + 2 {
            e |= 4;
        }
        if y >= r.bottom() - 3 {
            e |= 8;
        }
        if e != 0 {
            // near a corner both edges move
            if e & 3 == 0 {
                e |= if x < r.x + far { 1 } else if x >= r.right() - far { 2 } else { 0 };
            }
            if e & 12 == 0 {
                e |= if y < r.y + far { 4 } else if y >= r.bottom() - far { 8 } else { 0 };
            }
            return Some(Part::Edge(e));
        }
        Some(if y < r.y + FRAME.1 { Part::Title } else { Part::Inside })
    }

    /// Give it another place; terminals keep to whole cells unless the window
    /// fills a side of the screen.
    pub fn place(&mut self, r: Rect) {
        self.rect = r;
        let i = self.whole();
        if let Body::Term(t) = &mut self.body {
            t.resize((i.w - 2 * PAD.0) / CELL_W, (i.h - 2 * PAD.1) / CELL_H);
        }
    }

    /// The desktop's own program in it, if one is in sight.
    pub fn native(&mut self) -> Option<&mut Box<dyn Native>> {
        match &mut self.body {
            Body::Native(n) => Some(n),
            Body::Term(t) => t.over.as_mut().map(|o| &mut o.native),
        }
    }

    pub fn term(&mut self) -> Option<&mut TermView> {
        match &mut self.body {
            Body::Term(t) => Some(t),
            _ => None,
        }
    }

    /// Its picture: its own if it brings one (programs of others), or that of
    /// the program it is.
    pub fn icon(&self, c: &mut Canvas, x: i32, y: i32, n: i32) {
        let own = match &self.body {
            Body::Native(b) => b.icon(16 * n),
            Body::Term(t) => t.over.as_ref().and_then(|o| o.native.icon(16 * n)),
        };
        match own {
            Some(i) => i.draw(c, x, y),
            None => icons::draw(c, x, y, n, self.page.as_deref().unwrap_or(&self.app), &self.sign, &self.cat),
        }
    }

    pub fn draw(&mut self, c: &mut Canvas, l: &Look, theme: &[u32; 16], active: bool, hover: Option<Part>) {
        let r = self.rect;
        if !self.with_shadow().hits(c.clip()) {
            return;
        }
        // (a window that fills a side of the screen keeps square corners)
        let rad = if self.restore.is_some() { 0 } else { corner(r) };
        c.shadow(r, rad, SHADOW, l.line);
        let under = c.corners(r, rad);
        let flat = modern();
        let rim = match flat {
            true if active => l.accent,
            true => mix(l.panel, l.text, 90),
            _ => crate::desk::rim(l),
        };
        let tint = if flat { if active { l.well } else { l.panel } } else if active { mix(l.panel, l.line, 70) } else { mix(l.panel, l.line, 110) };
        c.round(r, rad, rim);
        c.round(r.inset(1), (rad - 1).max(0), tint);
        let bar = Rect::new(r.x + 1, r.y + 1, r.w - 2, TITLE_H);
        if bar.hits(c.clip()) {
            let ink = if active { l.text } else { l.dim };
            self.icon(c, bar.x + if flat { 8 } else { 10 }, bar.y + 7, 1);
            c.text_fit(bar.x + 34, bar.y + 7, self.button(2).x - bar.x - 44, &self.title, ink);
            // the window in use has a line in the accent colour
            if !flat {
            c.fill(Rect::new(bar.x, bar.bottom() - if active { 2 } else { 1 }, bar.w, if active { 2 } else { 1 }), if active { l.accent } else { rim });
            }
            for (i, p) in [Part::Close, Part::Max, Part::Min].iter().enumerate() {
                let b = self.button(i as i32);
                let on = hover == Some(*p);
                if on {
                    let col = if *p == Part::Close { if flat { 0xd9303e } else { 0xe0455a } } else { mix(tint, l.text, if flat { 32 } else { 70 }) };
                    if flat { c.fill(b.and(r.inset(1)), col) } else { c.chip(b, col) }
                }
                let sign = if on && *p == Part::Close { 0xffffff } else { ink };
                let (x, y) = (b.x + 9, b.y + 7);
                if flat {
                    let (x, y) = (b.x + 18, b.y + 10);
                    match p {
                        Part::Close => (0..10).for_each(|k| {
                            c.put(x + k, y + k, sign);
                            c.put(x + 9 - k, y + k, sign);
                        }),
                        Part::Max if self.restore.is_some() => {
                            c.frame(Rect::new(x, y + 2, 8, 8), 1, sign);
                            c.fill(Rect::new(x + 2, y, 8, 1), sign);
                            c.fill(Rect::new(x + 9, y, 1, 8), sign);
                        }
                        Part::Max => c.frame(Rect::new(x, y, 10, 10), 1, sign),
                        _ => c.fill(Rect::new(x, y + 5, 10, 1), sign),
                    }
                    continue;
                }
                match p {
                    Part::Close => {
                        for k in 0..8 {
                            c.fill(Rect::new(x + k.min(6), y + k, 2, 1), sign);
                            c.fill(Rect::new(x + (6 - k).max(0), y + k, 2, 1), sign);
                        }
                    }
                    Part::Max if self.restore.is_some() => {
                        c.frame(Rect::new(x + 2, y, 6, 6), 1, sign);
                        c.fill(Rect::new(x, y + 3, 6, 5), sign);
                    }
                    Part::Max => c.frame(Rect::new(x, y, 8, 8), 1, sign),
                    _ => c.fill(Rect::new(x, y + 6, 8, 2), sign),
                }
            }
        }
        let i = self.inside();
        if let Body::Term(t) = &self.body {
            if t.over.is_none() {
                c.fill(self.whole(), if t.seen { t.colours(theme)[0] } else { l.panel });
            }
        }
        let old = c.push_clip(i);
        if !c.clip().empty() {
            match &mut self.body {
                Body::Term(t) => match &mut t.over {
                    Some(o) => o.native.draw(c, i, l),
                    None if !t.seen => c.fill(i, l.panel),
                    None => t.draw(c, i, theme, active),
                },
                Body::Native(n) => n.draw(c, i, l),
            }
        }
        c.set_clip(old);
        c.cut(&under, rim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn start(cmd: &str, cols: i32, rows: i32) -> TermView {
        let argv: Vec<String> = ["sh", "-c", cmd].iter().map(|s| s.to_string()).collect();
        TermView::new(&argv, &[("TERM".into(), "xterm-256color".into())], None, cols, rows)
    }

    fn until(t: &mut TermView, done: impl Fn(&TermView) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !done(t) && Instant::now() < end {
            t.read(1 << 20);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn programs_run_in_a_terminal_of_their_own() {
        let mut t = start("stty size; tty | cut -c1-8; echo $TERM", 60, 9);
        until(&mut t, |t| t.ended);
        assert!(t.ended);
        assert_eq!(t.term.dump().trim_end(), "9 60\n/dev/pts\nxterm-256color");
    }

    #[test]
    fn missing_programs_say_so() {
        let t = TermView::new(&["/no/such/program".into()], &[], None, 60, 5);
        assert!(t.pty.is_none() && t.term.dump().contains("could not be started"));
    }

    #[test]
    fn mouse_reports() {
        let mut t = start("stty raw -echo; printf 'ok'; head -c 25 | od -An -c | tr -d ' \\n'", 60, 9);
        until(&mut t, |t| t.term.dump().starts_with("ok"));
        t.term.mouse_sgr = true;
        t.mouse(1, true, false, 4, 2);
        t.mouse(1, false, false, 4, 2);
        t.mouse(5, true, false, 0, 0);
        until(&mut t, |t| t.ended);
        assert!(t.term.dump().starts_with("ok033[<0;5;3M033[<0;5;3m033[<65;1"), "{}", t.term.dump());
    }

    #[test]
    fn colours_of_a_cell() {
        let pal = term::VGA_COLOURS;
        let mut t = Term::new(9, 1);
        t.feed(b"\x1b[1;34ma\x1b[0;7mb\x1b[0mc");
        assert_eq!(cell_colours(&t.row(0, 0)[0], &pal), (0x5555ff, 0));
        assert_eq!(cell_colours(&t.row(0, 0)[1], &pal), (0, 0xaaaaaa));
        assert_eq!(cell_colours(&t.row(0, 0)[2], &pal), (0xaaaaaa, 0));
    }
}
