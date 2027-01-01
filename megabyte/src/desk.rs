//! The desktop: windows on four workspaces, the rail at a side with the
//! programs, the Programs panel, menus, notes and what programs ask for.
use crate::console::{Input, WALL};
use crate::gate::{self, Gate};
use crate::gfx::{corner, fit, mix, text_width, wrap, Canvas, Color, Rect};
use crate::easy;
use crate::living;
use crate::more;
use crate::pets::{self, On, Pet, World};
use crate::visit;
use crate::drives::{self, Drive};
use crate::edit::Field;
use crate::form::Form;
use crate::glass::{Glass, Pane};
use crate::guest::{without, Guest, Info, Plan, Spot};
use crate::x11::Id;
use crate::icons;
use crate::json::Json;
use crate::lock::Lock;
use crate::keys::{Extra, Key, Sym, ALT, CTRL, SHIFT, SUPER};
use crate::look::{home, chosen, kilobyte_setting, text_colours, wallpaper, Look, Settings};
use crate::natives::{self, button, decode, meter, name_lines, well, Ask, Mouse, Native, Picture};
use crate::png;
use crate::sys;
use crate::tones;
use crate::three::Saver;
use crate::tune;
use crate::window::{outer, Body, Over, Part, Pixels, TermView, Window, CELL_H, CELL_W, FRAME, PAD, SHADOW};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

const LIB: &str = "/usr/lib/kilobyte";
pub const RAIL: i32 = 56;
const PIN: i32 = 42;
const SPACES: usize = 4;
/// The programs in the dock at first.
const USUAL_PINS: &str = "mb:files mb:browser mb:edit mb:music mb:view mb:shop mb:settings mb:help";
const NOTE_W: i32 = 290;
const CATEGORIES: [(&str, &str, &str); 10] = [
    ("start", "Start here", "mb:welcome"),
    ("", "All programs", "OpenX"),
    ("recent", "Recent files", "Editor"),
    ("main", "Everyday", "mb:browser"),
    ("internet", "Internet", "Web"),
    ("media", "Media", "Music"),
    ("accessories", "Tools", "Calculator"),
    ("games", "Games", "games"),
    ("more", "Installed", "Store"),
    ("system", "System", "Settings"),
];

/// A program of the Programs menu.
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub cat: String,
    pub name: String,
    pub help: String,
    pub sign: String,
    pub size: String,
}

pub fn read_table(text: &str) -> Vec<App> {
    let mut v = vec![];
    for l in text.lines() {
        let f: Vec<&str> = l.split('|').collect();
        if let [id, cat, name, help, sign, size, ..] = f[..] {
            v.push(App { id: id.into(), cat: cat.into(), name: name.into(), help: help.into(), sign: sign.into(), size: size.trim().into() });
        }
    }
    v
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

/// Results of work done beside the desktop.
enum Job {
    Apps(Vec<App>),
    /// Pages of Settings and the files changed last.
    Extra(Vec<App>),
    Status([String; 5]),
    Wall(String, Option<Picture>),
    /// What is plugged in, and what the kernel said when that was found out.
    Drives(String, Vec<Drive>),
    /// What kind it is and where it is open, or why not.
    Opened(Drive, Result<(String, String), String>),
    Ejected(Drive, Result<(), String>),
    /// The living valley in full resolution, for a screen of that size.
    Valley(Canvas),
    /// The open hard drive, painted aside: for this size of the desktop and its pixels.
    Hdd(Box<crate::hdd::Hdd>, (i32, i32), i32),
    /// A picture of the screen: its file, the same as bytes, a small one.
    Shot(Result<PathBuf, String>, Vec<u8>, Canvas),
    /// What Quick settings asked for.
    Quick(QuickNews),
}

/// What a click on the rail means.
#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Programs,
    App(String),
    Space(usize),
    Status,
    Clock,
}

#[derive(Clone, Debug, PartialEq)]
enum Do {
    Start(String),
    Focus(u32),
    Close(u32),
    CloseAll(String),
    Minimise(u32),
    Maximise(u32),
    ToSpace(u32, usize),
    Pin(String),
    Unpin(String),
    Open(PathBuf, bool),
    Trash(Vec<PathBuf>),
    Restore(Vec<PathBuf>),
    /// Ask first, then empty it.
    AskEmpty,
    Empty,
    Night,
    Reset,
    Shot,
    /// What was copied lately.
    Clips,
    Set(&'static str, &'static str),
    With(&'static str, PathBuf),
    /// A program's picture on the desktop.
    Shortcut(String),
    /// Choose one for it in Programs.
    ToDesktop,
    /// What a guest brought.
    Take(PathBuf),
    /// Something with one of the animals.
    Pet(usize, &'static str),
    Copy(u32),
    Paste(u32),
    Native(u32, String),
    NewFolder,
    Power(&'static str),
    Lock,
    Logout,
    /// Fetch what dictation needs.
    FetchVoice,
    Nothing,
}

struct Menu {
    items: Vec<(String, Do)>,
    rect: Rect,
    sel: Option<usize>,
}

struct Launcher {
    cat: usize,
    query: String,
    sel: usize,
    top: usize,
}

struct Question {
    title: String,
    text: String,
    yes: String,
    act: Do,
    sel: bool,
}

/// What lies over the windows; one at a time.
enum Pop {
    Launcher(Launcher),
    Menu(Menu),
    Quick,
    Calendar(i32),
    Question(Question),
    Switcher(Vec<u32>, usize),
    /// What was copied; which one is chosen.
    Clips(usize),
    /// All windows at once.
    Windows(Overview),
}

struct Note {
    title: String,
    lines: Vec<String>,
    until: Instant,
    /// A button in it.
    act: Option<(String, Do)>,
}

/// Something being dragged with the mouse.
enum Drag {
    Move { id: u32, dx: i32, dy: i32, from: (i32, i32), started: bool },
    Size { id: u32, edges: u8, start: Rect, at: (i32, i32) },
    Select { id: u32, from: (usize, usize) },
    Program { id: u32, button: u8 },
    Icon { i: usize, from: (i32, i32), started: bool },
    Volume,
    /// The brightness in Quick settings.
    Light,
}

/// What the desktop wants from whoever runs it (main.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Logout,
    /// Run this on the text console itself, then come back.
    Console(Vec<String>, String),
    SwitchConsole(i32),
    Rescale(i32),
    /// Two screens: look at the monitors again (Settings > Two screens).
    Screens,
    Speed(i32),
    /// Night light.
    Warm(i32),
    /// A held key: after how long, how often.
    Repeat(u32, u32),
    /// The screen's own pixels (`Desk::looked`).
    Look(Shoot),
    /// Ctrl+V for the X program that has the keyboard.
    Paste,
    /// The screen off (true) or on again: the darkest step of the brightness.
    Dark(bool),
}

struct DeskIcon {
    /// "home", "trash" and "help" are always there; "" is a file.
    kind: &'static str,
    name: String,
    path: PathBuf,
    dir: bool,
    /// The program a shortcut is for ("" for files).
    app: String,
    /// It lies elsewhere.
    link: bool,
}
impl DeskIcon {
    fn read(path: PathBuf) -> DeskIcon {
        let mut name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut app = String::new();
        if let Some(stem) = name.strip_suffix(".desktop").map(String::from) {
            let t = std::fs::read_to_string(&path).unwrap_or_default();
            let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
            // (one of an installed program that somebody copied here)
            let installed = || Path::new("/usr/share/applications").join(&name).exists().then(|| format!("Apt:{}", stem));
            if let Some(id) = get("X-Megabyte=").or_else(installed) {
                app = id;
                name = get("Name=").unwrap_or(stem);
            }
        }
        let link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink());
        DeskIcon { kind: "", dir: path.is_dir(), name, path, app, link }
    }
}

pub struct Desk {
    pub canvas: Canvas,
    size: (i32, i32),
    /// The pointer as it was last shown: where, and which shape.
    shown: (Rect, u8),
    look: Look,
    theme: [u32; 16],
    settings: Settings,
    side: Side,
    wall: Canvas,
    wall_picture: Option<(String, Picture)>,
    /// From the bottom to the top; those of every workspace.
    windows: Vec<Window>,
    focus: Option<u32>,
    space: usize,
    next_id: u32,
    apps: Vec<App>,
    apps_read: Option<Instant>,
    pins: Vec<String>,
    pop: Option<Pop>,
    notes: Vec<Note>,
    drag: Option<Drag>,
    snap: Option<Rect>,
    pub pointer: (i32, i32),
    hover_rail: Option<Hit>,
    hover_part: Option<(u32, Part)>,
    last_click: (Instant, i32, i32, u8),
    super_alone: bool,
    clip: String,
    /// The same as a picture, when that was copied last.
    clip_png: Option<Rc<Vec<u8>>>,
    clips: Vec<Clip>,
    /// Without an X server: where X programs from the Terminal knock, and those
    /// that have not shown a window yet.
    gate: Option<Gate>,
    behind: Vec<crate::xapp::XApp>,
    /// Somebody chooses a part of the screen.
    frozen: Option<Frozen>,
    shoot_at: Option<Instant>,
    icons: Vec<DeskIcon>,
    icon_sel: Option<usize>,
    icons_seen: Option<SystemTime>,
    tiles: Vec<(String, Vec<String>)>,
    status: [String; 5],
    status_seen: bool,
    status_next: Instant,
    slow_next: Instant,
    battery_told: bool,
    shown_time: (i32, i32),
    lock: Option<Lock>,
    saver: Option<Saver>,
    /// Where the pointer was when it began (a nudge does not end it).
    saver_at: (i32, i32),
    saver_locks: bool,
    last_input: Instant,
    jobs: (Sender<Job>, Receiver<Job>),
    sock: Option<UnixListener>,
    pub sock_path: PathBuf,
    consoles: Vec<UnixStream>,
    damage: Vec<Rect>,
    pub wants: Vec<Want>,
    dying: Vec<(TermView, Instant, bool)>,
    /// Pixels of the screen for one of the desktop's, both ways.
    scale: i32,
    /// A new wallpaper in all the screen's pixels (None: there is none).
    pub fine_wall: Option<Option<Canvas>>,
    glass: Glass,
    /// With glass, everything is drawn here first: more than what changed.
    aside: Canvas,
    /// Settings pages and recent files, found by the search in Programs.
    extra: Vec<App>,
    pets: Vec<Pet>,
    valley: Option<Valley>,
    inside: Option<Inside>,
    warm: i32,
    trash_full: bool,
    /// When the wallpaper changed by itself.
    shuffled: Instant,
    /// Kilobyte is really here (not a test on another computer).
    kilobyte: bool,
    /// The desktop looks after the windows of an X server.
    pub on_x: bool,
    /// The X server shows the pointer.
    pub no_pointer: bool,
    awaited: Vec<Awaited>,
    drives_sign: String,
    drives_busy: bool,
    drives_seen: bool,
    drives_next: Instant,
    /// Sticks that are being taken out: when they go, that is no news.
    let_go_of: Vec<String>,
    /// The notch of a Mac's screen, where nothing should be put (empty: none).
    notch: Rect,
    /// Somebody is dictating, or the words are being written down.
    speak: Option<Speak>,
    /// The brightness last set, and of the keyboard light: for small steps.
    light_at: Option<(i32, Instant)>,
    keys_at: Option<(i32, Instant)>,
    /// Changes to the light still to make (one program at a time).
    light_wish: Vec<(&'static str, i32)>,
    light_job: Option<std::process::Child>,
    /// The brightness keys switched the screen off.
    dark: bool,
    /// Nobody used it for a while: the screen is off until somebody does.
    asleep: bool,
    /// A lighter or firmer click of the trackpad, waiting to be pressed.
    click_trial: Option<Instant>,
    /// Each monitor's part, in the screen's own pixels, the computer's own
    /// first (empty: one screen).
    screens: Vec<Rect>,
    /// Windows on their way out of the dock or into it (motion.rs).
    zooms: Vec<Zoom>,
    /// The wallpaper of the open hard drive: it, since when, the next picture.
    hdd: Option<(Box<crate::hdd::Hdd>, Instant, Instant)>,
    zoom_last: Vec<Rect>,
    /// Only an outline moves (Settings: Show window contents while moving, off): which window, where.
    ghost: Option<(u32, Rect)>,
    /// Extend Notch (extend.rs).
    extend: Extend,
    quick: Quick,
}

fn clipboard_file() -> PathBuf {
    home().join(".cache/kilobyte-clipboard")
}

impl Desk {
    pub fn new(w: i32, h: i32, sock_path: PathBuf) -> Desk {
        let settings = Settings::load();
        let l = chosen(&settings);
        crate::gfx::set_radius(settings.int("corners", 6));
        crate::xapp::set_most(w, h);
        let side = side_of(&settings);
        let _ = std::fs::remove_file(&sock_path);
        let sock = sys::private(|| UnixListener::bind(&sock_path)).ok();
        if let Some(s) = &sock {
            let _ = s.set_nonblocking(true);
        }
        let pins = settings.get("pins", USUAL_PINS).split_whitespace().map(|p| natives::instead(p).unwrap_or(p).to_string()).collect();
        let glass = Glass::wanted(&settings, &l);
        let now = Instant::now();
        let mut d = Desk {
            canvas: Canvas::new(w, h),
            size: (w, h),
            shown: (Rect::default(), 0),
            look: l,
            theme: text_colours(&l),
            wall: Canvas::new(1, 1),
            wall_picture: None,
            settings,
            side,
            windows: vec![],
            focus: None,
            space: 0,
            next_id: 1,
            apps: read_table(natives::TABLE),
            apps_read: None,
            pins,
            pop: None,
            notes: vec![],
            drag: None,
            snap: None,
            pointer: (w / 2, h / 2),
            hover_rail: None,
            hover_part: None,
            last_click: (now, -99, -99, 0),
            super_alone: false,
            clip: std::fs::read_to_string(clipboard_file()).unwrap_or_default(),
            clips: vec![],
            clip_png: None,
            gate: None,
            behind: vec![],
            frozen: None,
            shoot_at: None,
            icons: vec![],
            icon_sel: None,
            icons_seen: None,
            tiles: vec![],
            status: Default::default(),
            status_seen: false,
            status_next: now,
            slow_next: now,
            battery_told: false,
            shown_time: (-1, -1),
            lock: None,
            saver: None,
            saver_at: (0, 0),
            scale: 1,
            fine_wall: None,
            glass,
            aside: Canvas::new(1, 1),
            extra: vec![],
            pets: vec![],
            valley: None,
            inside: None,
            warm: 0,
            trash_full: false,
            shuffled: now,
            saver_locks: false,
            last_input: now,
            jobs: channel(),
            sock,
            sock_path,
            consoles: vec![],
            damage: vec![],
            wants: vec![],
            dying: vec![],
            kilobyte: Path::new(LIB).is_dir(),
            on_x: false,
            no_pointer: false,
            awaited: vec![],
            drives_sign: String::new(),
            drives_busy: false,
            drives_seen: false,
            drives_next: Instant::now(),
            let_go_of: vec![],
            notch: Rect::default(),
            speak: None,
            light_at: None,
            keys_at: None,
            light_wish: vec![],
            light_job: None,
            dark: false,
            asleep: false,
            click_trial: None,
            screens: vec![],
            zooms: vec![],
            hdd: None,
            zoom_last: vec![],
            ghost: None,
            extend: Extend::default(),
            quick: Quick::default(),
        };
        d.find_notch();
        d.new_pets();
        d.make_wall();
        d.read_apps();
        d.hurt_all();
        d
    }

