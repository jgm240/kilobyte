//! A small X client: enough to be the window manager of an X server that draws
//! into memory, to work its mouse and keyboard, and to share the clipboard.
use crate::keys::{Key, Sym, ALT, CTRL, SHIFT, SUPER};
use crate::sys::{self, PollFd, POLLIN};
use std::collections::{HashMap, VecDeque};
use std::io::{self, ErrorKind};
use std::fs::File;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub type Id = u32;
type Packet = Vec<u8>;

pub const ANY: u32 = 0;
pub const ATOM: u32 = 4;
pub const CARDINAL: u32 = 6;
pub const WINDOW: u32 = 33;

pub fn u16_at(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
pub fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn padded(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.resize(b.len().div_ceil(4) * 4, 0);
    v
}
fn bad(why: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, why.to_string())
}

/// What happened there.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// A window wants to be seen.
    Map(Id),
    /// A window wants another place: which of (x, y, w, h) it named, and them.
    Place(Id, u16, [i32; 4]),
    Gone(Id),
    Property(Id, u32),
    /// Window, what it is about, five numbers.
    Message(Id, u32, [u32; 5]),
    Damage,
    /// Another program there has something copied.
    Copied,
    /// It asks for what was copied here: the event as it came.
    Wanted(Packet),
    /// What we asked for is in this property (0: there is none).
    Arrived(u32),
}

pub struct X {
    /// The socket, whatever kind it is.
    s: File,
    out: Vec<u8>,
    buf: Vec<u8>,
    seq: u16,
    next: Id,
    pub root: Id,
    /// Our own window, never seen: it owns what is copied.
    pub me: Id,
    /// Bits of a pixel of the screen, those that count and all of them.
    pub depth: u8,
    pub bpp: u8,
    events: VecDeque<Packet>,
    atoms: HashMap<String, u32>,
    first_code: u8,
    last_code: u8,
    per: usize,
    keymap: Vec<u32>,
    /// Key codes without a meaning, for letters the layout has not.
    spare: Vec<u8>,
    turn: usize,
    test: u8,
    damage: (u8, u8),
    fixes: (u8, u8),
    hurt: Id,
    /// The kind of request it refused last.
    no: u8,
}

impl X {
    /// Be the window manager of display `n`.
    pub fn connect(n: u32, cookie: &[u8; 16]) -> io::Result<X> {
        let s = UnixStream::connect(format!("/tmp/.X11-unix/X{}", n))?;
        s.set_nonblocking(true)?;
        let mut x = X::hello(File::from(OwnedFd::from(s)), Some(cookie), 3)?;
        x.manage()?;
        Ok(x)
    }

    /// Be an ordinary program on a display, with what ~/.Xauthority says.
    pub fn join(host: &str, n: u32) -> io::Result<X> {
        let near = host.is_empty() || host == "unix";
        let s: OwnedFd = if near {
            let s = UnixStream::connect(format!("/tmp/.X11-unix/X{}", n))?;
            s.set_nonblocking(true)?;
            s.into()
        } else {
            let s = std::net::TcpStream::connect((host, 6000 + n as u16))?;
            s.set_nonblocking(true)?;
            let _ = s.set_nodelay(true);
            s.into()
        };
        let mut x = X::hello(File::from(s), cookie_for(n).as_ref(), 25)?;
        x.read_keys()?;
        x.me = x.id();
        let (me, root) = (x.me, x.root);
        x.request(1, 0, &[me, root, 0, 1 | 1 << 16, 2 << 16, 0, 0]);
        Ok(x)
    }

