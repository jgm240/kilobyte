//! The computer's own screen, keyboard, mouse and touchpad: the framebuffer
//! (/dev/fb0), the text console it belongs to, and /dev/input.
use crate::gfx::{Canvas, Rect};
use crate::keys::{Key, Keymap, Mods, Sym, ALT, ALTGR, CTRL, SHIFT, SUPER};
use crate::sys::{self, Map};
use std::collections::HashMap;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::time::{Duration, Instant};

const KDSETMODE: u64 = 0x4B3A;
const KDSKBMODE: u64 = 0x4B45;
const VT_GETSTATE: u64 = 0x5603;
const VT_SETMODE: u64 = 0x5602;
const VT_RELDISP: u64 = 0x5605;
const VT_ACTIVATE: u64 = 0x5606;
const FBIOGET_VSCREENINFO: u64 = 0x4600;
const FBIOPUT_VSCREENINFO: u64 = 0x4601;
const FBIOBLANK: u64 = 0x4611;
const FB_ACTIVATE_FORCE: u32 = 128;

/// What the hardware did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key(Key),
    /// A key let go (games want to know; a letter is always the small one).
    Released(Sym),
    /// The pointer is here now.
    Move(i32, i32),
    /// Left 1, middle 2, right 3; pressed or let go.
    Button(u8, bool),
    /// Lines to scroll, down is positive.
    Wheel(i32),
}

// --- the screen ------------------------------------------------------------------
/// Set in a pixel of the desktop's picture where the bare wallpaper is.
pub const WALL: u32 = 1 << 24;
/// A pixel of an X program's window: the screen shows its own pixels of it
/// from `SHEET`, which has all of them (see xapp.rs).
pub const FINE: u32 = 1 << 25;
/// How many monitors there were when the graphics card could not show them
/// (so that it is not tried again and again).
static TRIED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
thread_local! {
    /// X programs' windows in all the pixels of the screen (scale times the desktop).
    pub static SHEET: std::cell::RefCell<Canvas> = std::cell::RefCell::new(Canvas::new(0, 0));
}

/// `n`: 1 a little to 3 very warm.
fn warm(p: u32, n: i32) -> u32 {
    let (g, b) = (p >> 8 & 255, p & 255);
    let (kg, kb) = [(236, 190), (215, 138), (188, 78)][(n - 1).clamp(0, 2) as usize];
    (p & 0xff0000) | (g * kg >> 8) << 8 | (b * kb >> 8)
}

/// White as the night light has it.
pub fn warmed(n: i32) -> u32 {
    if n > 0 { warm(0xffffff, n) } else { 0xffffff }
}

/// Where the pixels go.
enum Target {
    Map(Map),
    /// Memory of our own, for an X server: with what is new in it.
    Memory(Vec<u8>, Rect),
}

pub struct Screen {
    map: Target,
    _fd: Option<OwnedFd>,
    xres: i32,
    yres: i32,
    start: usize,
    stride: usize,
    bpp: usize,
    /// Red is the low byte (some old graphics cards).
    swapped: bool,
    pub scale: i32,
    row: Vec<u8>,
    /// The wallpaper with every pixel of the screen. Where the desktop's
    /// picture says so (`WALL`), it is shown instead.
    pub wall: Option<Canvas>,
    /// Night light: less blue.
    pub warm: i32,
    /// Without a framebuffer: the graphics driver itself.
    card: Option<crate::drm::Card>,
}

/// The driver of the screen: "i915drmfb", or "EFI VGA" for the firmware's.
fn fb_name() -> String {
    std::fs::read_to_string("/sys/class/graphics/fb0/name").unwrap_or_default().trim().to_string()
}

/// The screen is still the one the firmware left, and a graphics card is there
/// whose driver will take it over. Nobody may draw into it then: with some
/// Intel graphics the computer stands still when that happens in the middle of
/// the change.
pub fn changes_hands() -> bool {
    let cards = std::fs::read_dir("/sys/bus/pci/devices").into_iter().flatten().flatten().map(|e| e.path()).filter_map(|d| {
        let f = |n: &str| std::fs::read_to_string(d.join(n)).unwrap_or_default().trim().to_string();
        f("class").starts_with("0x03").then(|| f("vendor"))
    });
    taken_over(&fb_name(), &cards.collect::<Vec<_>>())
}
fn taken_over(fb: &str, cards: &[String]) -> bool {
    let firmware = !fb.contains("drm") || fb.contains("simpledrm");
    firmware && cards.iter().any(|v| ["0x8086", "0x1002", "0x10de"].contains(&v.as_str()))
}