    fn all(&self) -> Rect {
        Rect::new(0, 0, self.size.0, self.size.1)
    }
    /// The monitors: each one's part of the desktop, the computer's own first.
    pub fn set_screens(&mut self, v: Vec<Rect>) {
        if v != self.screens {
            self.screens = v;
            self.find_notch();
            self.fit_windows();
            self.hurt_all();
        }
    }
    fn screens(&self) -> Vec<Rect> {
        let n = self.scale.max(1);
        let v: Vec<Rect> = self.screens.iter().map(|r| Rect::new(r.x / n, r.y / n, r.w / n, r.h / n).and(self.all())).filter(|r| !r.empty()).collect();
        if v.is_empty() { vec![self.all()] } else { v }
    }
    /// The monitor at that point, or the nearest one.
    fn screen_at(&self, x: i32, y: i32) -> Rect {
        let v = self.screens();
        let far = |r: &Rect| (x - x.clamp(r.x, r.right() - 1)).abs() + (y - y.clamp(r.y, r.bottom() - 1)).abs();
        v.iter().copied().min_by_key(far).unwrap_or(self.all())
    }
    /// Where windows go on the monitor at that point.
    fn work_at(&self, x: i32, y: i32) -> Rect {
        let a = self.work().and(self.screen_at(x, y));
        if a.empty() { self.work() } else { a }
    }
    /// Where windows go on the computer's own screen (notes, for example).
    fn work_main(&self) -> Rect {
        let s = self.screens()[0];
        self.work_at(s.x + s.w / 2, s.y + s.h / 2)
    }

    /// A Mac's notch hidden (Settings: Show the notch, off): a black band across
    /// the top, as high as the notch, where nothing is; its height.
    fn band(&self) -> i32 {
        if self.notch.empty() || self.set_on("notch_show") { 0 } else { self.notch.bottom() }
    }
    /// How high the dock is at the top: with the notch shown, it is in it, as a
    /// Mac's menu bar is (and at least as high as the notch).
    fn top_rail(&self) -> i32 {
        if self.band() == 0 { RAIL.max(self.notch.bottom() + 6) } else { RAIL }
    }
    /// Where windows go: everything but the rail.
    /// (Below a Mac's notch: windows are not put under it.)
    fn work(&self) -> Rect {
        let (w, h) = self.size;
        let t = self.notch.bottom();
        match self.side {
            Side::Left => Rect::new(RAIL, t, w - RAIL, h - t),
            Side::Right => Rect::new(0, t, w - RAIL, h - t),
            Side::Top => Rect::new(0, self.band() + self.top_rail(), w, h - self.band() - self.top_rail()),
            Side::Bottom => Rect::new(0, t, w, h - RAIL - t),
        }
    }
    fn rail_box(&self) -> Rect {
        let (w, h) = self.size;
        let b = self.band();
        match self.side {
            // (beside the notch; below its band when it is hidden)
            Side::Left => Rect::new(0, b, RAIL, h - b),
            Side::Right => Rect::new(w - RAIL, b, RAIL, h - b),
            // (at the top, the notch in it)
            Side::Top => Rect::new(0, b, w, self.top_rail()),
            Side::Bottom => Rect::new(0, h - RAIL, w, RAIL),
        }
    }
    /// Where a Mac's notch is, in the desktop's pixels, for this size.
    fn find_notch(&mut self) {
        let n = self.scale.max(1);
        let s = self.screens()[0];
        self.notch = mac_notch().map_or(Rect::default(), |(part, high)| {
            // (a little room around it, so that nothing touches its edges)
            let (w, h) = (((s.w * n) as f32 * part) as i32 + 16, high + 4);
            let (w, h) = ((w + n - 1) / n, (h + n - 1) / n);
            Rect::new(s.x + (s.w - w) / 2, s.y, w, h)
        });
    }
    fn upright(&self) -> bool {
        matches!(self.side, Side::Left | Side::Right)
    }
    /// The place for something `w` x `h` next to the rail, beside `at`.
    fn beside(&self, at: Rect, w: i32, h: i32) -> Rect {
        let b = self.rail_box();
        let (x, y) = match self.side {
            Side::Left => (b.right() + 6, at.y),
            Side::Right => (b.x - 6 - w, at.y),
            Side::Top => (at.x, b.bottom() + 6),
            Side::Bottom => (at.x, b.y - 6 - h),
        };
        let a = self.all();
        Rect::new(x.min(a.w - w - 6).max(if self.upright() { 0 } else { 6 }), y.min(a.h - h - 6).max(if self.upright() { 6 } else { 0 }), w, h)
    }

    /// Windows go where there is room for them now.
    fn fit_windows(&mut self) {
        let a = self.work();
        let full: Vec<Rect> = self.windows.iter().map(|w| self.work_at(w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2)).collect();
        for (win, f) in self.windows.iter_mut().zip(full) {
            let r = win.rect;
            let r = if win.restore.is_some() && win.rect.w >= f.w - 2 { f } else if win.restore.is_some() { r.and(f) } else { Rect::new(r.x.min(a.right() - 80).max(a.x), r.y.min(a.bottom() - 60).max(a.y), r.w.min(a.w), r.h.min(a.h)) };
            win.place(r);
        }
    }

    /// How large the desktop's pixels are on the screen.
    pub fn set_scale(&mut self, n: i32) {
        crate::xapp::set_sharp(n);
        if self.scale != n {
            self.scale = n;
            self.find_notch();
            self.fit_windows();
            self.make_wall();
            self.hurt_all();
        }
    }

    /// The screen has another size (or its pixels have).
    pub fn resize(&mut self, w: i32, h: i32) {
        self.canvas = Canvas::new(w, h);
        self.size = (w, h);
        self.find_notch();
        crate::xapp::set_most(w, h);
        self.pointer = (self.pointer.0.min(w - 1), self.pointer.1.min(h - 1));
        self.make_wall();
        self.fit_windows();
        self.pop = None;
        self.hurt_all();
    }

    // --- what has to be drawn again ------------------------------------------------
    fn hurt(&mut self, r: Rect) {
        let r = r.and(self.all());
        if r.empty() {
            return;
        }
        let mut r = r;
        self.damage.retain(|d| {
            let near = d.hits(r);
            if near {
                r = r.or(*d);
            }
            !near
        });
        self.damage.push(r);
        if self.damage.len() > 16 {
            let all = self.damage.drain(..).fold(Rect::default(), |a, b| a.or(b));
            self.damage.push(all);
        }
    }
    pub fn hurt_all(&mut self) {
        self.damage = vec![self.all()];
    }
    fn hurt_rail(&mut self) {
        self.hurt(self.rail_box());
    }
    fn hurt_window(&mut self, id: u32) {
        if let Some(r) = self.win(id).map(|w| w.with_shadow()) {
            self.hurt(r);
        }
    }

