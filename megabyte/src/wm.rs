//! The desktop looks after the windows of an X server: every program's window
//! is put into a box of its own inside the desktop's. The box is where the
//! desktop has that window (guests.rs), and it has holes where the desktop
//! shows something above it. So programs draw into the screen themselves.
use crate::desk::Desk;
use crate::gfx::Rect;
use crate::guest::{Info, Plan, Tell};
use crate::x11::{u16_at, u32_at, Id, ATOM, CARDINAL, WINDOW};
use crate::xseat::Seat;
use std::io;

/// A program's window as it was last put.
pub struct Held {
    pub id: Id,
    pub room: Id,
    at: [i32; 4],
    seen: Option<Vec<Rect>>,
}
type News = Box<dyn FnOnce(&mut Desk)>;

#[derive(Default)]
pub struct Wm {
    /// Nobody else looks after windows there: we do.
    pub on: bool,
    held: Vec<Held>,
    pub news: Vec<News>,
    focus: Option<Option<Id>>,
    work: Rect,
    shape: u8,
    saver: Option<u8>,
    randr: Option<u8>,
    xkb: Option<(u8, u8)>,
    input: Option<u8>,
    fixes: Option<(u8, u8)>,
    /// The pointer it has, and what that looks like.
    pointer: Option<Pointer>,
    grabbed: bool,
    list: Vec<Id>,
}
/// Dots, whole size, the point that counts, and which are light.
pub type Pointer = Option<(i32, i32, (i32, i32), Vec<(i32, i32, bool)>)>;

const SUPER_KEYS: [u32; 2] = [0xffeb, 0xffec];
/// Print, quieter, mute, louder; brightness, all windows, search, the
/// microphone, the moon, music: the desktop's in every program.
const EVERYWHERE: [u32; 15] = [
    0xff61, 0x1008ff11, 0x1008ff12, 0x1008ff13, 0x1008ff02, 0x1008ff03, 0x1008ff05, 0x1008ff06, 0x1008ff4a, 0x1008ff1b, 0x1008ffb2, 0x1008ff2f, 0x1008ff16, 0x1008ff14, 0x1008ff17,
];

impl Seat {
    /// Take the windows of this X server over.
    pub fn look_after(&mut self) -> io::Result<()> {
        let ext = |s: &mut Seat, n: &str| s.x.extension(n).ok();
        let Some((shape, _)) = ext(self, "SHAPE") else { return Ok(()) };
        self.wm.shape = shape;
        let root = self.x.root;
        // the windows of the others come through us (one alone may ask for this)
        self.x.request(2, 0, &[root, 0x800, 0x100000 | 0x80000 | 0x20000]);
        if self.x.place(root).is_none() || self.x.refused(2) {
            return Ok(());
        }
        self.wm.on = true;
        self.x.may_press();
        self.wm.saver = ext(self, "MIT-SCREEN-SAVER").map(|e| e.0);
        self.wm.randr = ext(self, "RANDR").map(|e| e.0);
        self.wm.xkb = ext(self, "XKEYBOARD");
        self.wm.input = ext(self, "XInputExtension").map(|e| e.0);
        self.wm.fixes = ext(self, "XFIXES");
        let x = &mut self.x;
        if let Some((op, _)) = self.wm.fixes {
            x.request(op, 0, &[5, 0]);
            let _ = x.reply();
            let (me, clip) = (x.me, x.atom("CLIPBOARD")?);
            x.request(op, 2, &[me, clip, 1]);
        }
        if let Some((op, _)) = self.wm.xkb {
            x.request(op, 0, &[1]);
            let _ = x.reply();
            // (who speaks this is not told of another layout in the old way: a
            // new keyboard, or another meaning of its keys)
            x.request(op, 1, &[0x100 | 3 << 16, 3 << 16, 0xff | 0xff << 16]);
        }
        if let Some(op) = self.wm.input {
            x.request(op, 47, &[2]);
            let _ = x.reply();
        }
        if let Some(op) = self.wm.randr {
            x.request(op, 0, &[1, 3]);
            let _ = x.reply();
        }
        // (the desktop has a screen saver of its own)
        x.request(107, 0, &[0, 0]);
        if let Ok((op, _)) = x.extension("DPMS") {
            x.request(op, 5, &[]);
        }
        let me = x.me;
        for w in [root, me] {
            x.set(w, "_NET_SUPPORTING_WM_CHECK", WINDOW, &[me])?;
        }
        let (utf8, name) = (x.atom("UTF8_STRING")?, x.atom("_NET_WM_NAME")?);
        x.set_text(me, name, utf8, b"Megabyte");
        let can = ["_NET_SUPPORTING_WM_CHECK", "_NET_WM_NAME", "_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN", "_NET_WM_STATE_MAXIMIZED_HORZ", "_NET_WM_STATE_MAXIMIZED_VERT", "_NET_WM_STATE_HIDDEN", "_NET_WM_STATE_MODAL",
            "_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_NORMAL", "_NET_WM_WINDOW_TYPE_DIALOG", "_NET_WM_MOVERESIZE", "_NET_FRAME_EXTENTS", "_NET_CLIENT_LIST", "_NET_WORKAREA", "_NET_ACTIVE_WINDOW", "_NET_CURRENT_DESKTOP",
            "_NET_NUMBER_OF_DESKTOPS", "_NET_CLOSE_WINDOW"];
        let can: Vec<u32> = can.iter().map(|n| x.atom(n)).collect::<Result<_, _>>()?;
        x.set(root, "_NET_SUPPORTED", ATOM, &can)?;
        x.set(root, "_NET_NUMBER_OF_DESKTOPS", CARDINAL, &[1])?;
        x.set(root, "_NET_CURRENT_DESKTOP", CARDINAL, &[0])?;
        self.grab_keys();
        self.x.flush()
    }