impl Screen {
    pub fn open() -> io::Result<Screen> {
        // (/dev/fb0 shows one picture: with two monitors the graphics card itself)
        let n = crate::drm::monitors_plugged();
        if crate::drm::How::wanted() != crate::drm::How::One && n > 1 {
            match Screen::card() {
                Ok(s) => return Ok(s),
                // (not again for as many monitors: see plugs_changed)
                Err(_) => TRIED.store(n, std::sync::atomic::Ordering::Relaxed),
            }
        }
        Screen::framebuffer().or_else(|e| Screen::card().map_err(|d| io::Error::other(format!("/dev/fb0: {}; /dev/dri: {}", e, d))))
    }

    fn card() -> io::Result<Screen> {
        let (card, fd, map) = crate::drm::open()?;
        let (xres, yres, stride) = (card.w, card.h, card.stride);
        Ok(Screen { map: Target::Map(map), _fd: Some(fd), xres, yres, start: 0, stride, bpp: 32, swapped: false, scale: 1, row: vec![], wall: None, warm: 0, card: Some(card) })
    }

    /// Where each monitor's part of the picture is, in the screen's pixels,
    /// the computer's own first.
    pub fn screens(&self) -> Vec<Rect> {
        match &self.card {
            Some(c) => c.screens(),
            None => vec![Rect::new(0, 0, self.xres, self.yres)],
        }
    }

    /// Whether a monitor was plugged in or out, so that it has to be opened again.
    pub fn plugs_changed(&self) -> bool {
        match (&self.card, &self._fd) {
            (Some(c), Some(_)) => c.plugs_changed(),
            // (one picture for all: only a second monitor makes a difference)
            (None, Some(_)) => {
                let n = crate::drm::monitors_plugged();
                n > 1 && n != TRIED.load(std::sync::atomic::Ordering::Relaxed) && crate::drm::How::wanted() != crate::drm::How::One
            }
            _ => false,
        }
    }

    fn framebuffer() -> io::Result<Screen> {
        let fd = sys::open_rw("/dev/fb0")?;
        let mut v = [0u32; 40];
        sys::ioctl_ref(fd.as_raw_fd(), FBIOGET_VSCREENINFO, &mut v)?;
        let num = |n: &str| std::fs::read_to_string(format!("/sys/class/graphics/fb0/{}", n)).ok().and_then(|s| s.trim().parse::<usize>().ok());
        let bpp = v[6] as usize;
        if !matches!(bpp, 16 | 24 | 32) {
            return Err(io::Error::other(format!("the screen has {} bits a pixel", bpp)));
        }
        let stride = num("stride").unwrap_or(v[2] as usize * bpp / 8);
        // A graphics driver shows its picture only when somebody sets the mode:
        // usually the text console with its first line. In a quiet start there
        // is none, and the screen would stay as the firmware left it.
        if fb_name().contains("drm") {
            let mut set = v;
            set[21] = FB_ACTIVATE_FORCE;
            let _ = sys::ioctl_ref(fd.as_raw_fd(), FBIOPUT_VSCREENINFO, &mut set);
            let _ = sys::ioctl_int(fd.as_raw_fd(), FBIOBLANK, 0);
        }
        let map = Map::new(fd.as_raw_fd(), stride * v[3].max(v[1]) as usize, true)?;
        let start = v[5] as usize * stride + v[4] as usize * bpp / 8;
        Ok(Screen { map: Target::Map(map), _fd: Some(fd), xres: v[0] as i32, yres: v[1] as i32, start, stride, bpp, swapped: v[8] == 0, scale: 1, row: vec![], wall: None, warm: 0, card: None })
    }

    /// Switch the screen off (true) or on again; what is drawn meanwhile is
    /// there when it comes back.
    pub fn dark(&mut self, on: bool) {
        let Some(fd) = self._fd.as_ref().map(|f| f.as_raw_fd()) else { return };
        match &self.card {
            Some(card) => card.power(fd, !on),
            // (4: FB_BLANK_POWERDOWN, 0: on)
            None => {
                let _ = sys::ioctl_int(fd, FBIOBLANK, if on { 4 } else { 0 });
            }
        }
    }

    /// Not a real one: `changed` gives what was drawn.
    pub fn memory(w: i32, h: i32, bpp: usize) -> Screen {
        let bpp = if bpp == 16 { 16 } else { 32 };
        let stride = (w as usize * bpp / 8).div_ceil(4) * 4;
        Screen { map: Target::Memory(vec![0; stride * h as usize], Rect::default()), _fd: None, xres: w, yres: h, start: 0, stride, bpp, swapped: false, scale: 1, row: vec![], wall: None, warm: 0, card: None }
    }
    /// What is new since the last time, all pixels, bytes a row, bits a pixel.
    pub fn changed(&mut self) -> Option<(Rect, &[u8], usize, usize)> {
        let (stride, bpp) = (self.stride, self.bpp);
        match &mut self.map {
            Target::Memory(d, r) if !r.empty() => Some((std::mem::take(r), d, stride, bpp)),
            _ => None,
        }
    }
    /// That part has to be shown again, as it is.
    pub fn again(&mut self, q: Rect) {
        let all = Rect::new(0, 0, self.xres, self.yres);
        if let Target::Memory(_, r) = &mut self.map {
            *r = r.or(q.and(all));
        }
    }