    // --- windows ----------------------------------------------------------------------
    fn index(&self, id: u32) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }
    fn win_ref(&self, id: u32) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }
    fn win(&mut self, id: u32) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }
    fn visible(&self, w: &Window) -> bool {
        !w.minimised && w.space == self.space
    }
    fn focused(&mut self) -> Option<&mut Window> {
        let id = self.focus?;
        self.win(id)
    }
    fn at(&self, x: i32, y: i32) -> Option<(u32, Part)> {
        self.windows.iter().rev().filter(|w| self.visible(w)).find_map(|w| w.part(x, y).map(|p| (w.id, p)))
    }

    fn set_focus(&mut self, id: Option<u32>) {
        if let Some(i) = id.and_then(|id| self.index(id)) {
            let mut w = self.windows.remove(i);
            let back = w.minimised;
            if back {
                tones::play("up");
            }
            w.minimised = false;
            let r = w.with_shadow();
            let space = w.space;
            self.windows.push(w);
            self.hurt(r);
            if space != self.space {
                self.go_space(space);
            }
            if back {
                self.zoom_dock(id.unwrap_or(0), true);
            }
        }
        if self.focus != id {
            for f in [self.focus, id].into_iter().flatten() {
                self.hurt_window(f);
            }
            // (keys held down are not its any more)
            if let Some(n) = self.focused().and_then(|w| w.native()) {
                n.released(Sym::None);
            }
            self.focus = id;
        }
        self.hurt_rail();
    }

    /// Give the keyboard to the topmost window that can be seen.
    fn focus_top(&mut self) {
        let top = self.windows.iter().rev().find(|w| self.visible(w)).map(|w| w.id);
        self.set_focus(top);
    }

    fn go_space(&mut self, n: usize) {
        if n < SPACES && n != self.space {
            tones::play("space");
            self.space = n;
            self.drag = None;
            self.snap = None;
            self.focus_top();
            self.hurt_all();
        }
    }

    fn env(&self, id: u32) -> Vec<(String, String)> {
        let e = |k: &str, v: String| (k.to_string(), v);
        vec![
            e("TERM", "xterm-256color".into()),
            e("COLORTERM", "truecolor".into()),
            e("KILOBYTE_DESK", "1".into()),
            e("KB_MEGABYTE", "1".into()),
            e("KB_DESK_PID", std::process::id().to_string()),
            e("KB_DESK_SOCK", self.sock_path.display().to_string()),
            e("KB_WIN", id.to_string()),
            e("NCURSES_NO_UTF8_ACS", "1".into()),
        ]
        .into_iter()
        .chain(if self.on_x {
            let dark = crate::look::is_dark(&self.look);
            let mut v = vec![e("KB_X_DESK", "1".into()), e("XDG_CURRENT_DESKTOP", "Megabyte".into()), e("GTK_THEME", if dark { "Adwaita:dark" } else { "Adwaita" }.into())];
            if self.scale > 1 {
                v.extend([e("GDK_SCALE", self.scale.min(3).to_string()), e("QT_SCALE_FACTOR", self.scale.min(3).to_string())]);
            }
            // (LibreOffice takes its own old controls on a desktop it does not know)
            if std::fs::read_dir("/usr/lib/libreoffice/program").is_ok_and(|mut d| d.any(|f| f.is_ok_and(|f| f.file_name().to_string_lossy().contains("gtk3")))) {
                v.push(e("SAL_USE_VCLPLUGIN", "gtk3".into()));
            }
            v
        } else {
            // (only for what is typed: terminal-rc)
            self.gate.iter().map(|g| e("KB_X_DISPLAY", format!(":{}", g.display))).collect()
        })
        .collect()
    }

    /// Where a new window of this inside size goes.
    fn spot(&self, w: i32, h: i32) -> Rect {
        let a = self.work_at(self.pointer.0, self.pointer.1);
        let (w, h) = outer(w, h);
        let (w, h) = (w.min(a.w), h.min(a.h));
        let n = self.windows.iter().filter(|w| self.visible(w)).count() as i32 % 7;
        let room = (a.w - w - SHADOW, a.h - h - SHADOW);
        let x = (room.0 / 2 - 60 + 28 * n).clamp(0, room.0.max(0));
        let y = (room.1 / 3 - 30 + 26 * n).clamp(0, room.1.max(0));
        Rect::new(a.x + x, a.y + y, w, h)
    }

    fn add(&mut self, app: &str, title: String, rect: Rect, body: Body) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let (sign, cat) = self.app(app).map_or((title.chars().take(2).collect(), "more".into()), |a| (a.sign.clone(), a.cat.clone()));
        let mut w = Window { id, app: app.into(), page: None, sign, cat, title, rect, restore: None, minimised: false, space: self.space, body };
        w.place(rect);
        self.windows.push(w);
        tones::play("open");
        self.pop = None;
        self.set_focus(Some(id));
        self.hurt_all();
        self.zoom_dock(id, true);
        id
    }

    /// A text-mode program in a window: size S, M or L.
    pub fn open_term(&mut self, app: &str, title: &str, size: &str, argv: &[String], cwd: Option<&str>) -> u32 {
        let a = self.work_at(self.pointer.0, self.pointer.1);
        let most = ((a.w - FRAME.0 - FRAME.2 - 2 * PAD.0 - SHADOW) / CELL_W, (a.h - FRAME.1 - FRAME.3 - 2 * PAD.1 - SHADOW) / CELL_H);
        let (cols, rows) = match size {
            "S" => (76, 25),
            "L" => ((most.0 * 7 / 8).clamp(80, 150), (most.1 * 9 / 10).clamp(24, 50)),
            _ => ((most.0 * 3 / 4).clamp(80, 110), (most.1 * 3 / 4).clamp(24, 36)),
        };
        let (cols, rows) = (cols.min(most.0), rows.min(most.1));
        let rect = self.spot(cols * CELL_W + 2 * PAD.0, rows * CELL_H + 2 * PAD.1);
        let home = home().display().to_string();
        let mut view = TermView::new(argv, &self.env(self.next_id), Some(cwd.unwrap_or(&home)), cols, rows);
        view.seen = app == "Terminal" || !argv.iter().any(|a| a == "--app");
        let id = self.add(app, title.into(), rect, Body::Term(Box::new(view)));
        if cols == most.0 && rows == most.1 {
            self.maximise(id);
        }
        id
    }

    fn open_native(&mut self, id: &str, path: Option<&Path>) {
        if self.on_x && id == "mb:browser" && crate::xapp::which_browser().is_some() {
            return self.browse(path);
        }
        // One window each for those that show only one thing.
        let again = self.windows.iter().find(|w| {
            w.app == id
                && match &w.body {
                    Body::Native(n) => !matches!(id, "mb:files" | "mb:view" | "mb:paint" | "mb:edit" | "mb:sheet" | "mb:web" | "mb:sticky") || (path.is_some() && n.shows().as_deref() == path),
                    _ => false,
                }
        });
        if let Some(w) = again.map(|w| w.id) {
            if let (Some(n), Some(p)) = (self.win(w).and_then(|w| w.native()), path) {
                n.open(p);
            }
            return self.set_focus(Some(w));
        }
        if let Some(n) = natives::make(id, path, &self.settings) {
            let (w, h) = n.size();
            let r = self.spot(w, h);
            self.add(id, n.title(), r, Body::Native(n));
            self.hint(id);
        }
    }

    fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// The desktop's own program for it, if there is one and it may be used.
    fn native_for(&self, id: &str) -> Option<String> {
        let n = natives::instead(id).unwrap_or(id);
        let theirs = natives::INSTEAD.iter().find(|(_, m)| *m == n).map(|(k, _)| *k);
        let off = (theirs.is_some() || n == "mb:browser") && self.app(n).is_none();
        (n.starts_with("mb:") && !off && natives::takes(n, None)).then(|| n.to_string())
    }

    /// Start a program of the Programs menu.
    pub fn start(&mut self, id: &str) {
        if let Some((kind, rest)) = id.split_once(':') {
            match kind {
                "Help" => return self.open_native("mb:help", Some(Path::new(rest))),
                "file" => return self.open(Path::new(rest), false),
                "Settings" => return self.settings_page(rest),
                // (in this folder)
                "Terminal" => return self.open_terminal(Some(rest)),
                "Drive" => {
                    return match rest.split_once(':') {
                        Some(("open", d)) => self.open_drive(d),
                        Some(("eject", d)) => self.eject_drive(d),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if id == "mb:sticky" {
            return self.stickies(true);
        }
        if self.native_for(id).as_deref() == Some("mb:terminal") || id == "mb:terminal" {
            return self.open_terminal(None);
        }
        if let Some(n) = self.native_for(id) {
            return self.open_native(&n, None);
        }
        // (one that was turned off, by a parent for example: Kilobyte says so)
        let id = natives::INSTEAD.iter().find(|(_, n)| *n == id).map_or(id, |(k, _)| *k);
        // (one that was installed a moment ago is not in the list yet)
        let fresh = || {
            let f = std::fs::read_to_string(format!("/usr/share/applications/{}.desktop", id.strip_prefix("Apt:")?)).ok()?;
            f.lines().find_map(|l| l.strip_prefix("Name=")).map(String::from)
        };
        let (name, size) = self.app(id).map_or_else(|| (fresh().unwrap_or(id.to_string()), "L".to_string()), |a| (a.name.clone(), a.size.clone()));
        match id {
            "Logout" => return self.act(Do::Logout),
            "Shutdown" => return self.ask_power("poweroff"),
            "Restart" => return self.ask_power("reboot"),
            "Lock" => return self.lock(None),
            "Saver" => return self.save_screen(None),
            _ => {}
        }
        if self.on_x && id.starts_with("Apt:") {
            let id = id.to_string();
            return self.run_x(&id, &name, &[format!("{}/kb-xrun", LIB), id[4..].to_string(), name.clone()]);
        }
        let argv = if self.kilobyte { vec!["/usr/bin/kilobyte".into(), "--app".into(), id.into()] } else { vec![std::env::var("SHELL").unwrap_or("/bin/sh".into())] };
        self.open_term(id, &name, &size, &argv, None);
    }

    /// Megabyte's Terminal: the shell itself, in a window (no Program Manager
    /// around it, as in Kilobyte's).
    pub fn open_terminal(&mut self, cwd: Option<&str>) {
        let shell = std::env::var("SHELL").ok().filter(|s| s.ends_with("bash")).unwrap_or("/bin/bash".into());
        let rc = "/usr/share/kilobyte/megabyte-terminal-rc";
        let argv: Vec<String> = if Path::new(rc).exists() { vec![shell, "--rcfile".into(), rc.into(), "-i".into()] } else { vec![shell, "-i".into()] };
        self.open_term("mb:terminal", "Terminal", "M", &argv, cwd);
    }

    /// A page of Settings, in the place of the Settings window if that is open.
    fn settings_page(&mut self, page: &str) {
        let tab = match page {
            "Looks" => "Colours",
            "Wallpaper" => "Wallpaper",
            "Screen" => "Desktop",
            "Saver" => "Screen saver",
            _ => "",
        };
        if !tab.is_empty() {
            return self.open_native("mb:looks", Some(Path::new(tab)));
        }
        let old = self.windows.iter().rev().find(|w| w.app == "mb:settings" && self.visible(w)).map(|w| (w.id, w.rect, w.restore));
        let full = format!("Settings:{}", page);
        if let Some(t) = tune::page(page, &self.settings) {
            let (w, h) = t.size();
            let r = old.map_or_else(|| self.spot(w, h), |o| o.1);
            let id = self.add("mb:settings", t.title(), r, Body::Native(t));
            if let Some(w) = self.win(id) {
                (w.page, w.restore) = (Some(full), old.and_then(|o| o.2));
            }
            if let Some((o, ..)) = old {
                self.close(o);
            }
            self.set_focus(Some(id));
            return self.hurt_all();
        }
        let title = self.extra.iter().find(|a| a.id == full).map_or("Settings".to_string(), |a| a.name.clone());
        let argv = if self.kilobyte { vec!["/usr/bin/kilobyte".into(), "--app".into(), "Settings".into(), page.into()] } else { vec!["cat".into()] };
        let id = self.open_term("mb:settings", &title, "M", &argv, None);
        if let Some((o, rect, restore)) = old {
            self.close(o);
            if let Some(w) = self.win(id) {
                w.place(rect);
                w.restore = restore;
            }
        }
        if let Some(w) = self.win(id) {
            w.page = Some(full);
        }
        self.set_focus(Some(id));
        self.hurt_all();
    }

    /// The notes that stick to the desktop: all that are not in sight, or a new one.
    fn stickies(&mut self, new: bool) {
        let shown: Vec<PathBuf> = self.windows.iter().filter_map(|w| if let Body::Native(n) = &w.body { n.shows() } else { None }).collect();
        let hidden: Vec<PathBuf> = easy::stickies().into_iter().filter(|p| !shown.contains(p)).collect();
        let a = self.work();
        for (i, p) in hidden.iter().enumerate() {
            self.open_native("mb:sticky", Some(p));
            // side by side from the right
            if let Some(w) = self.windows.last_mut() {
                let (r, i) = (w.rect, i as i32);
                let down = ((a.h - 20) / (r.h + 14)).max(1);
                w.place(Rect::new((a.right() - (r.w + 14) * (i / down + 1)).max(a.x), a.y + 14 + i % down * (r.h + 14), r.w, r.h));
            }
        }
        if hidden.is_empty() && new {
            self.open_native("mb:sticky", None);
        }
        self.hurt_all();
    }

    /// The first time somebody is here: a look around. And their notes.
    /// What whoever runs the desktop has to know at the start.
    pub fn at_start(&mut self) {
        crate::look::TWELVE.store(self.set_on("clock12"), std::sync::atomic::Ordering::Relaxed);
        crate::gfx::set_shadows(self.set_on("shadows"));
        self.glass = Glass::wanted(&self.settings, &self.look);
        tones::listen(&self.settings);
        crate::haptic::listen(&self.settings);
        if self.settings.get("haptic_soft", "") != "" && crate::haptic::present() {
            let _ = sys::quiet(&["sudo", "-n", &format!("{}/kb-root", LIB), "haptic", "softness", &self.settings.get("haptic_soft", "144")], &[]);
        }
        self.light();
        if !self.on_x && self.gate.is_none() && crate::xapp::XApp::possible() {
            self.gate = Gate::open().ok();
        }
        if !self.settings.get("key_delay", "").is_empty() || !self.settings.get("key_rate", "").is_empty() {
            self.wants.push(Want::Repeat(self.setting("key_delay") as u32, self.setting("key_rate") as u32));
        }
    }

    /// A new click of the trackpad stays only if the trackpad is still heard
    /// being pressed (Mac trackpads leave clicking to the desktop then).
    fn click_tick(&mut self) {
        let Some(t) = self.click_trial else { return };
        if crate::haptic::pressed_since(t) {
            self.click_trial = None;
            self.note("The new click stays", "Settings > Haptics changes it again.", 5);
        } else if t.elapsed() > Duration::from_secs(15) {
            self.click_trial = None;
            self.change("haptic_click", "own");
            self.note("The trackpad clicks by itself again", "It did not answer with the new click.", 8);
        }
    }

    /// One of the settings of tune.rs.
    fn set_on(&self, k: &str) -> bool {
        self.settings.get(k, tune::usual(k)) == "1"
    }
    fn setting(&self, k: &str) -> i32 {
        self.settings.get(k, tune::usual(k)).parse().unwrap_or(0)
    }

    /// Something new to know at the first login of a day.
    fn tip_of_the_day(&mut self) {
        let t = sys::now();
        let today = format!("{}-{}-{}", t.year + 1900, t.month + 1, t.day);
        if self.set_on("tips") && self.settings.get("tip_day", "") != today {
            self.settings.set("tip_day", &today);
            let i = self.setting("tip") as usize;
            self.settings.set("tip", &((i + 1) % easy::TIPS_OF_THE_DAY.len()).to_string());
            let (text, label, go) = easy::TIPS_OF_THE_DAY[i % easy::TIPS_OF_THE_DAY.len()];
            self.note_with(&easy::hello(), text, 25, Some((label.into(), Do::Start(go.into()))));
        }
    }

    /// The first time a program is opened: a word about it.
    fn hint(&mut self, app: &str) {
        let Some((_, text, topic)) = easy::HINTS_FOR.iter().find(|h| h.0 == app) else { return };
        let had = self.settings.get("hinted", "");
        if self.set_on("hints") && !had.split(' ').any(|h| h == app) {
            self.settings.set("hinted", format!("{} {}", had, app).trim());
            let act = easy::TOPICS.iter().position(|t| t.title == *topic).map(|i| ("Tell me more".to_string(), Do::Start(format!("Help:{}", i))));
            let name = self.app(app).map_or("A hint".to_string(), |a| a.name.clone());
            self.note_with(&name, text, 20, act);
        }
    }

    /// Another wallpaper, when it is time for one.
    fn shuffle(&mut self) {
        let every = match self.settings.get("shuffle", "0").as_str() { "ten" => 600, "hour" => 3600, "day" => 86400, _ => return };
        let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let last: u64 = self.settings.get("shuffle_at", "0").parse().unwrap_or(0);
        if t >= last + every {
            self.settings.set("shuffle_at", &t.to_string());
            let v: Vec<&str> = crate::look::WALLPAPERS.iter().map(|w| w.0).filter(|w| *w != "plain" && *w != self.settings.get("wallpaper", "hills")).collect();
            let next = v[(t / every) as usize * 7 % v.len()];
            self.change("wallpaper", next);
        }
    }

    pub fn greet(&mut self) {
        tones::listen(&self.settings);
        self.hold_moon_key();
        // (the first one after the computer was switched on hears more)
        let up = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split('.').next()?.parse::<u32>().ok()).unwrap_or(u32::MAX);
        tones::play(if up < 240 { "start" } else { "login" });
        self.stickies(false);
        self.focus = None;
        self.focus_top();
        if self.settings.get("welcomed", "").is_empty() {
            self.settings.set("welcomed", "1");
            self.start("mb:welcome");
        } else {
            self.tip_of_the_day();
        }
        // (another desktop was chosen, and did not start: kb-session)
        let trouble = crate::look::config().join("kilobyte/session-trouble");
        if let Ok(t) = std::fs::read_to_string(&trouble) {
            let _ = std::fs::remove_file(&trouble);
            self.note("Sorry", t.trim(), 25);
        }
        // (it should run on an X server, and does not)
        if let Some(why) = std::env::var("KB_NO_X").ok().filter(|w| !w.is_empty()) {
            self.note_with("Without the X server", &format!("The Browser and other large programs are slower now. {}", why), 25, Some(("X server".into(), Do::Start("Settings:XServer".into()))));
        }
        if std::env::var_os("KB_MEGABYTE_AGAIN").is_some() {
            self.note("Sorry", "The desktop had a problem and started again. Windows that were open are closed; what you saved is safe.", 20);
        }
    }

    fn throw_away(&mut self, files: Vec<PathBuf>) {
        let ok = Command::new(format!("{}/kb-trash", LIB)).arg("put").args(&files).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        let name = files.first().and_then(|f| f.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let what = if files.len() == 1 { name } else { format!("{} things", files.len()) };
        self.slow_next = Instant::now();
        tones::play(if ok { "trash" } else { "error" });
        if ok {
            self.note_with("In the trash", &what, 12, Some(("Put back".into(), Do::Restore(files))));
        } else {
            self.note("Trash", &format!("{} could not be thrown away.", what), 8);
        }
    }

    fn restore(&mut self, files: &[PathBuf]) {
        tones::play("back");
        for f in files {
            if !crate::more::restore(f) {
                self.note("Trash", &format!("{} could not be put back.", f.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())), 8);
            }
        }
        self.slow_next = Instant::now();
    }

    fn open(&mut self, p: &Path, choose: bool) {
        if !choose && p.extension().is_some_and(|e| e == "desktop") && p.parent() == Some(&home().join("Desktop")) {
            let k = DeskIcon::read(p.to_path_buf());
            if !k.app.is_empty() {
                return self.start(&k.app);
            }
        }
        if !choose && p.is_dir() {
            return self.open_native("mb:files", Some(p));
        }
        let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        if !choose && icons::file_kind(&name, false) == "image" {
            return self.open_native("mb:view", Some(p));
        }
        // plain text and tables in its own editor and spreadsheet
        let ext = p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
        let own = match ext.as_str() {
            "txt" | "md" | "log" | "ini" | "conf" | "cfg" | "sh" | "py" | "c" | "h" | "rs" | "js" | "css" | "json" | "xml" | "yaml" | "yml" | "note" => "Editor",
            "csv" | "tsv" | "sc" | "xlsx" | "ods" => "Spreadsheet",
            "mp3" | "ogg" | "flac" | "wav" | "m4a" | "opus" | "m3u" | "aac" => "Music",
            "html" | "htm" => "Web",
            _ => "",
        };
        if ext == "rdp" && !choose {
            return self.open_native("mb:remote", Some(p));
        }
        if ext == "kbgame" && !choose {
            return self.open_native("mb:maker", Some(p));
        }
        if let Some(n) = self.native_for(own).filter(|_| !choose) {
            return self.open_native(&n, Some(p));
        }
        let mut argv = vec![format!("{}/kb-open", LIB), "--here".to_string()];
        if choose {
            argv.push("--choose".into());
        }
        argv.push(p.display().to_string());
        let app = match icons::file_kind(&name, false) {
            "audio" => "Music",
            "video" => "Video",
            "file" => "Editor",
            k => k,
        };
        self.open_term(app, &name, "L", &argv, None);
    }

    /// Close it, unless it has something that is not saved.
    fn wish_close(&mut self, id: u32) {
        if self.win(id).and_then(|w| w.native()).is_some_and(|n| !n.closing()) {
            self.set_focus(Some(id));
            return self.hurt_window(id);
        }
        // An editor that a program opened in its window: the program goes on
        // with what was written (Notes gives the file its name).
        if let Some(t) = self.win(id).and_then(|w| w.term()) {
            if t.over.as_ref().is_some_and(|o| o.reply.is_some()) && t.over.as_mut().is_some_and(|o| o.native.as_form().is_none()) {
                if let Some(mut o) = t.over.take() {
                    o.answer(0, "");
                }
                return self.hurt_window(id);
            }
        }
        self.close(id);
    }

    /// Its program is done. After a page of Settings all of them are shown again.
    fn leave(&mut self, id: u32) {
        let back = self.win(id).filter(|w| w.page.is_some()).map(|w| (w.rect, w.restore));
        self.close(id);
        if let Some((rect, restore)) = back {
            self.open_native("mb:settings", None);
            if let Some(w) = self.windows.last_mut().filter(|w| w.app == "mb:settings") {
                w.place(rect);
                w.restore = restore;
            }
            self.hurt_all();
        }
    }

    fn close(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        if self.windows[i].space == self.space && !self.windows[i].minimised {
            self.zoom_dock(id, false);
        }
        let w = self.windows.remove(i);
        if w.space == self.space && !w.minimised {
            tones::play("close");
        }
        self.hurt(w.with_shadow());
        if let Body::Term(t) = w.body {
            self.put_away(*t);
        }
        if self.focus == Some(id) {
            self.focus = None;
            self.focus_top();
        }
        self.hurt_rail();
        // (what was changed in Settings shows at once)
        self.status_next = self.status_next.min(Instant::now() + Duration::from_millis(400));
    }

    /// Closing a terminal is hanging up; programs that stay are ended later.
    fn put_away(&mut self, t: TermView) {
        if let Some(p) = &t.pty {
            p.signal(sys::SIGHUP);
            p.signal(sys::SIGCONT);
        }
        self.dying.push((t, Instant::now(), false));
    }

    fn maximise(&mut self, id: u32) {
        let a = self.win_ref(id).map_or(self.work(), |w| self.work_at(w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2));
        if let Some(w) = self.win(id) {
            let old = w.with_shadow();
            tones::play(if w.restore.is_some() { "small" } else { "large" });
            let r = match w.restore.take() {
                Some(r) => r,
                None => {
                    w.restore = Some(w.rect);
                    a
                }
            };
            w.place(r);
            let new = w.with_shadow();
            self.hurt(old.or(new));
        }
    }

    /// Put a window at a side: 1 left half, 2 right half, 4 all, 8 its old place.
    fn dock(&mut self, id: u32, side: u8) {
        let a = self.win_ref(id).map_or(self.work(), |w| self.work_at(w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2));
        self.dock_in(id, side, a);
    }
    fn dock_in(&mut self, id: u32, side: u8, a: Rect) {
        let r = match side {
            1 => Rect::new(a.x, a.y, a.w / 2, a.h),
            2 => Rect::new(a.x + a.w / 2, a.y, a.w - a.w / 2, a.h),
            _ => a,
        };
        let Some(w) = self.win(id) else { return };
        tones::play(if side == 8 { "small" } else { "snap" });
        let old = w.with_shadow();
        if side == 8 {
            match w.restore.take() {
                Some(r) => w.place(r),
                None => w.minimised = true,
            }
        } else {
            if w.restore.is_none() {
                w.restore = Some(w.rect);
            }
            w.place(r);
        }
        let (new, gone) = (w.with_shadow(), w.minimised);
        self.hurt(old.or(new));
        if gone {
            self.focus = None;
            self.focus_top();
        }
    }

    fn act(&mut self, d: Do) {
        match d {
            Do::Start(a) => self.start(&a),
            Do::Focus(id) => self.set_focus(Some(id)),
            Do::Close(id) => self.wish_close(id),
            Do::CloseAll(app) => {
                for id in self.windows.iter().filter(|w| w.app == app).map(|w| w.id).collect::<Vec<_>>() {
                    self.wish_close(id);
                }
            }
            Do::Minimise(id) => {
                tones::play("down");
                self.zoom_dock(id, false);
                self.hurt_window(id);
                if let Some(w) = self.win(id) {
                    w.minimised = true;
                }
                if self.focus == Some(id) {
                    self.focus = None;
                    self.focus_top();
                }
                self.hurt_rail();
            }
            Do::Maximise(id) => self.maximise(id),
            Do::ToSpace(id, n) => {
                self.hurt_window(id);
                if let Some(w) = self.win(id) {
                    w.space = n;
                }
                if self.focus == Some(id) && n != self.space {
                    self.focus = None;
                    self.focus_top();
                }
                self.hurt_rail();
            }
            Do::Pin(a) => {
                self.pins.push(a);
                self.save_pins();
            }
            Do::Unpin(a) => {
                self.pins.retain(|p| *p != a);
                self.save_pins();
            }
            Do::Open(p, choose) => self.open(&p, choose),
            Do::Trash(p) => self.throw_away(p),
            Do::Restore(p) => self.restore(&p),
            Do::AskEmpty => self.ask("Empty the trash", "Delete everything in the trash for good? It cannot be brought back then.", "Delete", Do::Empty),
            Do::Empty => {
                tones::play("empty");
                let _ = sys::quiet(&[&format!("{}/kb-trash", LIB), "empty"], &[]);
                self.slow_next = Instant::now() + Duration::from_millis(400);
            }
            Do::Reset => {
                self.settings.clear(&["welcomed", "hinted", "tip_day", "tip"]);
                self.pins = USUAL_PINS.split(' ').map(String::from).collect();
                self.pets.clear();
                (self.icons_seen, self.wall_picture) = (None, None);
                self.icons.clear();
                self.wants.extend([Want::Rescale(0), Want::Speed(1), Want::Repeat(400, 33)]);
                self.change("look", "dusk");
                // (open pages show old values)
                for id in self.windows.iter().filter(|w| w.page.is_some() || w.app == "mb:looks").map(|w| w.id).collect::<Vec<_>>() {
                    self.close(id);
                }
            }
            Do::Night => {
                self.settings.set("night", if self.warm > 0 { "0" } else { "1" });
                self.light();
            }
            Do::Shot => self.shoot(Shoot::Part),
            Do::Clips => self.show_clips(),
            Do::Pet(i, what) => {
                if let Some(p) = self.pets.get_mut(i) {
                    p.act(what);
                    self.hurt_all();
                }
            }
            Do::Take(f) => {
                if let Some(p) = visit::take(&f) {
                    self.pets.iter_mut().filter_map(|p| p.guest.as_mut()).filter(|g| g.file.as_ref() == Some(&f)).for_each(|g| g.file = None);
                    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    self.note_with("Taken", &format!("{} is in Documents, Received.", fit(&name, 200)), 12, Some(("Open it".into(), Do::Open(p, false))));
                }
            }
            Do::Set(k, v) => self.change(k, v),
            Do::With(n, p) => self.open_native(n, Some(&p)),
            Do::Shortcut(id) => self.shortcut_for(&id),
            Do::ToDesktop => {
                self.toggle_launcher();
                self.note("Shortcuts", "Find the program, press the right mouse button on it and choose \"Put on the desktop\".", 14);
            }
            Do::Copy(id) => self.copy_from(id),
            Do::Paste(id) => {
                let t = self.clip.clone();
                if let Some(n) = self.win(id).and_then(|w| w.native()) {
                    if !n.paste(&t) {
                        n.key(&Key { sym: Sym::Char('v'), mods: CTRL, repeat: false });
                    }
                    return self.hurt_window(id);
                }
                if let Some(v) = self.win(id).and_then(|w| w.term()) {
                    v.paste(&t);
                }
            }
            Do::Native(id, a) => {
                if let Some(n) = self.win(id).and_then(|w| w.native()) {
                    n.menu(&a);
                }
                self.hurt_window(id);
                self.native_asks(id);
            }
            Do::NewFolder => {
                let d = home().join("Desktop");
                if let Some(p) = (1..100).map(|i| d.join(if i == 1 { "New folder".into() } else { format!("New folder {}", i) })).find(|p| !p.exists()) {
                    let _ = std::fs::create_dir_all(p);
                }
                self.slow_next = Instant::now();
            }
            Do::Power(what) => {
                let _ = sys::quiet(&["bash", "-c", &format!(". {0}/lib.sh; timeout 5 /usr/bin/megabyte --sound {2}; exec sudo -n {0}/kb-root power {1}", LIB, what, if what == "reboot" { "restart" } else { "shutdown" })], &[]);
            }
            Do::FetchVoice => self.fetch_voice(),
            Do::Lock => self.lock(None),
            Do::Logout => {
                tones::play("logout");
                self.wants.push(Want::Logout);
            }
            Do::Nothing => {}
        }
    }

    /// Put a program on the desktop: a small file as other desktops have it, too.
    fn shortcut_for(&mut self, id: &str) {
        let name = self.app(id).or_else(|| self.extra.iter().find(|a| a.id == id)).map_or(id.to_string(), |a| a.name.clone());
        let dir = home().join("Desktop");
        let _ = std::fs::create_dir_all(&dir);
        let old = self.icons.iter().any(|k| k.app == id);
        let to = natives::free_name(&dir, &format!("{}.desktop", name.replace('/', "-")));
        let text = format!("[Desktop Entry]\nType=Application\nName={}\nExec=/usr/bin/megabyte --start {}\nX-Megabyte={}\n", name, id, id);
        match to.filter(|_| !old).map(|p| std::fs::write(p, text)) {
            None => self.note("Desktop", &format!("{} is on the desktop already.", name), 5),
            Some(Err(e)) => self.note("Not moved", &format!("No shortcut: {}", e), 8),
            Some(Ok(())) => tones::play("point"),
        }
        // (at once: a second click must see the first one's)
        self.icons_seen = None;
        self.read_desktop();
    }

    fn save_pins(&mut self) {
        self.settings.set("pins", &self.pins.join(" "));
        self.hurt_rail();
    }

    fn native_asks(&mut self, id: u32) {
        self.answers_of(id);
        let Some(n) = self.win(id).and_then(|w| w.native()) else { return };
        for a in n.asks() {
            match a {
                Ask::Open(p, choose) => self.open(&p, choose),
                Ask::Start(a) => self.start(&a),
                Ask::With(n, p) => self.open_native(n, Some(&p)),
                Ask::Window(app, name, argv) => self.window_for(&app, &name, &argv),
                Ask::Run(app, title, argv) => {
                    self.open_term(&app, &title, "M", &argv, None);
                }
                Ask::Note(t, x) => self.note(&t, &x, 6),
                Ask::Tell(t, x) => {
                    if self.focus != Some(id) {
                        self.note(&t, &x, 8);
                    }
                }
                Ask::Clip(t) => self.set_clip(t),
                Ask::Paste => {
                    let t = self.clip.clone();
                    if let Some(n) = self.win(id).and_then(|w| w.native()) {
                        n.paste(&t);
                    }
                }
                Ask::Close => match self.win(id).and_then(|w| w.term()) {
                    // only what lies over the terminal; its program goes on
                    Some(t) => {
                        if let Some(mut o) = t.over.take() {
                            o.answer(0, "");
                        }
                        self.hurt_window(id);
                    }
                    None => self.leave(id),
                },
                Ask::Menu(v) => {
                    let items = v.into_iter().map(|(t, a)| (t, Do::Native(id, a))).collect();
                    self.open_menu(items, self.pointer.0, self.pointer.1);
                }
                Ask::Saver(n) => self.save_screen(Some(&n)),
                Ask::Set(k, v) => self.change(k, &v),
                Ask::Discard(p) => self.throw_away(p),
                Ask::Programs => self.read_apps(),
            }
        }
        if let Some(w) = self.win(id) {
            if let Body::Native(n) = &w.body {
                let t = n.title();
                if t != w.title {
                    w.title = t;
                    let r = w.rect;
                    self.hurt(Rect::new(r.x, r.y, r.w, FRAME.1));
                }
            }
        }
    }

    /// A setting of the desktop has a new value.
    fn change(&mut self, k: &str, v: &str) {
        self.settings.set(k, v);
        match k {
            "motion" | "drag_full" | "extend" | "extend_hud" | "extend_focus" | "extend_privacy" | "screen_off" | "screen_off_lock" | "saver" | "saver_minutes" | "saver_lock" | "left_hand" | "natural" | "wheel" | "double" | "one_click" | "note_time" | "hints" | "tips" | "week" | "snap" | "first" | "start_here" | "recent" | "dock_tips" | "plug" | "disc" => {}
            "speak_lang" => {}
            "language" => {
                crate::words::set_german(v == "de");
                self.hurt_all();
            }
            "quiet" => crate::haptic::listen(&self.settings),
            "sounds" | "sound_set" | "sound_loud" | "chime" | "snd_start" | "snd_windows" | "snd_devices" | "snd_acts" | "snd_games" => {
                tones::listen(&self.settings);
                // (so that one hears what was chosen)
                if v != "0" {
                    tones::play(match k { "sound_loud" => "volume", "snd_start" => "login", "snd_windows" => "open", "snd_devices" => "plug", "snd_acts" => "shot", "snd_games" => "win", "sound_set" => "done", _ => "note" });
                }
            }
            "night" | "warmth" | "night_from" | "night_to" => self.light(),
            "clips" => self.clips.clear(),
            "clock12" | "shadows" | "glass" | "glass_clear" | "glass_depth" | "glass_frost" => {
                self.at_start();
                self.hurt_all();
            }
            "key_delay" | "key_rate" => self.at_start(),
            "shuffle" => {
                self.settings.set("shuffle_at", &SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()).to_string());
            }
            "light" => {
                self.settings.unset(k);
                let _ = sys::quiet(&["sudo", "-n", &format!("{}/kb-root", LIB), "light", v], &[]);
            }
            "again" => {
                self.settings.unset(k);
                self.start("mb:welcome");
            }
            "hints_again" => {
                self.settings.unset(k);
                self.settings.unset("hinted");
                self.note("Hints", "They will come again when you open a program.", 6);
            }
            "dock_reset" => {
                self.settings.unset(k);
                self.settings.unset("pins");
                self.pins = USUAL_PINS.split(' ').map(String::from).collect();
                self.hurt_rail();
            }
            "reset" => {
                self.settings.unset(k);
                self.ask("Start afresh", "All settings of the desktop as they were at first? Your files, your notes and your programs stay.", "As at first", Do::Reset);
            }
            "cat" | "pet_kind" | "pet_coat" | "pet_name" | "pet_size" | "pet_temper" | "pet_talk" | "pet_friends" | "pet_follow" | "pet_climb" | "pet_sound" | "pet_visits" => self.new_pets(),
            "living_sky" => {
                if self.valley.is_some() {
                    self.paint_valley();
                    self.hurt_all();
                }
            }
            "rewind" => {}
            "face" => self.hurt_all(),
            "desk_icons" => {
                self.icons_seen = None;
                self.icons.clear();
                self.slow_next = Instant::now();
                self.hurt_all();
            }
            "haptic_click" => {
                crate::haptic::listen(&self.settings);
                // (a lighter or firmer click: kept only when the trackpad is
                // still heard pressed, see slowly)
                self.click_trial = (v != "own").then(Instant::now);
                if v != "own" {
                    self.note("Press the trackpad once", "to keep this click. Otherwise its own comes back in 15 seconds.", 8);
                }
            }
            "haptic_strength" | "haptic_rate" | "haptic_events" => crate::haptic::listen(&self.settings),
            "screens" | "screens_side" => self.wants.push(Want::Screens),
            "notch_show" => {
                self.fit_windows();
                self.hurt_all();
            }
            "x_size" | "x_sharp" => self.note("Programs for other desktops", "Windows opened from now on get the new size. Close and open the others again.", 8),
            "haptic_soft" => {
                let _ = sys::quiet(&["sudo", "-n", &format!("{}/kb-root", LIB), "haptic", "softness", v], &[]);
                crate::haptic::fresh();
                let _ = crate::haptic::play("tap, wait 120, tap");
            }
            "haptic_test" => {
                let _ = crate::haptic::play("tap, wait 90, tap");
            }
            "scale" => self.wants.push(Want::Rescale(v.parse().unwrap_or(0))),
            "speed" => self.wants.push(Want::Speed(v.parse().unwrap_or(1))),
            _ => {
                self.look = chosen(&self.settings);
                self.theme = text_colours(&self.look);
                crate::gfx::set_radius(self.settings.int("corners", 6));
                if self.side != side_of(&self.settings) {
                    self.side = side_of(&self.settings);
                    self.fit_windows();
                }
                self.at_start();
                if matches!(k, "look" | "mode" | "accent" | "wallpaper" | "picture" | "detail") {
                    self.make_wall();
                }
                self.hurt_all();
            }
        }
    }

    /// The night light as it should be now.
    fn light(&mut self) {
        let h = sys::now().hour;
        let on = match self.settings.get("night", "0").as_str() {
            "1" => true,
            "evening" => h >= self.setting("night_from") || h < self.setting("night_to"),
            _ => false,
        };
        let on = if on { self.setting("warmth").clamp(1, 3) } else { 0 };
        if self.warm != on {
            self.warm = on;
            self.wants.push(Want::Warm(on));
            self.hurt_all();
        }
    }

    /// A form was answered: tell the program that asked.
    fn answers_of(&mut self, id: u32) {
        let Some(o) = self.win(id).and_then(|w| w.term()).and_then(|t| t.over.as_mut()) else { return };
        if let Some((code, text)) = o.native.answer() {
            if let Some(f) = o.native.as_form() {
                f.wait();
            }
            o.answer(code, &text);
            self.hurt_window(id);
        }
    }

    // --- wallpaper, programs, status: found out beside -------------------------------------
    /// The desktop's own pixels of a wallpaper that has all of the screen's.
    fn smaller(fine: &Canvas, w: i32, h: i32, n: i32) -> Canvas {
        let mut c = Canvas::new(w, h);
        for (i, p) in c.px.iter_mut().enumerate() {
            let (x, y) = (i as i32 % w * n + n / 2, i as i32 / w * n + n / 2);
            *p = fine.px[(y * fine.w + x) as usize] & 0xffffff | WALL;
        }
        c
    }

    fn make_wall(&mut self) {
        let (w, h) = (self.size.0, self.size.1);
        let n = self.scale;
        // the whole picture for the screen, and one for the desktop to draw on
        let show = |fine: Canvas| (Desk::smaller(&fine, w, h, n), fine);
        self.fine_wall = Some(None);
        let name = self.settings.get("wallpaper", "hills");
        if name == "living" {
            return self.paint_valley();
        }
        self.valley = None;
        if name == "hdd" {
            // (always in all the screen's pixels; that takes a moment: aside, the desk's colour until then)
            if !self.hdd.as_ref().is_some_and(|d| (d.0.w, d.0.h) == (w * n, h * n)) {
                self.hdd = None;
                self.wall = Canvas::new(w, h);
                self.wall.fill(self.wall.all(), 0x8a6a45);
                let (tx, look) = (self.jobs.0.clone(), self.look);
                std::thread::spawn(move || tx.send(Job::Hdd(Box::new(crate::hdd::Hdd::new(w * n, h * n, n, &look)), (w, h), n)));
            }
            return;
        }
        self.hdd = None;
        if name == "picture" {
            let path = self.settings.get("picture", "");
            match &self.wall_picture {
                Some((p, (pw, ph, px))) if *p == path => {
                    // fill the screen, cut off what is over
                    let (w, h) = (w * n, h * n);
                    let mut c = Canvas::new(w, h);
                    let wide = *pw as i64 * h as i64 > *ph as i64 * w as i64;
                    let (tw, th) = if wide { ((*pw as i64 * h as i64 / *ph as i64) as i32, h) } else { (w, (*ph as i64 * w as i64 / *pw as i64) as i32) };
                    c.stretch(px, *pw, *ph, Rect::new((w - tw) / 2, (h - th) / 2, tw, th));
                    let (low, fine) = show(c);
                    self.wall = low;
                    self.fine_wall = Some(Some(fine));
                    return;
                }
                _ => {
                    let tx = self.jobs.0.clone();
                    std::thread::spawn(move || {
                        let pic = decode(Path::new(&path), 3840, 3840);
                        tx.send(Job::Wall(path, pic))
                    });
                }
            }
        }
        if self.settings.get("detail", "pixels") == "fine" {
            if let Some(c) = crate::fine::paint(&name, &self.look, w * n, h * n) {
                let (low, fine) = show(c);
                self.wall = low;
                self.fine_wall = Some(Some(fine));
                return;
            }
        }
        self.wall = wallpaper(&name, &self.look, w, h);
    }

    fn read_apps(&mut self) {
        self.apps_read = Some(Instant::now());
        if !self.kilobyte {
            return;
        }
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let app = |id: String, cat: &str, name: String, help: String| App { id, cat: cat.into(), name, help, sign: String::new(), size: "M".into() };
            let mut v: Vec<App> = easy::pages().into_iter().map(|p| app(format!("Settings:{}", p.id), "setting", p.title.split(": ").next().unwrap_or("").to_string(), p.help)).collect();
            for (id, name, help) in easy::LOOKS_PAGES {
                v.insert(0, app(format!("Settings:{}", id), "setting", name.into(), help.into()));
            }
            v.extend(easy::recent().into_iter().map(|p| {
                let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                let at = p.parent().and_then(|d| d.strip_prefix(home()).ok()).map_or(String::new(), |d| format!("In {}", d.display()));
                app(format!("file:{}", p.display()), "recent", name, at)
            }));
            let _ = tx.send(Job::Extra(v));
            let out = Command::new("/usr/bin/kilobyte").arg("--list-apps").stdin(Stdio::null()).stderr(Stdio::null()).output();
            if let Ok(o) = out {
                let v = read_table(&String::from_utf8_lossy(&o.stdout));
                if !v.is_empty() {
                    let _ = tx.send(Job::Apps(v));
                }
            }
        });
    }

    fn ask_status(&mut self) {
        self.status_next = Instant::now() + Duration::from_secs(15);
        if !self.kilobyte {
            return;
        }
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let out = Command::new("bash").args(["-c", &format!(". {}/lib.sh; kb_status", LIB)]).stdin(Stdio::null()).stderr(Stdio::null()).output();
            if let Ok(o) = out {
                let s = String::from_utf8_lossy(&o.stdout).into_owned();
                let mut l = s.split('\n').map(|l| l.trim().to_string());
                let _ = tx.send(Job::Status(std::array::from_fn(|_| l.next().unwrap_or_default())));
            }
        });
    }

    /// Say what changed: the network, the battery, updates, USB sticks.
    fn new_status(&mut self, new: [String; 5]) {
        let old = std::mem::replace(&mut self.status, new.clone());
        if old != new {
            self.hurt_rail();
            if matches!(self.pop, Some(Pop::Quick)) {
                self.hurt(self.quick_rect());
            }
        }
        let low = !new[1].ends_with('+') && new[1].trim_end_matches('%').parse::<i32>().is_ok_and(|p| p <= 10);
        if low && !self.battery_told {
            self.note("Battery low", &format!("The battery is at {}. Plug in the charger or save your work.", new[1]), 20);
        }
        self.battery_told = low;
        if !std::mem::replace(&mut self.status_seen, true) {
            return;
        }
        if old[1].ends_with('+') != new[1].ends_with('+') && !old[1].is_empty() && !new[1].is_empty() {
            tones::play(if new[1].ends_with('+') { "power" } else { "battery" });
        }
        if old[0] != new[0] && !new[0].is_empty() {
            tones::play("network");
            self.note("Network", &new[0], 6);
        }
        if new[2] == "update" && old[2] != "update" {
            self.note_with("Update", "A newer Megabyte is ready.", 15, Some(("Have a look".into(), Do::Start("Settings:Update".into()))));
        }
    }

    pub fn note(&mut self, title: &str, text: &str, seconds: u64) {
        self.note_with(title, text, seconds, None);
    }

    fn note_with(&mut self, title: &str, text: &str, seconds: u64, act: Option<(String, Do)>) {
        // (volume and brightness: at the notch, if Extend Notch is there)
        if act.is_none() && self.extend_hud(title, text) {
            return;
        }
        // (what somebody just did themself, and an empty battery, is always said)
        let must = matches!(title, "Battery low" | "Volume" | "In the trash" | "Screenshot" | "Not moved" | "Worked out" | "Hints");
        if self.set_on("quiet") && !must {
            return;
        }
        let seconds = if title == "Volume" { seconds } else { (seconds * self.setting("note_time").max(1) as u64 / 10).max(2) };
        match title {
            // (these have a sound of their own, or somebody just did it)
            "Volume" | "In the trash" | "Screenshot" | "USB stick" | "Disc" | "Network" | "Power" => {}
            "Battery low" => tones::play("low"),
            "Not moved" | "Trash" | "Sorry" => tones::play("error"),
            "Email" | "New mail" => tones::play("mail"),
            "Update" | "Timer" => tones::play("important"),
            _ => tones::play("note"),
        }
        let mut lines = wrap(text, NOTE_W - 28);
        lines.truncate(5);
        self.hurt(self.notes_rect());
        self.notes.push(Note { title: fit(title, NOTE_W - 40), lines, until: Instant::now() + Duration::from_secs(seconds), act });
        if self.notes.len() > 4 {
            self.notes.remove(0);
        }
        self.hurt(self.notes_rect());
        // (it comes in from the edge of the screen: motion.rs; not the volume, which comes often)
        if title != "Volume" {
            if let Some(r) = self.note_rects().last().copied() {
                let edge = self.all().right();
                self.zoom(Rect::new(edge - 4, r.y, 4, r.h), r);
            }
        }
    }

    /// At the lower right, the newest at the bottom: there they are not over
    /// the buttons of a window.
    fn note_rects(&self) -> Vec<Rect> {
        let a = self.work_main();
        let mut y = a.bottom() - 14;
        let mut v: Vec<Rect> = self
            .notes
            .iter()
            .rev()
            .map(|n| {
                let h = 38 + 17 * n.lines.len() as i32 + if n.act.is_some() { 34 } else { 0 };
                y -= h;
                let r = Rect::new(a.right() - NOTE_W - 14, y, NOTE_W, h);
                y -= 10;
                r
            })
            .collect();
        v.reverse();
        v
    }
    fn notes_rect(&self) -> Rect {
        let r = self.note_rects().into_iter().fold(Rect::default(), |a, b| a.or(b));
        Rect::new(r.x, r.y, r.w + SHADOW, r.h + SHADOW)
    }

    /// What was copied last.
    pub fn copied(&self) -> &str {
        // (a picture was copied after it)
        if self.clip_png.is_some() { "" } else { &self.clip }
    }
    /// Somebody closed the window that all this is in.
    pub fn wish_logout(&mut self) {
        self.power_button(1);
    }
    pub fn set_clip(&mut self, t: String) {
        let f = clipboard_file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = sys::private(|| std::fs::write(f, &t));
        self.remember(Clip::Text(t.clone()));
        (self.clip, self.clip_png) = (t, None);
    }

    fn copy_from(&mut self, id: u32) {
        if let Some(n) = self.win(id).and_then(|w| w.native()) {
            if let Some(t) = n.copy() {
                self.set_clip(t);
            }
            return;
        }
        if let Some(v) = self.win(id).and_then(|w| w.term()) {
            if let Some((a, b)) = v.sel {
                let t = v.term.text_between(a, b, v.up);
                if !t.trim().is_empty() {
                    self.set_clip(t);
                }
            }
        }
    }

    // --- the lock and the screen saver ----------------------------------------------------------
    pub fn lock(&mut self, reply: Option<UnixStream>) {
        if self.lock.is_none() {
            self.pop = None;
            self.drag = None;
            self.lock = Some(Lock::new(reply));
            tones::play("lock");
            self.hurt_all();
        }
    }

    /// A setting of the screen saver, or what Kilobyte's own settings say.
    fn saver_setting(&self, own: &str, kilobyte: &str, usual: &str) -> String {
        let old = || kilobyte_setting(kilobyte).filter(|v| !v.is_empty()).unwrap_or(usual.into());
        let v = self.settings.get(own, "");
        if v.is_empty() { old() } else { v }
    }

    /// The screen saver now: this one, or the chosen one.
    fn save_screen(&mut self, name: Option<&str>) {
        let name = name.map_or_else(|| self.saver_setting("saver", "saver-mode", "random"), String::from);
        self.end_pop();
        self.drag = None;
        self.saver_at = self.pointer;
        self.saver = Some(Saver::new(&name, &self.look));
        self.hurt_all();
    }

    fn end_saver(&mut self) {
        self.saver = None;
        self.last_input = Instant::now();
        self.hurt_all();
        let own = self.settings.get("saver_lock", "");
        if std::mem::take(&mut self.saver_locks) && if own.is_empty() { kilobyte_setting("saver-lock").is_some() } else { own == "1" } {
            self.lock(None);
        }
    }

    fn idle(&mut self) {
        self.screen_off();
        if self.lock.is_some() || self.saver.is_some() || self.asleep {
            return;
        }
        let minutes: u64 = self.saver_setting("saver_minutes", "saver-minutes", "5").parse().unwrap_or(5);
        let off = minutes == 0 || self.saver_setting("saver", "saver-mode", "random") == "off";
        if !off && self.last_input.elapsed() > Duration::from_secs(minutes * 60) && !sounds() {
            self.save_screen(None);
            self.saver_locks = true;
        }
    }

    // --- what programs ask (deskrun.py, fbwin.py) ----------------------------------------------
    fn requests(&mut self) {
        while let Some((mut s, _)) = self.sock.as_ref().and_then(|l| l.accept().ok()) {
            let _ = s.set_nonblocking(false);
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let _ = s.set_write_timeout(Some(Duration::from_millis(500)));
            let mut d = vec![];
            let mut buf = [0u8; 65536];
            while !d.ends_with(b"\n") && d.len() < 1 << 20 {
                match s.read(&mut buf) {
                    Ok(n) if n > 0 => d.extend(&buf[..n]),
                    _ => break,
                }
            }
            if let Some(answer) = Json::parse(&String::from_utf8_lossy(&d)).map_or(Some("1".into()), |j| self.request(&j, &mut s)) {
                let _ = s.write_all(answer.as_bytes()).and_then(|_| s.write_all(b"\n"));
            }
        }
    }

    /// The answer, or None when it comes later.
    fn request(&mut self, j: &Json, s: &mut UnixStream) -> Option<String> {
        let id = j.get("win").int() as u32;
        match j.get("run").text().as_str() {
            "window" => {
                let argv = j.get("argv").texts();
                if argv.is_empty() {
                    return Some("1".into());
                }
                let at = argv.iter().position(|a| a == "--app");
                let app = at.and_then(|i| argv.get(i + 1)).cloned().unwrap_or_default();
                let cwd = j.get("cwd").text();
                let file = at.and_then(|i| argv.get(i + 2)).map(|f| Path::new(&cwd).join(f));
                if let Some(n) = self.native_for(&app).filter(|n| natives::takes(n, file.as_deref())) {
                    self.open_native(&n, file.as_deref());
                    return Some("0".into());
                }
                let title = j.get("title").text();
                let app = if app.is_empty() { title.clone() } else { app };
                self.open_term(&app, &title, &j.get("size").text(), &argv, Some(&cwd));
            }
            // forms and programs of the desktop's own in a terminal's window
            "dialog" | "native" => {
                let cwd = PathBuf::from(j.get("cwd").text());
                let native: Box<dyn Native> = if j.get("run").text() == "dialog" {
                    let Some(mut f) = Form::parse(&j.get("args").texts(), &cwd) else { return Some("125".into()) };
                    if let Some(o) = self.win(id).and_then(|w| w.term()).and_then(|t| t.over.take()) {
                        if let Some(old) = o.native.form() {
                            f = f.over(old);
                        }
                    }
                    f.icon = self.win(id).map_or(Default::default(), |w| (w.page.clone().unwrap_or(w.app.clone()), w.sign.clone(), w.cat.clone()));
                    Box::new(f)
                } else {
                    let path = j.get("path").text();
                    let path = (!path.is_empty()).then(|| cwd.join(path));
                    match self.native_for(&j.get("id").text()).filter(|n| natives::takes(n, path.as_deref())).and_then(|n| natives::make(&n, path.as_deref(), &self.settings)) {
                        Some(n) => n,
                        None => return Some("125".into()),
                    }
                };
                let Some(t) = self.win(id).and_then(|w| w.term()) else { return Some("125".into()) };
                t.over = Some(Over { native, reply: s.try_clone().ok(), pid: j.get("pid").int() as u32 });
                t.pix = None;
                self.answers_of(id);
                self.hurt_window(id);
                return None;
            }
            "feed" => {
                if let Some(f) = self.win(id).and_then(|w| w.native()).and_then(|n| n.as_form()) {
                    f.feed(j);
                    self.hurt_window(id);
                }
            }
            "start" => self.start(&j.get("id").text()),
            "open" => self.open(&PathBuf::from(j.get("path").text()), false),
            "notify" => self.note(&j.get("title").text(), &j.get("text").text(), 8),
            "clip" => self.set_clip(j.get("text").text()),
            "set" => {
                let (k, v) = (j.get("key").text(), j.get("value").text());
                if !["look", "mode", "accent", "wallpaper", "detail", "scale", "pointer", "speed", "dock", "corners", "night", "cat", "pet_kind", "pet_coat", "pet_name", "pet_size", "pet_temper", "pet_talk", "pet_friends", "pet_follow", "pet_climb", "pet_sound", "pet_visits", "living_sky", "rewind", "desk_icons", "saver", "saver_minutes", "saver_lock"].contains(&k.as_str()) {
                    return Some("1".into());
                }
                self.change(&k, &v);
            }
            "lock" => {
                self.lock(s.try_clone().ok());
                return None;
            }
            "kb-play" if self.lock.is_some() => return Some("125".into()),
            "kb-play" => {
                let mut argv = vec![format!("{}/kb-play", LIB)];
                argv.extend(j.get("args").texts());
                self.consoles.extend(s.try_clone());
                self.wants.push(Want::Console(argv, j.get("cwd").text()));
                return None;
            }
            // Real pixels in a window: where it is, a file to draw into, the end.
            "where" => {
                let seen = self.saver.is_none() && self.lock.is_none();
                let space = self.space;
                let a = self.work();
                let most = (a.w - FRAME.0 - FRAME.2 - 2 * PAD.0, a.h - FRAME.1 - FRAME.3 - 2 * PAD.1);
                return Some(match self.win(id).map(|w| (!w.minimised && w.space == space && seen, w.term().map(|t| (t.term.cols, t.term.rows)))) {
                    Some((v, Some((c, r)))) => format!(
                        r#"{{"ok": true, "x": 0, "y": 0, "cols": {c}, "rows": {r}, "W": {c}, "H": {r}, "visible": {v}, "pointer": null, "most": [{}, {}]}}"#,
                        most.0, most.1
                    ),
                    _ => r#"{"ok": false}"#.into(),
                });
            }
            "pixels" => {
                let p = Pixels::open(&j.get("path").text(), j.get("pid").int() as u32);
                let ok = p.is_some();
                if let Some(t) = self.win(id).and_then(|w| w.term()) {
                    t.pix = p;
                }
                return Some(if ok { "0" } else { "1" }.into());
            }
            "repaint" => {
                if let Some(w) = self.win(id) {
                    let r = w.inside();
                    if let Some(t) = w.term() {
                        if j.get("end") == &Json::Bool(true) {
                            t.pix = None;
                        } else if let Some(p) = &mut t.pix {
                            p.fresh();
                        }
                    }
                    self.hurt(r);
                }
            }
            _ => return Some("1".into()),
        }
        Some("0".into())
    }

    /// The program on the text console ended (see `Want::Console`).
    pub fn console_done(&mut self, rc: i32) {
        for mut s in self.consoles.drain(..) {
            let _ = writeln!(s, "{}", rc);
        }
        self.last_input = Instant::now();
        self.hurt_all();
    }

    // --- time passes ----------------------------------------------------------------------------
    pub fn fds(&self) -> Vec<RawFd> {
        let mut v: Vec<RawFd> = self.windows.iter().filter_map(|w| match &w.body {
            Body::Term(t) => t.fd(),
            _ => None,
        }).collect();
        v.extend(self.windows.iter().filter_map(|w| match &w.body {
            Body::Term(t) => t.over.as_ref().and_then(|o| o.native.fd()),
            Body::Native(n) => n.fd(),
        }));
        v.extend(self.sock.as_ref().map(|s| s.as_raw_fd()));
        v.extend(self.gate.as_ref().map(|g| g.fd()));
        v.extend(self.behind.iter().filter_map(|a| a.fd()));
        v
    }

    /// How long to wait for something to happen, in milliseconds.
    pub fn patience(&self) -> i32 {
        let pixels = self.windows.iter().any(|w| matches!(&w.body, Body::Term(t) if t.pix.is_some()));
        let lively = self.windows.iter().any(|w| matches!(&w.body, Body::Native(n) if n.lively() && !w.minimised));
        // (programs with pictures of their own: another one is waiting)
        let pixels = pixels || self.windows.iter().any(|w| match &w.body {
            Body::Native(n) => n.fd().is_some() && n.lively(),
            Body::Term(t) => t.over.as_ref().is_some_and(|o| o.native.fd().is_some() && o.native.lively()),
        });
        if self.saver.is_some() { 8 } else if self.zooming() || pixels || self.extend_moves() { 12 } else if self.hdd.is_some() { 40 } else if lively || self.pets.iter().any(|p| p.lively()) { 40 } else if self.valley.as_ref().is_some_and(|v| v.falling.is_some()) { 60 } else { 150 }
    }

    pub fn tick(&mut self) {
        self.shoot_tick();
        self.gate_tick();
        self.speak_tick();
        self.light_tick();
        let ids: Vec<u32> = self.windows.iter().map(|w| w.id).collect();
        for id in ids {
            let shown = self.win(id).map(|w| (w.space, w.minimised)).is_some_and(|(s, m)| s == self.space && !m);
            let mut hurt = vec![];
            let mut over = false;
            let mut clip = None;
            let Some(w) = self.win(id) else { continue };
            let inside = w.inside();
            let mut title = None;
            let mut native = false;
            match &mut w.body {
                Body::Term(t) => {
                    t.flush();
                    t.read(1 << 18);
                    let rows = t.term.take_dirty();
                    if !rows.is_empty() && !t.seen {
                        t.seen = !t.term.blank();
                    }
                    if let Some(o) = &mut t.over {
                        // answered, and the program shows something else now (or is gone)
                        let gone = !Path::new(&format!("/proc/{}", o.pid)).exists();
                        if o.reply.is_none() && !rows.is_empty() && !t.term.blank() || o.reply.is_some() && gone {
                            t.over = None;
                            hurt.push(inside);
                        } else if o.native.tick() {
                            hurt.push(inside);
                        }
                        native = t.over.is_some();
                    }
                    if let (Some(a), Some(b)) = (rows.first(), rows.last()) {
                        // (scrolled back, the rows are elsewhere)
                        let (a, b) = if t.up > 0 { (0, t.term.rows - 1) } else { (*a, *b) };
                        hurt.push(Rect::new(inside.x, inside.y + a as i32 * CELL_H, inside.w, (b - a + 1) as i32 * CELL_H));
                    }
                    if let Some(p) = &mut t.pix {
                        if let Some(r) = p.fresh() {
                            hurt.push(r.shift(inside.x, inside.y).and(inside));
                        }
                        if !Path::new(&format!("/proc/{}", p.pid)).exists() {
                            t.pix = None;
                            hurt.push(inside);
                        }
                    }
                    if !t.term.title.is_empty() && t.term.title != w.title {
                        title = Some(t.term.title.clone());
                    }
                    clip = t.term.clip.take();
                    over = t.ended;
                }
                Body::Native(n) => {
                    if n.tick() {
                        hurt.push(inside);
                    }
                    native = true;
                }
            }
            if let Some(t) = title {
                w.title = t;
                hurt.push(Rect::new(w.rect.x, w.rect.y, w.rect.w, FRAME.1));
            }
            if shown {
                hurt.into_iter().for_each(|r| self.hurt(r));
            }
            if let Some(t) = clip {
                self.set_clip(t);
            }
            if native {
                self.native_asks(id);
            }
            if over {
                self.leave(id);
            }
        }
        if self.saver.is_none() && self.lock.is_none() {
            self.visits();
            self.valley_tick();
            self.hdd_tick();
            self.extend_tick();
            self.inside_tick();
            let away = self.last_input.elapsed() > Duration::from_secs(90);
            let world = self.world();
            // (behind a window over all of the desktop nobody sees them)
            let over = self.windows.iter().rposition(|w| self.visible(w) && w.rect.and(world.a) == world.a);
            let (at, quiet) = (self.pointer, self.set_on("quiet") || over.is_some());
            for i in 0..self.pets.len() {
                let old = self.pets[i].room();
                let moved = self.pets[i].settle(&world);
                if self.pets[i].tick(away, at, quiet) || moved {
                    self.step_in_snow(i);
                    self.pets[i].settle(&world);
                    if over.is_none_or(|z| self.layer(&self.pets[i]) > z) {
                        self.hurt(old);
                        self.hurt(self.pets[i].room());
                    }
                }
            }
        }
        if self.saver.as_mut().is_some_and(|s| s.tick()) {
            self.hurt_all();
        }
        if let Some(k) = &mut self.lock {
            let again = k.tick();
            if k.open {
                self.lock = None;
                tones::play("unlock");
                self.last_input = Instant::now();
            }
            if again {
                self.hurt_all();
            }
        }
        self.requests();
        self.slowly();
        // Programs of closed windows: gone, or made to go after three seconds.
        self.dying.retain_mut(|(t, since, told)| {
            let Some(p) = &mut t.pty else { return false };
            if p.child.try_wait().is_ok_and(|s| s.is_some()) {
                return false;
            }
            if since.elapsed() > Duration::from_secs(3) {
                p.signal(if *told { sys::SIGKILL } else { sys::SIGTERM });
                *told = true;
                *since = Instant::now();
            }
            true
        });
    }

    /// The open hard drive's next picture, while it can be seen and somebody is there.
    fn hdd_tick(&mut self) {
        let Some((d, _, next)) = &self.hdd else { return };
        let now = Instant::now();
        if now < *next {
            return;
        }
        let n = self.scale.max(1);
        let a = d.area;
        let r = Rect::new(a.x / n, a.y / n, a.w / n, a.h / n);
        let covered = self.windows.iter().any(|w| self.visible(w) && w.rect.and(r) == r) || self.saver.is_some() || self.lock.is_some();
        let away = self.last_input.elapsed() > Duration::from_secs(240);
        let Some((d, since, next)) = &mut self.hdd else { return };
        *next = now + Duration::from_millis(if covered || away { 1000 } else { 80 });
        if !covered && !away {
            d.draw(since.elapsed().as_secs_f32());
            self.hurt(r);
        }
    }

    fn slowly(&mut self) {
        self.quick_tick();
        self.click_tick();
        while let Ok(j) = self.jobs.1.try_recv() {
            match j {
                Job::Apps(mut v) => {
                    crate::appicon::forget();
                    // Its own programs take the place of Kilobyte's; those that
                    // are not in the list are turned off.
                    for a in &mut v {
                        if let Some(n) = a.help.find(" (a graphical program") {
                            a.help.truncate(n);
                        }
                        if let Some(n) = natives::instead(&a.id) {
                            a.id = n.into();
                            if let Some(own) = read_table(natives::TABLE).into_iter().find(|o| o.id == n) {
                                (a.help, a.name) = (own.help, own.name);
                            }
                        }
                    }
                    // (the agenda and the calendar are one here)
                    let mut had: Vec<(String, String)> = vec![];
                    v.retain(|a| {
                        let k = (a.id.clone(), a.cat.clone());
                        let new = !a.id.starts_with("mb:") || !had.contains(&k);
                        had.push(k);
                        new
                    });
                    v.extend(read_table(natives::TABLE).into_iter().filter(|a| !natives::INSTEAD.iter().any(|(_, n)| *n == a.id)));
                    // (where the web is turned off, all of it is)
                    if !v.iter().any(|a| a.id == "mb:web") {
                        v.retain(|a| a.id != "mb:browser");
                    }
                    v.retain(|a| !natives::NOT_HERE.contains(&a.id.as_str()));
                    for (id, name, help) in natives::NAMES {
                        for a in v.iter_mut().filter(|a| a.id == *id) {
                            (a.name, a.help) = (name.to_string(), help.to_string());
                        }
                    }
                    if v != self.apps {
                        self.apps = v;
                        self.hurt_rail();
                        self.hurt_pop();
                    }
                }
                Job::Extra(v) => {
                    self.extra = v;
                    self.hurt_pop();
                }
                Job::Status(s) => self.new_status(s),
                Job::Wall(p, Some(pic)) => {
                    self.wall_picture = Some((p, pic));
                    self.make_wall();
                    self.hurt_all();
                }
                Job::Wall(..) => {}
                Job::Valley(c) => self.fine_valley(c),
                Job::Hdd(d, size, n) => {
                    if self.settings.get("wallpaper", "hills") == "hdd" && size == self.size && n == self.scale {
                        let (w, h) = size;
                        self.wall = Desk::smaller(&d.base, w, h, n);
                        self.fine_wall = Some(Some(d.base.clone()));
                        self.hdd = Some((d, Instant::now(), Instant::now()));
                        self.hurt_all();
                    }
                }
                Job::Shot(r, d, small) => self.shot_kept(r, d, small),
                Job::Drives(sign, v) => self.new_drives(sign, v),
                Job::Opened(d, r) => self.drive_opened(d, r),
                Job::Ejected(d, r) => self.drive_ejected(d, r),
                Job::Quick(n) => self.quick_news(n),
            }
        }
        let now = Instant::now();
        if self.notes.iter().any(|n| n.until <= now) {
            self.hurt(self.notes_rect());
            self.notes.retain(|n| n.until > now);
            self.hurt(self.notes_rect());
        }
        let t = sys::now();
        let sec = if self.set_on("seconds") { t.sec } else { 0 };
        if (t.hour, t.min * 60 + sec) != self.shown_time {
            self.shown_time = (t.hour, t.min * 60 + sec);
            self.light();
            self.hurt_rail();
        }
        if now >= self.status_next {
            self.ask_status();
        }
        if now >= self.drives_next {
            self.drives_next = now + Duration::from_millis(1000);
            self.watch_drives();
        }
        if now >= self.slow_next {
            self.slow_next = now + Duration::from_secs(2);
            if self.shuffled.elapsed() > Duration::from_secs(20) {
                self.shuffled = now;
                self.shuffle();
            }
            self.read_desktop();
            self.idle();
            self.x_wait();
            if self.kilobyte && self.settings.get("rewind", "1") == "1" {
                crate::rewind::hourly();
            }
        }
    }

    /// The files in ~/Desktop, and the weather and news.
    fn read_desktop(&mut self) {
        let d = home().join("Desktop");
        let seen = std::fs::metadata(&d).and_then(|m| m.modified()).ok();
        if seen != self.icons_seen || (self.icons.is_empty() && self.settings.get("desk_icons", "1") == "1") {
            self.icons_seen = seen;
            self.icons = std::fs::read_dir(&d).into_iter().flatten().flatten()
                .map(|e| DeskIcon::read(e.path()))
                .filter(|i| !i.name.starts_with('.')).collect();
            self.icons.sort_by_key(|i| (i.app.is_empty(), !i.dir, i.name.to_lowercase()));
            if self.settings.get("desk_icons", "1") == "1" {
                let own = [("home", "My files", home()), ("trash", "Trash", crate::more::bin().join("files")), ("help", "Help", PathBuf::new())];
                for d in drives::now().iter().rev() {
                    let icon = DeskIcon { kind: "drive", name: d.name.clone(), path: PathBuf::from(&d.dev), dir: false, app: d.icon().into(), link: false };
                    self.icons.insert(0, icon);
                }
                self.icons.splice(0..0, own.map(|(kind, name, path)| DeskIcon { kind, name: name.into(), path, dir: kind == "home", app: String::new(), link: false }));
            }
            self.icon_sel = None;
            self.hurt_all();
        }
        let full = std::fs::read_dir(crate::more::bin().join("files")).is_ok_and(|mut d| d.next().is_some());
        if full != self.trash_full {
            self.trash_full = full;
            self.hurt_all();
        }
        let mut tiles = vec![];
        if kilobyte_setting("tiles-off").is_none() && self.size.0 >= 1000 {
            for (f, t) in [("weather", "Weather"), ("news", "News")] {
                let lines: Vec<String> = kilobyte_setting(&format!("tiles/{}", f)).unwrap_or_default().lines().map(String::from).take(12).collect();
                if !lines.is_empty() {
                    tiles.push((t.to_string(), lines));
                }
            }
        }
        if tiles != self.tiles {
            self.tiles = tiles;
            self.hurt_all();
        }
    }

    // --- the mouse and the keys ---------------------------------------------------------------------
    pub fn input(&mut self, i: Input) {
        let i = match i {
            Input::Button(b @ (1 | 3), on) if self.set_on("left_hand") => Input::Button(4 - b, on),
            Input::Wheel(n) => Input::Wheel(n * self.setting("wheel").max(1) * if self.set_on("natural") { -1 } else { 1 }),
            i => i,
        };
        self.last_input = Instant::now();
        // (the screen went off by itself: anything brings it back, and is not
        // given to anybody: one does not type into a screen one cannot see)
        if std::mem::take(&mut self.asleep) {
            if !self.dark {
                self.wants.push(Want::Dark(false));
            }
            return self.hurt_all();
        }
        if self.saver.is_some() {
            match i {
                Input::Move(x, y) => {
                    self.pointer = (x, y);
                    if (x - self.saver_at.0).abs() + (y - self.saver_at.1).abs() > 12 {
                        self.end_saver();
                    }
                }
                Input::Released(_) | Input::Button(_, false) => {}
                Input::Key(k) if k.sym == Sym::Print => self.shoot(Shoot::All),
                _ => self.end_saver(),
            }
            return;
        }
        if let Some(k) = &mut self.lock {
            match i {
                Input::Key(q) => match console_key(&q) {
                    Some(n) => self.wants.push(Want::SwitchConsole(n)),
                    None => k.key(&q),
                },
                Input::Move(x, y) => self.pointer = (x, y),
                _ => {}
            }
            return self.hurt_all();
        }
        if self.frozen.is_some() {
            return self.frozen_input(i);
        }
        match i {
            Input::Move(x, y) => self.moved(x, y),
            Input::Button(b, true) => self.pressed(b),
            Input::Button(b, false) => self.let_go(b),
            Input::Wheel(n) => self.wheel(n),
            Input::Key(k) => self.key(&k),
            Input::Released(Sym::Super) => {
                self.finish_switch();
                if std::mem::take(&mut self.super_alone) {
                    self.toggle_launcher();
                }
            }
            Input::Released(Sym::Alt) => self.finish_switch(),
            Input::Released(s) => {
                // (held for a while it goes when the key does, a short press leaves it there)
                if s == Sym::Char('i') && self.inside.as_ref().is_some_and(|i| i.stays) {
                    self.inside = None;
                    self.hurt_all();
                }
                if let Some(n) = self.focused().and_then(|w| w.native()) {
                    n.released(s);
                }
            }
        }
    }

    fn cell_at(w: &mut Window, x: i32, y: i32) -> (i32, i32) {
        let i = w.inside();
        ((x - i.x).div_euclid(CELL_W), (y - i.y).div_euclid(CELL_H))
    }

    /// Where a dragged window would snap to, shown while it is dragged.
    fn snap_at(&mut self, x: i32, y: i32, work: Rect) {
        // (on the monitor under the pointer; between two monitors nothing snaps)
        let here = self.work_at(x, y);
        let snap = if y <= here.y + 1 {
            Some(here)
        } else if x >= work.right() - 2 && here.right() == work.right() {
            Some(Rect::new(here.x + here.w / 2, here.y, here.w - here.w / 2, here.h))
        } else if x < work.x.max(2) && here.x == work.x {
            Some(Rect::new(here.x, here.y, here.w / 2, here.h))
        } else {
            None
        }
        .filter(|_| self.set_on("snap"));
        if snap != self.snap {
            for r in [self.snap, snap].into_iter().flatten() {
                self.hurt(r);
            }
            self.snap = snap;
        }
    }

    fn moved(&mut self, x: i32, y: i32) {
        let old = std::mem::replace(&mut self.pointer, (x, y));
        let work = self.work();
        match self.drag {
            Some(Drag::Move { id, mut dx, dy, from, mut started }) => {
                if !started && (x - from.0).abs() + (y - from.1).abs() < 5 {
                    return;
                }
                started = true;
                // only an outline: it moves, the window stays until it is let go
                if !self.set_on("drag_full") {
                    let Some(w) = self.win_ref(id) else { return };
                    let mut r = self.ghost.map_or(w.rect, |g| g.1);
                    if let (Some(old), None) = (w.restore, self.ghost) {
                        dx = dx * old.w / w.rect.w.max(1);
                        (r.w, r.h) = (old.w, old.h);
                    }
                    r.x = (x - dx).clamp(work.x + 60 - r.w, work.right() - 40);
                    r.y = (y - dy).clamp(work.y, work.bottom() - 26);
                    self.ghost = Some((id, r));
                    self.drag = Some(Drag::Move { id, dx, dy, from, started });
                    return self.snap_at(x, y, work);
                }
                let Some(w) = self.win(id) else { return };
                let before = w.with_shadow();
                if let Some(r) = w.restore.take() {
                    // out of its maximised place: under the pointer in its old size
                    dx = dx * r.w / w.rect.w.max(1);
                    w.place(Rect::new(x - dx, y - dy, r.w, r.h));
                }
                w.rect.x = (x - dx).clamp(work.x + 60 - w.rect.w, work.right() - 40);
                w.rect.y = (y - dy).clamp(work.y, work.bottom() - 26);
                let after = w.with_shadow();
                self.drag = Some(Drag::Move { id, dx, dy, from, started });
                self.hurt(before);
                self.hurt(after);
                self.snap_at(x, y, work);
            }
            Some(Drag::Size { id, edges, start, at }) => {
                let (dx, dy) = (x - at.0, y - at.1);
                let full = self.set_on("drag_full");
                let Some(w) = self.win(id) else { return };
                let least = outer(20 * CELL_W + 2 * PAD.0, 5 * CELL_H + 2 * PAD.1);
                let cells = matches!(w.body, Body::Term(_));
                let mut r = start;
                let mut wide = start.w + if edges & 2 != 0 { dx } else if edges & 1 != 0 { -dx } else { 0 };
                let mut high = start.h + if edges & 8 != 0 { dy } else if edges & 4 != 0 { -dy } else { 0 };
                wide = wide.clamp(least.0, work.w);
                high = high.clamp(least.1, work.h);
                if cells {
                    let (fw, fh) = outer(2 * PAD.0, 2 * PAD.1);
                    wide = fw + (wide - fw) / CELL_W * CELL_W;
                    high = fh + (high - fh) / CELL_H * CELL_H;
                }
                if edges & 1 != 0 {
                    r.x = start.right() - wide;
                }
                if edges & 4 != 0 {
                    r.y = (start.bottom() - high).max(work.y);
                }
                (r.w, r.h) = (wide, high);
                if !full {
                    self.ghost = Some((id, r));
                } else if r != w.rect {
                    let before = w.with_shadow();
                    w.restore = None;
                    w.place(r);
                    let after = w.with_shadow();
                    self.hurt(before.or(after));
                }
            }
            Some(Drag::Select { id, from }) => {
                let Some(w) = self.win(id) else { return };
                let (c, r) = Desk::cell_at(w, x, y);
                let i = w.inside();
                if let Some(t) = w.term() {
                    let to = (r.clamp(0, t.term.rows as i32 - 1) as usize, c.clamp(0, t.term.cols as i32 - 1) as usize);
                    if t.sel.is_some() || to != from {
                        t.sel = Some((from, to));
                    }
                }
                self.hurt(i);
            }
            Some(Drag::Program { id, button }) => self.to_program(id, Mouse::Move, button, old),
            Some(Drag::Volume) => self.volume_at(x),
            Some(Drag::Light) => self.light_at_x(x),
            Some(Drag::Icon { i, from, started }) => {
                if started || (x - from.0).abs() + (y - from.1).abs() > 6 {
                    self.drag = Some(Drag::Icon { i, from, started: true });
                    self.hurt(Rect::new(old.0 - 24, old.1 - 24, 48, 48).or(Rect::new(x - 24, y - 24, 48, 48)));
                }
            }
            None => {
                self.hover(x, y);
                self.extend_moved(x, y);
                match self.pop {
                    Some(_) => self.pop_moved(x, y),
                    None => {
                        if let Some((id, Part::Inside)) = self.at(x, y) {
                            if Some(id) == self.focus {
                                self.to_program(id, Mouse::Move, 0, old);
                            }
                        }
                    }
                }
            }
        }
    }

    fn hover(&mut self, x: i32, y: i32) {
        let rail = if self.rail_box().contains(x, y) { self.rail().into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h) } else { None };
        if rail != self.hover_rail {
            self.hover_rail = rail;
            let b = self.rail_box();
            self.hurt(match self.side {
                Side::Left => Rect::new(0, 0, RAIL + 350, b.h),
                Side::Right => Rect::new(b.x - 350, 0, RAIL + 350, b.h),
                Side::Top => Rect::new(0, b.y, b.w, RAIL + 60),
                Side::Bottom => Rect::new(0, b.y - 60, b.w, RAIL + 60),
            });
        }
        let part = if !self.rail_box().contains(x, y) && self.pop.is_none() { self.at(x, y).filter(|(_, p)| matches!(p, Part::Close | Part::Max | Part::Min)) } else { None };
        if part != self.hover_part {
            for (id, _) in [self.hover_part, part].into_iter().flatten() {
                if let Some(w) = self.win(id) {
                    let r = Rect::new(w.rect.right() - 190, w.rect.y, 200, FRAME.1 + 34);
                    self.hurt(r);
                }
            }
            self.hover_part = part;
        }
    }

    /// The mouse over a window's inside: tell the program in it.
    fn to_program(&mut self, id: u32, m: Mouse, button: u8, old: (i32, i32)) {
        let (x, y) = self.pointer;
        let Some(w) = self.win(id) else { return };
        let i = w.inside();
        let cell = Desk::cell_at(w, x, y);
        let was = Desk::cell_at(w, old.0, old.1);
        let mut again = false;
        match &mut w.body {
            Body::Term(t) if t.over.is_some() => {
                if let Some(o) = &mut t.over {
                    again = o.native.mouse(m, x - i.x, y - i.y, Rect::new(0, 0, i.w, i.h));
                }
            }
            Body::Term(t) => {
                if let Some(p) = &mut t.pix {
                    p.pointer((x - i.x).max(0), (y - i.y).max(0));
                }
                match m {
                    Mouse::Move if cell == was => {}
                    Mouse::Move if t.term.mouse == 1003 || (t.term.mouse == 1002 && button > 0) => t.mouse(button, true, true, cell.0, cell.1),
                    Mouse::Down(_) | Mouse::Double => t.mouse(button, true, false, cell.0, cell.1),
                    Mouse::Up(_) => t.mouse(button, false, false, cell.0, cell.1),
                    _ => {}
                }
            }
            Body::Native(n) => again = n.mouse(m, x - i.x, y - i.y, Rect::new(0, 0, i.w, i.h)),
        }
        if again {
            self.hurt_window(id);
        }
        self.native_asks(id);
    }

    fn pressed(&mut self, b: u8) {
        if self.inside.take().is_some() {
            return self.hurt_all();
        }
        self.super_alone = false;
        let (x, y) = self.pointer;
        let (t, lx, ly, lb) = self.last_click;
        let twice = lb == b && t.elapsed() < Duration::from_millis(self.setting("double").max(200) as u64) && (x - lx).abs() + (y - ly).abs() < 6;
        self.last_click = (if twice { t - Duration::from_secs(9) } else { Instant::now() }, x, y, b);
        if self.extend_pressed(x, y, b) {
            return;
        }
        if let Some(i) = self.note_rects().iter().position(|r| r.contains(x, y)) {
            let r = self.note_rects()[i];
            self.hurt(self.notes_rect());
            let n = self.notes.remove(i);
            self.hurt(self.notes_rect());
            // (a click puts it away; its button is for the left one only)
            if let Some((_, d)) = n.act.filter(|_| b == 1 && y >= r.bottom() - 40) {
                self.act(d);
            }
            return;
        }
        if self.pop.is_some() && self.pop_pressed(x, y, b) {
            return;
        }
        if let Some(i) = self.pet_at(x, y) {
            return self.pet_pressed(i, b);
        }
        if self.rail_box().contains(x, y) {
            return self.rail_pressed(b);
        }
        let Some((id, part)) = self.at(x, y) else { return self.desktop_pressed(b, twice) };
        self.icon_sel = None;
        if self.focus != Some(id) {
            self.set_focus(Some(id));
        }
        let Some(w) = self.win(id) else { return };
        let r = w.rect;
        match part {
            Part::Close if b == 1 => self.wish_close(id),
            Part::Max if b == 1 => self.maximise(id),
            Part::Min if b == 1 => self.act(Do::Minimise(id)),
            Part::Title if b == 1 && twice => self.maximise(id),
            Part::Title if b == 1 => self.drag = Some(Drag::Move { id, dx: x - r.x, dy: y - r.y, from: (x, y), started: false }),
            Part::Title if b == 2 => self.act(Do::Minimise(id)),
            Part::Title if b == 3 => self.window_menu(id),
            Part::Edge(e) if b == 1 => self.drag = Some(Drag::Size { id, edges: e, start: r, at: (x, y) }),
            Part::Inside => {
                let (c, row) = Desk::cell_at(w, x, y);
                if let Some(v) = w.term() {
                    // (whole lines: a program that takes the mouse gets it, others are marked)
                    if v.term.mouse == 0 && v.over.is_none() {
                        match b {
                            1 => {
                                v.sel = None;
                                let from = (row.clamp(0, v.term.rows as i32 - 1) as usize, c.clamp(0, v.term.cols as i32 - 1) as usize);
                                if twice {
                                    v.sel = Some(word_at(v, from));
                                }
                                self.drag = Some(Drag::Select { id, from });
                                self.hurt_window(id);
                            }
                            2 => self.act(Do::Paste(id)),
                            _ => {
                                let items = vec![("Copy".to_string(), Do::Copy(id)), ("Paste".to_string(), Do::Paste(id)), ("Paste something older…".to_string(), Do::Clips)];
                                self.open_menu(items, x, y);
                            }
                        }
                        return;
                    }
                }
                self.drag = Some(Drag::Program { id, button: b });
                self.to_program(id, if twice && b == 1 { Mouse::Double } else { Mouse::Down(b) }, b, (x, y));
            }
            _ => {}
        }
    }

    fn let_go(&mut self, b: u8) {
        match self.drag.take() {
            Some(Drag::Move { id, .. }) => {
                let ghost = self.ghost.take();
                if let Some(r) = self.snap.take() {
                    self.hurt(r);
                    let a = self.work_at(self.pointer.0, self.pointer.1);
                    self.dock_in(id, if r == a { 4 } else if r.x == a.x { 1 } else { 2 }, a);
                } else if let Some((_, r)) = ghost {
                    // (the window goes where its outline is)
                    if let Some(w) = self.win(id) {
                        let before = w.with_shadow();
                        w.restore = None;
                        w.place(r);
                        let after = w.with_shadow();
                        self.hurt(before.or(after));
                    }
                }
            }
            Some(Drag::Size { id, .. }) => {
                if let Some((_, r)) = self.ghost.take() {
                    if let Some(w) = self.win(id) {
                        let before = w.with_shadow();
                        w.restore = None;
                        w.place(r);
                        let after = w.with_shadow();
                        self.hurt(before.or(after));
                    }
                }
            }
            Some(Drag::Select { id, .. }) => self.copy_from(id),
            Some(Drag::Icon { i, started: true, .. }) => self.drop_icon(i),
            Some(Drag::Icon { i, .. }) if self.set_on("one_click") => {
                if let Some(p) = self.icons.get(i).map(|k| k.path.clone()) {
                    self.open(&p, false);
                }
            }
            Some(Drag::Program { id, button }) if button == b => self.to_program(id, Mouse::Up(b), b, self.pointer),
            Some(d @ Drag::Program { .. }) => self.drag = Some(d),
            _ => {}
        }
    }

    fn wheel(&mut self, n: i32) {
        let (x, y) = self.pointer;
        match &mut self.pop {
            Some(Pop::Launcher(_)) => return self.launcher_scroll(n.signum()),
            Some(Pop::Quick) if self.quick.page == QPage::Main => return self.volume_step(-n.signum() * 5),
            Some(Pop::Calendar(m)) => {
                *m += n.signum();
                return self.hurt_pop();
            }
            _ => {}
        }
        let Some((id, Part::Inside)) = self.at(x, y) else { return };
        let Some(w) = self.win(id) else { return };
        let i = w.inside();
        let (c, r) = Desk::cell_at(w, x, y);
        if let Some(n2) = w.native() {
            if n2.mouse(Mouse::Wheel(n), x - i.x, y - i.y, Rect::new(0, 0, i.w, i.h)) {
                self.hurt(i);
            }
            return self.native_asks(id);
        }
        match &mut w.body {
            Body::Term(t) => {
                if t.term.mouse > 0 {
                    for _ in 0..(n.abs() + 2) / 3 {
                        t.mouse(if n < 0 { 4 } else { 5 }, true, false, c, r);
                    }
                } else if t.term.alt {
                    let k = Key::plain(if n < 0 { Sym::Up } else { Sym::Down });
                    for _ in 0..n.abs().min(9) {
                        t.key(&k);
                    }
                } else {
                    t.up = (t.up as i32 - n).clamp(0, t.term.back.len() as i32) as usize;
                    t.sel = None;
                    self.hurt(i);
                }
            }
            Body::Native(_) => {}
        }
    }

    pub fn key(&mut self, k: &Key) {
        if k.sym == Sym::Super {
            self.super_alone = true;
            return;
        }
        self.super_alone = false;
        if self.inside.is_some() && !(k.mods & SUPER != 0 && matches!(k.sym, Sym::Char('i' | 'I'))) {
            self.inside = None;
            return self.hurt_all();
        }
        if let Some(n) = console_key(k) {
            return self.wants.push(Want::SwitchConsole(n));
        }
        if matches!(self.pop, Some(Pop::Switcher(..))) && !(k.sym == Sym::Tab) {
            self.finish_switch();
            return;
        }
        match k.sym {
            Sym::Print => return self.shoot(if k.mods & SHIFT != 0 { Shoot::Part } else if k.mods & ALT != 0 { Shoot::Window } else { Shoot::All }),
            Sym::Mute => return self.volume("mute"),
            Sym::VolumeUp => return self.volume_step(5),
            Sym::VolumeDown => return self.volume_step(-5),
            Sym::Extra(e) => return self.extra_key(e, k.repeat),
            Sym::Tab if k.mods & (ALT | SUPER) != 0 => return self.switch(if k.mods & SHIFT != 0 { -1 } else { 1 }),
            Sym::F(4) if k.mods & ALT != 0 => {
                if let Some(id) = self.focus {
                    self.wish_close(id);
                }
                return;
            }
            Sym::F(12) => return self.toggle_launcher(),
            Sym::Char(' ') if k.mods & (CTRL | SUPER) == CTRL && self.kilobyte => return self.start("Find"),
            _ => {}
        }
        if k.mods & SUPER != 0 {
            return self.shortcut(k);
        }
        if self.pop.is_some() {
            return self.pop_key(k);
        }
        let Some(id) = self.focus else {
            if k.sym == Sym::F(1) {
                return self.start("mb:help");
            }
            if let Sym::Char(c) = k.sym {
                // typing on the empty desktop looks for a program
                if k.mods & (CTRL | ALT) == 0 && c != ' ' {
                    self.toggle_launcher();
                    self.pop_key(k);
                }
            }
            return;
        };
        if k.mods == CTRL | SHIFT {
            match k.sym {
                Sym::Char('C' | 'c') => return self.act(Do::Copy(id)),
                Sym::Char('V' | 'v') => return self.act(Do::Paste(id)),
                _ => {}
            }
        }
        let Some(w) = self.win(id) else { return };
        if let Some(n) = w.native() {
            // (copying and pasting are the same in all of them)
            match (k.sym, k.mods) {
                (Sym::Char('c'), CTRL) if n.copy().is_some() => return self.act(Do::Copy(id)),
                (Sym::Char('x'), CTRL) if n.copy().is_some() => {
                    self.act(Do::Copy(id));
                    if let Some(n) = self.win(id).and_then(|w| w.native()) {
                        n.key(&Key::plain(Sym::Delete));
                    }
                    return self.hurt_window(id);
                }
                (Sym::Char('v'), CTRL) => {
                    let t = self.clip.clone();
                    if self.win(id).and_then(|w| w.native()).is_some_and(|n| n.paste(&t)) {
                        return self.hurt_window(id);
                    }
                }
                _ => {}
            }
            let used = self.win(id).and_then(|w| w.native()).is_some_and(|n| n.key(k));
            if used {
                self.hurt_window(id);
            } else if k.sym == Sym::F(1) {
                let app = self.win(id).map_or(String::new(), |w| w.app.clone());
                return self.start(&format!("Help:{}", easy::topic_for(&app)));
            }
            return self.native_asks(id);
        }
        match &mut w.body {
            Body::Term(t) => {
                if k.mods & SHIFT != 0 && matches!(k.sym, Sym::PageUp | Sym::PageDown) && !t.term.alt {
                    let n = t.term.rows as i32 - 1;
                    return {
                        let i = w.inside();
                        if let Some(t) = w.term() {
                            t.up = (t.up as i32 + if k.sym == Sym::PageUp { n } else { -n }).clamp(0, t.term.back.len() as i32) as usize;
                        }
                        self.hurt(i)
                    };
                }
                let marked = t.sel.is_some() || t.up > 0;
                t.key(k);
                if marked {
                    self.hurt_window(id);
                }
            }
            Body::Native(_) => {}
        }
    }

    /// The Super key with another one.
    fn shortcut(&mut self, k: &Key) {
        let id = self.focus;
        match (k.sym, id) {
            (Sym::Char(c), _) if digit(c).is_some() => {
                let n = digit(c).unwrap_or(0);
                match (k.mods & SHIFT != 0, id) {
                    (true, Some(id)) => self.act(Do::ToSpace(id, n)),
                    _ => self.go_space(n),
                }
            }
            (Sym::Enter, _) => self.start("Terminal"),
            (Sym::Char(c), _) => match (c.to_ascii_lowercase(), id) {
                ('q', Some(id)) => self.wish_close(id),
                ('m', Some(id)) => self.act(Do::Minimise(id)),
                ('e', _) => self.start("mb:files"),
                ('l', _) => self.lock(None),
                ('h', _) => self.start("mb:help"),
                ('i', _) if !k.repeat => self.look_inside(),
                ('i', _) => if let Some(i) = &mut self.inside { i.stays = true },
                ('f', _) => self.start("Find"),
                ('v', _) => self.show_clips(),
                ('d', _) => {
                    // the desktop alone, and back
                    let all = self.windows.iter().filter(|w| self.visible(w)).map(|w| w.id).collect::<Vec<_>>();
                    let hide = !all.is_empty();
                    let space = self.space;
                    for w in self.windows.iter_mut().filter(|w| w.space == space) {
                        w.minimised = hide;
                    }
                    self.focus = None;
                    self.focus_top();
                    self.hurt_all();
                }
                _ => {}
            },
            (Sym::Left, Some(id)) => self.dock(id, 1),
            (Sym::Right, Some(id)) => self.dock(id, 2),
            (Sym::Up, Some(id)) => self.dock(id, 4),
            (Sym::Down, Some(id)) => self.dock(id, 8),
            _ => {}
        }
    }

    fn switch(&mut self, step: i32) {
        if let Some(Pop::Switcher(v, i)) = &mut self.pop {
            *i = (*i as i32 + step).rem_euclid(v.len() as i32) as usize;
        } else {
            let v: Vec<u32> = self.windows.iter().rev().filter(|w| w.space == self.space).map(|w| w.id).collect();
            if v.is_empty() {
                return;
            }
            let i = if self.focus.is_none() { 0 } else { step.rem_euclid(v.len() as i32) as usize };
            self.pop = Some(Pop::Switcher(v, i));
        }
        self.hurt_pop();
    }

    fn finish_switch(&mut self) {
        if let Some(Pop::Switcher(v, i)) = &self.pop {
            let id = v[*i];
            self.end_pop();
            self.set_focus(Some(id));
        }
    }

    fn volume(&mut self, how: &str) {
        let _ = sys::quiet(&["bash", "-c", &format!(". {}/lib.sh; kb_volume {}", LIB, how)], &[]);
        self.status_next = Instant::now() + Duration::from_millis(500);
    }
    fn level(&self) -> Option<i32> {
        self.status[3].parse().ok()
    }
    fn volume_step(&mut self, n: i32) {
        self.set_volume(self.level().unwrap_or(50) + n);
        if self.pop.is_none() {
            let t = format!("{}%", self.level().unwrap_or(0));
            self.hurt(self.notes_rect());
            tones::play("volume");
            self.notes.retain(|n| n.title != "Volume");
            self.note("Volume", &t, 2);
        }
    }
    fn set_volume(&mut self, v: i32) {
        let v = v.clamp(0, 100);
        if self.status[3].is_empty() {
            return; // no sound card
        }
        self.status[3] = v.to_string();
        self.volume(&format!("set {}", v));
        self.hurt_pop();
        self.hurt_rail();
    }
    fn volume_at(&mut self, x: i32) {
        let r = self.quick_rect();
        self.set_volume((x - r.x - 16) * 100 / (r.w - 32));
    }
}

