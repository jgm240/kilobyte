//! The desktop: windows on four workspaces, the rail at a side with the
//! programs, the Programs panel, menus, notes and what programs ask for.
use crate::console::Input;
use crate::gfx::{corner, fit, mix, text_width, wrap, Canvas, Color, Rect};
use crate::form::Form;
use crate::icons;
use crate::json::Json;
use crate::lock::Lock;
use crate::keys::{Key, Sym, ALT, CTRL, SHIFT, SUPER};
use crate::look::{home, chosen, kilobyte_setting, theme_colours, wallpaper, Look, Settings};
use crate::natives::{self, button, decode, meter, name_lines, well, Ask, Mouse, Native, Picture};
use crate::png;
use crate::sys;
use crate::window::{outer, Body, Over, Part, Pixels, TermView, Window, CELL_H, CELL_W, FRAME, SHADOW};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

const LIB: &str = "/usr/lib/kilobyte";
pub const RAIL: i32 = 56;
const PIN: i32 = 42;
const SPACES: usize = 4;
const NOTE_W: i32 = 290;
const CATEGORIES: [(&str, &str, &str); 9] = [
    ("", "All", "Find"),
    ("main", "Everyday", "Editor"),
    ("native", "Megabyte", "mb:about"),
    ("internet", "Internet", "Web"),
    ("media", "Media", "Music"),
    ("accessories", "Accessories", "Calculator"),
    ("games", "Games", "games"),
    ("more", "More", "Store"),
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
    Status([String; 5]),
    Wall(String, Option<Picture>),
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
    Trash(PathBuf),
    Copy(u32),
    Paste(u32),
    Native(u32, String),
    NewFolder,
    Power(&'static str),
    Lock,
    Logout,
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
}

struct Note {
    title: String,
    lines: Vec<String>,
    until: Instant,
}

/// Something being dragged with the mouse.
enum Drag {
    Move { id: u32, dx: i32, dy: i32, from: (i32, i32), started: bool },
    Size { id: u32, edges: u8, start: Rect, at: (i32, i32) },
    Select { id: u32, from: (usize, usize) },
    Program { id: u32, button: u8 },
    Volume,
}

/// A program that has the whole screen: the lock, the screen saver.
struct Modal {
    view: TermView,
    /// Who waits for it to end.
    reply: Option<UnixStream>,
    saver: bool,
}

/// What the desktop wants from whoever runs it (main.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Logout,
    /// Run this on the text console itself, then come back.
    Console(Vec<String>, String),
    SwitchConsole(i32),
    Rescale(i32),
    Speed(i32),
}

struct DeskIcon {
    name: String,
    path: PathBuf,
    dir: bool,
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
    modal: Option<Modal>,
    lock: Option<Lock>,
    modal_wait: bool,
    last_input: Instant,
    jobs: (Sender<Job>, Receiver<Job>),
    sock: Option<UnixListener>,
    pub sock_path: PathBuf,
    consoles: Vec<UnixStream>,
    damage: Vec<Rect>,
    pub wants: Vec<Want>,
    dying: Vec<(TermView, Instant, bool)>,
    /// Kilobyte is really here (not a test on another computer).
    kilobyte: bool,
}

fn clipboard_file() -> PathBuf {
    home().join(".cache/kilobyte-clipboard")
}

impl Desk {
    pub fn new(w: i32, h: i32, sock_path: PathBuf) -> Desk {
        let settings = Settings::load();
        let l = chosen(&settings);
        crate::gfx::set_radius(settings.int("corners", 2));
        crate::xapp::set_most(w, h);
        let side = side_of(&settings);
        let _ = std::fs::remove_file(&sock_path);
        let sock = sys::private(|| UnixListener::bind(&sock_path)).ok();
        if let Some(s) = &sock {
            let _ = s.set_nonblocking(true);
        }
        let pins = settings.get("pins", "mb:files Web Editor Terminal Music mb:paint Settings").split_whitespace().map(|p| natives::instead(p).unwrap_or(p).to_string()).collect();
        let now = Instant::now();
        let mut d = Desk {
            canvas: Canvas::new(w, h),
            size: (w, h),
            shown: (Rect::default(), 0),
            look: l,
            theme: theme_colours(),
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
            modal: None,
            lock: None,
            modal_wait: false,
            last_input: now,
            jobs: channel(),
            sock,
            sock_path,
            consoles: vec![],
            damage: vec![],
            wants: vec![],
            dying: vec![],
            kilobyte: Path::new(LIB).is_dir(),
        };
        d.make_wall();
        d.read_apps();
        d.hurt_all();
        d
    }