    /// The keys that are the desktop's whoever has the keyboard. (While the
    /// logo key is down, all others are as well.)
    pub fn grab_keys(&mut self) {
        // (Ctrl+Alt+Backspace ended the X server of a single program; here it
        // would be the end of everything)
        self.x.disarm();
        let win = self.win;
        self.x.request(34, 0, &[win, 0x8000]); // (none of the old ones)
        let mut todo: Vec<(u32, u16)> = SUPER_KEYS.iter().chain(&EVERYWHERE).map(|k| (*k, 0x8000)).collect();
        for lock in [0, 2, 16, 18] {
            todo.extend([(0xff09, 8 | lock), (0xff09, 9 | lock), (0xfe20, 9 | lock), (0xffc1, 8 | lock)]);
        }
        for (sym, mods) in todo {
            for code in self.x.codes(sym) {
                self.x.request(33, 1, &[win, mods as u32 | (code as u32) << 16 | 1 << 24, 1]);
            }
        }
    }

    fn holds(&self, id: Id) -> bool {
        self.wm.held.iter().any(|h| h.id == id)
    }
    fn tell_desk(&mut self, f: impl FnOnce(&mut Desk) + 'static) {
        self.wm.news.push(Box::new(f));
    }

    /// Somebody wants a window to be seen.
    fn new_window(&mut self, id: Id) -> io::Result<()> {
        if self.holds(id) {
            self.x.map(id);
            return Ok(());
        }
        let scale = self.screen.scale;
        let kinds = self.x.numbers(id, "_NET_WM_WINDOW_TYPE");
        for k in ["SPLASH", "DOCK", "DESKTOP", "NOTIFICATION", "TOOLTIP", "DND", "MENU", "DROPDOWN_MENU", "POPUP_MENU", "COMBO"] {
            let a = self.x.atom(&format!("_NET_WM_WINDOW_TYPE_{}", k))?;
            if kinds.first() == Some(&a) {
                // (these look after themselves; a picture at the start is in the middle)
                if k == "SPLASH" {
                    if let Some(p) = self.x.place(id) {
                        let (w, h) = self.screen.full();
                        self.x.put(id, [(w - p[2]) / 2, (h - p[3]) / 2, p[2], p[3]], true);
                    }
                }
                self.x.map(id);
                return Ok(());
            }
        }
        let info = self.read_info(id);
        let Some(p) = self.x.place(id) else { return Ok(()) };
        let x = &mut self.x;
        let (win, room) = (self.win, x.id());
        let (w, h) = (p[2].max(1) as u32, p[3].max(1) as u32);
        // the box: no border, nothing drawn, and we hear of what is in it
        x.request(1, 0, &[room, win, 0, w | h << 16, 1 << 16, 0, 0x200 | 0x800, 1, 0x80000 | 0x100000]);
        x.request(12, 0, &[id, 0x10, 0]);
        x.request(2, 0, &[id, 0x800, 0x400000 | 0x20000]);
        x.request(6, 0, &[id]); // (if we go, it lives)
        x.request(7, 0, &[id, room, 0]);
        // a click comes to us first, and then to the program
        x.request(28, 0, &[room, 4 | 1 << 24, 0, 0, 0x8000 << 16]);
        x.set(id, "WM_STATE", CARDINAL, &[1, 0])?;
        x.set(id, "_NET_FRAME_EXTENTS", CARDINAL, &[scale, scale, if info.bare { 1 } else { 31 } * scale, scale].map(|v| v as u32))?;
        x.map(id);
        self.wm.held.push(Held { id, room, at: [0; 4], seen: None });
        let info = Info { size: ((p[2] + scale - 1) / scale, (p[3] + scale - 1) / scale), ..info };
        self.states(id, info.full, info.large)?;
        self.tell_desk(move |d| d.x_new(info));
        Ok(())
    }