/// Something plays: a film, music.
fn sounds() -> bool {
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let name = |p: &Path| p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    list(Path::new("/proc/asound")).iter().filter(|p| name(p).starts_with("card")).flat_map(|p| list(p)).filter(|p| name(p).starts_with("pcm") && name(p).ends_with('p')).flat_map(|p| list(&p))
        .any(|p| std::fs::read_to_string(p.join("status")).is_ok_and(|t| t.contains("RUNNING")))
}

fn side_of(s: &Settings) -> Side {
    match s.get("dock", "left").as_str() {
        "top" => Side::Top,
        "right" => Side::Right,
        "bottom" => Side::Bottom,
        _ => Side::Left,
    }
}

/// Ctrl+Alt+F1 to F12: another text console.
fn console_key(k: &Key) -> Option<i32> {
    match k.sym {
        Sym::F(n) if k.mods & (CTRL | ALT) == CTRL | ALT => Some(n as i32),
        _ => None,
    }
}

/// 1 to 4, also with Shift (on English and German keyboards): the workspace.
fn digit(c: char) -> Option<usize> {
    ["1!", "2@\"", "3#§", "4$"].iter().position(|k| k.contains(c))
}

/// The word around a cell.
fn word_at(v: &TermView, at: (usize, usize)) -> ((usize, usize), (usize, usize)) {
    let row = v.term.row(at.0, v.up);
    let word = |i: usize| row.get(i).is_some_and(|c| c.ch.is_alphanumeric() || "_-./:~@%+=?&#".contains(c.ch));
    if !word(at.1) {
        return (at, at);
    }
    let a = (0..=at.1).rev().take_while(|i| word(*i)).last().unwrap_or(at.1);
    let b = (at.1..row.len()).take_while(|i| word(*i)).last().unwrap_or(at.1);
    ((at.0, a), (at.0, b))
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.sock_path);
        self.awaited.drain(..).for_each(|a| sys::end_group(a.child));
        for w in self.windows.drain(..).collect::<Vec<_>>() {
            if let Body::Term(t) = w.body {
                self.put_away(*t);
            }
        }
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end && !self.dying.is_empty() {
            self.dying.retain_mut(|(t, _, _)| t.pty.as_mut().is_some_and(|p| p.child.try_wait().is_ok_and(|s| s.is_none())));
            std::thread::sleep(Duration::from_millis(30));
        }
        for (t, _, _) in &self.dying {
            if let Some(p) = &t.pty {
                p.signal(sys::SIGKILL);
            }
        }
    }
}

include!("around.rs");
include!("guests.rs");
include!("plugged.rs");
include!("pops.rs");
include!("snap.rs");
include!("toprow.rs");
include!("quick.rs");
include!("motion.rs");
include!("extend.rs");