    /// Every pixel of the desktop is this many pixels of the screen, both ways.
    pub fn set_scale(&mut self, want: i32) {
        let most = (self.xres / 640).min(self.yres / 400).max(1);
        // (the light edition: larger pixels from a television's size on, a quarter as many to draw)
        let tall = if crate::look::light() { 800 } else { 1400 };
        self.scale = if want > 0 { want.min(most) } else if self.yres >= tall { (self.yres / (tall / 2)).min(most) } else { 1 };
    }

    /// The screen's own pixels.
    pub fn full(&self) -> (i32, i32) {
        (self.xres, self.yres)
    }

    /// The desktop's size.
    pub fn size(&self) -> (i32, i32) {
        (self.xres / self.scale, self.yres / self.scale)
    }

    pub fn show(&mut self, c: &Canvas, r: Rect) {
        let (w, h) = self.size();
        let r = r.and(Rect::new(0, 0, w, h)).and(c.all());
        if r.empty() {
            return;
        }
        let n = self.scale as usize;
        SHEET.with_borrow(|s| {
        let sheet = (n > 1 && (s.w, s.h) == (c.w * n as i32, c.h * n as i32)).then_some(&s.px);
        let fine = self.wall.as_ref().filter(|f| (f.w, f.h) == (c.w * n as i32, c.h * n as i32));
        let sw = c.w as usize * n;
        for y in r.y..r.bottom() {
            let i = (y * c.w + r.x) as usize;
            let line = &c.px[i..i + r.w as usize];
            let paper = fine.filter(|_| line.iter().any(|p| p & WALL != 0));
            let sharp = sheet.as_ref().filter(|_| line.iter().any(|p| p & FINE != 0));
            for k in 0..n {
                if k == 0 || paper.is_some() || sharp.is_some() {
                    self.row.clear();
                    for (x, p) in line.iter().enumerate() {
                        for q in 0..n {
                            let p = match (paper, sharp) {
                                (Some(f), _) if p & WALL != 0 => f.px[(y as usize * n + k) * f.w as usize + (r.x as usize + x) * n + q],
                                (_, Some(s)) if p & FINE != 0 => s[(y as usize * n + k) * sw + (r.x as usize + x) * n + q] & 0xffffff,
                                _ => *p,
                            };
                            let p = if self.warm > 0 { warm(p, self.warm) } else { p };
                            let p = if self.swapped { p.swap_bytes() >> 8 } else { p };
                            match self.bpp {
                                32 => self.row.extend((p | 0xff000000).to_le_bytes()),
                                24 => self.row.extend(&p.to_le_bytes()[..3]),
                                _ => self.row.extend(((p >> 8 & 0xf800 | p >> 5 & 0x07e0 | p >> 3 & 0x001f) as u16).to_le_bytes()),
                            }
                        }
                    }
                }
                let at = self.start + (y as usize * n + k) * self.stride + r.x as usize * n * self.bpp / 8;
                match &mut self.map {
                    Target::Map(m) => m.write(at, &self.row),
                    Target::Memory(d, _) => {
                        if let Some(d) = d.get_mut(at..at + self.row.len()) {
                            d.copy_from_slice(&self.row);
                        }
                    }
                }
            }
        }
        });
        let k = self.scale;
        self.again(Rect::new(r.x * k, r.y * k, r.w * k, r.h * k));
        if let Some(c) = &mut self.card {
            c.changed = c.changed.or(Rect::new(r.x * k, r.y * k, r.w * k, r.h * k));
        }
    }

    /// What `c` looks like on it, with all its pixels (without the night light).
    pub fn picture(&mut self, c: &Canvas) -> Canvas {
        let mut m = Screen::memory(self.xres, self.yres, 32);
        m.scale = self.scale;
        std::mem::swap(&mut m.wall, &mut self.wall);
        m.show(c, c.all());
        std::mem::swap(&mut m.wall, &mut self.wall);
        let mut o = Canvas::new(self.xres, self.yres);
        if let Target::Memory(d, _) = &m.map {
            o.px = d.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], 0])).collect();
        }
        o
    }

    /// After the last `show` of a picture: drivers with memory of their own copy it.
    pub fn flush(&mut self) {
        if let Some(c) = &mut self.card {
            c.flush(self._fd.as_ref().map_or(-1, |f| f.as_raw_fd()));
        }
    }

    /// The screen is lent to another program (false), or ours again.
    pub fn ours(&mut self, on: bool) {
        if let Some(c) = &self.card {
            c.master(self._fd.as_ref().map_or(-1, |f| f.as_raw_fd()), on);
        }
    }
}