    fn title(&mut self, id: Id) -> String {
        let t = self.x.text(id, "_NET_WM_NAME");
        if t.is_empty() { self.x.text(id, "WM_NAME") } else { t }
    }
    fn read_info(&mut self, id: Id) -> Info {
        let title = self.title(id);
        let x = &mut self.x;
        let classes = x.text(id, "WM_CLASS");
        let class = classes.split('\0').rfind(|s| !s.is_empty()).unwrap_or("").to_string();
        let one = |x: &mut crate::x11::X, n: &str| x.numbers(id, n).first().copied().unwrap_or(0);
        let state = x.numbers(id, "_NET_WM_STATE");
        let has = |x: &mut crate::x11::X, n: &str| x.atom(n).is_ok_and(|a| state.contains(&a));
        let pid = one(x, "_NET_WM_PID");
        // the program was told under which name it was started
        let app = std::fs::read(format!("/proc/{}/environ", pid)).ok().and_then(|e| e.split(|b| *b == 0).find_map(|v| v.strip_prefix(b"KB_APP=").map(|v| String::from_utf8_lossy(v).into_owned()))).unwrap_or_default();
        // (Chromium keeps that to itself, but says which profile it has)
        let app = if app.is_empty() { crate::xapp::by_class(&classes).to_string() } else { app };
        let owner = one(x, "WM_TRANSIENT_FOR");
        let owner = if owner == x.root { 0 } else { owner };
        Info {
            id,
            title,
            class,
            icon: x.numbers(id, "_NET_WM_ICON"),
            owner,
            modal: has(x, "_NET_WM_STATE_MODAL"),
            full: has(x, "_NET_WM_STATE_FULLSCREEN"),
            large: has(x, "_NET_WM_STATE_MAXIMIZED_VERT") && has(x, "_NET_WM_STATE_MAXIMIZED_HORZ"),
            pid,
            app,
            // (flags, what it can do, which parts of a frame it wants)
            bare: { let m = x.numbers(id, "_MOTIF_WM_HINTS"); m.len() > 2 && m[0] & 2 != 0 && m[2] == 0 },
            ..Info::default()
        }
    }
    fn states(&mut self, id: Id, full: bool, large: bool) -> io::Result<()> {
        let mut v = vec![];
        if full {
            v.push(self.x.atom("_NET_WM_STATE_FULLSCREEN")?);
        }
        if large {
            v.extend([self.x.atom("_NET_WM_STATE_MAXIMIZED_HORZ")?, self.x.atom("_NET_WM_STATE_MAXIMIZED_VERT")?]);
        }
        self.x.set(id, "_NET_WM_STATE", ATOM, &v)
    }