    /// (A server that has just been started takes a call at once, but answers
    /// only when it has set up the screen: seconds, on a slow computer.)
    fn hello(s: File, cookie: Option<&[u8; 16]>, patience: u64) -> io::Result<X> {
        let mut x = X {
            s,
            out: vec![],
            buf: vec![],
            seq: 0,
            next: 0,
            root: 0,
            me: 0,
            events: VecDeque::new(),
            atoms: HashMap::new(),
            first_code: 8,
            last_code: 255,
            per: 1,
            keymap: vec![],
            spare: vec![],
            turn: 0,
            test: 0,
            damage: (0, 0),
            fixes: (0, 0),
            hurt: 0,
            no: 0,
            depth: 24,
            bpp: 32,
        };
        let name = b"MIT-MAGIC-COOKIE-1";
        match cookie {
            Some(c) => {
                x.out.extend([b'l', 0, 11, 0, 0, 0, name.len() as u8, 0, 16, 0, 0, 0]);
                x.out.extend(padded(name));
                x.out.extend(c);
            }
            None => x.out.extend([b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        }
        x.flush()?;
        let end = Instant::now() + Duration::from_secs(patience);
        let hello = loop {
            x.fill()?;
            if x.buf.len() >= 8 {
                let all = 8 + u16_at(&x.buf, 6) as usize * 4;
                if x.buf.len() >= all {
                    break x.buf.drain(..all).collect::<Vec<u8>>();
                }
            }
            x.wait(end)?;
        };
        if hello[0] != 1 {
            let why = String::from_utf8_lossy(hello.get(8..8 + hello[1] as usize).unwrap_or(&[])).trim().to_string();
            return Err(bad(&format!("the X server said no: {}", why)));
        }
        x.next = u32_at(&hello, 12);
        let (first, last) = (hello[34], hello[35]);
        let formats = hello[29] as usize;
        let list = 40 + (u16_at(&hello, 24) as usize).div_ceil(4) * 4;
        let screen = list + formats * 8;
        x.root = u32_at(&hello, screen);
        x.depth = hello.get(screen + 38).copied().unwrap_or(24);
        x.bpp = (0..formats).map(|i| list + i * 8).find(|i| hello.get(*i) == Some(&x.depth)).map_or(32, |i| hello[i + 1]);
        x.first_code = first;
        x.last_code = last;
        Ok(x)
    }

    /// What every key means.
    pub fn read_keys(&mut self) -> io::Result<()> {
        let n = self.last_code - self.first_code + 1;
        let first = self.first_code;
        self.raw(101, 0, &[first, n, 0, 0]);
        let k = self.reply()?;
        self.per = (k[1] as usize).max(1);
        self.keymap = k[32..].chunks_exact(4).map(|c| u32_at(c, 0)).collect();
        Ok(())
    }
    pub fn meanings(&self, code: u8) -> &[u32] {
        let at = (code.saturating_sub(self.first_code)) as usize * self.per;
        self.keymap.get(at..at + self.per).unwrap_or(&[])
    }

    /// Look after the windows of the others.
    fn manage(&mut self) -> io::Result<()> {
        let x = self;
        x.test = x.extension("XTEST")?.0;
        x.damage = x.extension("DAMAGE")?;
        x.fixes = x.extension("XFIXES")?;
        // (both want to be told which version we speak)
        for (op, major, minor) in [(x.fixes.0, 5u32, 0u32), (x.damage.0, 1, 1)] {
            x.request(op, 0, &[major, minor]);
            x.reply()?;
        }
        x.read_keys()?;
        let first = x.first_code;
        x.spare = x.keymap.chunks(x.per).enumerate().filter(|(_, c)| c.iter().all(|s| *s == 0)).map(|(i, _)| first + i as u8).take(24).collect();

        // The windows of the others come through us.
        x.request(2, 0, &[x.root, 0x800, 0x100000 | 0x80000]);
        x.me = x.id();
        let (me, root) = (x.me, x.root);
        x.request(1, 0, &[me, root, 0, 1 | 1 << 16, 2 << 16, 0, 0]);
        let (op, op2) = (x.fixes.0, x.damage.0);
        let clip = x.atom("CLIPBOARD")?;
        x.request(op, 2, &[me, clip, 1]);
        x.request(op, 29, &[root]); // (the pointer in the picture: the desktop has its own)
        x.hurt = x.id();
        let hurt = x.hurt;
        x.request(op2, 1, &[hurt, root, 3]);
        x.flush()
    }

    pub fn fd(&self) -> RawFd {
        self.s.as_raw_fd()
    }
    pub fn id(&mut self) -> Id {
        self.next += 1;
        self.next
    }

    // --- requests ---------------------------------------------------------------
    pub fn raw(&mut self, op: u8, detail: u8, body: &[u8]) {
        let body = padded(body);
        self.out.extend([op, detail]);
        self.out.extend(((1 + body.len() / 4) as u16).to_le_bytes());
        self.out.extend(body);
        self.seq = self.seq.wrapping_add(1);
    }
    pub fn request(&mut self, op: u8, detail: u8, words: &[u32]) {
        let b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        self.raw(op, detail, &b);
    }
    pub fn flush(&mut self) -> io::Result<()> {
        let end = Instant::now() + Duration::from_secs(3);
        while !self.out.is_empty() {
            let n = sys::write_some(self.s.as_raw_fd(), &self.out)?;
            self.out.drain(..n);
            if n == 0 {
                if Instant::now() > end {
                    return Err(ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(())
    }
    fn wait(&self, end: Instant) -> io::Result<()> {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        sys::wait_for(&mut [PollFd { fd: self.s.as_raw_fd(), events: POLLIN, revents: 0 }], left.as_millis() as i32 + 1);
        Ok(())
    }
    /// Take in what has come.
    fn fill(&mut self) -> io::Result<()> {
        let mut b = [0u8; 16384];
        loop {
            match sys::read_some(self.s.as_raw_fd(), &mut b) {
                Some(0) => return Ok(()),
                Some(n) => self.buf.extend(&b[..n]),
                None => return Err(ErrorKind::UnexpectedEof.into()),
            }
        }
    }
    fn packet(&mut self) -> Option<Packet> {
        if self.buf.len() < 32 {
            return None;
        }
        let n = if matches!(self.buf[0] & 0x7f, 1 | 35) { 32 + u32_at(&self.buf, 4) as usize * 4 } else { 32 };
        (self.buf.len() >= n).then(|| self.buf.drain(..n).collect())
    }
    /// The answer to the request made last.
    pub fn reply(&mut self) -> io::Result<Packet> {
        self.flush()?;
        let end = Instant::now() + Duration::from_secs(3);
        loop {
            self.fill()?;
            while let Some(p) = self.packet() {
                match p[0] {
                    1 if u16_at(&p, 2) == self.seq => return Ok(p),
                    0 if u16_at(&p, 2) == self.seq => return Err(bad("the X server refused")),
                    // (errors about windows that have just gone)
                    0 => {
                        self.no = p[10];
                        complain(&p)
                    }
                    1 => {}
                    _ => self.events.push_back(p),
                }
            }
            self.wait(end)?;
        }
    }
    /// Was the last thing it did not like a request of this kind?
    pub fn refused(&mut self, op: u8) -> bool {
        std::mem::take(&mut self.no) == op
    }
    pub fn extension(&mut self, name: &str) -> io::Result<(u8, u8)> {
        let mut b = vec![name.len() as u8, 0, 0, 0];
        b.extend(name.as_bytes());
        self.raw(98, 0, &b);
        let r = self.reply()?;
        if r[8] == 1 { Ok((r[9], r[10])) } else { Err(bad(name)) }
    }
    pub fn atom(&mut self, name: &str) -> io::Result<u32> {
        if let Some(a) = self.atoms.get(name) {
            return Ok(*a);
        }
        let mut b = vec![name.len() as u8, 0, 0, 0];
        b.extend(name.as_bytes());
        self.raw(16, 0, &b);
        let a = u32_at(&self.reply()?, 8);
        self.atoms.insert(name.into(), a);
        Ok(a)
    }
    pub fn set(&mut self, w: Id, name: &str, kind: u32, v: &[u32]) -> io::Result<()> {
        let a = self.atom(name)?;
        let mut words = vec![w, a, kind, 32, v.len() as u32];
        words.extend(v);
        self.request(18, 0, &words);
        Ok(())
    }
    pub fn set_text(&mut self, w: Id, prop: u32, kind: u32, t: &[u8]) {
        let mut b: Vec<u8> = [w, prop, kind, 8, t.len() as u32].iter().flat_map(|v| v.to_le_bytes()).collect();
        b.extend(t);
        self.raw(18, 0, &b);
    }
    /// A property: its type and its bytes.
    pub fn get(&mut self, w: Id, prop: u32, delete: bool) -> io::Result<(u32, Vec<u8>)> {
        self.request(20, delete as u8, &[w, prop, ANY, 0, 1 << 20]);
        let r = self.reply()?;
        let n = u32_at(&r, 16) as usize * (r[1] as usize / 8);
        Ok((u32_at(&r, 8), r.get(32..32 + n).unwrap_or(&[]).to_vec()))
    }
    pub fn numbers(&mut self, w: Id, name: &str) -> Vec<u32> {
        let Ok(a) = self.atom(name) else { return vec![] };
        self.get(w, a, false).map_or(vec![], |(_, b)| b.chunks_exact(4).map(|c| u32_at(c, 0)).collect())
    }
    pub fn text(&mut self, w: Id, name: &str) -> String {
        let Ok(a) = self.atom(name) else { return String::new() };
        self.get(w, a, false).map_or(String::new(), |(_, b)| String::from_utf8_lossy(&b).into_owned())
    }
    /// Its place now: x, y, width, height.
    pub fn place(&mut self, w: Id) -> Option<[i32; 4]> {
        self.request(14, 0, &[w]);
        let r = self.reply().ok()?;
        let v = |i| u16_at(&r, i) as i16 as i32;
        Some([v(12), v(14), v(16), v(18)])
    }
    pub fn put(&mut self, w: Id, p: [i32; 4], front: bool) {
        let mask = 0x1f | if front { 0x40 } else { 0 };
        let mut v = vec![w, mask, p[0] as u32, p[1] as u32, p[2].max(1) as u32, p[3].max(1) as u32, 0];
        if front {
            v.push(0);
        }
        self.request(12, 0, &v);
        self.told(w, p);
    }
    /// Tell a program where its window is (also when nothing changed: some wait
    /// for that).
    pub fn told(&mut self, w: Id, p: [i32; 4]) {
        let mut e = vec![22u8, 0, 0, 0];
        e.extend(w.to_le_bytes());
        e.extend(w.to_le_bytes());
        e.extend(0u32.to_le_bytes());
        for n in [p[0], p[1], p[2], p[3], 0] {
            e.extend((n as i16).to_le_bytes());
        }
        self.send(w, 0x20000, e);
    }
    pub fn watch(&mut self, w: Id) {
        self.request(2, 0, &[w, 0x800, 0x400000]);
    }
    pub fn map(&mut self, w: Id) {
        self.request(8, 0, &[w]);
    }
    pub fn focus(&mut self, w: Id) {
        self.request(42, 1, &[w, 0]);
    }
    fn send(&mut self, w: Id, mask: u32, mut event: Vec<u8>) {
        event.resize(32, 0);
        let mut b: Vec<u8> = [w, mask].iter().flat_map(|v| v.to_le_bytes()).collect();
        b.extend(event);
        self.raw(25, 0, &b);
    }
    /// Tell a program something by WM_PROTOCOLS.
    pub fn tell(&mut self, w: Id, what: &str) -> io::Result<()> {
        let (p, a) = (self.atom("WM_PROTOCOLS")?, self.atom(what)?);
        let mut e = vec![33u8, 32, 0, 0];
        for v in [w, p, a, 0] {
            e.extend(v.to_le_bytes());
        }
        self.send(w, 0, e);
        Ok(())
    }
    pub fn kill(&mut self, w: Id) {
        self.request(113, 0, &[w]);
    }
    /// From now on, say again when the picture changes.
    pub fn seen(&mut self) {
        let (op, d) = (self.damage.0, self.hurt);
        self.request(op, 3, &[d, 0, 0]);
    }

    // --- the clipboard ------------------------------------------------------------
    pub fn own_clip(&mut self) -> io::Result<()> {
        let c = self.atom("CLIPBOARD")?;
        self.request(22, 0, &[self.me, c, 0]);
        Ok(())
    }
    pub fn ask_clip(&mut self) -> io::Result<()> {
        let (c, t, p) = (self.atom("CLIPBOARD")?, self.atom("UTF8_STRING")?, self.atom("MEGABYTE_CLIP")?);
        self.request(24, 0, &[self.me, c, t, p, 0]);
        Ok(())
    }
    /// The pixels of a window, with what lies on it.
    pub fn look(&mut self, w: Id, r: crate::gfx::Rect) -> io::Result<Vec<u32>> {
        let mut out = Vec::with_capacity((r.w * r.h) as usize);
        let two = |a: i32, b: i32| (a as u32 & 0xffff) | (b as u32) << 16;
        for y in (0..r.h).step_by(64) {
            let h = 64.min(r.h - y);
            self.request(73, 2, &[w, two(r.x, r.y + y), two(r.w, h), !0]);
            let p = self.reply()?;
            let wide = (r.w as usize * self.bpp as usize / 8).div_ceil(4) * 4;
            for row in p.get(32..32 + wide * h as usize).ok_or_else(|| bad("too little of a picture"))?.chunks_exact(wide) {
                out.extend(match self.bpp {
                    16 => row.chunks_exact(2).take(r.w as usize).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32).map(|v| (v & 0xf800) << 8 | (v & 0x07e0) << 5 | (v & 0x1f) << 3).collect::<Vec<_>>(),
                    _ => row.chunks_exact(4).take(r.w as usize).map(|b| u32::from_le_bytes([b[0], b[1], b[2], 0])).collect(),
                });
            }
        }
        Ok(out)
    }
    /// Is this a password (some managers say so)? Asked before `ask_clip`.
    pub fn ask_secret(&mut self) -> io::Result<()> {
        let (c, t, p) = (self.atom("CLIPBOARD")?, self.atom("x-kde-passwordManagerHint")?, self.atom("MEGABYTE_SECRET")?);
        self.request(24, 0, &[self.me, c, t, p, 0]);
        Ok(())
    }
    /// Tell the one who asked for the clipboard where it is; 0: not there.
    pub fn told_clip(&mut self, e: &[u8], prop: u32) {
        let (who, sel, target) = (u32_at(e, 12), u32_at(e, 16), u32_at(e, 20));
        let mut a = vec![31u8, 0, 0, 0];
        a.extend(&e[4..8]);
        for v in [who, sel, target, prop] {
            a.extend(v.to_le_bytes());
        }
        self.send(who, 0, a);
    }
    /// Give `text` to the one who asked for it (`Event::Wanted`).
    pub fn give_clip(&mut self, e: &[u8], text: &str) -> io::Result<()> {
        let (who, target, mut prop) = (u32_at(e, 12), u32_at(e, 20), u32_at(e, 24));
        let (utf8, targets) = (self.atom("UTF8_STRING")?, self.atom("TARGETS")?);
        if prop == 0 {
            prop = target;
        }
        // (one request holds a quarter of a megabyte)
        if target == targets {
            self.request(18, 0, &[who, prop, ATOM, 32, 2, targets, utf8]);
        } else if target == utf8 && text.len() < 240_000 {
            self.set_text(who, prop, utf8, text.as_bytes());
        } else {
            prop = 0;
        }
        self.told_clip(e, prop);
        Ok(())
    }

    /// Pixels for a part of a window.
    pub fn picture(&mut self, w: Id, gc: Id, r: crate::gfx::Rect, d: &[u8]) {
        let mut b: Vec<u8> = Vec::with_capacity(d.len() + 24);
        for v in [w, gc, r.w as u32 & 0xffff | (r.h as u32) << 16, r.x as u32 & 0xffff | (r.y as u32) << 16, (self.depth as u32) << 8] {
            b.extend(v.to_le_bytes());
        }
        b.extend(d);
        self.raw(72, 2, &b);
    }
    /// Ask whoever looks after the windows for something.
    pub fn ask_wm(&mut self, w: Id, what: &str, v: [u32; 5]) -> io::Result<()> {
        let a = self.atom(what)?;
        let mut e = vec![33u8, 32, 0, 0];
        for n in [w, a].into_iter().chain(v) {
            e.extend(n.to_le_bytes());
        }
        let root = self.root;
        self.send(root, 0x180000, e);
        Ok(())
    }
    /// Everything that came, as it came.
    pub fn packets(&mut self) -> io::Result<Vec<Packet>> {
        self.flush()?;
        let r = self.fill();
        while let Some(p) = self.packet() {
            match p[0] {
                0 => complain(&p),
                1 => {}
                _ => self.events.push_back(p),
            }
        }
        r?;
        Ok(std::mem::take(&mut self.events).into())
    }

    // --- the mouse and the keys ------------------------------------------------------
    fn fake(&mut self, kind: u8, detail: u8, x: i32, y: i32) {
        let mut b = [0u8; 32];
        b[0] = kind;
        b[1] = detail;
        b[20..22].copy_from_slice(&(x as i16).to_le_bytes());
        b[22..24].copy_from_slice(&(y as i16).to_le_bytes());
        let op = self.test;
        self.raw(op, 2, &b);
    }
    pub fn pointer(&mut self, x: i32, y: i32) {
        self.fake(6, 0, x, y);
    }
    pub fn button(&mut self, b: u8, down: bool) {
        self.fake(if down { 4 } else { 5 }, b, 0, 0);
    }
    /// So that `key` works on a server whose windows we do not look after alone.
    pub fn may_press(&mut self) {
        self.test = self.extension("XTEST").map_or(0, |e| e.0);
    }
    /// No key ends the X server.
    pub fn disarm(&mut self) {
        const END: u32 = 0xfed5;
        for i in 0..self.keymap.len() / self.per {
            let row = &mut self.keymap[i * self.per..(i + 1) * self.per];
            if row.contains(&END) {
                let plain = row[0];
                row.iter_mut().filter(|s| **s == END).for_each(|s| *s = plain);
                let mut w = vec![u32::from_le_bytes([self.first_code + i as u8, self.per as u8, 0, 0])];
                w.extend(&*row);
                self.request(100, 1, &w);
            }
        }
    }
    /// All keys that mean this, with or without another one.
    pub fn codes(&self, sym: u32) -> Vec<u8> {
        self.keymap.chunks(self.per).enumerate().filter(|(_, c)| c.iter().take(2).any(|s| *s == sym)).map(|(i, _)| self.first_code + i as u8).collect()
    }
    /// The key code with this meaning, and whether it needs Shift and AltGr.
    fn code(&mut self, sym: u32) -> Option<(u8, bool, bool)> {
        for s in [Some(sym), old_name(sym)].into_iter().flatten() {
            if let Some(k) = key_for(&self.keymap, self.per, self.first_code, s) {
                return Some(k);
            }
        }
        // A letter this layout has not: a key without a meaning gets it.
        let c = *self.spare.get(self.turn % self.spare.len().max(1))?;
        self.turn += 1;
        let at = (c - self.first_code) as usize * self.per;
        for (i, s) in self.keymap[at..at + self.per].iter_mut().enumerate() {
            *s = if i < 2 { sym } else { 0 };
        }
        let mut words = vec![u32::from_le_bytes([c, self.per as u8, 0, 0])];
        words.extend(&self.keymap[at..at + self.per]);
        self.request(100, 1, &words);
        Some((c, false, false))
    }
    pub fn key(&mut self, k: &Key) {
        if self.test == 0 {
            return;
        }
        let Some(sym) = keysym(k.sym) else { return };
        let letter = matches!(k.sym, Sym::Char(_));
        let short = k.mods & (CTRL | ALT | SUPER) != 0;
        // (Ctrl+Shift+T: the key is T, whatever the letter looks like)
        let sym = if letter && short && (0x41..=0x5a).contains(&sym) { sym + 0x20 } else { sym };
        let Some((code, shifted, third)) = self.code(sym) else { return };
        let shift = if letter && !short { shifted } else { shifted || k.mods & SHIFT != 0 };
        let mods: Vec<u8> = [(k.mods & CTRL != 0, 0xffe3), (k.mods & ALT != 0, 0xffe9), (k.mods & SUPER != 0, 0xffeb), (shift, 0xffe1), (third, 0xfe03)]
            .into_iter()
            .filter(|m| m.0)
            .filter_map(|m| self.code(m.1).map(|c| c.0))
            .collect();
        mods.iter().for_each(|m| self.fake(2, *m, 0, 0));
        self.fake(2, code, 0, 0);
        self.fake(3, code, 0, 0);
        mods.iter().rev().for_each(|m| self.fake(3, *m, 0, 0));
    }

    // --- what happened -------------------------------------------------------------------
    pub fn events(&mut self) -> io::Result<Vec<Event>> {
        self.flush()?;
        let r = self.fill();
        while let Some(p) = self.packet() {
            match p[0] {
                0 => complain(&p),
                1 => {}
                _ => self.events.push_back(p),
            }
        }
        r?;
        let (damage, fixes, me) = (self.damage.1, self.fixes.1, self.me);
        Ok(std::mem::take(&mut self.events).into_iter().filter_map(|p| event(p, damage, fixes, me)).collect())
    }
}

/// (for tests: MEGABYTE_X=1 shows what the X server did not like)
fn complain(p: &[u8]) {
    if std::env::var_os("MEGABYTE_X").is_some() {
        eprintln!("X error {} for {:#x}, request {}.{}", p[1], u32_at(p, 4), p[10], u16_at(p, 8));
    }
}

fn event(p: Packet, damage: u8, fixes: u8, me: Id) -> Option<Event> {
    let w = |i| u32_at(&p, i);
    let s = |i| u16_at(&p, i) as i16 as i32;
    Some(match p[0] & 0x7f {
        20 => Event::Map(w(8)),
        23 => Event::Place(w(8), u16_at(&p, 26), [s(16), s(18), u16_at(&p, 20) as i32, u16_at(&p, 22) as i32]),
        17 | 18 => Event::Gone(w(8)),
        28 => Event::Property(w(4), w(8)),
        33 => Event::Message(w(4), w(8), [w(12), w(16), w(20), w(24), w(28)]),
        30 => Event::Wanted(p),
        31 => Event::Arrived(w(20)),
        c if c == damage => Event::Damage,
        c if c == fixes && w(8) != me && w(8) != 0 => Event::Copied,
        _ => return None,
    })
}

/// The key that makes this, whether with Shift and with AltGr. Those that every
/// keyboard has come first: "(" is Shift and a digit, not the key of a rare
/// keypad, which another computer at the end of a line does not know.
fn key_for(map: &[u32], per: usize, first: u8, sym: u32) -> Option<(u8, bool, bool)> {
    const USUAL: usize = 108;
    let find = |most: usize, col: usize| map.chunks(per.max(1)).take((most + 1).saturating_sub(first as usize)).position(|c| c.get(col) == Some(&sym)).map(|i| first + i as u8);
    let has_third = find_sym(map, per, 0xfe03);
    for (most, cols) in [(USUAL, &[0usize, 1, 4, 5][..]), (255, &[0, 1])] {
        for col in cols.iter().filter(|c| **c < 2 || has_third) {
            if let Some(k) = find(most, *col) {
                return Some((k, col % 2 == 1, *col >= 4));
            }
        }
    }
    None
}
/// Letters of central Europe and the euro have numbers from before Unicode, which
/// the keyboards still use: those of ISO 8859-2, and 256.
fn old_name(sym: u32) -> Option<u32> {
    const SMALL: &str = "ą\u{1b1}ł\u{1b3}ľ\u{1b5}ś\u{1b6}š\u{1b9}ş\u{1ba}ť\u{1bb}ź\u{1bc}ž\u{1be}ż\u{1bf}ŕ\u{1e0}ă\u{1e3}ĺ\u{1e5}ć\u{1e6}č\u{1e8}ę\u{1ea}ě\u{1ec}ď\u{1ef}đ\u{1f0}ń\u{1f1}ň\u{1f2}ő\u{1f5}ř\u{1f8}ů\u{1f9}ű\u{1fb}ţ\u{1fe}";
    let c = char::from_u32(sym.checked_sub(0x0100_0000)?)?;
    if c == '€' {
        return Some(0x20ac);
    }
    let small = c.to_lowercase().next()?;
    let mut v = SMALL.chars();
    while let (Some(a), Some(n)) = (v.next(), v.next()) {
        if a == small {
            let n = n as u32;
            return Some(if c == small { n } else if n < 0x1c0 { n - 0x10 } else { n - 0x20 });
        }
    }
    None
}
fn find_sym(map: &[u32], per: usize, sym: u32) -> bool {
    map.chunks(per.max(1)).any(|c| c.first() == Some(&sym))
}

/// The number X has for a key.
pub fn keysym(s: Sym) -> Option<u32> {
    Some(match s {
        Sym::Char(c) => match c as u32 {
            n @ (0x20..=0x7e | 0xa0..=0xff) => n,
            n if n > 0xff => 0x0100_0000 | n,
            _ => return None,
        },
        Sym::Enter => 0xff0d,
        Sym::Backspace => 0xff08,
        Sym::Tab => 0xff09,
        Sym::Esc => 0xff1b,
        Sym::Home => 0xff50,
        Sym::Left => 0xff51,
        Sym::Up => 0xff52,
        Sym::Right => 0xff53,
        Sym::Down => 0xff54,
        Sym::PageUp => 0xff55,
        Sym::PageDown => 0xff56,
        Sym::End => 0xff57,
        Sym::Insert => 0xff63,
        Sym::Delete => 0xffff,
        Sym::F(n) => 0xffbd + n as u32,
        _ => return None,
    })
}

/// The key for display `n` in ~/.Xauthority: parts, each with its length in two
/// bytes (big end first): address, display, kind, key.
fn cookie_for(n: u32) -> Option<[u8; 16]> {
    let f = std::env::var_os("XAUTHORITY").map(std::path::PathBuf::from).unwrap_or_else(|| crate::look::home().join(".Xauthority"));
    cookie_in(&std::fs::read(f).ok()?, n)
}
fn cookie_in(d: &[u8], n: u32) -> Option<[u8; 16]> {
    let mut at = 0;
    while at + 2 < d.len() {
        at += 2;
        let mut part = || {
            let len = u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]) as usize;
            let v = d.get(at + 2..at + 2 + len)?;
            at += 2 + len;
            Some(v)
        };
        let (_, number, kind, key) = (part()?, part()?, part()?, part()?);
        if (number.is_empty() || number == n.to_string().as_bytes()) && kind == b"MIT-MAGIC-COOKIE-1" {
            return key.try_into().ok();
        }
    }
    None
}

/// The file by which programs may use the display (.Xauthority).
pub fn authority(cookie: &[u8; 16]) -> Vec<u8> {
    // (any address, any display)
    let mut v = vec![0xff, 0xff, 0, 0, 0, 0];
    for part in [&b"MIT-MAGIC-COOKIE-1"[..], &cookie[..]] {
        v.extend((part.len() as u16).to_be_bytes());
        v.extend(part);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_everybody_has_come_first() {
        // codes from 8: E with AltGr, 9, AltGr itself, and far away a keypad with a bracket
        let mut map = vec![0u32; 6 * 200];
        let mut set = |code: usize, v: &[u32]| map[(code - 8) * 6..(code - 8) * 6 + v.len()].copy_from_slice(v);
        set(26, &[0x65, 0x45, 0x65, 0x45, 0x20ac, 0xa2]);
        set(18, &[0x39, 0x28]);
        set(108, &[0xfe03]);
        set(187, &[0x28]);
        set(188, &[0x29]);
        let k = |m: &[u32], s| key_for(m, 6, 8, s);
        assert_eq!(k(&map, 0x65), Some((26, false, false)));
        assert_eq!(k(&map, 0x28), Some((18, true, false)));
        assert_eq!(k(&map, 0x29), Some((188, false, false)));
        assert_eq!(k(&map, 0x20ac), Some((26, false, true)));
        assert_eq!(k(&map, 0xa2), Some((26, true, true)));
        assert_eq!(k(&map, 0x1234), None);
        let old = |c: char| old_name(keysym(Sym::Char(c)).unwrap());
        assert_eq!([old('€'), old('ł'), old('Ł'), old('č'), old('Č'), old('a'), old('ж')], [Some(0x20ac), Some(0x1b3), Some(0x1a3), Some(0x1e8), Some(0x1c8), None, None]);
        map[(108 - 8) * 6] = 0;
        assert_eq!(k(&map, 0x20ac), None);
    }

    #[test]
    fn keys_have_numbers() {
        assert_eq!(keysym(Sym::Char('a')), Some(0x61));
        assert_eq!(keysym(Sym::Char('ü')), Some(0xfc));
        assert_eq!(keysym(Sym::Char('€')), Some(0x010020ac));
        assert_eq!(keysym(Sym::F(5)), Some(0xffc2));
        assert_eq!(keysym(Sym::Mute), None);
    }

    #[test]
    fn events_are_understood() {
        let mut p = vec![0u8; 32];
        p[0] = 20;
        p[8] = 7;
        assert_eq!(event(p.clone(), 91, 87, 1), Some(Event::Map(7)));
        p[0] = 91;
        assert_eq!(event(p.clone(), 91, 87, 1), Some(Event::Damage));
        p[0] = 87;
        assert_eq!(event(p.clone(), 91, 87, 1), Some(Event::Copied));
        // (what we copied ourselves is no news)
        assert_eq!(event(p.clone(), 91, 87, 7), None);
        p[0] = 0x80 | 33;
        p[4] = 9;
        assert_eq!(event(p, 91, 87, 1), Some(Event::Message(9, 7, [0; 5])));
    }

    #[test]
    fn the_authority_file_is_for_any_address() {
        let a = authority(&[5; 16]);
        assert_eq!(a.len(), 6 + 2 + 18 + 2 + 16);
        assert_eq!(&a[..8], &[0xff, 0xff, 0, 0, 0, 0, 0, 18]);
        assert_eq!(cookie_in(&authority(&[7; 16]), 3), Some([7; 16]));
        assert!(cookie_in(&[1, 0, 9, 9], 0).is_none() && cookie_in(b"", 0).is_none());
    }
}
