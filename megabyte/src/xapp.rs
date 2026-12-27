//! Graphical programs of the X kind in a window: the Browser (Chromium) and
//! whatever else is installed. Each gets an X server of its own that draws into
//! memory (Xvfb); the desktop is its window manager, shows its picture and
//! passes the mouse, the keys and what was copied on (x11.rs).
use crate::gfx::{wrap, Canvas, Rect};
use crate::keys::{Key, Sym, CTRL};
use crate::look::{home, Look};
use crate::natives::{button, Ask, Mouse, Native};
use crate::sys::{self, Map};
use crate::vector::Img;
use crate::x11::{authority, Event, Id, ATOM, CARDINAL, WINDOW, X};
use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The size of the desktop: no window here gets bigger.
static MOST: [AtomicI32; 2] = [AtomicI32::new(1280), AtomicI32::new(800)];
pub fn set_most(w: i32, h: i32) {
    MOST[0].store(w, Ordering::Relaxed);
    MOST[1].store(h, Ordering::Relaxed);
}

/// Every pixel of the desktop is this many of the screen, both ways
/// (console.rs). X programs draw in all of them, so they look sharp: their X
/// server is that much larger, and the screen shows their own pixels (FINE).
static SHARP: AtomicI32 = AtomicI32::new(1);
pub fn set_sharp(n: i32) {
    SHARP.store(n.clamp(1, 4), Ordering::Relaxed);
}
/// The screen's pixels for one of the desktop's (both ways).
pub fn sharp_k() -> i32 {
    SHARP.load(Ordering::Relaxed)
}

/// How large X programs are (Settings > Desktop and windows), in percent of
/// the desktop's own pixels. They are told so as the screen's dots per inch
/// (Xvfb's -dpi, and Xft.dpi in the root window's RESOURCE_MANAGER), which
/// Chromium and Electron programs, Qt and GTK go by: 96 is 100 percent.
pub fn size_percent() -> u32 {
    crate::look::Settings::load().get("x_size", "100").parse::<u32>().unwrap_or(100).clamp(25, 400)
}
pub fn dpi(percent: u32) -> u32 {
    96 * percent / 100
}
/// The XSETTINGS of a desktop that is `percent` large (GTK, and Chromium and
/// Electron through it, go by them): whole steps as the window scale, the
/// rest in the dots per inch, as GNOME's settings daemon gives them.
pub fn xsettings(percent: u32) -> Vec<u8> {
    let f = percent as f64 / 100.0;
    let scale = (f.floor() as i32).max(1);
    let ints: [(&str, i32); 3] = [("Xft/DPI", (96.0 * f * 1024.0).round() as i32), ("Gdk/WindowScalingFactor", scale), ("Gdk/UnscaledDPI", (96.0 * f / scale as f64 * 1024.0).round() as i32)];
    // little end first, serial, how many; each: type 0 (a number), its name, serial, value
    let mut b = vec![0u8, 0, 0, 0];
    b.extend(1u32.to_le_bytes());
    b.extend((ints.len() as u32).to_le_bytes());
    for (name, v) in ints {
        b.extend([0u8, 0]);
        b.extend((name.len() as u16).to_le_bytes());
        b.extend(name.as_bytes());
        b.extend(std::iter::repeat_n(0u8, (4 - name.len() % 4) % 4));
        b.extend(0u32.to_le_bytes());
        b.extend(v.to_le_bytes());
    }
    b
}

/// What the root window's RESOURCE_MANAGER says (as xrdb would put it there).
pub fn resources(percent: u32) -> String {
    format!("Xft.dpi:\t{}\n", dpi(percent))
}

/// The first of these that is there: Megabyte's Browser is Chromium, and was
/// Firefox before.
const BROWSERS: [&str; 2] = ["chromium", "firefox-esr"];
const PACKAGES: &str = "chromium xvfb fonts-dejavu-core";

/// What a new browser profile starts with: the frame is the desktop's, and the
/// first page is empty.
const CHROMIUM: &str = r#"{"browser": {"custom_chrome_frame": false, "check_default_browser": false}, "distribution": {"skip_first_run_ui": true}, "bookmark_bar": {"show_on_all_tabs": true}}"#;
const FIREFOX: &str = r#"// Megabyte's settings for a new profile; Browser > Settings changes them.
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.tabs.inTitlebar", 0);
user_pref("browser.newtabpage.activity-stream.showSponsored", false);
user_pref("browser.newtabpage.activity-stream.showSponsoredTopSites", false);
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("ui.prefersReducedMotion", 1);
"#;

struct Win {
    id: Id,
    /// It fills the window; the others are dialogs on top of it.
    main: bool,
    full: bool,
    at: [i32; 4],
    title: String,
}

enum State {
    /// The X server is starting (since when).
    Server(Instant),
    /// So is the program.
    Program,
    Running,
    /// It cannot: why, and whether installing packages would help.
    Failed(String, bool),
}