    fn all(&self) -> Rect {
        Rect::new(0, 0, self.size.0, self.size.1)
    }
    /// Where windows go: everything but the rail.
    fn work(&self) -> Rect {
        let (w, h) = self.size;
        match self.side {
            Side::Left => Rect::new(RAIL, 0, w - RAIL, h),
            Side::Right => Rect::new(0, 0, w - RAIL, h),
            Side::Top => Rect::new(0, RAIL, w, h - RAIL),
            Side::Bottom => Rect::new(0, 0, w, h - RAIL),
        }
    }
    fn rail_box(&self) -> Rect {
        let (w, h) = self.size;
        match self.side {
            Side::Left => Rect::new(0, 0, RAIL, h),
            Side::Right => Rect::new(w - RAIL, 0, RAIL, h),
            Side::Top => Rect::new(0, 0, w, RAIL),
            Side::Bottom => Rect::new(0, h - RAIL, w, RAIL),
        }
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
        for win in &mut self.windows {
            let r = win.rect;
            let r = if win.restore.is_some() { a } else { Rect::new(r.x.min(a.right() - 80).max(a.x), r.y.min(a.bottom() - 60).max(a.y), r.w.min(a.w), r.h.min(a.h)) };
            win.place(r);
        }
    }

    /// The screen has another size (or its pixels have).
    pub fn resize(&mut self, w: i32, h: i32) {
        self.canvas = Canvas::new(w, h);
        self.size = (w, h);
        crate::xapp::set_most(w, h);
        self.pointer = (self.pointer.0.min(w - 1), self.pointer.1.min(h - 1));
        self.make_wall();
        self.fit_windows();
        if let Some(m) = &mut self.modal {
            m.view.resize(w / CELL_W, h / CELL_H);
        }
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
            w.minimised = false;
            let r = w.with_shadow();
            let space = w.space;
            self.windows.push(w);
            self.hurt(r);
            if space != self.space {
                self.go_space(space);
            }
        }
        if self.focus != id {
            for f in [self.focus, id].into_iter().flatten() {
                self.hurt_window(f);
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
    }

    /// Where a new window of this inside size goes.
    fn spot(&self, w: i32, h: i32) -> Rect {
        let a = self.work();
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
        let mut w = Window { id, app: app.into(), sign, cat, title, rect, restore: None, minimised: false, space: self.space, body };
        w.place(rect);
        self.windows.push(w);
        self.pop = None;
        self.set_focus(Some(id));
        self.hurt_all();
        id
    }

    /// A text-mode program in a window: size S, M or L.
    pub fn open_term(&mut self, app: &str, title: &str, size: &str, argv: &[String], cwd: Option<&str>) -> u32 {
        let a = self.work();
        let most = ((a.w - FRAME.0 - FRAME.2 - SHADOW) / CELL_W, (a.h - FRAME.1 - FRAME.3 - SHADOW) / CELL_H);
        let (cols, rows) = match size {
            "S" => (76, 25),
            "L" => ((most.0 * 7 / 8).clamp(80, 150), (most.1 * 9 / 10).clamp(24, 50)),
            _ => ((most.0 * 3 / 4).clamp(80, 110), (most.1 * 3 / 4).clamp(24, 36)),
        };
        let (cols, rows) = (cols.min(most.0), rows.min(most.1));
        let rect = self.spot(cols * CELL_W, rows * CELL_H);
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
        // One window each for those that show only one thing.
        let again = self.windows.iter().find(|w| {
            w.app == id
                && match &w.body {
                    Body::Native(n) => !matches!(id, "mb:files" | "mb:view" | "mb:paint" | "mb:edit" | "mb:sheet" | "mb:web") || (path.is_some() && n.shows().as_deref() == path),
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
        }
    }

    fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// The desktop's own program for it, if there is one and it may be used.
    fn native_for(&self, id: &str) -> Option<String> {
        let n = natives::instead(id).unwrap_or(id);
        let theirs = natives::INSTEAD.iter().find(|(_, m)| *m == n).map(|(k, _)| *k);
        // another editor and so on, chosen in Settings
        let kind = match n { "mb:files" => "files", "mb:edit" => "editor", "mb:music" => "music", "mb:sheet" => "spreadsheet", "mb:web" => "web", "mb:mail" => "mail", _ => "" };
        let other = !kind.is_empty() && kilobyte_setting("defaults").is_some_and(|d| d.lines().filter_map(|l| l.split_once('=')).any(|(k, v)| k == kind && !v.is_empty() && v != "kilobyte"));
        let off = (theirs.is_some() || n == "mb:browser") && self.app(n).is_none();
        (n.starts_with("mb:") && !other && !off && natives::takes(n, None)).then(|| n.to_string())
    }

    /// Start a program of the Programs menu.
    pub fn start(&mut self, id: &str) {
        if let Some(n) = self.native_for(id) {
            return self.open_native(&n, None);
        }
        // (one that was turned off, by a parent for example: Kilobyte says so)
        let id = natives::INSTEAD.iter().find(|(_, n)| *n == id).map_or(id, |(k, _)| *k);
        let (name, size) = self.app(id).map_or((id.to_string(), "M".to_string()), |a| (a.name.clone(), a.size.clone()));
        match id {
            "Shutdown" => return self.ask_power("poweroff"),
            "Restart" => return self.ask_power("reboot"),
            "Lock" => return self.lock(None),
            _ => {}
        }
        let argv = if self.kilobyte { vec!["/usr/bin/kilobyte".into(), "--app".into(), id.into()] } else { vec![std::env::var("SHELL").unwrap_or("/bin/sh".into())] };
        self.open_term(id, &name, &size, &argv, None);
    }

    fn open(&mut self, p: &Path, choose: bool) {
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

    fn close(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        let w = self.windows.remove(i);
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
        self.theme = theme_colours();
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
        let a = self.work();
        if let Some(w) = self.win(id) {
            let old = w.with_shadow();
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
        let a = self.work();
        let r = match side {
            1 => Rect::new(a.x, a.y, a.w / 2, a.h),
            2 => Rect::new(a.x + a.w / 2, a.y, a.w - a.w / 2, a.h),
            _ => a,
        };
        let Some(w) = self.win(id) else { return };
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
            Do::Trash(p) => {
                let _ = sys::quiet(&[&format!("{}/kb-trash", LIB), "put", &p.display().to_string()], &[]);
            }
            Do::Copy(id) => self.copy_from(id),
            Do::Paste(id) => {
                let t = self.clip.clone();
                if let Some(n) = self.win(id).and_then(|w| w.native()) {
                    n.paste(&t);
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
                let _ = sys::quiet(&["bash", "-c", &format!(". {0}/lib.sh; kb_sound shutdown wait; exec sudo -n {0}/kb-root power {1}", LIB, what)], &[]);
            }
            Do::Lock => self.lock(None),
            Do::Logout => self.wants.push(Want::Logout),
            Do::Nothing => {}
        }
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
                    None => self.close(id),
                },
                Ask::Menu(v) => {
                    let items = v.into_iter().map(|(t, a)| (t, Do::Native(id, a))).collect();
                    self.open_menu(items, self.pointer.0, self.pointer.1);
                }
                Ask::Set(k, v) => {
                    self.settings.set(k, &v);
                    match k {
                        "scale" => self.wants.push(Want::Rescale(v.parse().unwrap_or(0))),
                        "speed" => self.wants.push(Want::Speed(v.parse().unwrap_or(1))),
                        _ => {
                            self.look = chosen(&self.settings);
                            crate::gfx::set_radius(self.settings.int("corners", 2));
                            if self.side != side_of(&self.settings) {
                                self.side = side_of(&self.settings);
                                self.fit_windows();
                            }
                            if matches!(k, "look" | "wallpaper" | "picture") {
                                self.make_wall();
                            }
                            self.hurt_all();
                        }
                    }
                }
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
    fn make_wall(&mut self) {
        let (w, h) = (self.size.0, self.size.1);
        let name = self.settings.get("wallpaper", "hills");
        if name == "picture" {
            let path = self.settings.get("picture", "");
            match &self.wall_picture {
                Some((p, (pw, ph, px))) if *p == path => {
                    // fill the screen, cut off what is over
                    let mut c = Canvas::new(w, h);
                    let wide = *pw as i64 * h as i64 > *ph as i64 * w as i64;
                    let (tw, th) = if wide { ((*pw as i64 * h as i64 / *ph as i64) as i32, h) } else { (w, (*ph as i64 * w as i64 / *pw as i64) as i32) };
                    c.stretch(px, *pw, *ph, Rect::new((w - tw) / 2, (h - th) / 2, tw, th));
                    self.wall = c;
                    return;
                }
                _ => {
                    let tx = self.jobs.0.clone();
                    std::thread::spawn(move || {
                        let pic = decode(Path::new(&path), 2560, 2560);
                        tx.send(Job::Wall(path, pic))
                    });
                }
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
        if old[0] != new[0] && !new[0].is_empty() {
            self.note("Network", &new[0], 6);
        }
        if new[2] == "update" && old[2] != "update" {
            self.note("Update", "A newer version is there: Settings > Kilobyte Update.", 12);
        }
        let list = |s: &str| s.split(';').filter(|u| !u.is_empty()).map(String::from).collect::<Vec<_>>();
        let (was, is) = (list(&old[4]), list(&new[4]));
        for u in is.iter().filter(|u| !was.contains(u)) {
            self.note("USB stick", &format!("{} was plugged in. USB sticks (Accessories) opens it.", u), 10);
        }
        for u in was.iter().filter(|u| !is.contains(u)) {
            self.note("USB stick", &format!("{} was removed.", u), 6);
        }
    }

    pub fn note(&mut self, title: &str, text: &str, seconds: u64) {
        let mut lines = wrap(text, NOTE_W - 28);
        lines.truncate(5);
        self.hurt(self.notes_rect());
        self.notes.push(Note { title: fit(title, NOTE_W - 40), lines, until: Instant::now() + Duration::from_secs(seconds) });
        if self.notes.len() > 4 {
            self.notes.remove(0);
        }
        self.hurt(self.notes_rect());
    }

    fn note_rects(&self) -> Vec<Rect> {
        let mut y = self.work().y + 10;
        self.notes
            .iter()
            .map(|n| {
                let r = Rect::new(self.work().right() - NOTE_W - 14, y, NOTE_W, 34 + 17 * n.lines.len() as i32);
                y += r.h + 10;
                r
            })
            .collect()
    }
    fn notes_rect(&self) -> Rect {
        let r = self.note_rects().into_iter().fold(Rect::default(), |a, b| a.or(b));
        Rect::new(r.x, r.y, r.w + SHADOW, r.h + SHADOW)
    }

    fn set_clip(&mut self, t: String) {
        let f = clipboard_file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = sys::private(|| std::fs::write(f, &t));
        self.clip = t;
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

    // --- the whole screen for one program ------------------------------------------------------
    fn modal(&mut self, argv: &[String], reply: Option<UnixStream>, saver: bool) {
        self.pop = None;
        self.drag = None;
        let view = TermView::new(argv, &self.env(0), None, self.size.0 / CELL_W, self.size.1 / CELL_H);
        if view.pty.is_some() {
            self.modal = Some(Modal { view, reply, saver });
        }
        self.hurt_all();
    }

    pub fn lock(&mut self, reply: Option<UnixStream>) {
        if self.lock.is_none() {
            self.pop = None;
            self.drag = None;
            self.lock = Some(Lock::new(reply));
            self.hurt_all();
        }
    }

    fn idle(&mut self) {
        if self.modal.is_some() || self.lock.is_some() || !self.kilobyte {
            return;
        }
        let mode = kilobyte_setting("saver-mode").filter(|m| !m.is_empty()).unwrap_or("random".into());
        let minutes = kilobyte_setting("saver-minutes").and_then(|m| m.parse().ok()).unwrap_or(5);
        if mode != "off" && minutes > 0 && self.last_input.elapsed() > Duration::from_secs(minutes * 60) {
            self.modal_wait = kilobyte_setting("saver-lock").is_some();
            self.modal(&[format!("{}/apps/saver", LIB), mode], None, true);
        }
    }

    fn end_modal(&mut self) {
        let Some(mut m) = self.modal.take() else { return };
        if let Some(mut s) = m.reply.take() {
            let _ = s.write_all(b"0\n");
        }
        self.put_away(m.view);
        self.last_input = Instant::now();
        self.hurt_all();
        if std::mem::take(&mut self.modal_wait) && m.saver {
            self.lock(None);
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
                let seen = self.modal.is_none() && self.lock.is_none();
                let space = self.space;
                let a = self.work();
                let most = (a.w - FRAME.0 - FRAME.2, a.h - FRAME.1 - FRAME.3);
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
        v.extend(self.modal.as_ref().and_then(|m| m.view.fd()));
        v.extend(self.sock.as_ref().map(|s| s.as_raw_fd()));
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
        if pixels { 12 } else if lively { 40 } else { 150 }
    }

    pub fn tick(&mut self) {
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
                self.close(id);
            }
        }
        if let Some(k) = &mut self.lock {
            let again = k.tick();
            if k.open {
                self.lock = None;
                self.last_input = Instant::now();
            }
            if again {
                self.hurt_all();
            }
        }
        if let Some(m) = &mut self.modal {
            m.view.flush();
            m.view.read(1 << 18);
            if !m.view.term.take_dirty().is_empty() {
                self.hurt_all();
            }
            if self.modal.as_ref().is_some_and(|m| m.view.ended) {
                self.end_modal();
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

    fn slowly(&mut self) {
        while let Ok(j) = self.jobs.1.try_recv() {
            match j {
                Job::Apps(mut v) => {
                    // Its own programs take the place of Kilobyte's; those that
                    // are not in the list are turned off.
                    for a in &mut v {
                        if let Some(n) = natives::instead(&a.id) {
                            a.id = n.into();
                            if let Some(own) = read_table(natives::TABLE).into_iter().find(|o| o.id == n) {
                                a.help = own.help;
                                if n == "mb:calendar" {
                                    a.name = own.name;
                                }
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
                    if v != self.apps {
                        self.apps = v;
                        self.hurt_rail();
                        self.hurt_pop();
                    }
                }
                Job::Status(s) => self.new_status(s),
                Job::Wall(p, Some(pic)) => {
                    self.wall_picture = Some((p, pic));
                    self.make_wall();
                    self.hurt_all();
                }
                Job::Wall(..) => {}
            }
        }
        let now = Instant::now();
        if self.notes.iter().any(|n| n.until <= now) {
            self.hurt(self.notes_rect());
            self.notes.retain(|n| n.until > now);
            self.hurt(self.notes_rect());
        }
        let t = sys::now();
        if (t.hour, t.min) != self.shown_time {
            self.shown_time = (t.hour, t.min);
            self.hurt_rail();
        }
        if now >= self.status_next {
            self.ask_status();
        }
        if now >= self.slow_next {
            self.slow_next = now + Duration::from_secs(2);
            self.read_desktop();
            self.idle();
        }
    }

    /// The files in ~/Desktop, and the weather and news.
    fn read_desktop(&mut self) {
        let d = home().join("Desktop");
        let seen = std::fs::metadata(&d).and_then(|m| m.modified()).ok();
        if seen != self.icons_seen || (seen.is_none() && !self.icons.is_empty()) {
            self.icons_seen = seen;
            self.icons = std::fs::read_dir(&d).into_iter().flatten().flatten()
                .map(|e| DeskIcon { name: e.file_name().to_string_lossy().into_owned(), dir: e.path().is_dir(), path: e.path() })
                .filter(|i| !i.name.starts_with('.')).collect();
            self.icons.sort_by_key(|i| (!i.dir, i.name.to_lowercase()));
            self.icon_sel = None;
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
        self.last_input = Instant::now();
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
        if let Some(m) = &mut self.modal {
            match i {
                Input::Key(k) if !matches!(k.sym, Sym::Super | Sym::Print) => {
                    if let Some(n) = console_key(&k) {
                        self.wants.push(Want::SwitchConsole(n));
                    } else {
                        m.view.key(&k);
                    }
                }
                Input::Button(1, true) if m.saver => m.view.send(b" "),
                Input::Move(x, y) => self.pointer = (x, y),
                _ => {}
            }
            return;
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
            Input::Released(_) => {}
        }
    }

    fn cell_at(w: &mut Window, x: i32, y: i32) -> (i32, i32) {
        let i = w.inside();
        ((x - i.x).div_euclid(CELL_W), (y - i.y).div_euclid(CELL_H))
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
                let snap = if y <= work.y + 1 {
                    Some(work)
                } else if x >= work.right() - 2 {
                    Some(Rect::new(work.x + work.w / 2, work.y, work.w / 2, work.h))
                } else if x < work.x.max(2) {
                    Some(Rect::new(work.x, work.y, work.w / 2, work.h))
                } else {
                    None
                };
                if snap != self.snap {
                    for r in [self.snap, snap].into_iter().flatten() {
                        self.hurt(r);
                    }
                    self.snap = snap;
                }
            }
            Some(Drag::Size { id, edges, start, at }) => {
                let (dx, dy) = (x - at.0, y - at.1);
                let Some(w) = self.win(id) else { return };
                let least = outer(20 * CELL_W, 5 * CELL_H);
                let cells = matches!(w.body, Body::Term(_));
                let mut r = start;
                let mut wide = start.w + if edges & 2 != 0 { dx } else if edges & 1 != 0 { -dx } else { 0 };
                let mut high = start.h + if edges & 8 != 0 { dy } else if edges & 4 != 0 { -dy } else { 0 };
                wide = wide.clamp(least.0, work.w);
                high = high.clamp(least.1, work.h);
                if cells {
                    let (fw, fh) = outer(0, 0);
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
                if r != w.rect {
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
            None => {
                self.hover(x, y);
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
                Side::Left => Rect::new(0, 0, RAIL + 230, b.h),
                Side::Right => Rect::new(b.x - 230, 0, RAIL + 230, b.h),
                Side::Top => Rect::new(0, 0, b.w, RAIL + 34),
                Side::Bottom => Rect::new(0, b.y - 34, b.w, RAIL + 34),
            });
        }
        let part = if !self.rail_box().contains(x, y) && self.pop.is_none() { self.at(x, y).filter(|(_, p)| matches!(p, Part::Close | Part::Max | Part::Min)) } else { None };
        if part != self.hover_part {
            for (id, _) in [self.hover_part, part].into_iter().flatten() {
                if let Some(w) = self.win(id) {
                    let r = Rect::new(w.rect.right() - 80, w.rect.y, 80, FRAME.1);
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
        self.super_alone = false;
        let (x, y) = self.pointer;
        let (t, lx, ly, lb) = self.last_click;
        let twice = lb == b && t.elapsed() < Duration::from_millis(420) && (x - lx).abs() + (y - ly).abs() < 6;
        self.last_click = (if twice { t - Duration::from_secs(9) } else { Instant::now() }, x, y, b);
        if let Some(i) = self.note_rects().iter().position(|r| r.contains(x, y)) {
            self.hurt(self.notes_rect());
            self.notes.remove(i);
            return self.hurt(self.notes_rect());
        }
        if self.pop.is_some() && self.pop_pressed(x, y, b) {
            return;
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
                                let items = vec![("Copy".to_string(), Do::Copy(id)), ("Paste".to_string(), Do::Paste(id))];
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
                if let Some(r) = self.snap.take() {
                    self.hurt(r);
                    let a = self.work();
                    self.dock(id, if r == a { 4 } else if r.x == a.x { 1 } else { 2 });
                }
            }
            Some(Drag::Select { id, .. }) => self.copy_from(id),
            Some(Drag::Program { id, button }) if button == b => self.to_program(id, Mouse::Up(b), b, self.pointer),
            Some(d @ Drag::Program { .. }) => self.drag = Some(d),
            _ => {}
        }
    }

    fn wheel(&mut self, n: i32) {
        let (x, y) = self.pointer;
        match &mut self.pop {
            Some(Pop::Launcher(_)) => return self.launcher_scroll(n.signum()),
            Some(Pop::Quick) => return self.volume_step(-n.signum() * 5),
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
        if let Some(n) = console_key(k) {
            return self.wants.push(Want::SwitchConsole(n));
        }
        if matches!(self.pop, Some(Pop::Switcher(..))) && !(k.sym == Sym::Tab) {
            self.finish_switch();
            return;
        }
        match k.sym {
            Sym::Print => return self.screenshot(),
            Sym::Mute => return self.volume("mute"),
            Sym::VolumeUp => return self.volume_step(5),
            Sym::VolumeDown => return self.volume_step(-5),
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
            if self.win(id).and_then(|w| w.native()).is_some_and(|n| n.key(k)) {
                self.hurt_window(id);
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
                ('f', _) => self.start("Find"),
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

    pub fn screenshot(&mut self) {
        let dir = home().join("Pictures");
        let _ = std::fs::create_dir_all(&dir);
        self.compose();
        let t = sys::now();
        let name = format!("Screenshot-{:04}-{:02}-{:02}-{:02}{:02}{:02}.png", t.year + 1900, t.month + 1, t.day, t.hour, t.min, t.sec);
        let text = match png::save(&dir.join(&name), &self.canvas.px, self.canvas.w, self.canvas.h) {
            Ok(()) => format!("Saved as Pictures / {}", name),
            Err(e) => format!("Not saved: {}", e),
        };
        self.note("Screenshot", &text, 6);
        self.hurt_all();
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

include!("pops.rs");