// --- the console -------------------------------------------------------------------
/// The text console Megabyte was started on, lent to graphics while it runs.
pub struct Console {
    pub fd: OwnedFd,
    pub active: bool,
}

#[repr(C)]
struct VtMode {
    mode: i8,
    waitv: i8,
    leave: i16,
    enter: i16,
    unused: i16,
}

impl Console {
    pub fn open() -> io::Result<Console> {
        let fd = sys::open_rw("/dev/tty")?;
        // (fails on anything that is not a console of this computer)
        sys::ioctl_ref(fd.as_raw_fd(), VT_GETSTATE, &mut [0u16; 3])?;
        Ok(Console { fd, active: true })
    }

    pub fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    pub fn graphics(&mut self) -> io::Result<()> {
        sys::ioctl_ref(self.fd(), VT_SETMODE, &mut VtMode { mode: 1, waitv: 0, leave: sys::SIG_LEAVE as i16, enter: sys::SIG_ENTER as i16, unused: 0 })?;
        sys::ioctl_int(self.fd(), KDSETMODE, 1)?;
        sys::ioctl_int(self.fd(), KDSKBMODE, 4)?; // off: the keys come from /dev/input
        Ok(())
    }

    /// Back to text, as it was. (Also run by itself after a crash.)
    pub fn text(&self) {
        let _ = sys::ioctl_int(self.fd(), KDSKBMODE, 3);
        let _ = sys::ioctl_int(self.fd(), KDSETMODE, 0);
        let _ = sys::ioctl_ref(self.fd(), VT_SETMODE, &mut VtMode { mode: 0, waitv: 0, leave: 0, enter: 0, unused: 0 });
        sys::flush_input(self.fd());
    }

    pub fn keymap(&self) -> Keymap {
        let _ = sys::ioctl_int(self.fd(), KDSKBMODE, 3);
        let m = Keymap::read(self.fd());
        let _ = sys::ioctl_int(self.fd(), KDSKBMODE, 4);
        m
    }

    pub fn leave(&mut self) {
        self.active = false;
        let _ = sys::ioctl_int(self.fd(), VT_RELDISP, 1);
    }

    pub fn enter(&mut self) {
        self.active = true;
        let _ = sys::ioctl_int(self.fd(), VT_RELDISP, 2);
        let _ = sys::ioctl_int(self.fd(), KDSETMODE, 1);
    }

    pub fn switch(&self, n: i32) {
        let _ = sys::ioctl_int(self.fd(), VT_ACTIVATE, n);
    }
}

// --- keyboard, mouse, touchpad ---------------------------------------------------------
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const BTN_LEFT: u16 = 0x110;
const BTN_TOUCH: u16 = 0x14a;
const TOOL_FINGER: u16 = 0x145;
const TOOL_TWO: u16 = 0x14d;
const TOOL_THREE: u16 = 0x14e;

fn ev_get(dir_nr: u64, len: usize) -> u64 {
    2 << 30 | (len as u64) << 16 | 0x4500 | dir_nr
}
const EVIOCGRAB: u64 = 0x4004_4590;
/// _IOW('E', 0x03, unsigned int[2])
const EVIOCSREP: u64 = 0x4008_4503;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Relative,
    /// Tells where on the screen it is (touch screens, virtual machines).
    Direct,
    Pad,
}

/// A touchpad between two reports.
#[derive(Default)]
struct Pad {
    now: (i32, i32),
    last: Option<(i32, i32)>,
    down: Option<Instant>,
    fingers: u8,
    most: u8,
    travel: i32,
    wheel: f32,
    pressed: Option<u8>,
}

struct Device {
    fd: OwnedFd,
    kind: Kind,
    points: bool,
    range: [(i32, i32); 2],
    pad: Pad,
    wheel_fine: bool,
    /// Its name in /dev/input.
    node: String,
}

pub struct Inputs {
    devices: HashMap<String, Device>,
    looked: Option<Instant>,
    pub map: Keymap,
    pub mods: Mods,
    caps: bool,
    num: bool,
    dead: Option<char>,
    pos: (f32, f32),
    size: (i32, i32),
    pub speed: f32,
    repeat: Option<[u32; 2]>,
}