pub struct XApp {
    name: String,
    argv: Vec<String>,
    /// It is the Browser: more pages go to the one that runs.
    browser: bool,
    /// Its size in percent (see size_percent), from when it started.
    percent: u32,
    /// Its X server's pixels for one of the desktop's, both ways (see SHARP).
    k: i32,
    state: State,
    display: u32,
    dir: PathBuf,
    cookie: [u8; 16],
    server: Option<Child>,
    child: Option<Child>,
    x: Option<X>,
    picture: Option<Map>,
    /// Where the pixels start in it, and how long a row is.
    layout: (usize, usize),
    most: (i32, i32),
    view: (i32, i32),
    want: (i32, i32),
    wins: Vec<Win>,
    px: Vec<u32>,
    changed: bool,
    last: Instant,
    clip: String,
    asks: Vec<Ask>,
    /// The icon its main window gives, in the sizes asked for.
    pic: Vec<u32>,
    class: String,
    pics: std::cell::RefCell<HashMap<i32, Option<Rc<Img>>>>,
    closing: Option<Instant>,
    alone: Option<Instant>,
    typed: Option<Typed>,
}

/// It was not started from here but came by itself (gate.rs).
struct Typed {
    group: i32,
    open: Arc<AtomicI32>,
    /// They wait for the X server.
    waiting: Vec<UnixStream>,
}

fn has(program: &str) -> bool {
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| Path::new(d).join(program).is_file())
}

pub fn which_browser() -> Option<&'static str> {
    BROWSERS.into_iter().find(|b| has(b))
}

/// An address as it is, a file as the browser wants it.
fn address(p: &Path) -> String {
    let s = p.to_string_lossy();
    for k in ["https:/", "http:/", "about:", "file:/"] {
        // (a program's folder may have been put in front of it)
        if let Some(i) = s.find(k) {
            let rest = s[i + k.len()..].trim_start_matches('/');
            return match k {
                "about:" => format!("about:{}", rest),
                "file:/" => format!("file:///{}", rest),
                _ => format!("{}/{}", k, rest),
            };
        }
    }
    s.into_owned()
}

/// The program a window of this class belongs to, if it is one of ours:
/// "chromium (/home/ann/.local/share/megabyte/chromium)" is the Browser.
pub fn by_class(classes: &str) -> &'static str {
    if classes.contains(".local/share/megabyte/chromium") { "mb:browser" } else { "" }
}

/// The browser with a profile of its own, and perhaps a page. (One that runs
/// already opens the page itself.)
pub fn browser_command(page: Option<&Path>) -> Vec<String> {
    let name = which_browser().unwrap_or(BROWSERS[0]);
    let profile = new_profile(name).display().to_string();
    let mut argv: Vec<String> = match name {
        "chromium" => vec![name.into(), format!("--user-data-dir={}", profile), "--no-first-run".into(), "--no-default-browser-check".into()],
        _ => vec![name.into(), "--profile".into(), profile],
    };
    if let Some(p) = page {
        if name != "chromium" {
            argv.push("--new-tab".into());
        }
        argv.push(address(p));
    }
    argv
}
fn new_profile(name: &str) -> PathBuf {
    let old = home().join(".local/share/megabyte/browser");
    let profile = if name == "chromium" { home().join(".local/share/megabyte/chromium") } else { old.clone() };
    if !profile.is_dir() && has(name) {
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(profile.join("Default"));
        if name == "chromium" {
            let _ = std::fs::write(profile.join("Default/Preferences"), CHROMIUM);
            // (what was bookmarked in Firefox comes along)
            let _ = std::process::Command::new("python3").arg("/usr/lib/kilobyte/py/bookmarks.py").arg(&old).arg(&profile).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        } else {
            let _ = std::fs::write(profile.join("user.js"), FIREFOX);
        }
    }
    profile
}

impl XApp {
    pub fn browser(page: Option<&Path>) -> XApp {
        let mut argv = browser_command(page);
        if argv[0] == "chromium" {
            // (there is no graphics card behind an X server in memory)
            argv.push("--disable-gpu".into());
        }
        let mut a = XApp::new("Browser", argv);
        a.browser = true;
        if which_browser().is_none() || !has("Xvfb") {
            a.state = State::Failed("The Browser is not installed on this computer yet. It is Chromium from Debian, with an X server that draws into memory: about 120 MB to download.".into(), true);
        } else {
            a.serve();
        }
        a
    }

    /// A shell script that starts the program; its first line may name it
    /// ("# title").
    pub fn script(path: Option<&Path>) -> XApp {
        let p = path.map(|p| p.display().to_string()).unwrap_or_default();
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let name = text.lines().next().and_then(|l| l.strip_prefix("# ")).unwrap_or("Program").to_string();
        XApp::command(&name, vec!["bash".into(), p])
    }

    pub fn command(name: &str, argv: Vec<String>) -> XApp {
        let mut a = XApp::new(name, argv);
        if !has("Xvfb") {
            a.state = State::Failed("Showing graphical programs needs an X server that draws into memory (Xvfb), which is not installed.".into(), false);
        } else {
            a.serve();
        }
        a
    }