    fn let_go_of(&mut self, id: Id, there: bool) {
        let Some(i) = self.wm.held.iter().position(|h| h.id == id) else { return };
        let h = self.wm.held.remove(i);
        if there {
            // (put away by its program: it may want to show it again)
            let root = self.x.root;
            self.x.request(7, 0, &[id, root, 0]);
            self.x.request(6, 1, &[id]);
        }
        self.x.request(4, 0, &[h.room]);
        self.wm.focus = None;
        self.tell_desk(move |d| d.x_gone(id));
    }

    /// What the X server says about the windows of the others. False: it is
    /// nothing of that kind.
    pub fn wm_event(&mut self, p: &[u8]) -> io::Result<bool> {
        if !self.wm.on {
            return Ok(false);
        }
        let (w, root) = (|i| u32_at(p, i), self.x.root);
        let scale = self.screen.scale;
        match p[0] & 0x7f {
            20 => self.new_window(w(8))?,
            17 if self.holds(w(8)) => self.let_go_of(w(8), false),
            // (the box tells of its going as well as the window itself)
            18 if self.holds(w(8)) && w(4) == w(8) => self.let_go_of(w(8), true),
            17..=19 | 21 | 16 | 24 => {}
            23 => {
                let (id, mask) = (w(8), u16_at(p, 26));
                let s = |i| u16_at(p, i) as i16 as i32;
                let want = [s(16), s(18), u16_at(p, 20) as i32, u16_at(p, 22) as i32];
                if let Some(h) = self.wm.held.iter().find(|h| h.id == id) {
                    let at = h.at;
                    if mask & 12 != 0 {
                        let (ww, hh) = (if mask & 4 != 0 { want[2] } else { at[2] }, if mask & 8 != 0 { want[3] } else { at[3] });
                        self.tell_desk(move |d| d.x_size(id, (ww + scale - 1) / scale, (hh + scale - 1) / scale));
                    }
                    // (it is told where it is even if that stays the same)
                    self.x.told(id, at);
                } else {
                    let mut at = self.x.place(id).unwrap_or([0, 0, 1, 1]);
                    (0..4).filter(|i| mask & [1, 2, 4, 8][*i] != 0).for_each(|i| at[i] = want[i]);
                    self.x.put(id, at, false);
                }
            }
            22 if w(4) == root => {
                // the screen has another size
                let (ww, hh) = (u16_at(p, 20) as u32, u16_at(p, 22) as u32);
                if w(8) == root {
                    let win = self.win;
                    self.x.request(12, 0, &[win, 12, ww, hh]);
                }
            }
            22 if w(8) != self.win => {}
            28 if self.holds(w(4)) => {
                let (id, atom) = (w(4), w(8));
                if atom == 39 || atom == self.x.atom("_NET_WM_NAME")? {
                    let t = self.title(id);
                    self.tell_desk(move |d| d.x_change(id, |i| i.title = t));
                } else if atom == self.x.atom("_NET_WM_ICON")? {
                    let v = self.x.numbers(id, "_NET_WM_ICON");
                    self.tell_desk(move |d| d.x_change(id, |i| i.icon = v));
                }
            }
            28 => {}
            33 if self.holds(w(4)) => self.asked(w(4), w(8), [w(12), w(16), w(20), w(24), w(28)])?,
            4 if self.wm.held.iter().any(|h| h.room == w(12)) => {
                let id = self.wm.held.iter().find(|h| h.room == w(12)).map_or(0, |h| h.id);
                if p[1] <= 3 {
                    self.tell_desk(move |d| d.x_front(id));
                }
                self.x.request(35, 2, &[0]); // (and now the program has it)
            }
            5 if self.wm.grabbed => {
                self.wm.grabbed = false;
                self.x.request(27, 0, &[0]);
                return Ok(false);
            }
            c if self.wm.xkb.is_some_and(|k| k.1 != 0 && c == k.1) => {
                self.x.read_keys()?;
                self.grab_keys();
            }
            c if self.wm.fixes.is_some_and(|f| f.1 != 0 && c == f.1) => {
                if w(8) != self.x.me && w(8) != 0 {
                    self.ask_clip()?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// A program asks for something about its window.
    fn asked(&mut self, id: Id, what: u32, v: [u32; 5]) -> io::Result<()> {
        let x = &mut self.x;
        if what == x.atom("_NET_WM_STATE")? {
            let (full, high) = (x.atom("_NET_WM_STATE_FULLSCREEN")?, x.atom("_NET_WM_STATE_MAXIMIZED_VERT")?);
            let is = x.numbers(id, "_NET_WM_STATE");
            let to = |a: u32| match v[0] { 0 => false, 1 => true, _ => !is.contains(&a) };
            if v[1] == full || v[2] == full {
                let on = to(full);
                self.states(id, on, is.contains(&high))?;
                self.tell_desk(move |d| d.x_full(id, on));
            } else if v[1] == high || v[2] == high {
                let on = to(high);
                self.states(id, is.contains(&full), on)?;
                self.tell_desk(move |d| d.x_large(id, Some(on)));
            }
        } else if what == x.atom("_NET_ACTIVE_WINDOW")? {
            self.tell_desk(move |d| d.x_front(id));
        } else if what == x.atom("_NET_CLOSE_WINDOW")? {
            self.close_window(id, false)?;
        } else if what == x.atom("WM_CHANGE_STATE")? && v[0] == 3 {
            self.tell_desk(move |d| d.x_small(id));
        } else if what == x.atom("_NET_WM_MOVERESIZE")? && v[2] != 11 {
            let edges = match v[2] { 0 => 5, 1 => 4, 2 => 6, 3 => 2, 4 => 10, 5 => 8, 6 => 9, 7 => 1, _ => 0 };
            let at = (v[0] as i32 / self.screen.scale, v[1] as i32 / self.screen.scale);
            // (the pointer is ours until the button goes up)
            let win = self.win;
            self.x.request(26, 0, &[win, (8 | 0x40) | 1 << 16 | 1 << 24, 0, 0, 0]);
            self.x.reply().ok();
            self.wm.grabbed = true;
            self.tell_desk(move |d| d.x_drag(id, edges, at));
        }
        Ok(())
    }

    fn close_window(&mut self, id: Id, now: bool) -> io::Result<()> {
        let del = self.x.atom("WM_DELETE_WINDOW")?;
        if !now && self.x.numbers(id, "WM_PROTOCOLS").contains(&del) {
            self.x.tell(id, "WM_DELETE_WINDOW")
        } else {
            self.x.kill(id);
            Ok(())
        }
    }

    /// Put all windows where the desktop has them.
    pub fn follow(&mut self, plan: &Plan) -> io::Result<()> {
        let n = self.screen.scale;
        let (fw, fh) = self.screen.full();
        for t in &plan.tells {
            match t {
                Tell::Close(id) => self.close_window(*id, false)?,
                Tell::Kill(id) => self.close_window(*id, true)?,
            }
        }
        for s in &plan.spots {
            let Some(i) = self.wm.held.iter().position(|h| h.id == s.id) else { continue };
            let (id, room, old) = (self.wm.held[i].id, self.wm.held[i].room, self.wm.held[i].at);
            let at = if s.full { [0, 0, fw, fh] } else { [s.at.x * n, s.at.y * n, (s.at.w * n).max(1), (s.at.h * n).max(1)] };
            if at != old {
                self.x.request(12, 0, &[room, 15, at[0] as u32, at[1] as u32, at[2] as u32, at[3] as u32]);
                if (at[2], at[3]) != (old[2], old[3]) {
                    self.x.request(12, 0, &[id, 15, 0, 0, at[2] as u32, at[3] as u32]);
                }
                self.x.told(id, at);
                self.wm.held[i].at = at;
            }
            let seen: Vec<Rect> = if s.full && s.seen.len() == 1 { vec![Rect::new(0, 0, fw, fh)] } else { s.seen.iter().map(|r| Rect::new(r.x * n, r.y * n, r.w * n, r.h * n)).collect() };
            if self.wm.held[i].seen.as_ref() != Some(&seen) {
                let was = self.wm.held[i].seen.as_ref().is_some_and(|s| !s.is_empty());
                if seen.is_empty() {
                    self.x.request(10, 0, &[room]);
                } else {
                    let mut w = vec![0, room, 0];
                    w.extend(seen.iter().flat_map(|r| [r.x as u32 & 0xffff | (r.y as u32) << 16, r.w as u32 | (r.h as u32) << 16]));
                    let op = self.wm.shape;
                    self.x.request(op, 1, &w);
                    if !was {
                        self.x.map(room);
                    }
                }
                self.wm.held[i].seen = Some(seen);
            }
        }
        if plan.work != self.wm.work {
            self.wm.work = plan.work;
            let (r, w) = (self.x.root, plan.work);
            self.x.set(r, "_NET_WORKAREA", CARDINAL, &[w.x * n, w.y * n, w.w * n, w.h * n].map(|v| v as u32))?;
        }
        let list: Vec<Id> = self.wm.held.iter().map(|h| h.id).collect();
        if list != self.wm.list {
            let r = self.x.root;
            self.x.set(r, "_NET_CLIENT_LIST", WINDOW, &list)?;
            self.wm.list = list;
        }
        let focus = plan.focus.filter(|id| self.holds(*id));
        if self.wm.focus != Some(focus) {
            self.wm.focus = Some(focus);
            let (root, win) = (self.x.root, self.win);
            self.x.focus(focus.unwrap_or(win));
            self.x.set(root, "_NET_ACTIVE_WINDOW", WINDOW, &[focus.unwrap_or(0)])?;
            if let Some(id) = focus {
                let take = self.x.atom("WM_TAKE_FOCUS")?;
                if self.x.numbers(id, "WM_PROTOCOLS").contains(&take) {
                    self.x.tell(id, "WM_TAKE_FOCUS")?;
                }
            }
        }
        self.x.flush()
    }

    /// The pointer over the desktop looks like this.
    pub fn point(&mut self, p: Pointer) -> io::Result<()> {
        if self.wm.pointer.as_ref() == Some(&p) {
            return Ok(());
        }
        let x = &mut self.x;
        let win = self.win;
        let cur = x.id();
        let (n, size, hot, dots) = p.clone().unwrap_or((1, 1, (0, 0), vec![]));
        let side = size.max(1) as u32;
        let mut maps = [0; 2];
        for (k, m) in maps.iter_mut().enumerate() {
            // the dots of one colour, and all that is not clear
            let (map, gc) = (x.id(), x.id());
            x.request(53, 1, &[map, win, side | side << 16]);
            x.request(55, 0, &[gc, map, 4, 0]);
            x.request(70, 0, &[map, gc, 0, side | side << 16]);
            x.request(56, 0, &[gc, 4, 1]);
            for part in dots.iter().filter(|d| k == 1 || !d.2).collect::<Vec<_>>().chunks(4000) {
                let mut w = vec![map, gc];
                w.extend(part.iter().flat_map(|d| [d.0 as u32 | (d.1 as u32) << 16, n as u32 | (n as u32) << 16]));
                x.request(70, 0, &w);
            }
            x.request(60, 0, &[gc]);
            *m = map;
        }
        // (0x0f0d1c on white, as the desktop itself draws it)
        x.request(93, 0, &[cur, maps[0], maps[1], 0x0f0f | 0x0d0d << 16, 0x1c1c | 0xffff << 16, 0xffff | 0xffff << 16, hot.0 as u32 | (hot.1 as u32) << 16]);
        x.request(2, 0, &[win, 0x4000, cur]);
        if self.wm.on {
            // (menus of programs lie on the screen itself)
            let root = x.root;
            x.request(2, 0, &[root, 0x4000, cur]);
        }
        x.request(95, 0, &[cur]);
        maps.iter().for_each(|m| x.request(54, 0, &[*m]));
        self.wm.pointer = Some(p);
        Ok(())
    }

    /// The session is over: whoever still has a window here goes. (The X server
    /// ends with its last program; one that stayed would keep the screen.)
    pub fn send_home(&mut self) {
        let root = self.x.root;
        self.x.request(15, 0, &[root]);
        let mut all: Vec<Id> = self.x.reply().map_or(vec![], |r| (0..u16_at(&r, 16) as usize).map(|i| u32_at(&r, 32 + i * 4)).collect());
        all.extend(self.wm.held.iter().map(|h| h.id));
        let (win, me) = (self.win, self.x.me);
        for w in all.into_iter().filter(|w| *w != win && *w != me) {
            self.x.kill(w);
        }
        // (an answer means that all of it was done)
        let _ = self.x.place(root);
    }

    /// Milliseconds since somebody touched the keyboard or the mouse, whoever
    /// got it.
    pub fn idle(&mut self) -> Option<u32> {
        let (op, root) = (self.wm.saver?, self.x.root);
        self.x.request(op, 1, &[root]);
        self.x.reply().ok().map(|r| u32_at(&r, 16))
    }

    /// Night light for all of the screen, by the graphics card's tables.
    /// False: it has none.
    pub fn warm(&mut self, n: i32) -> bool {
        let (Some(op), root) = (self.wm.randr, self.x.root) else { return false };
        self.x.request(op, 25, &[root]);
        let Ok(r) = self.x.reply() else { return false };
        let crtcs: Vec<u32> = (0..u16_at(&r, 16) as usize).map(|i| u32_at(&r, 32 + i * 4)).collect();
        let full = crate::console::warmed(n);
        let mut any = false;
        for c in crtcs {
            self.x.request(op, 22, &[c]);
            let size = self.x.reply().map_or(0, |r| u16_at(&r, 8)) as usize;
            if size < 2 {
                continue;
            }
            let mut b: Vec<u8> = c.to_le_bytes().to_vec();
            b.extend((size as u16).to_le_bytes());
            b.extend([0, 0]);
            for k in 0..3 {
                let most = (full >> (16 - 8 * k) & 255) as usize * 257;
                (0..size).for_each(|i| b.extend(((i * most / (size - 1)) as u16).to_le_bytes()));
            }
            self.x.raw(op, 24, &b);
            any = true;
        }
        any
    }

    /// How soon a held key comes again, and how often.
    pub fn repeat(&mut self, delay: u32, every: u32) {
        let Some((op, _)) = self.wm.xkb else { return };
        let mut b = vec![0u8; 96];
        b[1] = 1; // the usual keyboard
        b[28] = 1; // what changes: how keys repeat
        b[32..34].copy_from_slice(&(delay as u16).to_le_bytes());
        b[34..36].copy_from_slice(&(every as u16).to_le_bytes());
        self.x.raw(op, 7, &b);
    }

    /// The speed of every mouse and touchpad (as libinput counts: -1 to 1).
    pub fn speed(&mut self, v: f32) {
        let Some(op) = self.wm.input else { return };
        let (Ok(prop), Ok(kind)) = (self.x.atom("libinput Accel Speed"), self.x.atom("FLOAT")) else { return };
        self.x.request(op, 48, &[0]);
        let Ok(r) = self.x.reply() else { return };
        let mut at = 32;
        for _ in 0..u16_at(&r, 8) {
            let (id, kind_of, classes, name) = (u16_at(&r, at), u16_at(&r, at + 2), u16_at(&r, at + 6), u16_at(&r, at + 8) as usize);
            at += 12 + name.div_ceil(4) * 4;
            for _ in 0..classes {
                at += (u16_at(&r, at + 2) as usize * 4).max(4);
            }
            // (3: a pointer that is really there)
            if kind_of == 3 {
                self.x.request(op, 57, &[id as u32 | 32 << 24, prop, kind, 1, v.to_bits()]);
            }
        }
    }
}