/// One `struct input_event`: (type, code, value).
pub fn events(buf: &[u8]) -> Vec<(u16, u16, i32)> {
    let t = 2 * std::mem::size_of::<std::ffi::c_long>();
    buf.chunks_exact(t + 8)
        .map(|e| {
            let e = &e[t..];
            (u16::from_ne_bytes([e[0], e[1]]), u16::from_ne_bytes([e[2], e[3]]), i32::from_ne_bytes([e[4], e[5], e[6], e[7]]))
        })
        .collect()
}

impl Inputs {
    pub fn new(map: Keymap, w: i32, h: i32) -> Inputs {
        Inputs {
            devices: HashMap::new(),
            looked: None,
            map,
            mods: 0,
            caps: false,
            num: true,
            dead: None,
            pos: (w as f32 / 2.0, h as f32 / 2.0),
            size: (w, h),
            speed: 1.0,
            repeat: None,
        }
    }

    /// How soon a held key repeats, and how often, in milliseconds.
    pub fn repeat(&mut self, delay: u32, rate: u32) {
        self.repeat = Some([delay, rate]);
        for d in self.devices.values() {
            d.set_repeat([delay, rate]);
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.size = (w, h);
        self.pos = (self.pos.0.min(w as f32 - 1.0), self.pos.1.min(h as f32 - 1.0));
    }

    pub fn fds(&self) -> Vec<RawFd> {
        self.devices.values().map(|d| d.fd.as_raw_fd()).collect()
    }

    pub fn any(&self) -> bool {
        !self.devices.is_empty()
    }

    /// Look for new devices every two seconds.
    pub fn look(&mut self) {
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.looked = Some(Instant::now());
        let Ok(dir) = std::fs::read_dir("/dev/input") else { return };
        let names: Vec<String> = dir.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("event")).collect();
        self.devices.retain(|n, _| names.contains(n));
        for n in names {
            if !self.devices.contains_key(&n) {
                if let Some(d) = Device::open(&format!("/dev/input/{}", n)) {
                    if let Some(r) = self.repeat {
                        d.set_repeat(r);
                    }
                    self.devices.insert(n, d);
                }
            }
        }
    }

    /// The mouse is ours alone while our console is shown (gpm waits).
    pub fn grab(&mut self, on: bool) {
        for d in self.devices.values().filter(|d| d.points) {
            let _ = sys::ioctl_int(d.fd.as_raw_fd(), EVIOCGRAB, on as i32);
        }
        // (on another console the trackpad clicks by itself)
        crate::haptic::shown(on);
        self.mods = 0;
    }

    pub fn read(&mut self, ready: &[RawFd]) -> Vec<Input> {
        let mut out = vec![];
        let mut gone = vec![];
        let names: Vec<String> = self.devices.iter().filter(|(_, d)| ready.contains(&d.fd.as_raw_fd())).map(|(n, _)| n.clone()).collect();
        for n in names {
            let mut buf = [0u8; 24 * 64];
            let Some(mut d) = self.devices.remove(&n) else { continue };
            match sys::read_some(d.fd.as_raw_fd(), &mut buf) {
                Some(k) => {
                    let es = events(&buf[..k]);
                    self.device(&mut d, &es, &mut out);
                    self.devices.insert(n, d);
                }
                None => gone.push(n),
            }
        }
        out
    }

    fn device(&mut self, d: &mut Device, es: &[(u16, u16, i32)], out: &mut Vec<Input>) {
        let (mut dx, mut dy) = (0, 0);
        for &(kind, code, v) in es {
            match (kind, code) {
                (EV_REL, 0) => dx += v,
                (EV_REL, 1) => dy += v,
                (EV_REL, 8) if v != 0 => out.push(Input::Wheel(-3 * v)),
                (EV_ABS, 0) => d.pad.now.0 = v,
                (EV_ABS, 1) => d.pad.now.1 = v,
                (EV_KEY, BTN_TOUCH) if d.kind == Kind::Direct && !d.wheel_fine => {
                    self.direct(d, out);
                    out.push(Input::Button(1, v == 1));
                }
                (EV_KEY, BTN_LEFT..=0x112) if v < 2 => {
                    if d.kind == Kind::Direct {
                        self.direct(d, out);
                    }
                    self.moved(&mut dx, &mut dy, out);
                    let mut b = [1, 3, 2][(code - BTN_LEFT) as usize];
                    // (a Mac's trackpad: the desktop may click for it, see haptic.rs)
                    if d.kind == Kind::Pad && code == BTN_LEFT {
                        crate::haptic::pressed(&d.node, v == 1);
                    }
                    // Touchpads that are one big button: two fingers mean the right one.
                    if d.kind == Kind::Pad && b == 1 {
                        if v == 1 && d.pad.fingers >= 2 {
                            b = if d.pad.fingers == 2 { 3 } else { 2 };
                        }
                        if v == 1 {
                            d.pad.pressed = Some(b);
                        } else {
                            b = d.pad.pressed.take().unwrap_or(1);
                        }
                        d.pad.travel = i32::MAX / 2; // (no tap as well)
                    }
                    out.push(Input::Button(b, v == 1));
                }
                (EV_KEY, BTN_TOUCH | TOOL_FINGER | TOOL_TWO | TOOL_THREE) => {
                    if d.kind == Kind::Pad {
                        d.finger(code, v == 1, out);
                    }
                }
                (EV_KEY, c) if c < 0x100 || (0x160..0x220).contains(&c) => self.key(c, v, out),
                (0, 0) => match d.kind {
                    Kind::Pad => {
                        if let Some((x, y)) = d.slide(self.size, out) {
                            self.go(x, y, out);
                        }
                    }
                    Kind::Direct => self.direct(d, out),
                    Kind::Relative => self.moved(&mut dx, &mut dy, out),
                },
                _ => {}
            }
        }
        self.moved(&mut dx, &mut dy, out);
    }