    /// For a program that looks for an X server by itself.
    pub fn typed(name: &str, group: i32, s: UnixStream) -> XApp {
        let mut a = XApp::new(name, vec![]);
        a.typed = Some(Typed { group, open: Default::default(), waiting: vec![s] });
        // (nobody has drawn it yet; the window comes when the program shows one)
        a.want = (a.size().0 * a.k, a.size().1 * a.k);
        a.serve();
        a
    }
    pub fn shows(&self) -> bool {
        matches!(self.state, State::Running) && !self.wins.is_empty()
    }
    /// It ended, or never showed anything.
    pub fn over(&self) -> bool {
        matches!(self.state, State::Failed(..)) || !self.asks.is_empty()
    }
    pub fn possible() -> bool {
        has("Xvfb")
    }

    fn new(name: &str, argv: Vec<String>) -> XApp {
        let k = if crate::look::Settings::load().get("x_sharp", "1") == "1" { SHARP.load(Ordering::Relaxed) } else { 1 };
        XApp {
            name: name.into(),
            argv,
            browser: false,
            percent: size_percent(),
            k,
            state: State::Program,
            display: 0,
            dir: PathBuf::new(),
            cookie: [0; 16],
            server: None,
            child: None,
            x: None,
            picture: None,
            layout: (0, 0),
            most: (MOST[0].load(Ordering::Relaxed) * k, MOST[1].load(Ordering::Relaxed) * k),
            view: (0, 0),
            want: (0, 0),
            wins: vec![],
            px: vec![],
            changed: false,
            last: Instant::now(),
            clip: String::new(),
            asks: vec![],
            pic: vec![],
            class: String::new(),
            pics: Default::default(),
            closing: None,
            alone: None,
            typed: None,
        }
    }

    fn log() -> PathBuf {
        home().join(".cache/kilobyte-xwin.log")
    }

    /// Start the X server.
    fn serve(&mut self) {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        self.dir = PathBuf::from(format!("/dev/shm/megabyte-{}-{}", std::process::id(), n));
        let start = || -> std::io::Result<Child> {
            std::fs::File::open("/dev/urandom")?.read_exact(&mut self.cookie)?;
            std::fs::DirBuilder::new().mode(0o700).create(&self.dir)?;
            std::fs::write(self.dir.join("auth"), authority(&self.cookie))?;
            // (those of Kilobyte's own scripts count from 10)
            self.display = (40 + n..).find(|d| !Path::new(&format!("/tmp/.X{}-lock", d)).exists() && !Path::new(&format!("/tmp/.X11-unix/X{}", d)).exists()).unwrap_or(40);
            let _ = std::fs::create_dir_all(home().join(".cache"));
            let _ = std::fs::write(XApp::log(), "");
            let (d, dir) = (format!(":{}", self.display), self.dir.display().to_string());
            let (size, auth) = (format!("{}x{}x24", self.most.0, self.most.1), format!("{}/auth", dir));
            let dpi = dpi(self.percent * self.k as u32).to_string();
            sys::tied(&["Xvfb", &d, "-screen", "0", &size, "-dpi", &dpi, "-fbdir", &dir, "-auth", &auth, "-nolisten", "tcp", "-noreset"].map(String::from), &[], &[], &XApp::log())
        }();
        match start {
            Ok(c) => {
                self.server = Some(c);
                self.state = State::Server(Instant::now());
            }
            Err(e) => self.state = State::Failed(format!("The X server did not start: {}", e), false),
        }
    }