    fn moved(&mut self, dx: &mut i32, dy: &mut i32, out: &mut Vec<Input>) {
        if *dx != 0 || *dy != 0 {
            let far = (dx.abs() + dy.abs()) as f32;
            let k = (0.8 + far / 14.0).min(2.6) * self.speed;
            self.go(*dx as f32 * k, *dy as f32 * k, out);
            (*dx, *dy) = (0, 0);
        }
    }

    fn go(&mut self, x: f32, y: f32, out: &mut Vec<Input>) {
        let old = (self.pos.0 as i32, self.pos.1 as i32);
        self.pos = ((self.pos.0 + x).clamp(0.0, self.size.0 as f32 - 1.0), (self.pos.1 + y).clamp(0.0, self.size.1 as f32 - 1.0));
        let new = (self.pos.0 as i32, self.pos.1 as i32);
        if new != old {
            if let Some(Input::Move(a, b)) = out.last_mut() {
                (*a, *b) = new;
            } else {
                out.push(Input::Move(new.0, new.1));
            }
        }
    }

    fn direct(&mut self, d: &Device, out: &mut Vec<Input>) {
        let at = |v: i32, (lo, hi): (i32, i32), n: i32| ((v - lo) as f32 * (n - 1) as f32 / (hi - lo).max(1) as f32).clamp(0.0, n as f32 - 1.0);
        let (x, y) = (at(d.pad.now.0, d.range[0], self.size.0), at(d.pad.now.1, d.range[1], self.size.1));
        self.go(x - self.pos.0, y - self.pos.1, out);
    }

    /// A key by its number: what it means now, with the console's own layout.
    fn key(&mut self, code: u16, v: i32, out: &mut Vec<Input>) {
        if let Some(m) = self.map.modifier(code) {
            if v == 1 {
                self.mods |= m;
            } else if v == 0 {
                self.mods &= !m;
            }
            if m == SUPER && v < 2 {
                out.push(if v == 1 { Input::Key(Key { sym: Sym::Super, mods: self.mods, repeat: false }) } else { Input::Released(Sym::Super) });
            } else if v == 0 {
                out.push(Input::Released(if m == ALT { Sym::Alt } else { Sym::None }));
            }
            return;
        }
        if v == 0 {
            if !self.map.is_caps(code) && code != 69 {
                let sym = self.map.sym(code, 0, false, self.num);
                if !matches!(sym, Sym::None | Sym::Dead(_)) {
                    out.push(Input::Released(sym));
                }
            }
            return;
        }
        if self.map.is_caps(code) {
            self.caps ^= v == 1;
            return;
        }
        if code == 69 {
            self.num ^= v == 1;
            return;
        }
        let sym = self.map.sym(code, self.mods & (SHIFT | ALTGR), self.caps, self.num);
        let mods = self.mods & (SHIFT | CTRL | ALT | SUPER);
        let sym = match sym {
            Sym::Dead(a) => {
                if let Some(b) = self.dead.take() {
                    if a == b {
                        out.push(Input::Key(Key { sym: Sym::Char(a), mods, repeat: false }));
                    }
                } else {
                    self.dead = Some(a);
                }
                return;
            }
            Sym::Char(c) => match self.dead.take() {
                Some(a) => match self.map.compose(a, c) {
                    Some(r) => Sym::Char(r),
                    None => {
                        out.push(Input::Key(Key { sym: Sym::Char(a), mods: 0, repeat: false }));
                        if c == ' ' {
                            return;
                        }
                        Sym::Char(c)
                    }
                },
                None => Sym::Char(c),
            },
            Sym::None => return,
            s => s,
        };
        out.push(Input::Key(Key { sym, mods, repeat: v == 2 }));
    }
}

impl Device {
    fn set_repeat(&self, mut v: [u32; 2]) {
        // (mice have no keys to repeat: nothing happens)
        let _ = sys::ioctl_ref(self.fd.as_raw_fd(), EVIOCSREP, &mut v);
    }
    fn open(path: &str) -> Option<Device> {
        let fd = sys::open_ro(path).ok()?;
        let f = fd.as_raw_fd();
        let bits = |nr: u64| {
            let mut b = [0u8; 96];
            let _ = sys::ioctl_ref(f, ev_get(nr, b.len()), &mut b);
            move |i: u16| b[i as usize / 8] >> (i % 8) & 1 == 1
        };
        let (types, keys, rels, abss, props) = (bits(0x20), bits(0x20 + EV_KEY as u64), bits(0x20 + EV_REL as u64), bits(0x20 + EV_ABS as u64), bits(0x09));
        if !types(EV_KEY) && !types(EV_REL) {
            return None;
        }
        let mut range = [(0, 0); 2];
        let mut kind = Kind::Relative;
        let has_abs = types(EV_ABS) && abss(0) && abss(1);
        if has_abs {
            for (i, r) in range.iter_mut().enumerate() {
                let mut a = [0i32; 6];
                sys::ioctl_ref(f, ev_get(0x40 + i as u64, 24), &mut a).ok()?;
                *r = (a[1], a[2]);
            }
            // (props: 0 is a pointer such as a touchpad, 1 a touch screen)
            kind = if keys(TOOL_FINGER) && !props(1) { Kind::Pad } else if keys(BTN_TOUCH) || keys(BTN_LEFT) { Kind::Direct } else { Kind::Relative };
        }
        let points = kind != Kind::Relative || (types(EV_REL) && rels(0));
        if points {
            let _ = sys::ioctl_int(f, EVIOCGRAB, 1);
        }
        let node = path.rsplit('/').next().unwrap_or(path).to_string();
        Some(Device { fd, kind, points, range, pad: Pad::default(), wheel_fine: keys(BTN_LEFT), node })
    }

    /// Fingers put down or lifted: taps are clicks.
    fn finger(&mut self, code: u16, on: bool, out: &mut Vec<Input>) {
        let p = &mut self.pad;
        match code {
            BTN_TOUCH if on => {
                *p = Pad { now: p.now, fingers: p.fingers.max(1), most: p.fingers.max(1), down: Some(Instant::now()), pressed: p.pressed, ..Pad::default() };
            }
            BTN_TOUCH => {
                let short = p.down.is_some_and(|t| t.elapsed() < Duration::from_millis(190));
                if short && p.travel < (self.range[0].1 - self.range[0].0) / 40 && p.pressed.is_none() {
                    let b = [1, 1, 3, 2][p.most.min(3) as usize];
                    out.push(Input::Button(b, true));
                    out.push(Input::Button(b, false));
                }
                p.down = None;
                p.last = None;
                p.fingers = 0;
            }
            _ if on => {
                p.fingers = [1, 2, 3][match code { TOOL_TWO => 1, TOOL_THREE => 2, _ => 0 }];
                p.most = p.most.max(p.fingers);
                p.last = None; // (the point jumps to the other finger)
            }
            _ => p.last = None,
        }
    }