    /// The server listens: take its windows over and start the program.
    fn begin(&mut self) -> std::io::Result<()> {
        // (the keyboard as it is in Settings: programs can ask for it, and another
        // computer at the end of a line gets the right keys)
        if let Some((layout, variant)) = keyboard(&std::fs::read_to_string("/etc/default/keyboard").unwrap_or_default()) {
            let _ = Command::new("setxkbmap").args(["-layout", &layout, "-variant", &variant]).env("DISPLAY", format!(":{}", self.display)).env("XAUTHORITY", self.dir.join("auth")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
        let mut x = X::connect(self.display, &self.cookie)?;
        let f = sys::open_ro(&self.dir.join("Xvfb_screen0").display().to_string())?;
        let len = std::fs::metadata(self.dir.join("Xvfb_screen0"))?.len() as usize;
        let m = Map::new(f.as_raw_fd(), len, false)?;
        // (an XWD file: big numbers first)
        let v = |i: usize| m.u32(i * 4).swap_bytes() as usize;
        if v(11) != 32 {
            return Err(std::io::Error::other("its picture has another shape"));
        }
        self.layout = (v(0) + v(19) * 12, v(12));
        self.picture = Some(m);
        let (root, me) = (x.root, x.me);
        for w in [root, me] {
            x.set(w, "_NET_SUPPORTING_WM_CHECK", WINDOW, &[me])?;
        }
        let (utf8, name) = (x.atom("UTF8_STRING")?, x.atom("_NET_WM_NAME")?);
        x.set_text(me, name, utf8, b"Megabyte");
        let can = ["_NET_SUPPORTING_WM_CHECK", "_NET_WM_NAME", "_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN", "_NET_WM_STATE_MAXIMIZED_HORZ", "_NET_WM_STATE_MAXIMIZED_VERT",
            "_NET_WORKAREA", "_NET_ACTIVE_WINDOW", "_NET_CURRENT_DESKTOP", "_NET_NUMBER_OF_DESKTOPS", "_NET_CLOSE_WINDOW"];
        let can: Vec<u32> = can.iter().map(|n| x.atom(n)).collect::<Result<_, _>>()?;
        x.set(root, "_NET_SUPPORTED", ATOM, &can)?;
        x.set(root, "_NET_NUMBER_OF_DESKTOPS", CARDINAL, &[1])?;
        // how large its programs are drawn (STRING is atom 31)
        let rm = x.atom("RESOURCE_MANAGER")?;
        x.set_text(root, rm, 31, resources(self.percent * self.k as u32).as_bytes());
        // ... and as XSETTINGS: our window owns the selection, its property says them
        let (sel, prop) = (x.atom("_XSETTINGS_S0")?, x.atom("_XSETTINGS_SETTINGS")?);
        x.set_text(me, prop, prop, &xsettings(self.percent * self.k as u32));
        x.request(22, 0, &[me, sel, 0]);
        x.set(root, "_NET_CURRENT_DESKTOP", CARDINAL, &[0])?;
        self.x = Some(x);
        self.resize()?;
        if let Some(t) = &mut self.typed {
            for s in t.waiting.drain(..) {
                t.open.fetch_add(1, Ordering::SeqCst);
                crate::gate::relay(s, self.display, self.cookie, t.open.clone());
            }
        } else {
            self.child = Some(self.run(&self.argv)?);
        }
        self.state = State::Program;
        Ok(())
    }

    fn run(&self, argv: &[String]) -> std::io::Result<Child> {
        let env = [
            ("DISPLAY", format!(":{}", self.display)),
            ("XAUTHORITY", format!("{}/auth", self.dir.display())),
            ("GDK_BACKEND", "x11".into()),
            ("QT_QPA_PLATFORM", "xcb".into()),
            ("SDL_VIDEODRIVER", "x11".into()),
            ("NO_AT_BRIDGE", "1".into()),
            // (Qt 5 goes by the screen's dots per inch only when asked to)
            ("QT_AUTO_SCREEN_SCALE_FACTOR", if self.percent * self.k as u32 == 100 { "0" } else { "1" }.into()),
        ].map(|(k, v)| (k.to_string(), v));
        sys::tied(argv, &env, &["WAYLAND_DISPLAY"], &XApp::log())
    }

    /// The window has another size: so have the program's.
    fn resize(&mut self) -> std::io::Result<()> {
        if self.want == (0, 0) {
            return Ok(());
        }
        self.view = (self.want.0.clamp(1, self.most.0), self.want.1.clamp(1, self.most.1));
        self.px = vec![0; (self.view.0 * self.view.1) as usize];
        let (w, h) = self.view;
        let Some(x) = &mut self.x else { return Ok(()) };
        let root = x.root;
        // (menus and dialogs keep to this part of the X screen)
        x.set(root, "_NET_WORKAREA", CARDINAL, &[0, 0, w as u32, h as u32])?;
        for q in &mut self.wins {
            q.at = if q.main { [0, 0, w, h] } else { centred(q.at, (w, h)) };
            x.put(q.id, q.at, false);
        }
        x.flush()?;
        self.changed = true;
        Ok(())
    }

    /// Copy what can be seen of the X screen.
    fn copy_picture(&mut self) {
        let Some(m) = &self.picture else { return };
        let w = self.view.0 as usize;
        for (y, row) in self.px.chunks_exact_mut(w.max(1)).enumerate() {
            m.row(self.layout.0 + y * self.layout.1, row);
        }
    }

    fn focus_top(&mut self) -> std::io::Result<()> {
        let (Some(w), Some(x)) = (self.wins.last(), &mut self.x) else { return Ok(()) };
        let (id, root) = (w.id, x.root);
        x.focus(id);
        x.set(root, "_NET_ACTIVE_WINDOW", WINDOW, &[id])?;
        let take = x.atom("WM_TAKE_FOCUS")?;
        if x.numbers(id, "WM_PROTOCOLS").contains(&take) {
            x.tell(id, "WM_TAKE_FOCUS")?;
        }
        Ok(())
    }

    fn states(&mut self, i: usize) -> std::io::Result<()> {
        let (Some(w), Some(x)) = (self.wins.get(i), &mut self.x) else { return Ok(()) };
        let mut v = vec![];
        if w.main {
            v.extend([x.atom("_NET_WM_STATE_MAXIMIZED_HORZ")?, x.atom("_NET_WM_STATE_MAXIMIZED_VERT")?]);
        }
        if w.full {
            v.push(x.atom("_NET_WM_STATE_FULLSCREEN")?);
        }
        x.set(w.id, "_NET_WM_STATE", ATOM, &v)
    }

    fn event(&mut self, e: Event) -> std::io::Result<()> {
        let Some(x) = &mut self.x else { return Ok(()) };
        match e {
            Event::Map(id) => {
                self.wins.retain(|w| w.id != id);
                let owner = x.numbers(id, "WM_TRANSIENT_FOR").first().copied().unwrap_or(0);
                let dialog = x.atom("_NET_WM_WINDOW_TYPE_DIALOG")?;
                let small = x.numbers(id, "_NET_WM_WINDOW_TYPE").first() == Some(&dialog);
                let main = !(owner != 0 || small);
                let (w, h) = self.view;
                let at = if main { [0, 0, w, h] } else { centred(x.place(id).unwrap_or([0, 0, 300, 200]), (w, h)) };
                let title = title_of(x, id);
                x.watch(id);
                if main || self.pic.is_empty() {
                    self.pic = x.numbers(id, "_NET_WM_ICON");
                    if self.pic.is_empty() {
                        // (some only have a name that an icon file has, too)
                        self.class = x.text(id, "WM_CLASS").split('\0').next().unwrap_or("").to_lowercase();
                    }
                    self.pics.borrow_mut().clear();
                }
                self.wins.push(Win { id, main, full: false, at, title });
                self.states(self.wins.len() - 1)?;
                if let Some(x) = &mut self.x {
                    x.put(id, at, true);
                    x.set(id, "WM_STATE", CARDINAL, &[1, 0])?;
                    x.map(id);
                }
                self.focus_top()?;
                self.state = State::Running;
                self.changed = true;
            }
            Event::Place(id, mask, p) => {
                let known = self.wins.iter_mut().find(|w| w.id == id);
                let mut at = match &known {
                    Some(w) => w.at,
                    None => x.place(id).unwrap_or([0, 0, 1, 1]),
                };
                if !known.as_ref().is_some_and(|w| w.main) {
                    (0..4).filter(|i| mask & [1, 2, 4, 8][*i] != 0).for_each(|i| at[i] = p[i]);
                }
                if let Some(w) = known {
                    if !w.main {
                        at = centred(at, self.view);
                    }
                    w.at = at;
                }
                x.put(id, at, false);
            }
            Event::Gone(id) => {
                let n = self.wins.len();
                self.wins.retain(|w| w.id != id);
                if self.wins.len() != n {
                    self.focus_top()?;
                    self.changed = true;
                }
            }
            Event::Property(id, _) => {
                if let Some(w) = self.wins.iter_mut().find(|w| w.id == id) {
                    w.title = title_of(x, id);
                    if w.main && self.pic.is_empty() {
                        self.pic = x.numbers(id, "_NET_WM_ICON");
                        self.pics.borrow_mut().clear();
                    }
                }
            }
            Event::Message(id, what, v) => {
                let (state, full, active) = (x.atom("_NET_WM_STATE")?, x.atom("_NET_WM_STATE_FULLSCREEN")?, x.atom("_NET_ACTIVE_WINDOW")?);
                let Some(i) = self.wins.iter().position(|w| w.id == id) else { return Ok(()) };
                if what == state && (v[1] == full || v[2] == full) {
                    let w = &mut self.wins[i];
                    w.full = match v[0] { 0 => false, 1 => true, _ => !w.full };
                    self.states(i)?;
                } else if what == active {
                    let w = self.wins.remove(i);
                    x.put(w.id, w.at, true);
                    self.wins.push(w);
                    self.focus_top()?;
                }
            }
            Event::Damage => self.changed = true,
            Event::Copied => x.ask_clip()?,
            Event::Wanted(p) => x.give_clip(&p, &self.clip)?,
            Event::Arrived(0) => {}
            Event::Arrived(p) => {
                let (me, utf8) = (x.me, x.atom("UTF8_STRING")?);
                let (kind, b) = x.get(me, p, true)?;
                if kind == utf8 && !b.is_empty() {
                    self.clip = String::from_utf8_lossy(&b).into_owned();
                    self.asks.push(Ask::Clip(self.clip.clone()));
                }
            }
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.x = None;
        self.picture = None;
        for c in [self.child.take(), self.server.take()].into_iter().flatten() {
            sys::end_group(c);
        }
        if self.dir.starts_with("/dev/shm") {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn fail(&mut self, why: String) {
        self.stop();
        self.wins.clear();
        self.state = State::Failed(why, false);
    }

    fn install_at(r: Rect) -> Rect {
        Rect::new(r.x + r.w / 2 - 70, r.y + r.h / 2 + 50, 140, 30)
    }
}

/// In the middle, and not bigger than what can be seen.
/// The first layout in /etc/default/keyboard and its variant.
fn keyboard(t: &str) -> Option<(String, String)> {
    let get = |k: &str| {
        let v = t.lines().rev().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')).unwrap_or("").trim_matches(['"', '\'']);
        v.split(',').next().unwrap_or("").trim().to_string()
    };
    let (l, v) = (get("XKBLAYOUT"), get("XKBVARIANT"));
    let ok = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    (!l.is_empty() && !l.starts_with('-') && ok(&l) && ok(&v) && !v.starts_with('-')).then_some((l, v))
}

fn centred(p: [i32; 4], (w, h): (i32, i32)) -> [i32; 4] {
    let (pw, ph) = (p[2].clamp(1, w.max(1)), p[3].clamp(1, h.max(1)));
    [(w - pw) / 2, (h - ph) / 2, pw, ph]
}

fn title_of(x: &mut X, id: Id) -> String {
    let t = x.text(id, "_NET_WM_NAME");
    if t.is_empty() { x.text(id, "WM_NAME") } else { t }
}

/// An X window of k times the desktop's pixels at `r`: on the desktop one of
/// every k x k (marked FINE), and all of them on the sheet the screen shows.
pub fn sharp(c: &mut Canvas, px: &[u32], view: (i32, i32), r: Rect, k: i32) {
    use crate::console::{FINE, SHEET};
    let (vw, vh) = view;
    let q = c.clip().and(r).and(Rect::new(r.x, r.y, vw / k, vh / k));
    if q.empty() {
        return;
    }
    for y in q.y..q.bottom() {
        let from = ((y - r.y) * k * vw) as usize;
        let to = (y * c.w) as usize;
        for x in q.x..q.right() {
            c.px[to + x as usize] = px[from + ((x - r.x) * k) as usize] & 0xffffff | FINE;
        }
    }
    SHEET.with_borrow_mut(|s| {
        if (s.w, s.h) != (c.w * k, c.h * k) {
            *s = Canvas::new(c.w * k, c.h * k);
        }
        let n = (q.w * k) as usize;
        for y in q.y * k..q.bottom() * k {
            let from = ((y - r.y * k) * vw + (q.x - r.x) * k) as usize;
            let to = (y * s.w + q.x * k) as usize;
            s.px[to..to + n].copy_from_slice(&px[from..from + n]);
        }
    });
}

impl Drop for XApp {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Native for XApp {
    fn title(&self) -> String {
        let t = self.wins.iter().rev().find(|w| w.main).map_or("", |w| &w.title);
        if t.is_empty() { self.name.clone() } else { t.into() }
    }
    fn size(&self) -> (i32, i32) {
        (1000.min(self.most.0 / self.k * 9 / 10), 680.min(self.most.1 / self.k * 17 / 20))
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let k = self.k;
        self.want = (r.w * k, r.h * k);
        if matches!(self.state, State::Running) && !self.px.is_empty() {
            if self.view.0 < r.w * k || self.view.1 < r.h * k {
                c.fill(r, l.panel);
            }
            if k == 1 {
                return c.blit(&self.px, self.view.0, self.view.1, r.x, r.y);
            }
            return sharp(c, &self.px, self.view, r, k);
        }
        c.fill(r, l.panel);
        let (text, more) = match &self.state {
            State::Failed(t, more) => (t.clone(), *more),
            _ => (format!("Starting {} ...", self.name), false),
        };
        let lines = wrap(&text, (r.w - 40).min(520));
        let top = r.y + r.h / 2 - lines.len() as i32 * 9;
        for (i, t) in lines.iter().enumerate() {
            c.text_center(Rect::new(r.x, top + i as i32 * 18, r.w, 18), t, l.text);
        }
        if more {
            button(c, XApp::install_at(r), "Install it", l, true);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if matches!(self.state, State::Failed(_, true)) && k.sym == Sym::Enter {
            self.install();
        }
        if let Some(x) = &mut self.x {
            x.key(k);
            let _ = x.flush();
        }
        false
    }
    /// (Ctrl+V comes here: what was copied in another window comes along)
    fn paste(&mut self, t: &str) -> bool {
        if let Some(x) = &mut self.x {
            if t != self.clip && !t.is_empty() {
                self.clip = t.into();
                let _ = x.own_clip();
            }
            x.key(&Key { sym: Sym::Char('v'), mods: CTRL, repeat: false });
            let _ = x.flush();
        }
        true
    }
    fn mouse(&mut self, m: Mouse, px: i32, py: i32, r: Rect) -> bool {
        if matches!(self.state, State::Failed(_, true)) && matches!(m, Mouse::Down(1)) && XApp::install_at(r).contains(px, py) {
            self.install();
        }
        let (w, h) = self.view;
        let (px, py) = (px * self.k + self.k / 2, py * self.k + self.k / 2);
        if let Some(x) = &mut self.x {
            x.pointer(px.clamp(0, (w - 1).max(0)), py.clamp(0, (h - 1).max(0)));
            match m {
                Mouse::Move => {}
                Mouse::Down(b) => x.button(b, true),
                Mouse::Double => x.button(1, true),
                Mouse::Up(b) => x.button(b, false),
                Mouse::Wheel(n) => {
                    for _ in 0..((n.abs() + 2) / 3).min(8) {
                        x.button(if n < 0 { 4 } else { 5 }, true);
                        x.button(if n < 0 { 4 } else { 5 }, false);
                    }
                }
            }
            let _ = x.flush();
        }
        false
    }
    fn tick(&mut self) -> bool {
        match self.state {
            State::Failed(..) => return false,
            State::Server(since) => {
                if self.server.as_mut().is_some_and(|s| s.try_wait().is_ok_and(|e| e.is_some())) || since.elapsed() > Duration::from_secs(15) {
                    self.fail("The X server did not start (see ~/.cache/kilobyte-xwin.log).".into());
                    return true;
                }
                // (its size is known when it has been drawn once)
                if self.want != (0, 0) && Path::new(&format!("/tmp/.X11-unix/X{}", self.display)).exists() {
                    if let Err(e) = self.begin() {
                        if since.elapsed() > Duration::from_secs(5) {
                            self.fail(format!("{} could not be started: {}", self.name, e));
                            return true;
                        }
                    }
                }
                return false;
            }
            _ => {}
        }
        let events = match self.x.as_mut().map(X::events) {
            Some(Ok(v)) => v,
            _ => {
                // The X server is gone, so everything is.
                self.asks.push(Ask::Close);
                return false;
            }
        };
        for e in events {
            // (windows may go while they are asked about)
            let _ = self.event(e);
        }
        if self.want != self.view && self.want != (0, 0) && self.last.elapsed() > Duration::from_millis(60) {
            let _ = self.resize();
        }
        let over = match &self.typed {
            Some(t) => t.open.load(Ordering::SeqCst) <= 0,
            None => self.child.as_mut().is_none_or(|c| c.try_wait().is_ok_and(|e| e.is_some())),
        };
        if over && self.wins.is_empty() {
            let since = *self.alone.get_or_insert_with(Instant::now);
            if matches!(self.state, State::Running) {
                if since.elapsed() > Duration::from_millis(1500) || self.closing.is_some() {
                    self.asks.push(Ask::Close);
                }
            } else if since.elapsed() > Duration::from_secs(4) {
                let log = std::fs::read_to_string(XApp::log()).unwrap_or_default();
                let why = log.lines().rev().find(|l| !l.trim().is_empty() && !l.contains("xkbcomp") && !l.contains("_XSERV")).unwrap_or("").to_string();
                self.fail(format!("{} ended without showing a window. {}", self.name, why));
                return true;
            }
        } else {
            self.alone = None;
        }
        let again = self.changed && self.last.elapsed() >= Duration::from_millis(25);
        if again {
            self.changed = false;
            self.last = Instant::now();
            if let Some(x) = &mut self.x {
                x.seen();
                let _ = x.flush();
            }
            self.copy_picture();
        }
        again
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn closing(&mut self) -> bool {
        // Its own windows are closed the kind way: it may ask about them.
        let stuck = self.closing.is_some_and(|t| t.elapsed() > Duration::from_secs(4) && t.elapsed() < Duration::from_secs(60));
        let (Some(x), false) = (&mut self.x, stuck || self.wins.is_empty()) else { return true };
        self.closing = Some(Instant::now());
        for w in self.wins.iter().rev() {
            let del = x.atom("WM_DELETE_WINDOW").unwrap_or(0);
            if x.numbers(w.id, "WM_PROTOCOLS").contains(&del) {
                let _ = x.tell(w.id, "WM_DELETE_WINDOW");
            } else {
                x.kill(w.id);
            }
        }
        let _ = x.flush();
        false
    }
    fn icon(&self, n: i32) -> Option<Rc<Img>> {
        if self.browser || !matches!(self.state, State::Running) {
            return None; // (the Browser has one of ours)
        }
        self.pics.borrow_mut().entry(n).or_insert_with(|| crate::appicon::from_window(&self.pic, n).map(Rc::new).or_else(|| crate::appicon::of(&format!("icon:{}", self.class), n))).clone()
    }
    fn process(&self) -> Option<u32> {
        self.child.as_ref().map(|c| c.id())
    }
    fn caller(&mut self, group: i32, s: UnixStream) -> Option<UnixStream> {
        let there = self.x.is_some();
        match &mut self.typed {
            Some(t) if t.group == group && !matches!(self.state, State::Failed(..)) => {
                if there {
                    t.open.fetch_add(1, Ordering::SeqCst);
                    crate::gate::relay(s, self.display, self.cookie, t.open.clone());
                } else {
                    t.waiting.push(s);
                }
                None
            }
            _ => Some(s),
        }
    }
    fn lively(&self) -> bool {
        self.changed || matches!(self.state, State::Server(_))
    }
    fn fd(&self) -> Option<RawFd> {
        self.x.as_ref().map(X::fd)
    }
    fn open(&mut self, p: &Path) -> bool {
        if !self.browser {
            return false;
        }
        let argv = browser_command(Some(p));
        // (it hands the page to the one that runs, and ends)
        self.x.is_some() && self.run(&argv).map(sys::forget).is_ok()
    }
    fn dump(&self) -> String {
        let state = match &self.state {
            State::Server(_) => "server",
            State::Program => "program",
            State::Running => "running",
            State::Failed(..) => "failed",
        };
        let wins: Vec<String> = self.wins.iter().map(|w| format!("[{} {:?}{}{}]", w.title, w.at, if w.main { "" } else { " dialog" }, if w.full { " full" } else { "" })).collect();
        let lit = self.px.iter().filter(|p| **p != 0).count() * 100 / self.px.len().max(1);
        format!("{} {} {} {}% lit", self.name, state, wins.join(" "), lit)
    }
}

impl XApp {
    fn install(&mut self) {
        let sh = format!("echo 'Installing the Browser ...'; sudo apt-get update -q && sudo apt-get install -y --no-install-recommends {}; echo; read -r -n 1 -s -p 'Press any key.'", PACKAGES);
        self.asks.push(Ask::Run("Terminal".into(), "Install the Browser".into(), vec!["bash".into(), "-c".into(), sh]));
        self.asks.push(Ask::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_windows_are_sharp_on_a_large_screen() {
        use crate::console::{Screen, FINE};
        // the desktop 20 x 12, the screen twice that; an X window of 8 x 5 at 3, 2
        let (k, r) = (2, Rect::new(3, 2, 8, 5));
        let view = (r.w * k, r.h * k);
        let px: Vec<u32> = (0..view.0 * view.1).map(|i| 0x100000 * (i % view.0) as u32 + (i / view.0) as u32).collect();
        let mut c = Canvas::new(20, 12);
        c.fill(c.all(), 0x123456);
        sharp(&mut c, &px, view, r, k);
        // on the desktop: one of every 2 x 2, marked
        assert_eq!(c.px[(2 * 20 + 3) as usize], FINE);
        assert_eq!(c.px[(3 * 20 + 4) as usize], 0x200002 | FINE);
        assert_eq!(c.px[(2 * 20 + 2) as usize], 0x123456);
        // a menu over it: its pixels are the desktop's again
        c.fill(Rect::new(9, 5, 4, 4), 0xabcdef);
        // on the screen: all of the window's own pixels, the rest doubled
        let mut screen = Screen::memory(40, 24, 32);
        screen.scale = k;
        let shown = screen.picture(&c);
        let at = |x: i32, y: i32| shown.px[(y * 40 + x) as usize];
        assert_eq!(at(6, 4), 0);
        assert_eq!(at(7, 5), 0x100001);
        assert_eq!(at(13, 9), 0x700005);
        assert_eq!(at(18, 10), 0xabcdef);
        assert_eq!((at(4, 4), at(5, 5)), (0x123456, 0x123456));
        // with the clip: only what is drawn changes
        let mut c2 = Canvas::new(20, 12);
        let old = c2.set_clip(Rect::new(0, 0, 5, 12));
        sharp(&mut c2, &px, view, r, k);
        c2.set_clip(old);
        assert!(c2.px[(3 * 20 + 4) as usize] & FINE != 0 && c2.px[(3 * 20 + 6) as usize] == 0);
    }

    #[test]
    fn programs_are_told_their_size() {
        assert_eq!((dpi(100), dpi(150), dpi(50), dpi(200)), (96, 144, 48, 192));
        assert_eq!(resources(125), "Xft.dpi:\t120\n");
        // XSETTINGS: 150 % is a window scale of 1 and 144 dots per inch; 200 % a scale of 2
        let b = xsettings(150);
        assert_eq!((b[0], u32::from_le_bytes(b[8..12].try_into().unwrap())), (0, 3));
        assert_eq!(&b[16..23], b"Xft/DPI");
        assert_eq!(i32::from_le_bytes(b[28..32].try_into().unwrap()), 144 * 1024);
        let b = xsettings(200);
        let at = b.windows(23).position(|w| w == b"Gdk/WindowScalingFactor").unwrap() + 24 + 4;
        assert_eq!(i32::from_le_bytes(b[at..at + 4].try_into().unwrap()), 2);
        // (the setting, with what is not a number or too much)
        assert!((25..=400).contains(&size_percent()));
    }

    #[test]
    fn addresses() {
        assert_eq!(address(Path::new("/home/ann/https:/debian.org/a")), "https://debian.org/a");
        assert_eq!(address(Path::new("https://debian.org/a?b=c")), "https://debian.org/a?b=c");
        assert_eq!(address(Path::new("/home/ann/a.html")), "/home/ann/a.html");
        assert_eq!(address(Path::new("about:config")), "about:config");
    }

    #[test]
    fn the_keyboard_of_the_settings() {
        let k = |t: &str| keyboard(t).map(|(a, b)| format!("{}/{}", a, b));
        assert_eq!(k("XKBMODEL=\"pc105\"\nXKBLAYOUT=\"de\"\nXKBVARIANT=\"\"\n").as_deref(), Some("de/"));
        assert_eq!(k("XKBLAYOUT=us,de\nXKBVARIANT=intl,\n").as_deref(), Some("us/intl"));
        assert_eq!(k("# nothing\n"), None);
        assert_eq!(k("XKBLAYOUT=\"-x\"\n"), None);
    }

    #[test]
    fn the_browser_is_known_by_its_profile() {
        assert_eq!(by_class("chromium (/home/ann/.local/share/megabyte/chromium)\0Chromium\0"), "mb:browser");
        assert_eq!(by_class("chromium\0Chromium\0"), "");
    }

    #[test]
    fn dialogs_stay_in_sight() {
        assert_eq!(centred([0, 0, 200, 100], (1000, 500)), [400, 200, 200, 100]);
        assert_eq!(centred([9, 9, 2000, 900], (1000, 500)), [0, 0, 1000, 500]);
    }
}