    /// The movement of this report, in the desktop's pixels; two fingers scroll.
    fn slide(&mut self, size: (i32, i32), out: &mut Vec<Input>) -> Option<(f32, f32)> {
        let p = &mut self.pad;
        p.down?;
        let (dx, dy) = p.last.map_or((0, 0), |l| (p.now.0 - l.0, p.now.1 - l.1));
        p.last = Some(p.now);
        if (dx, dy) == (0, 0) {
            return None;
        }
        p.travel = p.travel.saturating_add(dx.abs() + dy.abs());
        let unit = size.0 as f32 * 0.9 / (self.range[0].1 - self.range[0].0).max(1) as f32;
        if p.fingers >= 2 {
            p.wheel += dy as f32 * unit / 14.0;
            let n = p.wheel as i32;
            if n != 0 {
                p.wheel -= n as f32;
                out.push(Input::Wheel(-n)); // the page follows the fingers
            }
            return None;
        }
        let far = (dx.abs() + dy.abs()) as f32 * unit;
        let k = unit * (0.7 + far / 12.0).min(2.2);
        Some((dx as f32 * k, dy as f32 * k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Keymap;

    #[test]
    fn nobody_draws_while_the_screen_changes_hands() {
        let v = |s: &str| vec![s.to_string()];
        for fb in ["EFI VGA", "VESA VGA", "simpledrmdrmfb", ""] {
            assert!(taken_over(fb, &v("0x8086")) && taken_over(fb, &v("0x10de")), "{}", fb);
            // (an emulator's, or none at all: nobody comes)
            assert!(!taken_over(fb, &v("0x1234")) && !taken_over(fb, &[]), "{}", fb);
        }
        assert!(!taken_over("i915drmfb", &v("0x8086")) && !taken_over("radeondrmfb", &v("0x1002")));
    }

    fn dev(kind: Kind) -> Device {
        Device { fd: sys::open_ro("/dev/null").unwrap(), kind, points: true, range: [(0, 1000), (0, 1000)], pad: Pad::default(), wheel_fine: true, node: "test".into() }
    }

    fn feed(i: &mut Inputs, d: &mut Device, es: &[(u16, u16, i32)]) -> Vec<Input> {
        let mut out = vec![];
        i.device(d, es, &mut out);
        out
    }

    #[test]
    fn a_mouse_moves_clicks_and_scrolls() {
        let mut i = Inputs::new(Keymap::us(), 800, 600);
        let mut d = dev(Kind::Relative);
        let e = feed(&mut i, &mut d, &[(2, 0, 10), (2, 1, -5), (0, 0, 0), (1, 0x110, 1), (0, 0, 0), (1, 0x110, 0), (1, 0x111, 1), (2, 8, 1)]);
        assert!(matches!(e[0], Input::Move(x, y) if x > 405 && y < 298));
        assert_eq!(e[1..], [Input::Button(1, true), Input::Button(1, false), Input::Button(3, true), Input::Wheel(-3)]);
        for _ in 0..100 {
            feed(&mut i, &mut d, &[(2, 0, 100), (2, 1, 100), (0, 0, 0)]);
        }
        assert_eq!(i.pos, (799.0, 599.0));
    }

    #[test]
    fn a_tablet_says_where_it_is() {
        let mut i = Inputs::new(Keymap::us(), 801, 601);
        let e = feed(&mut i, &mut dev(Kind::Direct), &[(3, 0, 250), (3, 1, 500), (0, 0, 0), (1, 0x110, 1)]);
        assert_eq!(e, [Input::Move(200, 300), Input::Button(1, true)]);
    }

    #[test]
    fn a_touchpad_slides_taps_and_scrolls() {
        let mut i = Inputs::new(Keymap::us(), 800, 600);
        let mut d = dev(Kind::Pad);
        let down = [(1, TOOL_FINGER, 1), (1, BTN_TOUCH, 1), (3, 0, 500), (3, 1, 500), (0, 0, 0)];
        let e = feed(&mut i, &mut d, &down);
        assert_eq!(e, []);
        assert_eq!(feed(&mut i, &mut d, &[(1, TOOL_FINGER, 0), (1, BTN_TOUCH, 0), (0, 0, 0)]), [Input::Button(1, true), Input::Button(1, false)]);
        feed(&mut i, &mut d, &down);
        let e = feed(&mut i, &mut d, &[(3, 0, 600), (0, 0, 0)]);
        assert!(matches!(e[..], [Input::Move(x, 300)] if x > 450), "{:?}", e);
        assert_eq!(feed(&mut i, &mut d, &[(1, BTN_TOUCH, 0), (0, 0, 0)]), []);
        feed(&mut i, &mut d, &down);
        feed(&mut i, &mut d, &[(1, TOOL_FINGER, 0), (1, TOOL_TWO, 1), (3, 0, 100), (0, 0, 0)]);
        let e = feed(&mut i, &mut d, &[(3, 1, 600), (0, 0, 0)]);
        assert!(matches!(e[..], [Input::Wheel(n)] if n < 0), "{:?}", e);
    }

    #[test]
    fn keys_and_dead_keys() {
        let mut i = Inputs::new(Keymap::us(), 800, 600);
        let mut d = dev(Kind::Relative);
        let e = feed(&mut i, &mut d, &[(1, 42, 1), (1, 30, 1), (1, 30, 0), (1, 42, 0), (1, 30, 1), (1, 103, 2)]);
        let k = |sym, mods, repeat| Input::Key(Key { sym, mods, repeat });
        assert_eq!(e, [k(Sym::Char('A'), SHIFT, false), Input::Released(Sym::Char('a')), Input::Released(Sym::None), k(Sym::Char('a'), 0, false), k(Sym::Up, 0, true)]);
        i.dead = Some('"');
        let e = feed(&mut i, &mut d, &[(1, 22, 1)]);
        assert_eq!(e, [k(Sym::Char('ü'), 0, false)]);
    }
}
